use super::Issue;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Open,
    Progress,
    Review,
    Completed,
    Cancelled,
    Closed,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Workflow {
    kind: Kind,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

fn stage(text: &str) -> Option<Kind> {
    let normalized = text.trim().replace(['-', '_'], " ").to_ascii_lowercase();
    match normalized.as_str() {
        "in progress" | "wip" | "进行中" | "开发中" => Some(Kind::Progress),
        "in review" | "ready for review" | "待审核" | "审核中" | "待审查" => {
            Some(Kind::Review)
        }
        _ => None,
    }
}

fn label_stage(label: &str) -> Option<Kind> {
    let text = match label.split_once(':') {
        Some((prefix, value)) => match prefix.trim().to_ascii_lowercase().as_str() {
            "status" | "workflow" | "state" | "状态" => value.strip_prefix(':').unwrap_or(value),
            _ => return None,
        },
        None => label,
    };
    stage(text)
}

impl Issue {
    // Project the last complete snapshot, never the local review or read history.
    pub fn workflow(&self) -> Workflow {
        use Kind::*;
        let state = |kind, name: &str| Workflow {
            kind,
            name: name.into(),
            label: None,
        };
        let reason = self.reason.as_deref().unwrap_or("").trim();
        if self.identifier.is_some() {
            if reason.is_empty() {
                return if self.closed {
                    state(Closed, "Closed")
                } else {
                    state(Open, "Open")
                };
            }
            // Older Plane snapshots only stored the original name and closed flag.
            let kind = match (self.closed, self.plane_group.as_deref()) {
                (true, Some("completed")) => Completed,
                (true, Some("cancelled" | "canceled")) => Cancelled,
                (true, _) => match reason.to_ascii_lowercase().as_str() {
                    "completed" | "done" | "已完成" => Completed,
                    "cancelled" | "canceled" | "已取消" => Cancelled,
                    _ => Closed,
                },
                (false, Some("started")) => stage(reason).unwrap_or(Progress),
                (false, None) => stage(reason).unwrap_or(Open),
                (false, _) => Open,
            };
            return state(kind, reason);
        }
        if self.closed {
            return match reason {
                "completed" => state(Completed, "Completed"),
                "not_planned" => state(Cancelled, "Not planned"),
                "duplicate" => state(Cancelled, "Duplicate"),
                _ => state(Closed, "Closed"),
            };
        }
        let fallback = || {
            state(
                Open,
                if reason == "reopened" {
                    "Reopened"
                } else {
                    "Open"
                },
            )
        };
        let mut hints = self
            .labels
            .iter()
            .filter_map(|l| label_stage(&l.name).map(|k| (k, &l.name)));
        let Some((kind, label)) = hints.next() else {
            return fallback();
        };
        if hints.any(|(other, _)| other != kind) {
            return fallback();
        }
        Workflow {
            kind,
            name: if kind == Review {
                "In Review"
            } else {
                "In Progress"
            }
            .into(),
            label: Some(label.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn issue(labels: &[&str]) -> Issue {
        serde_json::from_value(json!({
            "id":1,"number":2,"title":"Map","body":"","author":"Alex","closed":false,
            "labels":labels.iter().enumerate().map(|(id,name)| json!({"id":id,"name":name,"color":"abc"})).collect::<Vec<_>>(),
            "assignees":[],"created":"a","updated":"b","url":"test"
        })).unwrap()
    }

    #[test]
    fn only_unambiguous_workflow_labels_refine_open_issues() {
        for (labels, expected) in [
            (vec!["Design", "Status::IN-PROGRESS"], "In Progress"),
            (vec!["workflow: in_review"], "In Review"),
            (vec!["状态::进行中", "WIP"], "In Progress"),
            (vec!["待审核"], "In Review"),
            (
                vec!["preview", "team::in review", "post-review", "done"],
                "Open",
            ),
            (vec!["in review", "wip"], "Open"),
            (vec!["WIP", "in review"], "Open"),
        ] {
            assert_eq!(issue(&labels).workflow().name, expected);
        }
        let item = issue(&["Bug", "status::in review"]);
        assert_eq!(
            serde_json::to_value(item.workflow()).unwrap(),
            json!({
                "kind":"review", "name":"In Review", "label":"status::in review"
            })
        );
        assert_eq!(item.review_revision(), issue(&[]).review_revision());
    }

    #[test]
    fn closing_an_issue_never_infers_completion_from_labels() {
        let mut item = issue(&["In progress", "completed"]);
        item.closed = true;
        assert_eq!(item.workflow().name, "Closed");
        for (reason, name) in [
            ("completed", "Completed"),
            ("not_planned", "Not planned"),
            ("duplicate", "Duplicate"),
            ("unknown", "Closed"),
        ] {
            item.reason = Some(reason.into());
            assert_eq!(item.workflow().name, name);
            assert!(item.workflow().label.is_none());
        }
        item.closed = false;
        item.labels.clear();
        item.reason = Some("reopened".into());
        assert_eq!(item.workflow().name, "Reopened");
    }

    #[test]
    fn plane_names_survive_custom_groups_and_old_snapshots_without_label_inference() {
        let mut item = issue(&["in review"]);
        item.identifier = Some("MAP-2".into());
        item.reason = Some("Working on it".into());
        assert_eq!(item.workflow().name, "Working on it");
        assert_eq!(item.workflow().kind, Kind::Open);
        let revisions = (item.read_revision(), item.review_revision());
        item.plane_group = Some("started".into());
        assert_eq!(item.workflow().kind, Kind::Progress);
        assert_eq!((item.read_revision(), item.review_revision()), revisions);
        item.closed = true;
        item.reason = Some("Won't do".into());
        item.plane_group = Some("cancelled".into());
        assert_eq!(item.workflow().kind, Kind::Cancelled);
        assert_eq!(item.workflow().name, "Won't do");
        item.plane_group = None;
        item.reason = Some("Cancelled".into());
        assert_eq!(item.workflow().kind, Kind::Cancelled);
    }
}
