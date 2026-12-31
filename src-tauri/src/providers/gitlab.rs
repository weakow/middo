use super::{client, Account, Discovery, Repository};
use crate::domain::{Issue, Label, Milestone, Snapshot};
use reqwest::{
    header::{HeaderMap, HeaderValue, LINK},
    Client, Response, StatusCode,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    future::Future,
};

const INVALID: &str = "Incomplete GitLab response. Previous data retained. Try refreshing.";
const SCOPE: &str = "GitLab denied access. Create a personal access token with the read_api scope.";
const REJECTED: &str =
    "GitLab rejected the token. Check its value and expiration or create a new token with read_api.";
const INVALID_SITE: &str =
    "Enter the GitLab site URL starting with https://, without credentials, query, fragment or /api/v4.";

pub struct Site(String);

impl Site {
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        let url = super::site_url(raw, false).ok_or(INVALID_SITE)?;
        if url.path().trim_end_matches('/').ends_with("/api/v4") {
            return Err(INVALID_SITE);
        }
        Ok(Self(url.as_str().trim_end_matches('/').to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn api(&self, path: &str) -> String {
        format!("{}/api/v4/{path}", self.as_str())
    }
}

#[derive(Deserialize)]
struct TokenInfo {
    active: bool,
    user_id: i64,
    #[serde(default)]
    scopes: Vec<String>,
}

#[derive(Deserialize)]
struct User {
    id: i64,
    username: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Visibility {
    Public,
    Internal,
    Private,
}

#[derive(Deserialize)]
struct Project {
    id: i64,
    path_with_namespace: String,
    name_with_namespace: String,
    visibility: Visibility,
    archived: bool,
    description: Option<String>,
}

impl TryFrom<Project> for Repository {
    type Error = &'static str;

    fn try_from(p: Project) -> Result<Self, Self::Error> {
        if p.id <= 0
            || p.path_with_namespace.trim().is_empty()
            || p.name_with_namespace.trim().is_empty()
        {
            return Err(INVALID);
        }
        Ok(Self {
            id: p.id.into(),
            full_name: p.path_with_namespace,
            display_name: Some(p.name_with_namespace),
            private: !matches!(p.visibility, Visibility::Public),
            archived: p.archived,
            description: p.description,
        })
    }
}

pub(super) fn credential(token: &str) -> Result<HeaderValue, &'static str> {
    let mut credential = HeaderValue::from_str(token).map_err(|_| REJECTED)?;
    credential.set_sensitive(true);
    Ok(credential)
}

pub(super) async fn get(
    client: &Client,
    token: &str,
    url: String,
) -> Result<Response, &'static str> {
    let project_request = url.contains("/api/v4/projects/");
    let response = client
        .get(url)
        .header("PRIVATE-TOKEN", credential(token)?)
        .send()
        .await
        .map_err(|_| "Cannot reach GitLab. Check the site URL, network and HTTPS certificate.")?;
    if project_request
        && matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
        )
    {
        return Err("GitLab project unavailable. Check your membership, issue access and read_api permission.");
    }
    checked(response)
}

fn checked(response: Response) -> Result<Response, &'static str> {
    match response.status() {
        StatusCode::OK => Ok(response),
        StatusCode::UNAUTHORIZED => Err(REJECTED),
        StatusCode::FORBIDDEN => Err(SCOPE),
        StatusCode::NOT_FOUND => {
            Err("GitLab API not found. Check the site URL and installation path.")
        }
        status if status.is_redirection() => {
            Err("GitLab redirected the request. Enter the final HTTPS site URL.")
        }
        StatusCode::TOO_MANY_REQUESTS => Err("GitLab rate limit reached. Try again later."),
        _ => Err("GitLab could not complete the request. Try again later."),
    }
}

fn more(headers: &HeaderMap, page: u32) -> Result<bool, &'static str> {
    // Never send the credential to a URL from a pagination header.
    if headers
        .get("x-page")
        .is_some_and(|value| value != page.to_string().as_str())
    {
        return Err(INVALID);
    }
    let mut linked = false;
    for link in headers.get_all(LINK) {
        for part in link.to_str().map_err(|_| INVALID)?.split(',') {
            if !["next", "prev", "first", "last"]
                .iter()
                .any(|rel| part.contains(&format!("rel=\"{rel}\"")))
            {
                return Err(INVALID);
            }
            linked |= part.contains("rel=\"next\"");
        }
    }
    let next = match headers.get("x-next-page") {
        None => linked,
        Some(value) if value.is_empty() && !linked => false,
        Some(value) if value == (page + 1).to_string().as_str() => true,
        _ => return Err(INVALID),
    };
    if let Some(total) = headers.get("x-total-pages").filter(|v| !v.is_empty()) {
        let pages = total
            .to_str()
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or(INVALID)?;
        if page > pages.max(1) || next != (page < pages) {
            return Err(INVALID);
        }
    }
    Ok(next)
}

pub async fn discover(site: &Site, token: &str) -> Result<Discovery, &'static str> {
    let client = client()?;
    discover_with(site, |url| get(&client, token, url)).await
}

pub async fn account_id(site: &Site, token: &str) -> Result<u64, &'static str> {
    let client = client()?;
    Ok(account(site, |url| get(&client, token, url))
        .await?
        .id
        .git_id()? as u64)
}

async fn account<F: Future<Output = Result<Response, &'static str>>>(
    site: &Site,
    mut request: impl FnMut(String) -> F,
) -> Result<Account, &'static str> {
    let mut fetch = |path: &str| request(site.api(path));
    let info = fetch("personal_access_tokens/self")
        .await?
        .json::<TokenInfo>()
        .await
        .map_err(|_| INVALID)?;
    if !info.active {
        return Err(REJECTED);
    }
    if !info.scopes.iter().any(|s| s == "read_api" || s == "api") {
        return Err(SCOPE);
    }
    let user = fetch("user")
        .await?
        .json::<User>()
        .await
        .map_err(|_| INVALID)?;
    if user.id <= 0 || info.user_id != user.id || user.username.trim().is_empty() {
        return Err(INVALID);
    }
    Ok(Account {
        id: user.id.into(),
        login: user.username,
    })
}

async fn discover_with<F: Future<Output = Result<Response, &'static str>>>(
    site: &Site,
    mut request: impl FnMut(String) -> F,
) -> Result<Discovery, &'static str> {
    let account = account(site, &mut request).await?;
    let mut repositories = Vec::new();
    for page in 1..=100 {
        let response = request(site.api(&format!(
            "projects?membership=true&order_by=id&sort=asc&per_page=100&page={page}"
        )))
        .await?;
        let next = more(response.headers(), page)?;
        let batch = response.json::<Vec<Project>>().await.map_err(|_| INVALID)?;
        if batch.len() > 100 || (batch.is_empty() && (next || page > 1)) {
            return Err(INVALID);
        }
        for project in batch {
            repositories.push(project.try_into()?);
        }
        if !next {
            let mut discovery = Discovery::new(account, repositories);
            discovery.site = Some(site.as_str().to_owned());
            return Ok(discovery);
        }
    }
    Err("Discovery exceeded 10,000 GitLab projects.")
}

pub async fn repository(site: &Site, token: &str, remote: i64) -> Result<String, &'static str> {
    let project = get(&client()?, token, site.api(&format!("projects/{remote}")))
        .await?
        .json::<Project>()
        .await
        .map_err(|_| INVALID)?;
    if remote <= 0 || project.id != remote {
        return Err("GitLab project identity changed. Refresh the project list.");
    }
    Ok(Repository::try_from(project)?.full_name)
}

#[derive(Deserialize)]
struct Reference {
    id: i64,
}

#[derive(Deserialize)]
struct Ticket {
    project_id: i64,
    id: i64,
    iid: i64,
    title: String,
    description: Option<String>,
    state: String,
    author: Option<User>,
    assignees: Vec<User>,
    milestone: Option<Reference>,
    labels: Vec<String>,
    created_at: String,
    updated_at: String,
    web_url: String,
}

#[derive(Deserialize)]
struct Release {
    id: i64,
    project_id: Option<i64>,
    group_id: Option<i64>,
    title: String,
    description: Option<String>,
    due_date: Option<String>,
    state: String,
}

pub(super) async fn pages<
    T: serde::de::DeserializeOwned,
    F: Future<Output = Result<Response, &'static str>>,
>(
    request: &mut impl FnMut(String) -> F,
    path: &str,
) -> Result<Vec<T>, &'static str> {
    let mut rows = Vec::new();
    for page in 1..=1000 {
        let separator = if path.contains('?') { '&' } else { '?' };
        let response = request(format!("{path}{separator}per_page=100&page={page}")).await?;
        let headers = response.headers();
        let next = more(headers, page)?;
        let missing_pagination = !headers.contains_key(LINK)
            && !headers.contains_key("x-next-page")
            && !headers.contains_key("x-total-pages");
        let batch = response.json::<Vec<T>>().await.map_err(|_| INVALID)?;
        if batch.len() > 100
            || (next && batch.len() != 100)
            || (page > 1 && batch.is_empty())
            || (batch.len() == 100 && missing_pagination)
        {
            return Err(INVALID);
        }
        rows.extend(batch);
        if !next {
            return Ok(rows);
        }
    }
    Err("GitLab pagination limit reached. Previous data retained.")
}

pub async fn changes(
    site: &Site,
    token: &str,
    remote: i64,
    cursor: Option<i64>,
) -> Result<Snapshot, &'static str> {
    let client = client()?;
    changes_with(remote, cursor, |path| get(&client, token, site.api(&path))).await
}

async fn changes_with<F: Future<Output = Result<Response, &'static str>>>(
    remote: i64,
    cursor: Option<i64>,
    mut request: impl FnMut(String) -> F,
) -> Result<Snapshot, &'static str> {
    let mut path =
        format!("projects/{remote}/issues?scope=all&state=all&order_by=created_at&sort=asc");
    if let Some(start) = cursor {
        let since = time::OffsetDateTime::from_unix_timestamp(start.saturating_sub(120))
            .map_err(|_| INVALID)?
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| INVALID)?;
        path.push_str(&format!("&updated_after={since}"));
    }
    let tickets: Vec<Ticket> = pages(&mut request, &path).await?;
    let releases: Vec<Release> = pages(
        &mut request,
        &format!("projects/{remote}/milestones?include_ancestors=true"),
    )
    .await?;
    // The issue list returns label names. Resolve stable IDs, including group labels,
    // only when this page set actually contains a labeled issue.
    let mut labels = HashMap::new();
    if tickets.iter().any(|t| !t.labels.is_empty()) {
        let rows: Vec<Label> = pages(
            &mut request,
            &format!("projects/{remote}/labels?include_ancestor_groups=true"),
        )
        .await?;
        for label in rows {
            if !matches!(label.id, super::RemoteId::Number(n) if n > 0) || label.name.is_empty() {
                return Err(INVALID);
            }
            labels.insert(label.name.clone(), label);
        }
    }
    normalize(remote, tickets, releases, labels)
}

fn normalize(
    remote: i64,
    tickets: Vec<Ticket>,
    releases: Vec<Release>,
    labels: HashMap<String, Label>,
) -> Result<Snapshot, &'static str> {
    let mut milestones = Vec::new();
    let mut ids = HashSet::new();
    for m in releases {
        if m.id <= 0
            || !ids.insert(m.id)
            || m.title.trim().is_empty()
            || !matches!(m.state.as_str(), "active" | "closed")
        {
            return Err(INVALID);
        }
        milestones.push(Milestone {
            id: m.id.into(),
            inherited: m.group_id.is_some() || m.project_id != Some(remote),
            name: m.title,
            closed: m.state == "closed",
            description: m.description,
            due: m.due_date,
            // Counts are derived from the merged cache, not this refresh's delta.
            open_issues: 0,
            closed_issues: 0,
        });
    }
    let mut issues = Vec::new();
    let mut numbers = HashSet::new();
    let mut issue_ids = HashSet::new();
    for t in tickets {
        if t.project_id != remote
            || t.id <= 0
            || t.iid <= 0
            || t.title.trim().is_empty()
            || !issue_ids.insert(t.id)
            || !numbers.insert(t.iid)
            || !matches!(t.state.as_str(), "opened" | "closed")
            || t.milestone.as_ref().is_some_and(|m| !ids.contains(&m.id))
        {
            return Err(INVALID);
        }
        issues.push(Issue {
            id: t.id.into(),
            identifier: None,
            number: t.iid,
            title: t.title,
            body: t.description.unwrap_or_default(),
            author: t.author.map_or_else(|| "ghost".into(), |u| u.username),
            closed: t.state == "closed",
            reason: None,
            plane_group: None,
            parent_id: None,
            github_links: None,
            milestone_id: t.milestone.map(|m| m.id.into()),
            labels: t
                .labels
                .iter()
                .map(|name| labels.get(name).cloned().ok_or(INVALID))
                .collect::<Result<_, _>>()?,
            assignees: t.assignees.into_iter().map(|u| u.username).collect(),
            created: t.created_at,
            updated: t.updated_at,
            url: t.web_url,
        });
    }
    Ok(Snapshot { issues, milestones })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;
    use tauri::http::Response as HttpResponse;

    const INFO: &str = include_str!("../../tests/fixtures/gitlab-token-info.json");
    const USER: &str = include_str!("../../tests/fixtures/gitlab-user.json");
    const PROJECTS: &str = include_str!("../../tests/fixtures/gitlab-projects.json");
    const ISSUES: &str = include_str!("../../tests/fixtures/gitlab-issues.json");
    const MILESTONES: &str = include_str!("../../tests/fixtures/gitlab-milestones.json");
    const LABELS: &str = include_str!("../../tests/fixtures/gitlab-labels.json");

    #[test]
    fn sync_paginates_locally_and_fails_closed_on_incomplete_pages() {
        tauri::async_runtime::block_on(async {
            let page = || {
                HttpResponse::builder()
                    .header(LINK, "<https://other.invalid/>; rel=\"next\"")
                    .header("x-total-pages", "2")
                    .body(serde_json::to_string(&(1..=100).collect::<Vec<_>>()).unwrap())
                    .unwrap()
                    .into()
            };
            let mut responses = [page(), response("[101]")].into_iter();
            let mut paths = vec![];
            let rows: Vec<u32> = pages(
                &mut |path| {
                    paths.push(path);
                    ready(Ok(responses.next().unwrap()))
                },
                "projects/817/issues?scope=all",
            )
            .await
            .unwrap();
            assert_eq!(rows.len(), 101);
            assert_eq!(
                paths[1],
                "projects/817/issues?scope=all&per_page=100&page=2"
            );
            let mut interrupted = [Ok(page()), Err("offline")].into_iter();
            let result: Result<Vec<u32>, _> = pages(
                &mut |_| ready(interrupted.next().unwrap()),
                "issues?scope=all",
            )
            .await;
            assert_eq!(result, Err("offline"));
            for (key, value) in [("x-total-pages", "2"), ("x-page", "3"), ("link", "invalid")] {
                let mut headers = HeaderMap::new();
                headers.insert(key, value.parse().unwrap());
                assert_eq!(more(&headers, 1), Err(INVALID));
            }
        });
    }

    #[test]
    fn reads_gitlab_issues_and_rejects_incomplete_or_foreign_data() {
        tauri::async_runtime::block_on(async {
            let mut replies = [ISSUES, MILESTONES, LABELS].into_iter();
            let mut paths = vec![];
            let data = changes_with(817, Some(180), |path| {
                paths.push(path);
                ready(Ok(response(replies.next().unwrap())))
            })
            .await
            .unwrap();
            assert!(paths[0].starts_with("projects/817/issues?scope=all"));
            assert!(paths[0].contains("updated_after=1970-01-01T00:01:00Z"));
            assert!(paths[1].starts_with("projects/817/milestones?include_ancestors=true"));
            assert!(paths[2].starts_with("projects/817/labels?include_ancestor_groups=true"));
            let first = &data.issues[0];
            assert_eq!((first.id, first.number), (910.into(), 7));
            assert_eq!(first.milestone_id, Some(data.milestones[0].id));
            assert!(data.milestones[0].inherited);
            assert_eq!(first.labels[0].id, 19.into());
            assert_eq!(first.assignees, ["max"]);
            assert_eq!(first.author, "sam");
            assert!(data.issues[1].closed);
            assert_eq!(data.issues[1].workflow().name, "Closed");
            assert_eq!(first.workflow().name, "Open");
            assert!(data.issues[1].body.is_empty());
            for (remote, rows) in [
                (818, [ISSUES, MILESTONES, LABELS]),
                (817, [ISSUES, "[]", LABELS]),
                (817, [ISSUES, MILESTONES, "[]"]),
                (817, [ISSUES, "[{}]", LABELS]),
            ] {
                let mut replies = rows.into_iter();
                assert!(changes_with(remote, None, |_| ready(Ok(response(
                    replies.next().unwrap()
                ))))
                .await
                .is_err());
            }
            assert!(changes_with(817, None, |_| ready(Ok(first_page())))
                .await
                .is_err());
        });
    }

    #[test]
    fn isolates_sites_caches_read_history_and_sync_cursors() {
        use crate::storage::*;
        tauri::async_runtime::block_on(async {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("workspace.db");
            let db = open(&path).await.unwrap();
            let mut replies = [ISSUES, MILESTONES, LABELS].into_iter();
            let mut data = changes_with(817, None, |path| {
                assert!(!path.contains("updated_after"));
                ready(Ok(response(replies.next().unwrap())))
            })
            .await
            .unwrap();
            let mut ids = vec![];
            for host in [
                "github.com",
                "https://work.test/code",
                "https://work.test/other",
            ] {
                let id = add(&db, host, 817, "team/maps").await.unwrap();
                assert_eq!(add(&db, host, 817, "team/maps").await.unwrap(), id);
                ids.push(id);
                save(&db, id, "team/maps", &data, 100, true, 0)
                    .await
                    .unwrap();
            }
            db.close().await;
            let db = open(&path).await.unwrap();
            assert_eq!(projects(&db).await.unwrap().len(), 3);
            let id = ids[1];
            let cached_before = cached(&db, id).await.unwrap();
            assert_eq!(cached_before.milestones[0].open_issues, 1);
            assert!(!cached_before.issues[0].unread);
            data.issues.remove(1);
            data.issues[0].closed = true;
            save(&db, id, "team/maps", &data, 200, false, 0)
                .await
                .unwrap();
            let after = cached(&db, id).await.unwrap();
            assert_eq!(after.issues.len(), 2);
            assert_eq!(after.milestones[0].closed_issues, 1);
            assert_eq!(
                projects(&db)
                    .await
                    .unwrap()
                    .iter()
                    .map(|p| p.unread)
                    .collect::<Vec<_>>(),
                [0, 1, 0]
            );
            assert!(
                !set_read(&db, id, 910, &cached_before.issues[0].revision, true)
                    .await
                    .unwrap()
            );
            for (i, id) in ids.into_iter().enumerate() {
                let target = sync_target(&db, id).await.unwrap().unwrap();
                assert_eq!(target.cursor, Some(if i == 1 { 200 } else { 100 }));
            }
        });
    }

    fn response(body: &'static str) -> Response {
        HttpResponse::new(body).into()
    }

    fn first_page() -> Response {
        let projects: Vec<serde_json::Value> = serde_json::from_str(PROJECTS).unwrap();
        HttpResponse::builder()
            .header("x-next-page", "2")
            .header(LINK, "<https://other.invalid/>; rel=\"next\"")
            .body(serde_json::to_string(&projects[..1]).unwrap())
            .unwrap()
            .into()
    }

    #[test]
    fn validates_https_sites_and_preserves_installation_paths() {
        for (input, expected) in [
            (" https://GitLab.com:443/ ", "https://gitlab.com"),
            (
                "https://intranet:8443/tools/gitlab/",
                "https://intranet:8443/tools/gitlab",
            ),
            ("https://[::1]:9443/git", "https://[::1]:9443/git"),
        ] {
            assert_eq!(Site::parse(input).unwrap().as_str(), expected);
        }
        for input in [
            "",
            "https://",
            "gitlab.example.org",
            "http://company.test",
            "file:///git",
            "https:///other.test",
            "https://user:secret@company.test",
            "https://company.test?private_token=secret",
            "https://company.test/#token",
            "https://company.test:0",
            "https://company.test/api/v4/",
            "https://company.test/git/../other",
            "https://company.test/git/%2e%2e",
            "https://company.test\\@other.test",
            "https://company.\ntest",
        ] {
            assert_eq!(Site::parse(input).err(), Some(INVALID_SITE));
        }
    }

    #[test]
    fn discovers_member_projects_across_pages_and_returns_only_display_fields() {
        let mut paths = vec![];
        let mut pages = [
            response(INFO),
            response(USER),
            first_page(),
            response(PROJECTS),
        ]
        .into_iter();
        let site = Site::parse("https://git.company.test:8443/tools/gitlab/").unwrap();
        let result = tauri::async_runtime::block_on(discover_with(&site, |path| {
            paths.push(path);
            ready(Ok(pages.next().unwrap()))
        }))
        .unwrap();
        assert_eq!(
            paths,
            [
                "https://git.company.test:8443/tools/gitlab/api/v4/personal_access_tokens/self",
                "https://git.company.test:8443/tools/gitlab/api/v4/user",
                "https://git.company.test:8443/tools/gitlab/api/v4/projects?membership=true&order_by=id&sort=asc&per_page=100&page=1",
                "https://git.company.test:8443/tools/gitlab/api/v4/projects?membership=true&order_by=id&sort=asc&per_page=100&page=2",
            ]
        );
        let out = serde_json::to_value(result).unwrap();
        assert_eq!(out["site"], "https://git.company.test:8443/tools/gitlab");
        assert_eq!(
            out["account"],
            serde_json::json!({"login":"sample-maintainer","id":15})
        );
        let repos = out["repositories"].as_array().unwrap();
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0]["full_name"], "atlas/docs");
        assert_eq!(repos[0]["archived"], true);
        assert_eq!(repos[0]["private"], false);
        assert_eq!(repos[1]["private"], true);
        assert_eq!(repos[1]["display_name"], "Studio / Mobile / Trail Maps");
        assert!(repos[1].get("permissions").is_none());
    }

    #[test]
    fn rejects_missing_permissions_inactive_tokens_and_incomplete_discovery() {
        let site = Site::parse("https://gitlab.com").unwrap();
        let run = |responses: Vec<Response>| {
            let mut pages = responses.into_iter();
            tauri::async_runtime::block_on(discover_with(&site, |_| {
                ready(Ok(pages.next().unwrap()))
            }))
            .err()
        };
        assert_eq!(
            run(vec![response(
                r#"{"active":true,"user_id":15,"scopes":["read_user"]}"#
            )]),
            Some(SCOPE)
        );
        assert_eq!(
            run(vec![response(
                r#"{"active":false,"user_id":15,"scopes":["read_api"]}"#
            )]),
            Some(REJECTED)
        );
        assert_eq!(
            run(vec![
                response(INFO),
                response(r#"{"id":16,"username":"other"}"#)
            ]),
            Some(INVALID)
        );
        assert_eq!(
            run(vec![
                response(INFO),
                response(USER),
                first_page(),
                response("[{}]")
            ]),
            Some(INVALID)
        );
        assert_eq!(
            run(vec![response(INFO), response(USER), response("[]")]),
            None
        );
    }

    #[test]
    fn returns_actionable_errors_without_provider_content() {
        for (status, message) in [
            (401, "expiration"),
            (403, "read_api"),
            (429, "rate limit"),
            (302, "final HTTPS site URL"),
            (404, "installation path"),
        ] {
            let response = HttpResponse::builder()
                .status(status)
                .body("private detail")
                .unwrap()
                .into();
            let error = checked(response).unwrap_err();
            assert!(error.contains(message));
            assert!(!error.contains("private detail"));
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            LINK,
            "<https://other.invalid/>; rel=\"next\"".parse().unwrap(),
        );
        assert_eq!(more(&headers, 1), Ok(true));
        headers.insert("x-next-page", "7".parse().unwrap());
        assert_eq!(more(&headers, 1), Err(INVALID));
    }
}
