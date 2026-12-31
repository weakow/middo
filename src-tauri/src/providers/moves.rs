use super::{client, github, gitlab};
use crate::{connection::Access, domain::Issue};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::Deserialize;
use serde_json::Value;

const STALE: &str = "The issue or milestone changed. Refresh the project before continuing.";
const UNKNOWN: &str = "Could not confirm the move. Refresh the project before trying again.";
const GITHUB_ACCESS: &str =
    "GitHub did not allow the move. Check repository access and Issues write permission.";
const GITLAB_ACCESS: &str =
    "GitLab did not allow the move. Check project permissions and use a token with the api scope.";

#[derive(Deserialize)]
pub(super) struct GithubMilestone {
    id: i64,
    number: i64,
}

pub(super) fn github_number(rows: &[GithubMilestone], id: i64) -> Result<i64, &'static str> {
    rows.iter()
        .find(|m| m.id == id && m.number > 0)
        .map(|m| m.number)
        .ok_or(STALE)
}

// The issue endpoint uses a repository-local number (GitLab iid), while
// returned milestone objects and our cache use stable global IDs.
pub(super) fn matches_issue(
    value: &Value,
    issue: &Issue,
    project: Option<i64>,
    target: Option<crate::domain::RemoteId>,
) -> bool {
    let identity = match project {
        Some(id) => value["project_id"] == id && value["iid"] == issue.number,
        None => value.get("pull_request").is_none() && value["number"] == issue.number,
    };
    identity
        && value["id"].as_i64().map(Into::into) == Some(issue.id)
        && match target {
            Some(id) => value["milestone"]["id"].as_i64().map(Into::into) == Some(id),
            None => value.get("milestone").is_some_and(Value::is_null),
        }
}

pub(super) fn check_current(
    value: &Value,
    issue: &Issue,
    project: Option<i64>,
) -> Result<(), &'static str> {
    if !matches_issue(value, issue, project, issue.milestone_id)
        || value["updated_at"] != issue.updated
    {
        return Err(STALE);
    }
    Ok(())
}

fn github_patch(client: &Client, token: &str, path: &str, number: Option<i64>) -> RequestBuilder {
    client
        .patch(format!("https://api.github.com/{path}"))
        .bearer_auth(token)
        .json(&serde_json::json!({"milestone": number}))
}

fn gitlab_put(
    client: &Client,
    token: &str,
    url: &str,
    target: Option<i64>,
) -> Result<RequestBuilder, &'static str> {
    Ok(client
        .put(url)
        .header("PRIVATE-TOKEN", gitlab::credential(token)?)
        .json(&serde_json::json!({"milestone_id": target.unwrap_or(0)})))
}

pub(super) fn gitlab_can_write(info: &Value) -> bool {
    info["active"] == true
        && info["scopes"]
            .as_array()
            .is_some_and(|scopes| scopes.iter().any(|s| s == "api"))
}

fn check_result(
    status: StatusCode,
    value: &Value,
    issue: &Issue,
    project: Option<i64>,
    target: Option<i64>,
) -> Result<(), &'static str> {
    let denied = if project.is_some() {
        GITLAB_ACCESS
    } else {
        GITHUB_ACCESS
    };
    match status {
        StatusCode::OK if matches_issue(value, issue, project, target.map(Into::into)) => Ok(()),
        // GitHub may silently ignore the milestone field on a successful request.
        StatusCode::OK if matches_issue(value, issue, project, issue.milestone_id) => Err(denied),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(denied),
        StatusCode::NOT_FOUND
        | StatusCode::CONFLICT
        | StatusCode::UNPROCESSABLE_ENTITY
        | StatusCode::BAD_REQUEST => {
            Err("The issue or milestone is unavailable. Refresh and check your permissions.")
        }
        StatusCode::TOO_MANY_REQUESTS => Err("Rate limit reached. Refresh and try again later."),
        _ => Err(UNKNOWN),
    }
}

pub async fn assign(
    access: &Access,
    remote: i64,
    name: &str,
    issue: &Issue,
    target: Option<i64>,
) -> Result<(), &'static str> {
    let client = client()?;
    let (current, request, project) = match access {
        Access::Plane(..) => return Err(super::plane::READ_ONLY),
        Access::Github(token) => {
            // Resolve the repository-local milestone number against the current catalog.
            let number = if let Some(id) = target {
                let milestones = github::pages(
                    &client,
                    token,
                    &format!("repos/{name}/milestones?state=all"),
                )
                .await?;
                Some(github_number(&milestones, id)?)
            } else {
                None
            };
            let path = format!("repos/{name}/issues/{}", issue.number);
            let current = github::get(&client, token, &path).await?;
            (current, github_patch(&client, token, &path, number), None)
        }
        Access::Gitlab(site, token) => {
            let info: Value = gitlab::get(&client, token, site.api("personal_access_tokens/self"))
                .await?
                .json()
                .await
                .map_err(|_| GITLAB_ACCESS)?;
            if !gitlab_can_write(&info) {
                return Err(GITLAB_ACCESS);
            }
            let url = site.api(&format!("projects/{remote}/issues/{}", issue.number));
            let current = gitlab::get(&client, token, url.clone()).await?;
            (
                current,
                gitlab_put(&client, token, &url, target)?,
                Some(remote),
            )
        }
    };
    let before = current.json::<Value>().await.map_err(|_| STALE)?;
    check_current(&before, issue, project)?;
    let response = request.send().await.map_err(|_| UNKNOWN)?;
    let status = response.status();
    let result = if status == StatusCode::OK {
        response.json().await.map_err(|_| UNKNOWN)?
    } else {
        Value::Null
    };
    check_result(status, &result, issue, project, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sends_only_the_provider_specific_milestone_field() {
        let client = client().unwrap();
        let rows: Vec<GithubMilestone> =
            serde_json::from_str(include_str!("../../tests/fixtures/milestones.json")).unwrap();
        assert_eq!(github_number(&rows, 77), Err(STALE));
        let site = gitlab::Site::parse("https://work.test/scm").unwrap();
        for target in [Some(42), None] {
            let number = target.map(|id| github_number(&rows, id).unwrap());
            let req = github_patch(&client, "example", "repos/sample/tools/issues/7", number)
                .build()
                .unwrap();
            assert_eq!(req.method(), reqwest::Method::PATCH);
            assert_eq!(req.url().path(), "/repos/sample/tools/issues/7");
            let body: Value =
                serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(body, json!({"milestone":target.map(|_|3)}));
            let req = gitlab_put(
                &client,
                "example",
                &site.api("projects/817/issues/7"),
                target,
            )
            .unwrap()
            .build()
            .unwrap();
            assert_eq!(req.method(), reqwest::Method::PUT);
            assert_eq!(
                req.url().as_str(),
                "https://work.test/scm/api/v4/projects/817/issues/7"
            );
            let body: Value =
                serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(body, json!({"milestone_id":target.unwrap_or(0)}));
        }
        assert!(!gitlab_can_write(
            &serde_json::from_str(include_str!("../../tests/fixtures/gitlab-token-info.json"))
                .unwrap()
        ));
        assert!(gitlab_can_write(&json!({"active":true,"scopes":["api"]})));
    }

    #[test]
    fn rejects_stale_foreign_and_silently_ignored_moves() {
        for (fixture, project) in [
            (include_str!("../../tests/fixtures/issues.json"), None),
            (
                include_str!("../../tests/fixtures/gitlab-issues.json"),
                Some(817),
            ),
        ] {
            let mut value = serde_json::from_str::<Vec<Value>>(fixture)
                .unwrap()
                .remove(0);
            let issue:Issue=serde_json::from_value(json!({
                "id":910,"number":7,"title":"Example","body":"","author":"a","closed":false,"milestone_id":42,
                "labels":[],"assignees":[],"created":"a","updated":value["updated_at"],"url":"url"
            })).unwrap();
            assert!(check_current(&value, &issue, project).is_ok());
            let mut changed = value.clone();
            changed["updated_at"] = json!("newer");
            assert_eq!(check_current(&changed, &issue, project), Err(STALE));
            assert_eq!(check_current(&value, &issue, Some(818)), Err(STALE));
            assert!(check_result(StatusCode::OK, &value, &issue, project, None).is_err());
            value["milestone"] = json!({"id":43});
            assert!(check_result(StatusCode::OK, &value, &issue, project, Some(43)).is_ok());
            assert!(
                check_result(StatusCode::FORBIDDEN, &value, &issue, project, Some(43)).is_err()
            );
            value["milestone"] = Value::Null;
            assert!(check_result(StatusCode::OK, &value, &issue, project, None).is_ok());
            value.as_object_mut().unwrap().remove("milestone");
            assert_eq!(
                check_result(StatusCode::OK, &value, &issue, project, None),
                Err(UNKNOWN)
            );
        }
    }
}
