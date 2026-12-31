use super::{client, github, gitlab, plane};
use crate::{
    connection::Access,
    domain::{Issue, Relation, RelationKind, RemoteId},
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
        rows.push(Relation {
            kind: Parent,
            target: git_target(&item)?,
        });
    }
    for (enabled, kind, route) in [
        (hints.children, Child, "sub_issues"),
        (hints.blocking, Blocks, "dependencies/blocking"),
        (hints.blocked_by, BlockedBy, "dependencies/blocked_by"),
    ] {
        if enabled {
            for item in github::pages::<Value>(&client, token, &format!("{path}/{route}")).await? {
                rows.push(Relation {
                    kind,
                    target: git_target(&item)?,
                });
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
              nodes { id }
              pageInfo { hasNextPage endCursor }
            }
          }
        }
      }
    }
  }
}"#;

fn hierarchy_page<'a>(
    data: &'a Value,
    remote: i64,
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
        rows.push(Relation {
            kind: Parent,
            target: work_item(&hierarchy["parent"])?,
        });
    }
    let page = &hierarchy["children"];
    for child in page["nodes"].as_array().ok_or(INVALID)? {
        rows.push(Relation {
            kind: Child,
            target: work_item(child)?,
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
    Ok(Relation {
        kind,
        target: git_target(item)?,
    })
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
    for _ in 0..1000 {
        let response = client.post(format!("{}/api/graphql", site.as_str()))
            .header("PRIVATE-TOKEN", gitlab::credential(token)?)
            .json(&json!({"query": HIERARCHY, "variables": {"path":name,"iid":issue.number.to_string(),"after":after}}))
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
            return Ok(rows);
        }
        let Some(cursor) = hierarchy_page(&data, remote, issue.id, &mut rows)? else {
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
            rows.push(Relation {
                kind,
                target: RemoteId::Uuid(id),
            });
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
    rows.retain(|row| row.target != issue.id && seen.insert(*row));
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
        let data = fixture();
        let mut page = data["gitlab"].clone();
        let mut rows = vec![];
        assert_eq!(
            hierarchy_page(&page, 817, 910.into(), &mut rows),
            Ok(Some("page-two"))
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, Parent);
        assert_eq!(
            rows[2],
            Relation {
                kind: Child,
                target: 912.into()
            }
        );
        assert_eq!(
            gitlab_link(&data["link"]).unwrap(),
            Relation {
                kind: BlockedBy,
                target: 913.into()
            }
        );
        assert!(hierarchy_page(&page, 818, 910.into(), &mut rows).is_err());
        assert!(hierarchy_page(&page, 817, 911.into(), &mut rows).is_err());
        page["errors"] = json!([{"message":"private text"}]);
        assert_eq!(
            hierarchy_page(&page, 817, 910.into(), &mut rows),
            Err(INVALID)
        );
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
