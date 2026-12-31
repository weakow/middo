use super::{
    github,
    issues::{Repository, UNKNOWN},
    moves,
};
use crate::{connection::Access, domain::Milestone};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};

const STALE: &str = "This milestone changed or is not a project milestone. Refresh before editing.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    name: String,
    description: String,
    due: Option<String>,
    closed: bool,
}

impl Draft {
    pub fn matches(&self, m: &Milestone) -> bool {
        self.name == m.name
            && self.description == m.description.as_deref().unwrap_or_default()
            && self.due.as_deref()
                == m.due
                    .as_deref()
                    .map(|s| s.split('T').next().unwrap_or_default())
            && self.closed == m.closed
    }

    fn payload(&self, old: Option<&Milestone>, gitlab: bool) -> Result<Value, &'static str> {
        if self.name.trim().is_empty() || self.name.contains(['\r', '\n']) {
            return Err("Enter a single-line milestone title.");
        }
        let mut data = json!({});
        if old.is_none_or(|m| m.name != self.name) {
            data["title"] = json!(self.name);
        }
        if old
            .and_then(|m| m.description.as_deref())
            .unwrap_or_default()
            != self.description
        {
            data["description"] = json!(self.description);
        }
        if old
            .and_then(|m| m.due.as_deref())
            .map(|s| s.split('T').next().unwrap_or_default())
            != self.due.as_deref()
        {
            if let Some(date) = &self.due {
                let format = time::format_description::parse_borrowed::<2>("[year]-[month]-[day]")
                    .expect("fixed date format");
                if date.len() != 10 || time::Date::parse(date, &format).is_err() {
                    return Err("Check the milestone due date.");
                }
            }
            if gitlab {
                data["due_date"] = json!(self.due);
            } else {
                data["due_on"] = json!(self.due.as_ref().map(|d| format!("{d}T23:59:59Z")));
            }
        }
        if let Some(m) = old {
            if self.closed != m.closed {
                if gitlab {
                    data["state_event"] = json!(if self.closed { "close" } else { "activate" });
                } else {
                    data["state"] = json!(if self.closed { "closed" } else { "open" });
                }
            }
        } else if self.closed {
            return Err("Create an open milestone first.");
        }
        if data == json!({}) {
            return Err("No changes to save.");
        }
        Ok(data)
    }
}

pub fn current<'a>(
    catalog: &'a [Milestone],
    displayed: &Milestone,
) -> Result<&'a Milestone, &'static str> {
    catalog
        .iter()
        .find(|m| {
            !m.inherited
                && m.id.git_id().is_ok()
                && m.id == displayed.id
                && m.name == displayed.name
                && m.closed == displayed.closed
                && m.due == displayed.due
                && m.description == displayed.description
        })
        .ok_or(STALE)
}

fn identity(value: &Value, project: Option<i64>) -> Option<i64> {
    if project.is_some_and(|p| value["project_id"] != p || !value["group_id"].is_null()) {
        return None;
    }
    value["id"].as_i64().filter(|id| *id > 0)
}

fn verify(value: &Value, m: &Milestone, project: Option<i64>) -> Result<(), &'static str> {
    let state = if m.closed {
        "closed"
    } else if project.is_some() {
        "active"
    } else {
        "open"
    };
    let due = if project.is_some() {
        "due_date"
    } else {
        "due_on"
    };
    if identity(value, project).map(Into::into) != Some(m.id)
        || value["title"] != m.name
        || value["state"] != state
        || value.get("description") != Some(&json!(m.description))
        || value.get(due) != Some(&json!(m.due))
    {
        return Err(STALE);
    }
    Ok(())
}

impl Repository<'_> {
    pub async fn save_milestone(
        &self,
        old: Option<&Milestone>,
        draft: &Draft,
    ) -> Result<i64, &'static str> {
        let project = self.project();
        let body = draft.payload(old, project.is_some())?;
        self.writable().await?;
        let (method, path) = if let Some(m) = old {
            let (method, number) = match self.access {
                Access::Plane(..) => return Err(super::plane::READ_ONLY),
                Access::Github(token) => {
                    let rows = github::pages(
                        &self.client,
                        token,
                        &format!("repos/{}/milestones?state=all", self.name),
                    )
                    .await?;
                    (Method::PATCH, moves::github_number(&rows, m.id.git_id()?)?)
                }
                Access::Gitlab(..) => (Method::PUT, m.id.git_id()?),
            };
            let path = format!("milestones/{number}");
            verify(&self.get(&path).await?, m, project)?;
            (method, path)
        } else {
            (Method::POST, "milestones".into())
        };
        let response = self.send(method, &path, &body).await?;
        identity(&response, project)
            .filter(|id| old.is_none_or(|m| m.id == (*id).into()))
            .ok_or(UNKNOWN)
    }
}

#[test]
fn milestones_validate_dates_scope_and_transitions() {
    let mut row = serde_json::from_str::<Vec<Value>>(include_str!(
        "../../tests/fixtures/gitlab-milestones.json"
    ))
    .unwrap()
    .remove(0);
    let mut m:Milestone=serde_json::from_value(json!({"id":42,"name":"Release","closed":false,"due":"2026-02-06","open_issues":0,"closed_issues":0})).unwrap();
    assert!(verify(&row, &m, Some(817)).is_err());
    row["group_id"] = Value::Null;
    row["project_id"] = json!(817);
    assert!(verify(&row, &m, Some(817)).is_ok());
    row["title"] = json!("another");
    assert!(verify(&row, &m, Some(817)).is_err());
    m.inherited = true;
    assert!(current(std::slice::from_ref(&m), &m).is_err());
    m.inherited = false;
    let mut draft = Draft {
        name: "Release".into(),
        description: String::new(),
        due: m.due.clone(),
        closed: true,
    };
    assert_eq!(
        draft.payload(Some(&m), true).unwrap(),
        json!({"state_event":"close"})
    );
    assert_eq!(
        draft.payload(Some(&m), false).unwrap(),
        json!({"state":"closed"})
    );
    draft.closed = false;
    m.closed = true;
    draft.due = None;
    assert_eq!(
        draft.payload(Some(&m), true).unwrap(),
        json!({"state_event":"activate","due_date":null})
    );
    draft.due = Some("2026-02-30".into());
    assert!(draft.payload(None, true).is_err());
    draft.due = Some("2026-03-01".into());
    assert_eq!(
        draft.payload(None, false).unwrap(),
        json!({"title":"Release","due_on":"2026-03-01T23:59:59Z"})
    );
}
