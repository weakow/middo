use super::{client, github, gitlab, moves};
use crate::{connection::Access, domain::Issue};
use reqwest::{Client, Method, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Details {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
}

fn same(left: &[String], right: &[String]) -> bool {
    let normalized = |values: &[String]| {
        let mut out: Vec<_> = values.iter().map(|s| s.to_lowercase()).collect();
        out.sort();
        out
    };
    normalized(left) == normalized(right)
}

impl Details {
    pub fn matches(&self, issue: &Issue) -> bool {
        self.title == issue.title
            && self.body == issue.body
            && same(
                &self.labels,
                &issue
                    .labels
                    .iter()
                    .map(|l| l.name.clone())
                    .collect::<Vec<_>>(),
            )
            && same(&self.assignees, &issue.assignees)
    }

    fn payload(&self, issue: Option<&Issue>, gitlab: bool) -> Result<Value, &'static str> {
        let mut data = json!({});
        if issue.is_none_or(|i| self.title != i.title) {
            if self.title.trim().is_empty() || self.title.contains(['\r', '\n']) {
                return Err("Enter a single-line title.");
            }
            data["title"] = json!(self.title);
        }
        if self.body != issue.map_or("", |i| &i.body) {
            data[if gitlab { "description" } else { "body" }] = json!(self.body);
        }
        if !same(
            &self.labels,
            &issue
                .into_iter()
                .flat_map(|i| &i.labels)
                .map(|l| l.name.clone())
                .collect::<Vec<_>>(),
        ) {
            if self.labels.iter().any(|s| {
                s.trim().is_empty() || s.contains(['\r', '\n']) || (gitlab && s.contains(','))
            }) {
                return Err("Check label names. GitLab labels cannot contain commas.");
            }
            data["labels"] = if gitlab {
                json!(self.labels.join(","))
            } else {
                json!(self.labels)
            };
        }
        if !same(&self.assignees, issue.map_or(&[], |i| &i.assignees)) {
            if self.assignees.len() > 100
                || self.assignees.iter().any(|s| {
                    s.is_empty()
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                })
            {
                return Err("Enter valid assignee usernames.");
            }
            data["assignees"] = json!(self.assignees);
        }
        if data == json!({}) {
            return Err("No changes to save.");
        }
        Ok(data)
    }
}

pub(super) const UNKNOWN: &str = "Could not confirm the change. Refresh before trying again.";
const PARTIAL: &str =
    "The provider did not confirm every field. Refresh and check your permissions.";

pub struct Repository<'a> {
    pub access: &'a Access,
    pub client: Client,
    pub remote: i64,
    pub name: &'a str,
}

impl<'a> Repository<'a> {
    pub fn new(access: &'a Access, remote: i64, name: &'a str) -> Result<Self, &'static str> {
        Ok(Self {
            access,
            remote,
            name,
            client: client()?,
        })
    }

    pub(super) fn project(&self) -> Option<i64> {
        matches!(self.access, Access::Gitlab(..)).then_some(self.remote)
    }

    pub async fn writable(&self) -> Result<(), &'static str> {
        if let Access::Gitlab(site, token) = self.access {
            let info = gitlab::get(&self.client, token, site.api("personal_access_tokens/self"))
                .await?
                .json()
                .await
                .map_err(|_| "Cannot verify GitLab access.")?;
            if !moves::gitlab_can_write(&info) {
                return Err("GitLab writes require a token with the api scope.");
            }
        }
        Ok(())
    }

    pub async fn get(&self, path: &str) -> Result<Value, &'static str> {
        let response = match self.access {
            Access::Plane(..) => return Err(super::plane::READ_ONLY),
            Access::Github(token) => {
                github::get(&self.client, token, &format!("repos/{}/{path}", self.name)).await?
            }
            Access::Gitlab(site, token) => {
                gitlab::get(
                    &self.client,
                    token,
                    site.api(&format!("projects/{}/{path}", self.remote)),
                )
                .await?
            }
        };
        response
            .json()
            .await
            .map_err(|_| "Cannot verify current data. Refresh the project.")
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        data: &Value,
    ) -> Result<Value, &'static str> {
        let req = match self.access {
            Access::Plane(..) => return Err(super::plane::READ_ONLY),
            Access::Github(token) => self
                .client
                .request(
                    method,
                    format!("https://api.github.com/repos/{}/{path}", self.name),
                )
                .bearer_auth(token),
            Access::Gitlab(site, token) => self
                .client
                .request(
                    method,
                    site.api(&format!("projects/{}/{path}", self.remote)),
                )
                .header("PRIVATE-TOKEN", gitlab::credential(token)?),
        };
        let response = req.json(data).send().await.map_err(|_| UNKNOWN)?;
        match response.status() {
            StatusCode::OK | StatusCode::CREATED => response.json().await.map_err(|_| UNKNOWN),
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                Err("Access denied. Check your account and write permissions.")
            }
            StatusCode::CONFLICT | StatusCode::NOT_FOUND => {
                Err("The item changed or is unavailable. Refresh the project.")
            }
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
                Err("The provider rejected these fields. Check the values and permissions.")
            }
            StatusCode::TOO_MANY_REQUESTS => Err("Rate limit reached. Try again later."),
            _ => Err(UNKNOWN),
        }
    }

    async fn resolve_assignees(
        &self,
        data: &mut Value,
        details: &Details,
    ) -> Result<(), &'static str> {
        if let Access::Gitlab(site, token) = self.access {
            if data.get("assignees").is_none() {
                return Ok(());
            }
            let mut ids = Vec::new();
            for login in &details.assignees {
                let users: Vec<Value> = gitlab::get(
                    &self.client,
                    token,
                    site.api(&format!("users?username={login}")),
                )
                .await?
                .json()
                .await
                .map_err(|_| "Cannot resolve GitLab assignees.")?;
                let id = users
                    .iter()
                    .find(|u| {
                        u["username"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(login))
                    })
                    .and_then(|u| u["id"].as_i64())
                    .filter(|id| *id > 0)
                    .ok_or("GitLab username not found.")?;
                ids.push(id);
            }
            data.as_object_mut().unwrap().remove("assignees");
            data["assignee_ids"] = json!(ids);
        }
        Ok(())
    }

    pub async fn edit(&self, issue: &Issue, details: &Details) -> Result<(), &'static str> {
        let project = self.project();
        let mut data = details.payload(Some(issue), project.is_some())?;
        self.writable().await?;
        self.resolve_assignees(&mut data, details).await?;
        let path = format!("issues/{}", issue.number);
        let before = self.get(&path).await?;
        moves::check_current(&before, issue, project)?;
        if project.is_some() && (data.get("title").is_some() || data.get("description").is_some()) {
            if let Some(version) = before["lock_version"].as_i64() {
                data["lock_version"] = json!(version);
            }
        }
        let value = self
            .send(
                if project.is_some() {
                    Method::PUT
                } else {
                    Method::PATCH
                },
                &path,
                &data,
            )
            .await?;
        if !moves::matches_issue(&value, issue, project, issue.milestone_id) {
            return Err(PARTIAL);
        }
        Ok(())
    }

    pub async fn create(
        &self,
        details: &Details,
        milestone: Option<i64>,
    ) -> Result<(i64, i64), &'static str> {
        let mut data = details.payload(None, self.project().is_some())?;
        self.writable().await?;
        self.resolve_assignees(&mut data, details).await?;
        if let Some(id) = milestone {
            match self.access {
                Access::Plane(..) => return Err(super::plane::READ_ONLY),
                Access::Github(token) => {
                    let rows = github::pages(
                        &self.client,
                        token,
                        &format!("repos/{}/milestones?state=all", self.name),
                    )
                    .await?;
                    data["milestone"] = json!(moves::github_number(&rows, id)?);
                }
                Access::Gitlab(..) => data["milestone_id"] = json!(id),
            }
        }
        let value = self.send(Method::POST, "issues", &data).await?;
        created_identity(&value, self.project())
    }
}

fn created_identity(value: &Value, project: Option<i64>) -> Result<(i64, i64), &'static str> {
    let number = match project {
        Some(id) if value["project_id"] == id => &value["iid"],
        None if value.get("pull_request").is_none() => &value["number"],
        _ => return Err(UNKNOWN),
    };
    value["id"]
        .as_i64()
        .zip(number.as_i64())
        .filter(|(id, n)| *id > 0 && *n > 0)
        .ok_or(UNKNOWN)
}

#[test]
fn creation_checks_provider_identity_and_required_fields() {
    let mut draft = Details {
        title: "New".into(),
        body: "Notes".into(),
        labels: vec!["A".into(), "B".into()],
        assignees: vec![],
    };
    assert_eq!(
        draft.payload(None, false).unwrap(),
        json!({"title":"New","body":"Notes","labels":["A","B"]})
    );
    assert_eq!(
        draft.payload(None, true).unwrap(),
        json!({"title":"New","description":"Notes","labels":"A,B"})
    );
    draft.title.clear();
    assert!(draft.payload(None, false).is_err());
    for (fixture, project) in [
        (include_str!("../../tests/fixtures/issues.json"), None),
        (
            include_str!("../../tests/fixtures/gitlab-issues.json"),
            Some(817),
        ),
    ] {
        let mut row = serde_json::from_str::<Vec<Value>>(fixture)
            .unwrap()
            .remove(0);
        assert_eq!(created_identity(&row, project), Ok((910, 7)));
        assert!(created_identity(&row, Some(99)).is_err());
        row["pull_request"] = json!({});
        assert!(created_identity(&row, None).is_err());
    }
}

#[test]
fn partial_edits_preserve_unspecified_fields_and_encode_removals() {
    let issue:Issue=serde_json::from_value(json!({"id":910,"number":7,"title":"Fix restore","body":"","author":"a","closed":false,"labels":[{"id":6,"name":"bug","color":"fff"}],"assignees":["casey"],"created":"a","updated":"b","url":"test"})).unwrap();
    let mut draft = Details {
        title: "Fix startup".into(),
        body: String::new(),
        labels: vec!["bug".into()],
        assignees: vec!["Casey".into()],
    };
    assert_eq!(
        draft.payload(Some(&issue), false).unwrap(),
        json!({"title":"Fix startup"})
    );
    draft.title = issue.title.clone();
    draft.body = "Example".into();
    draft.labels.clear();
    draft.assignees.clear();
    assert_eq!(
        draft.payload(Some(&issue), false).unwrap(),
        json!({"body":"Example","labels":[],"assignees":[]})
    );
    assert_eq!(
        draft.payload(Some(&issue), true).unwrap(),
        json!({"description":"Example","labels":"","assignees":[]})
    );
    draft.assignees.push("other&admin=true".into());
    assert!(draft.payload(Some(&issue), true).is_err());
}
