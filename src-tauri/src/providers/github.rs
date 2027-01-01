use super::{client, Account, Discovery, Repository};
use reqwest::{
    header::{HeaderMap, LINK, RETRY_AFTER},
    Client, StatusCode,
};
use serde::Deserialize;

fn failure(status: StatusCode, headers: &HeaderMap) -> &'static str {
    match status {
        StatusCode::NOT_FOUND => {
            "Repository unavailable. Check repository access and Issues read permission."
        }
        StatusCode::UNAUTHORIZED => "GitHub rejected the token. Check its value and expiration.",
        StatusCode::TOO_MANY_REQUESTS => "GitHub rate limit reached. Try again later.",
        StatusCode::FORBIDDEN
            if headers.contains_key(RETRY_AFTER)
                || headers
                    .get("x-ratelimit-remaining")
                    .is_some_and(|v| v == "0") =>
        {
            "GitHub rate limit reached. Try again later."
        }
        StatusCode::FORBIDDEN => {
            "GitHub denied access. Check Issues read permission and organization approval."
        }
        _ => "GitHub could not complete the request. Try again later.",
    }
}

use std::sync::atomic::{AtomicI64, Ordering};
static RETRY_AT: AtomicI64 = AtomicI64::new(0);
pub(super) async fn get(
    client: &Client,
    token: &str,
    path: &str,
) -> Result<reqwest::Response, &'static str> {
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    if RETRY_AT.load(Ordering::Relaxed) > now {
        return Err("GitHub rate limit reached. Try again later.");
    }
    let response = client
        .get(format!("https://api.github.com/{path}"))
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Cannot reach GitHub. Check your network and retry.")?;
    if response.status() != StatusCode::OK {
        let headers = response.headers();
        if response.status() == StatusCode::TOO_MANY_REQUESTS
            || (response.status() == StatusCode::FORBIDDEN
                && (headers.contains_key(RETRY_AFTER)
                    || headers
                        .get("x-ratelimit-remaining")
                        .is_some_and(|v| v == "0")))
        {
            let seconds = headers
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.parse::<i64>().ok())
                .unwrap_or(60);
            let reset = headers
                .get("x-ratelimit-reset")
                .and_then(|v| v.to_str().ok()?.parse::<i64>().ok())
                .unwrap_or(0);
            RETRY_AT.fetch_max(reset.max(now + seconds), Ordering::Relaxed);
        }
        return Err(failure(response.status(), response.headers()));
    }
    Ok(response)
}

fn more(headers: &HeaderMap) -> bool {
    headers
        .get_all(LINK)
        .iter()
        .any(|v| v.to_str().is_ok_and(|s| s.contains("rel=\"next\"")))
}

async fn account(client: &Client, token: &str) -> Result<Account, &'static str> {
    let account = get(client, token, "user")
        .await?
        .json::<Account>()
        .await
        .map_err(|_| "Cannot read the GitHub account.")?;
    if account.id.git_id().is_err() || account.login.trim().is_empty() {
        return Err("Cannot read the GitHub account.");
    }
    Ok(account)
}

pub async fn account_id(token: &str) -> Result<u64, &'static str> {
    Ok(account(&client()?, token).await?.id.git_id()? as u64)
}

pub async fn discover(token: &str) -> Result<Discovery, &'static str> {
    let client = client()?;
    let account = account(&client, token).await?;
    let mut repositories = Vec::new();
    // Only use the next relation as a signal. Never forward authorization to a supplied URL.
    for page in 1..=100 {
        let response = get(
            &client,
            token,
            &format!("user/repos?sort=full_name&direction=asc&per_page=100&page={page}"),
        )
        .await?;
        let next = more(response.headers());
        repositories.extend(
            response
                .json::<Vec<Repository>>()
                .await
                .map_err(|_| "Cannot read the repository list.")?,
        );
        if !next {
            return Ok(Discovery::new(account, repositories));
        }
    }
    Err("Discovery exceeded 10,000 repositories. Limit the token to selected repositories.")
}

use crate::domain::{GitHubLinks, Issue, Label, Milestone, Snapshot};

pub async fn repository(token: &str, id: i64) -> Result<String, &'static str> {
    let repo = get(&client()?, token, &format!("repositories/{id}"))
        .await?
        .json::<Repository>()
        .await
        .map_err(|_| "Invalid repository metadata.")?;
    if id <= 0 || repo.id != id.into() {
        return Err("Repository identity changed. Refresh discovery.");
    }
    Ok(repo.full_name)
}

#[derive(Deserialize)]
struct User {
    login: String,
}
#[derive(Deserialize)]
struct Reference {
    id: i64,
}
#[derive(Deserialize)]
struct Ticket {
    id: i64,
    number: i64,
    title: String,
    body: Option<String>,
    user: Option<User>,
    state: String,
    state_reason: Option<String>,
    milestone: Option<Reference>,
    labels: Vec<Label>,
    assignees: Vec<User>,
    created_at: String,
    updated_at: String,
    html_url: String,
}
#[derive(Deserialize)]
struct Release {
    id: i64,
    title: String,
    state: String,
    description: Option<String>,
    due_on: Option<String>,
    open_issues: u64,
    closed_issues: u64,
}

const INVALID: &str = "Incomplete GitHub response. Previous data retained.";
pub(super) fn links(raw: &serde_json::Value) -> GitHubLinks {
    let deps = &raw["issue_dependencies_summary"];
    let issue_path = |s: &str| {
        let path = s
            .strip_prefix("https://api.github.com/repos/")
            .or_else(|| s.strip_prefix("https://github.com/"))?;
        let (repo, number) = path.rsplit_once("/issues/")?;
        Some((repo.to_ascii_lowercase(), number.parse::<i64>().ok()?))
    };
    let local_parent_number = raw["parent_issue_url"]
        .as_str()
        .and_then(issue_path)
        .zip(raw["html_url"].as_str().and_then(issue_path))
        .and_then(|((parent, n), (repo, current))| {
            (parent == repo && n > 0 && n != current).then_some(n)
        });
    GitHubLinks {
        parent: raw["parent_issue_url"].is_string(),
        local_parent_number,
        children: raw["sub_issues_summary"]["total"].as_u64() != Some(0),
        blocking: deps["total_blocking"]
            .as_u64()
            .or(deps["blocking"].as_u64())
            .unwrap_or(0)
            > 0,
        blocked_by: deps["total_blocked_by"]
            .as_u64()
            .or(deps["blocked_by"].as_u64())
            .unwrap_or(0)
            > 0,
    }
}

fn normalize(
    issues: Vec<serde_json::Value>,
    releases: Vec<Release>,
) -> Result<Snapshot, &'static str> {
    let mut data = Snapshot {
        issues: vec![],
        milestones: vec![],
    };
    let mut ids = std::collections::HashSet::new();
    for raw in issues {
        if raw.get("pull_request").is_some() {
            continue;
        }
        let github_links = Some(links(&raw));
        let t: Ticket = serde_json::from_value(raw).map_err(|_| INVALID)?;
        if !ids.insert(t.id) || !matches!(t.state.as_str(), "open" | "closed") {
            return Err(INVALID);
        }
        data.issues.push(Issue {
            id: t.id.into(),
            identifier: None,
            number: t.number,
            title: t.title,
            body: t.body.unwrap_or_default(),
            author: t.user.map_or_else(|| "ghost".into(), |u| u.login),
            closed: t.state == "closed",
            reason: t.state_reason,
            plane_group: None,
            parent_id: None,
            github_links,
            milestone_id: t.milestone.map(|m| m.id.into()),
            labels: t.labels,
            assignees: t.assignees.into_iter().map(|u| u.login).collect(),
            created: t.created_at,
            updated: t.updated_at,
            url: t.html_url,
        });
    }
    ids.clear();
    for m in releases {
        if !ids.insert(m.id) || !matches!(m.state.as_str(), "open" | "closed") {
            return Err(INVALID);
        }
        data.milestones.push(Milestone {
            id: m.id.into(),
            inherited: false,
            name: m.title,
            closed: m.state == "closed",
            description: m.description,
            due: m.due_on,
            open_issues: m.open_issues,
            closed_issues: m.closed_issues,
        });
    }
    Ok(data)
}

pub(super) async fn pages<T: serde::de::DeserializeOwned>(
    client: &Client,
    token: &str,
    path: &str,
) -> Result<Vec<T>, &'static str> {
    let mut rows = vec![];
    for page in 1..=1000 {
        let join = if path.contains('?') { '&' } else { '?' };
        let response = get(
            client,
            token,
            &format!("{path}{join}per_page=100&page={page}"),
        )
        .await?;
        for link in response.headers().get_all(LINK) {
            for part in link.to_str().map_err(|_| INVALID)?.split(',') {
                if !["next", "prev", "first", "last"]
                    .iter()
                    .any(|rel| part.contains(&format!("rel=\"{rel}\"")))
                {
                    return Err(INVALID);
                }
            }
        }
        let next = more(response.headers());
        let batch = response.json::<Vec<T>>().await.map_err(|_| INVALID)?;
        if (next && batch.len() != 100) || (page > 1 && batch.is_empty()) {
            return Err(INVALID);
        }
        rows.extend(batch);
        if !next {
            return Ok(rows);
        }
    }
    Err("GitHub pagination limit reached. Previous data retained.")
}

pub async fn changes(
    token: &str,
    name: &str,
    cursor: Option<i64>,
) -> Result<Snapshot, &'static str> {
    let client = client()?;
    let mut path = format!("repos/{name}/issues?state=all&sort=created&direction=asc");
    if let Some(start) = cursor {
        let since = time::OffsetDateTime::from_unix_timestamp(start - 120)
            .map_err(|_| INVALID)?
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| INVALID)?;
        path.push_str(&format!("&since={since}"));
    }
    let issues = pages(&client, token, &path).await?;
    let milestones = pages(
        &client,
        token,
        &format!("repos/{name}/milestones?state=all&sort=due_on&direction=asc"),
    )
    .await?;
    normalize(issues, milestones)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_only_display_fields() {
        let account: Account =
            serde_json::from_str(include_str!("../../tests/fixtures/account.json")).unwrap();
        let repositories: Vec<Repository> =
            serde_json::from_str(include_str!("../../tests/fixtures/repos.json")).unwrap();
        let out = serde_json::to_value(Discovery::new(account, repositories)).unwrap();
        assert_eq!(out["account"]["login"], "sample-dev");
        assert!(out["account"].get("email").is_none());
        assert_eq!(out["repositories"][0]["id"], 817);
        assert_eq!(out["repositories"][0]["private"], true);
        assert!(out["repositories"][0].get("permissions").is_none());
    }
    #[test]
    fn pagination_and_rate_limits() {
        let mut h = HeaderMap::new();
        assert!(!more(&h));
        h.insert(
            LINK,
            "<https://api.github.com/user/repos?page=2>; rel=\"next\""
                .parse()
                .unwrap(),
        );
        assert!(more(&h));
        assert_ne!(
            failure(StatusCode::FORBIDDEN, &h),
            failure(StatusCode::UNAUTHORIZED, &h)
        );
        h.insert("x-ratelimit-remaining", "0".parse().unwrap());
        assert_eq!(
            failure(StatusCode::FORBIDDEN, &h),
            failure(StatusCode::TOO_MANY_REQUESTS, &h)
        );
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::storage::*;
    fn fixture() -> Snapshot {
        normalize(
            serde_json::from_str(include_str!("../../tests/fixtures/issues.json")).unwrap(),
            serde_json::from_str(include_str!("../../tests/fixtures/milestones.json")).unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn excludes_prs_and_rejects_partial_data() {
        let data = fixture();
        assert_eq!(data.issues.len(), 1);
        assert_eq!(data.issues[0].milestone_id, Some(data.milestones[0].id));
        assert!(data.issues[0].closed);
        assert_eq!(data.issues[0].workflow().name, "Completed");
        assert_eq!(data.issues[0].body, "");
        assert!(normalize(vec![serde_json::json!({"id":1})], vec![]).is_err());
    }
    async fn memory() -> sqlx::SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        db
    }
    #[test]
    fn resolves_local_parents_across_deltas_without_changing_read_history() {
        tauri::async_runtime::block_on(async {
            let db = memory().await;
            let name = "sample-dev/tools";
            let id = add(&db, "github.com", 817, name).await.unwrap();
            let mut child = fixture();
            let revision = child.issues[0].read_revision();
            child.issues[0].github_links = Some(links(&serde_json::json!({
                "parent_issue_url":"https://api.github.com/repos/sample-dev/tools/issues/3",
                "html_url":child.issues[0].url
            })));
            save(&db, id, name, &child, 1, true, 0).await.unwrap();
            assert!(cached(&db, id).await.unwrap().issues[0]
                .issue
                .parent_id
                .is_none());
            let mut parent = fixture();
            parent.issues[0].id = 912.into();
            parent.issues[0].number = 3;
            save(&db, id, name, &parent, 2, false, 0).await.unwrap();
            let rows = cached(&db, id).await.unwrap().issues;
            let row = rows.iter().find(|r| r.issue.number == 7).unwrap();
            assert_eq!(row.issue.parent_id, Some(912.into()));
            assert_eq!(row.revision, revision);
            assert!(!row.unread);
        });
    }
    #[test]
    fn failed_initial_sync_does_not_establish_a_baseline() {
        tauri::async_runtime::block_on(async {
            let db = memory().await;
            let id = add(&db, "github.com", 817, "sample/tools").await.unwrap();
            sqlx::query("CREATE TRIGGER fail BEFORE INSERT ON milestones BEGIN SELECT RAISE(ABORT,'test'); END").execute(&db).await.unwrap();
            assert!(save(&db, id, "sample/tools", &fixture(), 100, true, 0)
                .await
                .is_err());
            assert!(projects(&db).await.unwrap()[0].refreshed.is_none());
            assert!(cached(&db, id).await.unwrap().issues.is_empty());
            assert_eq!(
                sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM read_baselines")
                    .fetch_one(&db)
                    .await
                    .unwrap(),
                0
            );
            sqlx::query("DROP TRIGGER fail").execute(&db).await.unwrap();
            save(&db, id, "sample/tools", &fixture(), 101, true, 0)
                .await
                .unwrap();
            assert!(!cached(&db, id).await.unwrap().issues[0].unread);
        });
    }
    #[test]
    fn empty_baseline_and_cache_rebuild_preserve_personal_state() {
        tauri::async_runtime::block_on(async {
            let db = memory().await;
            let id = add(&db, "github.com", 817, "sample/tools").await.unwrap();
            save(
                &db,
                id,
                "sample/tools",
                &Snapshot {
                    issues: vec![],
                    milestones: vec![],
                },
                100,
                true,
                0,
            )
            .await
            .unwrap();
            save(&db, id, "sample/tools", &fixture(), 110, false, 0)
                .await
                .unwrap();
            let previous = cached(&db, id).await.unwrap().issues.remove(0);
            assert!(previous.unread);
            assert_eq!(projects(&db).await.unwrap()[0].unread, 1);
            assert!(set_read(&db, id, 910, &previous.revision, true)
                .await
                .unwrap());
            assert_eq!(projects(&db).await.unwrap()[0].unread, 0);
            let mut newer = fixture();
            newer.issues[0].body = "updated".into();
            save(&db, id, "sample/tools", &newer, 120, false, 0)
                .await
                .unwrap();
            assert!(!set_read(&db, id, 910, &previous.revision, true)
                .await
                .unwrap());
            let current = cached(&db, id).await.unwrap().issues.remove(0);
            assert!(current.unread);
            assert!(set_read(&db, id, 910, &current.revision, true)
                .await
                .unwrap());
            assert!(!set_read(&db, id, 910, &previous.revision, false)
                .await
                .unwrap());
            sqlx::raw_sql("DELETE FROM issues; DELETE FROM sync_state;")
                .execute(&db)
                .await
                .unwrap();
            save(&db, id, "sample/tools", &newer, 130, true, 0)
                .await
                .unwrap();
            assert!(!cached(&db, id).await.unwrap().issues[0].unread);
            assert!(set_read(&db, id, 910, &current.revision, false)
                .await
                .unwrap());
            save(&db, id, "sample/tools", &newer, 140, true, 0)
                .await
                .unwrap();
            assert!(cached(&db, id).await.unwrap().issues[0].unread);
        });
    }
    #[test]
    fn durable_atomic_reconciliation() {
        tauri::async_runtime::block_on(async {
            let path = std::env::temp_dir().join(format!(
                "middo-{}-{}.db",
                std::process::id(),
                time::OffsetDateTime::now_utc().unix_timestamp_nanos()
            ));
            let db = open(&path).await.unwrap();
            let id = add(&db, "github.com", 817, "sample-dev/tools")
                .await
                .unwrap();
            assert_eq!(
                id,
                add(&db, "github.com", 817, "sample-dev/renamed")
                    .await
                    .unwrap()
            );
            assert!(projects(&db).await.unwrap()[0].refreshed.is_none());
            save(&db, id, "sample-dev/renamed", &fixture(), 100, true, 0)
                .await
                .unwrap();
            db.close().await;
            let db = open(&path).await.unwrap();
            let mut delta = fixture();
            delta.issues[0].id = 920.into();
            delta.issues[0].number = 9;
            save(&db, id, "sample-dev/renamed", &delta, 110, false, 0)
                .await
                .unwrap();
            assert_eq!(cached(&db, id).await.unwrap().issues.len(), 2);
            sqlx::query("CREATE TRIGGER fail BEFORE INSERT ON milestones BEGIN SELECT RAISE(ABORT,'test'); END").execute(&db).await.unwrap();
            assert!(save(&db, id, "bad", &fixture(), 120, true, 0)
                .await
                .is_err());
            let list = projects(&db).await.unwrap();
            assert_eq!(list.len(), 1);
            let target = sync_target(&db, id).await.unwrap().unwrap();
            assert_eq!(target.cursor, Some(110));
            assert_eq!(target.full_at, Some(100));
            assert_eq!(list[0].name, "sample-dev/renamed");
            assert_eq!(cached(&db, id).await.unwrap().issues.len(), 2);
            save(
                &db,
                id,
                "sample-dev/renamed",
                &Snapshot {
                    issues: vec![],
                    milestones: vec![],
                },
                130,
                true,
                0,
            )
            .await
            .unwrap();
            assert!(cached(&db, id).await.unwrap().issues.is_empty());
            assert_eq!(projects(&db).await.unwrap().len(), 1);
            db.close().await;
            std::fs::remove_file(path).unwrap();
        });
    }
}

pub fn remote_matches(raw: &str, expected: &str) -> bool {
    let normalized = raw
        .strip_prefix("git@github.com:")
        .map(|path| format!("ssh://git@github.com/{path}"));
    let Ok(url) = reqwest::Url::parse(normalized.as_deref().unwrap_or(raw)) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let allowed = match url.scheme() {
        "https" => host == "github.com" && url.port().is_none(),
        "ssh" => {
            (host == "github.com" && matches!(url.port(), None | Some(22)))
                || (host == "ssh.github.com" && url.port() == Some(443))
        }
        _ => false,
    };
    let path = url.path().trim_matches('/');
    allowed
        && path
            .strip_suffix(".git")
            .unwrap_or(path)
            .eq_ignore_ascii_case(expected)
}
