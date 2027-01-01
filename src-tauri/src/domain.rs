use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod workflow;
pub use workflow::Workflow;

// Keep existing numeric JSON (including revision inputs) and preserve full Plane UUIDs.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RemoteId {
    Number(i64),
    Uuid(Uuid),
}

impl RemoteId {
    pub fn git_id(self) -> Result<i64, &'static str> {
        match self {
            Self::Number(n) if n > 0 => Ok(n),
            _ => Err("This operation requires a GitHub or GitLab ID."),
        }
    }
}

impl From<i64> for RemoteId {
    fn from(value: i64) -> Self {
        Self::Number(value)
    }
}

impl std::fmt::Display for RemoteId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(n) => n.fmt(f),
            Self::Uuid(id) => id.fmt(f),
        }
    }
}

impl TryFrom<String> for RemoteId {
    type Error = uuid::Error;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.parse::<i64>() {
            Ok(n) => Ok(Self::Number(n)),
            Err(_) => Uuid::parse_str(&value).map(Self::Uuid),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Issue {
    pub id: RemoteId,
    pub number: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    pub title: String,
    pub body: String,
    pub author: String,
    pub closed: bool,
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plane_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<RemoteId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_links: Option<GitHubLinks>,
    pub milestone_id: Option<RemoteId>,
    pub labels: Vec<Label>,
    pub assignees: Vec<String>,
    pub created: String,
    pub updated: String,
    pub url: String,
}

#[derive(Serialize, Deserialize)]
pub struct GitHubLinks {
    pub parent: bool,
    pub local_parent_number: Option<i64>,
    pub children: bool,
    pub blocking: bool,
    pub blocked_by: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Parent,
    Child,
    Related,
    Blocks,
    BlockedBy,
    Duplicate,
}

#[derive(Serialize, Deserialize)]
pub struct Relation {
    pub kind: RelationKind,
    pub target: RemoteId,
    // GitLab tasks can be visible in the hierarchy but absent from REST issues.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<Box<Issue>>,
}

impl Relation {
    pub fn new(kind: RelationKind, target: RemoteId) -> Self {
        Self {
            kind,
            target,
            task: None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Label {
    pub id: RemoteId,
    pub name: String,
    pub color: String,
}

#[derive(Serialize, Deserialize)]
pub struct Milestone {
    pub id: RemoteId,
    #[serde(default)]
    pub inherited: bool,
    pub name: String,
    pub closed: bool,
    pub description: Option<String>,
    pub due: Option<String>,
    pub open_issues: u64,
    pub closed_issues: u64,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub issues: Vec<Issue>,
    pub milestones: Vec<Milestone>,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    pub created: String,
    pub author: String,
    pub body: String,
    pub system: bool,
}

impl Issue {
    pub fn review_revision(&self) -> String {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(&(&self.title, &self.body, self.closed, &self.reason))
            .expect("review revision contains only JSON primitives");
        format!("review:v1:{:x}", Sha256::digest(bytes))
    }

    pub fn read_revision(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut labels: Vec<_> = self.labels.iter().map(|l| (l.id, &l.name)).collect();
        labels.sort_unstable();
        let mut assignees: Vec<_> = self
            .assignees
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        assignees.sort_unstable();
        // A fixed tuple keeps field order independent of provider JSON and struct layout.
        let bytes = serde_json::to_vec(&(
            &self.title,
            &self.body,
            self.closed,
            &self.reason,
            self.milestone_id,
            labels,
            assignees,
        ))
        .expect("read revision contains only JSON primitives");
        format!("read:v1:{:x}", Sha256::digest(bytes))
    }
}

#[derive(Serialize)]
pub struct CachedIssue {
    #[serde(flatten)]
    pub issue: Issue,
    pub workflow: Workflow,
    pub revision: String,
    pub review_revision: Option<String>,
    pub reviewed: bool,
    pub unread: bool,
    pub position: Option<i64>,
}

#[derive(Serialize)]
pub struct CachedProject {
    pub issues: Vec<CachedIssue>,
    pub milestones: Vec<Milestone>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_fingerprint_covers_only_content_and_membership() {
        let mut i:Issue=serde_json::from_str(r#"{"id":1,"number":5,"title":"Title","body":"Body","author":"a","closed":false,"reason":null,"milestone_id":2,"labels":[{"id":1,"name":"bug","color":"abc"},{"id":2,"name":"ui","color":"def"}],"assignees":["Eli","Maya"],"created":"yesterday","updated":"today","url":"example"}"#).unwrap();
        let expected = i.read_revision();
        assert!(expected.starts_with("read:v1:"));
        i.updated = "later".into();
        i.labels.reverse();
        i.labels[0].color = "000".into();
        i.assignees.reverse();
        i.assignees[0] = "maya".into();
        assert_eq!(expected, i.read_revision());
        let source = serde_json::to_value(&i).unwrap();
        for (field, value) in [
            ("title", serde_json::json!("Edited")),
            ("body", serde_json::json!("Notes")),
            ("closed", serde_json::json!(true)),
            ("reason", serde_json::json!("completed")),
            ("milestone_id", serde_json::json!(null)),
            ("labels", serde_json::json!([])),
            ("assignees", serde_json::json!(["Eli"])),
        ] {
            let mut changed = source.clone();
            changed[field] = value;
            assert_ne!(
                expected,
                serde_json::from_value::<Issue>(changed)
                    .unwrap()
                    .read_revision(),
                "{field}"
            );
        }
    }
}
