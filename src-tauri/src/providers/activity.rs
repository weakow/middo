use super::{
    github, gitlab,
    issues::{Repository, UNKNOWN},
    moves,
};
use crate::{
    connection::Access,
    domain::{Entry, Issue},
};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashSet;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const INVALID: &str = "Could not verify issue activity. Previous conversation retained.";
pub const CHECK: &str =
    "Change accepted. Refresh activity to check for your comment before posting again.";

fn text<'a>(v: &'a Value, field: &str) -> Result<&'a str, &'static str> {
    v[field].as_str().ok_or(INVALID)
}

fn comment(source: &Value, gitlab: bool, issue: i64) -> Result<Option<Entry>, &'static str> {
    if gitlab {
        if source["internal"] == true || source["confidential"] == true {
            return Ok(None);
        }
        if source.get("noteable_id").is_some_and(|id| id != issue)
            || source
                .get("noteable_type")
                .is_some_and(|kind| kind != "Issue")
        {
            return Err(INVALID);
        }
    }
    let id = source["id"].as_i64().filter(|id| *id > 0).ok_or(INVALID)?;
    let author = if gitlab {
        &source["author"]["username"]
    } else {
        &source["user"]["login"]
    };
    Ok(Some(Entry {
        key: format!("comment:{id}"),
        created: text(source, "created_at")?.into(),
        author: author.as_str().unwrap_or("ghost").into(),
        body: text(source, "body")?.into(),
        system: gitlab && source["system"].as_bool().ok_or(INVALID)?,
    }))
}

fn normalize(
    notes: Vec<Value>,
    events: Vec<Value>,
    gitlab: bool,
    issue: i64,
) -> Result<Vec<Entry>, &'static str> {
    let mut entries = Vec::new();
    for row in notes {
        if let Some(note) = comment(&row, gitlab, issue)? {
            entries.push(note);
        }
    }
    for event in events {
        let id = event["id"].as_i64().filter(|id| *id > 0).ok_or(INVALID)?;
        let kind = text(&event, "event")?;
        let detail = match kind {
            "labeled" | "unlabeled" => event["label"]["name"].as_str(),
            "milestoned" | "demilestoned" => event["milestone"]["title"].as_str(),
            "assigned" | "unassigned" => event["assignee"]["login"].as_str(),
            "renamed" => event["rename"]["to"].as_str(),
            _ => None,
        };
        let mut body = kind.replace('_', " ");
        if let Some(value) = detail {
            body.push_str(": ");
            body.push_str(value);
        }
        entries.push(Entry {
            key: format!("event:{id}"),
            created: text(&event, "created_at")?.into(),
            author: event["actor"]["login"].as_str().unwrap_or("ghost").into(),
            body,
            system: true,
        });
    }
    let mut keys = HashSet::new();
    let mut ordered = Vec::new();
    for entry in entries {
        if !keys.insert(entry.key.clone()) {
            return Err(INVALID);
        }
        ordered.push((
            OffsetDateTime::parse(&entry.created, &Rfc3339).map_err(|_| INVALID)?,
            entry,
        ));
    }
    ordered.sort_by_key(|(date, _)| *date);
    Ok(ordered.into_iter().map(|(_, e)| e).collect())
}

impl Repository<'_> {
    async fn timeline(&self, issue: &Issue) -> Result<Vec<Entry>, &'static str> {
        match self.access {
            Access::Plane(..) => Err(super::plane::READ_ONLY),
            Access::Github(token) => {
                let prefix = format!("repos/{}/issues/{}", self.name, issue.number);
                let notes =
                    github::pages(&self.client, token, &format!("{prefix}/comments")).await?;
                let events =
                    github::pages(&self.client, token, &format!("{prefix}/events")).await?;
                normalize(notes, events, false, issue.id.git_id()?)
            }
            Access::Gitlab(site, token) => {
                let path = format!(
                    "projects/{}/issues/{}/notes?order_by=created_at&sort=asc",
                    self.remote, issue.number
                );
                let notes = gitlab::pages(
                    &mut |p| gitlab::get(&self.client, token, site.api(&p)),
                    &path,
                )
                .await?;
                normalize(notes, vec![], true, issue.id.git_id()?)
            }
        }
    }

    pub async fn activity(
        &self,
        issue: &Issue,
        body: Option<&str>,
    ) -> Result<Vec<Entry>, &'static str> {
        let path = format!("issues/{}", issue.number);
        let gitlab = self.project().is_some();
        if let Some(body) = body {
            if body.trim().is_empty() {
                return Err("Enter a comment.");
            }
            if gitlab && body.lines().any(|line| line.trim_start().starts_with('/')) {
                return Err(
                    "GitLab quick actions are not supported. Check lines beginning with /.",
                );
            }
            self.writable().await?;
        }
        let current = self.get(&path).await?;
        if !moves::matches_issue(&current, issue, self.project(), issue.milestone_id)
            || current["title"] != issue.title
            || current[if gitlab { "description" } else { "body" }]
                .as_str()
                .unwrap_or_default()
                != issue.body
        {
            return Err("The issue changed. Refresh the project first.");
        }
        let Some(body) = body else {
            return self.timeline(issue).await;
        };
        let suffix = if gitlab { "notes" } else { "comments" };
        let row = self
            .send(
                Method::POST,
                &format!("{path}/{suffix}"),
                &json!({"body":body}),
            )
            .await?;
        let posted = comment(&row, gitlab, issue.id.git_id()?)
            .map_err(|_| UNKNOWN)?
            .filter(|note| !note.system)
            .ok_or(UNKNOWN)?;
        let entries = self.timeline(issue).await.map_err(|_| CHECK)?;
        if !entries
            .iter()
            .any(|item| item.key == posted.key && !item.system)
        {
            return Err(CHECK);
        }
        Ok(entries)
    }
}

#[test]
fn activity_orders_comments_and_events_and_excludes_private_notes() {
    let mut rows: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/activity.json")).unwrap();
    let list = |v: &Value| v.as_array().unwrap().clone();
    let gh = normalize(list(&rows["github"]), list(&rows["events"]), false, 910).unwrap();
    assert_eq!(gh[0].body, "labeled: design");
    assert!(gh[0].system && !gh[1].system);
    let notes = normalize(list(&rows["gitlab"]), vec![], true, 910).unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].author, "casey");
    assert!(notes[1].system);
    assert!(normalize(list(&rows["gitlab"]), vec![], true, 9).is_err());
    rows["github"][0]["created_at"] = json!("invalid");
    assert!(normalize(list(&rows["github"]), vec![], false, 910).is_err());
}
