use super::{client, github, gitlab, plane};
use crate::{
    connection::Access,
    domain::{Issue, Label, Relation, RelationKind, RemoteId},
};
use serde_json::{json, Value};
use std::collections::HashSet;

use RelationKind::*;

const INVALID: &str = "Could not verify issue relationships. Previous links retained.";

fn git_target(value: &Value) -> Result<RemoteId, &'static str> {
    value["id"]
        .as_i64()
        .filter(|id| *id > 0)
        .map(RemoteId::Number)
        .ok_or(INVALID)
}

async fn github_links(
    token: &str,
    remote: i64,
    issue: &Issue,
) -> Result<Vec<Relation>, &'static str> {
    let client = client()?;
    if issue
        .github_links
        .as_ref()
        .is_some_and(|h| !h.parent && !h.children && !h.blocking && !h.blocked_by)
    {
        return Ok(vec![]);
    }
    let name = github::repository(token, remote).await?;
    let path = format!("repos/{name}/issues/{}", issue.number);
    // Old caches lack summaries. Only use fixed routes, never parent_issue_url.
    let hints = match &issue.github_links {
        Some(hints) => hints,
        None => {
            let item: Value = github::get(&client, token, &path)
                .await?
                .json()
                .await
                .map_err(|_| INVALID)?;
            if git_target(&item)? != issue.id {
                return Err(INVALID);
            }
            &github::links(&item)
        }
    };
    let mut rows = vec![];
    if hints.parent {
        let item = github::get(&client, token, &format!("{path}/parent"))
            .await?
            .json()
            .await
            .map_err(|_| INVALID)?;
        rows.push(Relation::new(Parent, git_target(&item)?));
    }
    for (enabled, kind, route) in [
        (hints.children, Child, "sub_issues"),
        (hints.blocking, Blocks, "dependencies/blocking"),
        (hints.blocked_by, BlockedBy, "dependencies/blocked_by"),
    ] {
        if enabled {
            for item in github::pages::<Value>(&client, token, &format!("{path}/{route}")).await? {
                rows.push(Relation::new(kind, git_target(&item)?));
            }
        }
    }
    Ok(rows)
}

// WorkItem and Issue share the same database ID on GitLab. The iid is only
// project-local and must never be used as an identity across projects.
fn work_item(item: &Value) -> Result<RemoteId, &'static str> {
    item["id"]
        .as_str()
        .and_then(|s| s.strip_prefix("gid://gitlab/WorkItem/"))
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .map(RemoteId::Number)
        .ok_or(INVALID)
}

const HIERARCHY: &str = r#"
query Hierarchy($path: ID!, $iid: String!, $after: String) {
  project(fullPath: $path) {
    id
    workItems(iid: $iid, first: 1) {
      nodes {
        id
        widgets {
          ... on WorkItemWidgetHierarchy {
            parent { id }
            children(first: 100, after: $after) {
              nodes { id ...TaskFields }
              pageInfo { hasNextPage endCursor }
            }
          }
        }
      }
    }
  }
}
fragment TaskFields on WorkItem {
  iid title state webUrl createdAt updatedAt
  workItemType { name }
  author { username }
  widgets {
    ... on WorkItemWidgetDescription { description }
    ... on WorkItemWidgetAssignees { assignees(first: 20) { nodes { username } } }
    ... on WorkItemWidgetLabels { labels(first: 50) { nodes { id title color } } }
  }
}"#;

fn task_preview(
    child: &Value,
    project_url: &str,
    id: RemoteId,
    parent: RemoteId,
) -> Result<Option<Box<Issue>>, &'static str> {
    if child["workItemType"]["name"] != "Task" {
        return Ok(None);
    }
    let number = child["iid"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .ok_or(INVALID)?;
    // On older GitLab versions WorkItem has no project or namespace field.
    // Compare the exact canonical URL; it is never used as a request target.
    let Some(url) = child["webUrl"]
        .as_str()
        .map(|url| url.strip_suffix("?iid_path=true").unwrap_or(url))
        .filter(|url| {
            ["work_items", "issues"]
                .iter()
                .any(|route| *url == format!("{project_url}/-/{route}/{number}"))
        })
    else {
        return Ok(None);
    };
    let text = |key: &str| {
        child[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or(INVALID)
    };
    let mut labels = vec![];
    let mut assignees = vec![];
    let mut body = String::new();
    for widget in child["widgets"].as_array().ok_or(INVALID)? {
        if let Some(description) = widget["description"].as_str() {
            body = description.to_owned();
        }
        if let Some(nodes) = widget["assignees"]["nodes"].as_array() {
            assignees.extend(
                nodes
                    .iter()
                    .filter_map(|u| u["username"].as_str().map(str::to_owned)),
            );
        }
        if let Some(nodes) = widget["labels"]["nodes"].as_array() {
            for label in nodes {
                let id = label["id"]
                    .as_str()
                    .and_then(|s| s.rsplit('/').next())
                    .and_then(|n| n.parse::<i64>().ok())
                    .filter(|n| *n > 0)
                    .ok_or(INVALID)?;
                labels.push(Label {
                    id: id.into(),
                    name: label["title"].as_str().ok_or(INVALID)?.into(),
                    color: label["color"].as_str().unwrap_or_default().into(),
                });
            }
        }
    }
    Ok(Some(Box::new(Issue {
        id,
        number,
        title: text("title")?,
        body,
        author: child["author"]["username"]
            .as_str()
            .unwrap_or("ghost")
            .into(),
        closed: match child["state"].as_str() {
            Some("OPEN" | "OPENED") => false,
            Some("CLOSED") => true,
            _ => return Err(INVALID),
        },
        created: text("createdAt")?,
        updated: text("updatedAt")?,
        url: url.into(),
        parent_id: Some(parent),
        labels,
        assignees,
        identifier: None,
        plane_group: None,
        reason: None,
        github_links: None,
        milestone_id: None,
    })))
}

fn hierarchy_page<'a>(
    data: &'a Value,
    remote: i64,
    project_url: &str,
    source: RemoteId,
    rows: &mut Vec<Relation>,
) -> Result<Option<&'a str>, &'static str> {
    let project = &data["data"]["project"];
    if !data["errors"].is_null() || project["id"] != format!("gid://gitlab/Project/{remote}") {
        return Err(INVALID);
    }
    let item = &project["workItems"]["nodes"][0];
    if work_item(item)? != source {
        return Err(INVALID);
    }
    let widgets = item["widgets"].as_array().ok_or(INVALID)?;
    let Some(hierarchy) = widgets.iter().find(|w| w.get("children").is_some()) else {
        return Ok(None);
    };
    if !hierarchy["parent"].is_null() {
        rows.push(Relation::new(Parent, work_item(&hierarchy["parent"])?));
    }
    let page = &hierarchy["children"];
    for child in page["nodes"].as_array().ok_or(INVALID)? {
        let target = work_item(child)?;
        rows.push(Relation {
            kind: Child,
            target,
            task: task_preview(child, project_url, target, source)?,
        });
    }
    if page["pageInfo"]["hasNextPage"].as_bool().ok_or(INVALID)? {
        return Ok(Some(
            page["pageInfo"]["endCursor"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or(INVALID)?,
        ));
    }
    Ok(None)
}

fn gitlab_link(item: &Value) -> Result<Relation, &'static str> {
    let kind = match item["link_type"].as_str() {
        Some("blocks") => Blocks,
        Some("is_blocked_by") => BlockedBy,
        _ => Related,
    };
    Ok(Relation::new(kind, git_target(item)?))
}

async fn gitlab_links(
    site: &gitlab::Site,
    token: &str,
    remote: i64,
    name: &str,
    issue: &Issue,
) -> Result<Vec<Relation>, &'static str> {
    let client = client()?;
    let path = format!("projects/{remote}/issues/{}/links", issue.number);
    let items =
        gitlab::pages::<Value, _>(&mut |p| gitlab::get(&client, token, site.api(&p)), &path)
            .await?;
    let mut rows = items
        .iter()
        .map(gitlab_link)
        .collect::<Result<Vec<_>, _>>()?;
    let mut after = None::<String>;
    let project_url = format!("{}/{name}", site.as_str());
    let mut query = HIERARCHY.to_owned();
    for _ in 0..1000 {
        let response = client.post(format!("{}/api/graphql", site.as_str()))
            .header("PRIVATE-TOKEN", gitlab::credential(token)?)
            .json(&json!({"query": query, "variables": {"path":name,"iid":issue.number.to_string(),"after":after}}))
            .send().await.map_err(|_| INVALID)?;
        let data: Value = response
            .error_for_status()
            .map_err(|_| INVALID)?
            .json()
            .await
            .map_err(|_| INVALID)?;
        // Older installations may support REST issue links but no hierarchy widget.
        if after.is_none()
            && data["errors"].as_array().is_some_and(|errors| {
                errors.iter().any(|e| {
                    matches!(
                        e["extensions"]["code"].as_str(),
                        Some("undefinedField" | "undefinedType" | "argumentNotAccepted")
                    )
                })
            })
        {
            // Some servers support hierarchy but lack one of the detail widgets.
            if let Some((base, _)) = query.split_once("fragment TaskFields") {
                query = base.replace("...TaskFields", "");
                continue;
            }
            return Ok(rows);
        }
        let Some(cursor) = hierarchy_page(&data, remote, &project_url, issue.id, &mut rows)? else {
            return Ok(rows);
        };
        if after.as_deref() == Some(cursor) {
            return Err(INVALID);
        }
        after = Some(cursor.into());
    }
    Err(INVALID)
}

fn plane_links(data: &Value) -> Result<Vec<Relation>, &'static str> {
    let mut rows = Vec::new();
    let mut recognized = false;
    for (field, kind) in [
        ("blocking", Blocks),
        ("blocked_by", BlockedBy),
        ("duplicate", Duplicate),
        ("relates_to", Related),
        ("start_before", Related),
        ("start_after", Related),
        ("finish_before", Related),
        ("finish_after", Related),
    ] {
        let Some(values) = data.get(field) else {
            continue;
        };
        recognized = true;
        for value in values.as_array().ok_or(INVALID)? {
            let id = value
                .as_str()
                .or_else(|| value["id"].as_str())
                .and_then(|s| uuid::Uuid::parse_str(s).ok())
                .filter(|id| !id.is_nil())
                .ok_or(INVALID)?;
            rows.push(Relation::new(kind, RemoteId::Uuid(id)));
        }
    }
    recognized.then_some(rows).ok_or(INVALID)
}

pub async fn fetch(
    access: &Access,
    remote: RemoteId,
    name: &str,
    issue: &Issue,
) -> Result<Vec<Relation>, &'static str> {
    let mut rows = match (access, remote, issue.id) {
        (Access::Github(token), RemoteId::Number(repo), RemoteId::Number(_)) => {
            github_links(token, repo, issue).await?
        }
        (Access::Gitlab(site, token), RemoteId::Number(repo), RemoteId::Number(_)) => {
            gitlab_links(site, token, repo, name, issue).await?
        }
        (Access::Plane(site, token), RemoteId::Uuid(project), RemoteId::Uuid(id)) => {
            plane_links(&plane::relations(site, token, project, id).await?)?
        }
        _ => return Err(INVALID),
    };
    let mut seen = HashSet::new();
    rows.retain(|row| row.target != issue.id && seen.insert((row.kind, row.target)));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../tests/fixtures/issue-relations.json")).unwrap()
    }

    #[test]
    fn github_summaries_select_routes_without_following_urls() {
        let hints = github::links(&fixture()["github"]);
        assert_eq!(hints.local_parent_number, Some(3));
        let mut remote = fixture()["github"].clone();
        remote["html_url"] = json!("https://github.com/example/other/issues/7");
        assert_eq!(github::links(&remote).local_parent_number, None);
        assert!(hints.parent && hints.children && hints.blocking && !hints.blocked_by);
        assert!(!github::links(&json!({"sub_issues_summary":{"total":0}})).children);
        assert!(github::links(&json!({})).children);
        assert_eq!(git_target(&json!({"id":52,"number":7})), Ok(52.into()));
        assert!(git_target(&json!({"id":-2})).is_err());
    }

    #[test]
    fn gitlab_hierarchy_checks_identity_and_partial_pages() {
        let url = "https://git.test/base/team/maps";
        let data = fixture();
        let mut page = data["gitlab"].clone();
        let mut rows = vec![];
        assert_eq!(
            hierarchy_page(&page, 817, url, 910.into(), &mut rows),
            Ok(Some("page-two"))
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, Parent);
        let task = rows[1].task.as_ref().unwrap();
        assert_eq!(
            (task.id, task.number, task.parent_id),
            (911.into(), 47, Some(910.into()))
        );
        assert_eq!(task.assignees, ["sam"]);
        assert_eq!(task.workflow().name, "In Progress");
        assert!(task.body.starts_with("**Restore**"));
        assert!(!task.url.contains('?'));
        assert!(rows[2].task.is_none());
        assert_eq!((rows[2].kind, rows[2].target), (Child, 912.into()));
        let link = gitlab_link(&data["link"]).unwrap();
        assert_eq!((link.kind, link.target), (BlockedBy, 913.into()));
        assert!(hierarchy_page(&page, 818, url, 910.into(), &mut rows).is_err());
        assert!(hierarchy_page(&page, 817, url, 911.into(), &mut rows).is_err());
        page["errors"] = json!([{"message":"private text"}]);
        assert_eq!(
            hierarchy_page(&page, 817, url, 910.into(), &mut rows),
            Err(INVALID)
        );
    }

    #[test]
    fn gitlab_tasks_require_exact_membership_and_keep_closed_state() {
        let mut task = fixture()["gitlab"]["data"]["project"]["workItems"]["nodes"][0]["widgets"]
            [1]["children"]["nodes"][0]
            .clone();
        let parse = |child: &Value| {
            task_preview(
                child,
                "https://git.test/base/team/maps",
                911.into(),
                910.into(),
            )
        };
        task["state"] = json!("CLOSED");
        assert!(parse(&task).unwrap().unwrap().closed);
        for url in [
            "https://git.test/team/maps/-/work_items/47",
            "https://git.test/base/team/other/-/work_items/47",
            "https://git.test/base/team/maps/-/work_items/48",
            "https://git.test/base/team/maps/-/work_items/47?key=secret",
        ] {
            task["webUrl"] = json!(url);
            assert!(parse(&task).unwrap().is_none());
        }
    }

    #[test]
    fn plane_links_require_complete_uuid_lists() {
        let rows = plane_links(&fixture()["plane"]).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, Blocks);
        assert_eq!(rows[1].kind, Related);
        assert!(plane_links(&json!({"blocked_by":["bad"]})).is_err());
        assert!(plane_links(&json!({"results":[]})).is_err());
    }
}
