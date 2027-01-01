use super::{client, Account, Discovery, Repository};
use crate::domain::{Issue, Label, Milestone, RemoteId, Snapshot};
use dom_query::Document;
use reqwest::{
    header::{HeaderMap, HeaderValue, RETRY_AFTER},
    Client, Response, StatusCode,
};
use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use uuid::Uuid;

pub const READ_ONLY: &str = "Plane supports read-only access to work items.";
const CLOUD: &str = "https://app.plane.so";
const INVALID_SITE: &str = "Enter the Plane site URL without credentials, query, fragment or /api/v1. Use HTTPS or HTTP on localhost.";
const INVALID: &str = "Incomplete Plane response. Previous data retained. Try refreshing.";
const MISSING: &str =
    "Plane API unavailable. Check the site URL, workspace slug and project access.";
const DENIED: &str =
    "Plane denied access. Check the workspace slug in your Plane URL and your project permissions.";
const BAD_REQUEST: &str = "Plane rejected the request. Check the workspace slug and API version.";
const REJECTED: &str = "Plane rejected the API key. Check its value and expiration.";

pub struct Site {
    pub url: String,
    pub workspace: String,
    pub host: String,
}

impl Site {
    pub fn parse(raw: &str, workspace: &str) -> Result<Self, &'static str> {
        let url = super::site_url(raw, true).ok_or(INVALID_SITE)?;
        let path = url.path().trim_end_matches('/');
        if path.ends_with("/api/v1") || path.ends_with("/api/v2") {
            return Err(INVALID_SITE);
        }
        let url = match url.as_str().trim_end_matches('/') {
            "https://api.plane.so" => CLOUD,
            site => site,
        };
        let workspace = workspace.trim();
        if workspace.is_empty()
            || workspace.len() > 255
            || !workspace
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Enter the workspace slug from your Plane URL, for example my-team.");
        }
        Ok(Self {
            url: url.to_owned(),
            workspace: workspace.to_owned(),
            host: format!("plane:{url}/{workspace}"),
        })
    }

    fn api(&self, path: &str) -> String {
        let base = if self.url == CLOUD {
            "https://api.plane.so"
        } else {
            &self.url
        };
        format!("{base}/api/v1/{path}")
    }
}

// Large projects may span more than one Plane rate window. Only wait for
// an explicit reset in the next minute, then retry that same GET once.
fn retry_delay(headers: &HeaderMap, now: u64) -> Option<Duration> {
    let seconds = if let Some(value) = headers.get(RETRY_AFTER) {
        value.to_str().ok()?.parse::<u64>().ok()?
    } else {
        let reset = headers
            .get("x-ratelimit-reset")?
            .to_str()
            .ok()?
            .parse::<u64>()
            .ok()?;
        reset.checked_sub(now)?.checked_add(1)?
    };
    (seconds <= 61).then(|| Duration::from_secs(seconds))
}

struct Api<'a> {
    client: Client,
    key: HeaderValue,
    site: &'a Site,
}

impl<'a> Api<'a> {
    fn new(site: &'a Site, token: &str) -> Result<Self, &'static str> {
        let mut key = HeaderValue::from_str(token).map_err(|_| REJECTED)?;
        key.set_sensitive(true);
        Ok(Self {
            client: client()?,
            key,
            site,
        })
    }

    async fn get(&self, path: &str) -> Result<Response, &'static str> {
        let send = || {
            self.client
                .get(self.site.api(path))
                .header("X-API-Key", self.key.clone())
                .send()
        };
        let unreachable =
            |_| "Cannot reach Plane. Check the site URL, network and HTTPS certificate.";
        let mut response = send().await.map_err(unreachable)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let now = time::OffsetDateTime::now_utc().unix_timestamp() as u64;
            if let Some(delay) = retry_delay(response.headers(), now) {
                drop(response);
                tokio::time::sleep(delay).await;
                response = send().await.map_err(unreachable)?;
            }
        }
        match response.status() {
            StatusCode::OK => Ok(response),
            StatusCode::BAD_REQUEST => Err(BAD_REQUEST),
            StatusCode::UNAUTHORIZED => Err(REJECTED),
            StatusCode::FORBIDDEN => Err(DENIED),
            StatusCode::NOT_FOUND => Err(MISSING),
            StatusCode::TOO_MANY_REQUESTS => Err("Plane rate limit reached. Try again later."),
            status if status.is_redirection() => {
                Err("Plane redirected the request. Enter the final site URL.")
            }
            _ => Err("Plane could not complete the request. Try again later."),
        }
    }

    fn projects(&self) -> String {
        format!("workspaces/{}/projects/", self.site.workspace)
    }

    async fn project(&self, id: Uuid) -> Result<Project, &'static str> {
        let project: Project = self
            .get(&format!("{}{id}/", self.projects()))
            .await?
            .json()
            .await
            .map_err(|_| INVALID)?;
        if project.id != id {
            return Err("Plane project identity changed. Refresh the project list.");
        }
        project.validate()?;
        Ok(project)
    }

    async fn pages<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &str,
    ) -> Result<Vec<T>, &'static str> {
        let mut rows = Vec::new();
        let mut cursor = String::new();
        let mut total = None;
        let projects = self.projects();
        let limit = if path == projects { 100 } else { 1000 };
        let collection = path.strip_prefix(&projects).ok_or(INVALID)?;
        let allow_array = collection.contains("/milestones/")
            || collection.ends_with("/project-members/")
            || collection.ends_with("/issues/");
        for page in 1..=limit {
            let response = match self
                .get(&format!("{path}?per_page=100{query}{cursor}"))
                .await
            {
                // Never switch endpoints or workspaces partway through a list.
                Err(MISSING | BAD_REQUEST | DENIED) if page > 1 => return Err(INVALID),
                other => other?,
            };
            let batch: Batch<T> = response.json().await.map_err(|_| INVALID)?;
            let page_data = match batch {
                Batch::Page(data) => data,
                // Only some v1 collections also support unpaginated arrays.
                Batch::Array(items) if allow_array && page == 1 && items.len() <= limit * 100 => {
                    return Ok(items);
                }
                _ => return Err(INVALID),
            };
            let count = page_data.results.len();
            if count > 100
                || (page_data.results.is_empty() && (page > 1 || page_data.next_page_results))
                || page_data.count.is_some_and(|n| n != count)
                || (page > 1 && total != page_data.total_results)
            {
                return Err(INVALID);
            }
            total = page_data.total_results;
            rows.extend(page_data.results);
            if !page_data.next_page_results {
                if total.is_some_and(|n| n != rows.len()) {
                    return Err(INVALID);
                }
                return Ok(rows);
            }
            // Plane v1 cursors are page-size:offset:direction. Never follow supplied URLs.
            let next = page_data.next_cursor.ok_or(INVALID)?;
            if next != format!("{count}:{page}:0") || total.is_some_and(|n| rows.len() >= n) {
                return Err(INVALID);
            }
            cursor = format!("&cursor={next}");
        }
        Err("Plane pagination limit reached. Previous data retained.")
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Batch<T> {
    Page(Page<T>),
    Array(Vec<T>),
}

#[derive(Deserialize)]
struct Page<T> {
    results: Vec<T>,
    count: Option<usize>,
    total_results: Option<usize>,
    next_page_results: bool,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct User {
    id: Uuid,
    display_name: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
}

impl User {
    fn name(&self) -> String {
        if let Some(name) = self
            .display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            return name.to_owned();
        }
        let name = format!(
            "{} {}",
            self.first_name.as_deref().unwrap_or_default(),
            self.last_name.as_deref().unwrap_or_default()
        );
        name.trim().to_owned()
    }
}

#[derive(Deserialize)]
struct Project {
    id: Uuid,
    name: String,
    identifier: String,
    description: Option<String>,
    network: Option<u8>,
    archived_at: Option<String>,
    cycle_view: Option<bool>,
}

impl Project {
    fn validate(&self) -> Result<(), &'static str> {
        if self.id.is_nil() || self.name.trim().is_empty() || self.identifier.trim().is_empty() {
            return Err(INVALID);
        }
        Ok(())
    }
}

impl Api<'_> {
    async fn account(&self) -> Result<Account, &'static str> {
        let user: User = self
            .get("users/me/")
            .await?
            .json()
            .await
            .map_err(|_| INVALID)?;
        let account = Account {
            id: RemoteId::Uuid(user.id),
            login: user.name(),
        };
        if user.id.is_nil() || account.login.is_empty() {
            return Err(INVALID);
        }
        Ok(account)
    }

    async fn project_list(&self) -> Result<Vec<Project>, &'static str> {
        self.pages(&self.projects(), "").await
    }
}

// Try the exact slug first. Only a newly supplied key may resolve a differently
// cased workspace, and only after authenticating on the same site.
pub async fn connect(site: Site, token: &str) -> Result<(Site, Discovery), &'static str> {
    let api = Api::new(&site, token)?;
    let account = api.account().await?;
    let (site, projects) = match api.project_list().await {
        Err(DENIED | MISSING) if site.workspace.bytes().any(|b| b.is_ascii_uppercase()) => {
            let lower = Site::parse(&site.url, &site.workspace.to_ascii_lowercase())?;
            let projects = Api::new(&lower, token)?.project_list().await?;
            (lower, projects)
        }
        result => (site, result?),
    };
    let result = discovery(&site, account, projects)?;
    Ok((site, result))
}

pub async fn discover(site: &Site, token: &str) -> Result<Discovery, &'static str> {
    let api = Api::new(site, token)?;
    let account = api.account().await?;
    discovery(site, account, api.project_list().await?)
}

fn discovery(
    site: &Site,
    account: Account,
    projects: Vec<Project>,
) -> Result<Discovery, &'static str> {
    let mut repositories = Vec::new();
    let mut ids = HashSet::new();
    for p in projects {
        p.validate()?;
        if !ids.insert(p.id) {
            return Err(INVALID);
        }
        repositories.push(Repository {
            id: RemoteId::Uuid(p.id),
            full_name: format!("{}/{}", site.workspace, p.identifier),
            display_name: Some(p.name),
            private: p.network != Some(2),
            archived: p.archived_at.is_some(),
            description: p.description,
        });
    }
    let mut discovery = Discovery::new(account, repositories);
    discovery.site = Some(site.url.clone());
    discovery.workspace = Some(site.workspace.clone());
    discovery.host = Some(site.host.clone());
    Ok(discovery)
}

pub async fn repository(site: &Site, token: &str, id: Uuid) -> Result<String, &'static str> {
    Ok(Api::new(site, token)?.project(id).await?.name)
}

#[derive(Deserialize)]
struct WorkItem {
    id: Uuid,
    project: Uuid,
    parent: Option<Relation<Parent>>,
    parent_id: Option<Uuid>,
    sequence_id: i64,
    name: String,
    description_html: Option<String>,
    description_stripped: Option<String>,
    created_by: Option<Relation<User>>,
    assignees: Vec<Relation<User>>,
    labels: Vec<Relation<Label>>,
    state: Relation<State>,
    created_at: String,
    updated_at: String,
}

#[derive(Deserialize)]
struct Parent {
    id: Uuid,
}

// Some self-hosted releases return IDs even with expand. Resolve only the
// collections needed by this refresh, once per project.
#[derive(Deserialize)]
#[serde(untagged)]
enum Relation<T> {
    Id(Uuid),
    Expanded(T),
}

impl<T> Relation<T> {
    fn needs_lookup(&self) -> bool {
        matches!(self, Self::Id(_))
    }

    fn resolve<'a>(&'a self, lookup: &'a HashMap<RemoteId, T>) -> Option<&'a T> {
        match self {
            Self::Id(id) => lookup.get(&RemoteId::Uuid(*id)),
            Self::Expanded(value) => Some(value),
        }
    }
}

#[derive(Deserialize)]
struct State {
    id: Uuid,
    name: String,
    group: String,
}

#[derive(Deserialize)]
struct Group {
    id: Uuid,
    project: Option<Uuid>,
    #[serde(alias = "title")]
    name: String,
    description: Option<String>,
    #[serde(alias = "target_date")]
    end_date: Option<String>,
    status: Option<String>,
    total_issues: Option<usize>,
}

#[derive(Deserialize)]
struct Member {
    id: Uuid,
    issue: Option<Uuid>,
    project: Option<Uuid>,
    cycle: Option<Uuid>,
    milestone: Option<Uuid>,
}

impl Api<'_> {
    async fn groups(
        &self,
        project: &Project,
        root: &str,
        issues: &mut [Issue],
    ) -> Result<Vec<Milestone>, &'static str> {
        let milestones = match self.pages::<Group>(&format!("{root}milestones/"), "").await {
            Err(MISSING) => vec![],
            other => other?,
        };
        // Community editions expose cycles but may have no milestone API.
        let (kind, member_path, groups) = if !milestones.is_empty() {
            ("milestones", "work-items", milestones)
        } else if project.cycle_view != Some(false) {
            let groups = self.pages::<Group>(&format!("{root}cycles/"), "").await?;
            ("cycles", "cycle-issues", groups)
        } else {
            return Ok(vec![]);
        };
        let mut result = Vec::new();
        let mut ids = HashSet::new();
        let mut membership = HashMap::new();
        for group in groups {
            if group.id.is_nil()
                || !ids.insert(group.id)
                || group.name.trim().is_empty()
                || group.project.is_some_and(|id| id != project.id)
            {
                return Err(INVALID);
            }
            let id = RemoteId::Uuid(group.id);
            if !issues.is_empty() && group.total_issues != Some(0) {
                let path = format!("{root}{kind}/{}/{member_path}/", group.id);
                for member in self.pages::<Member>(&path, "").await? {
                    // Some versions return work items, others return association records.
                    let issue = RemoteId::Uuid(member.issue.unwrap_or(member.id));
                    if member.project.is_some_and(|p| p != project.id)
                        || member
                            .cycle
                            .or(member.milestone)
                            .is_some_and(|m| m != group.id)
                        || membership.insert(issue, id).is_some()
                    {
                        return Err(INVALID);
                    }
                }
            }
            result.push(Milestone {
                inherited: false,
                id,
                name: group.name,
                closed: group.status.as_deref() == Some("completed"),
                description: group.description,
                due: group.end_date,
                open_issues: 0,
                closed_issues: 0,
            });
        }
        for item in issues {
            item.milestone_id = membership.get(&item.id).copied();
        }
        Ok(result)
    }
}

fn is_item_link(href: &str, site: &Site) -> bool {
    let prefix = format!("{}/{}/projects/", site.url, site.workspace);
    let Some(path) = href.strip_prefix(&prefix) else {
        return false;
    };
    let mut parts = path.trim_end_matches('/').split('/');
    let uuid = |s: &str| Uuid::parse_str(s).is_ok_and(|id| id.to_string() == s);
    parts.next().is_some_and(uuid)
        && matches!(parts.next(), Some("issues" | "work-items"))
        && parts.next().is_some_and(uuid)
        && parts.next().is_none()
}

fn body(item: &WorkItem, site: &Site) -> String {
    let Some(html) = item
        .description_html
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return item.description_stripped.clone().unwrap_or_default();
    };
    let document = Document::from(html);
    for link in document.select("a").nodes() {
        if !link.attr("href").is_some_and(|s| is_item_link(&s, site)) {
            link.remove_attr("href");
        }
    }
    for image in document.select("img, image-component").nodes() {
        let alt = image.attr("alt").unwrap_or_default();
        image.rename("span");
        image.remove_all_attrs();
        image.set_text(alt);
    }
    document
        .md(Some(&[
            "script", "style", "meta", "head", "iframe", "object", "svg",
        ]))
        .to_string()
}

impl Api<'_> {
    async fn items(&self, path: &str) -> Result<Vec<WorkItem>, &'static str> {
        let query = "&expand=state,labels,assignees,created_by&order_by=created_at";
        match self.pages(path, query).await {
            Err(BAD_REQUEST) => self.pages(path, "&order_by=created_at").await,
            other => other,
        }
    }
}

pub async fn changes(
    site: &Site,
    token: &str,
    id: Uuid,
) -> Result<(String, Snapshot), &'static str> {
    let api = Api::new(site, token)?;
    let project = api.project(id).await?;
    let root = format!("{}{id}/", api.projects());
    let items = match api.items(&format!("{root}work-items/")).await {
        Err(MISSING) => api.items(&format!("{root}issues/")).await?,
        other => other?,
    };
    let mut states = HashMap::new();
    if items.iter().any(|i| i.state.needs_lookup()) {
        for state in api.pages::<State>(&format!("{root}states/"), "").await? {
            states.insert(RemoteId::Uuid(state.id), state);
        }
    }
    let mut labels = HashMap::new();
    if items
        .iter()
        .any(|i| i.labels.iter().any(Relation::needs_lookup))
    {
        for label in api.pages::<Label>(&format!("{root}labels/"), "").await? {
            labels.insert(label.id, label);
        }
    }
    let mut users = HashMap::new();
    if items.iter().any(|i| {
        i.assignees
            .iter()
            .chain(&i.created_by)
            .any(Relation::needs_lookup)
    }) {
        for user in api
            .pages::<User>(&format!("{root}project-members/"), "")
            .await?
        {
            users.insert(RemoteId::Uuid(user.id), user);
        }
    }
    let user_name = |user: &Relation<User>| {
        user.resolve(&users)
            .map(User::name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown".into())
    };
    let mut ids = HashSet::new();
    let mut numbers = HashSet::new();
    let mut issues = Vec::new();
    for item in items {
        let state = item.state.resolve(&states).ok_or(INVALID)?;
        let item_labels = item
            .labels
            .iter()
            .map(|label| label.resolve(&labels).cloned().ok_or(INVALID))
            .collect::<Result<Vec<_>, _>>()?;
        if item.project != id
            || item.id.is_nil()
            || !ids.insert(item.id)
            || item.sequence_id <= 0
            || !numbers.insert(item.sequence_id)
            || item.name.trim().is_empty()
            || state.id.is_nil()
            || state.name.trim().is_empty()
            || item_labels.iter().any(|l| {
                !matches!(l.id, RemoteId::Uuid(u) if !u.is_nil()) || l.name.trim().is_empty()
            })
        {
            return Err(INVALID);
        }
        let closed = match state.group.as_str() {
            "completed" | "cancelled" | "canceled" => true,
            "backlog" | "unstarted" | "started" | "triage" => false,
            _ => return Err(INVALID),
        };
        let parent = match &item.parent {
            Some(Relation::Id(id)) => Some(*id),
            Some(Relation::Expanded(parent)) => Some(parent.id),
            None => item.parent_id,
        };
        issues.push(Issue {
            body: body(&item, site),
            id: RemoteId::Uuid(item.id),
            number: item.sequence_id,
            identifier: Some(format!("{}-{}", project.identifier, item.sequence_id)),
            title: item.name,
            author: item
                .created_by
                .as_ref()
                .map(user_name)
                .unwrap_or_else(|| "Unknown".into()),
            closed,
            reason: Some(state.name.clone()),
            plane_group: Some(state.group.clone()),
            parent_id: parent
                .filter(|p| *p != item.id && !p.is_nil())
                .map(RemoteId::Uuid),
            github_links: None,
            milestone_id: None,
            labels: item_labels,
            assignees: item.assignees.iter().map(user_name).collect(),
            created: item.created_at,
            updated: item.updated_at,
            url: format!(
                "{}/{}/projects/{id}/issues/{}",
                site.url, site.workspace, item.id
            ),
        });
    }
    let milestones = api.groups(&project, &root, &mut issues).await?;
    Ok((project.name, Snapshot { issues, milestones }))
}

pub(super) async fn relations(
    site: &Site,
    token: &str,
    project: Uuid,
    issue: Uuid,
) -> Result<serde_json::Value, &'static str> {
    let api = Api::new(site, token)?;
    api.get(&format!(
        "{}{project}/work-items/{issue}/relations/",
        api.projects()
    ))
    .await?
    .json()
    .await
    .map_err(|_| INVALID)
}

#[cfg(test)]
mod tests;
