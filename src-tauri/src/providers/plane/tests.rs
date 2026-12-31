use super::*;
use crate::storage;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

const USER: &str = include_str!("../../../tests/fixtures/plane-user.json");
const PROJECT: &str = include_str!("../../../tests/fixtures/plane-project.json");
const ITEMS: &str = include_str!("../../../tests/fixtures/plane-work-items.json");

#[test]
fn keeps_only_exact_workspace_item_links_in_descriptions() {
    let site = Site::parse("https://work.test/base", "trails").unwrap();
    let mut item = serde_json::from_str::<Page<WorkItem>>(ITEMS)
        .unwrap()
        .results
        .remove(0);
    let href = format!(
        "https://work.test/base/trails/projects/{}/work-items/{}",
        item.project, item.id
    );
    item.description_html = Some(format!(
        "<a href=\"{href}\">Route</a> <a href=\"{href}?key=private\">Query</a>"
    ));
    let md = body(&item, &site);
    assert!(md.contains(&href));
    assert!(!md.contains("private"));
    assert!(!is_item_link(&href.replace("trails", "other"), &site));
}
const CYCLES: &str = include_str!("../../../tests/fixtures/plane-cycles.json");
const MILESTONES: &str = include_str!("../../../tests/fixtures/plane-milestones.json");
const ID: Uuid = uuid::uuid!("10000000-0000-4000-a000-000000000001");
const ROOT: &str = "workspaces/trails/projects/10000000-0000-4000-a000-000000000001/";
const USER_PATH: &str = "users/me/";
const LIST: &str = "workspaces/trails/projects/?per_page=100";
const QUERY: &str = "?per_page=100&expand=state,labels,assignees,created_by&order_by=created_at";

// Exercise the real HTTP client against a loopback-only installation.
fn server(responses: Vec<(String, u16, &str)>) -> (Site, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = Site::parse(
        &format!("http://{}/tools/plane/", listener.local_addr().unwrap()),
        "trails",
    )
    .unwrap();
    let replies: Vec<_> = responses
        .into_iter()
        .map(|(path, status, body)| (path, status, body.to_owned()))
        .collect();
    let worker = thread::spawn(move || {
        for (path, status, body) in replies {
            let (mut socket, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(&socket).lines().map(Result::unwrap);
            assert_eq!(
                lines.next().unwrap(),
                format!("GET /tools/plane/api/v1/{path} HTTP/1.1")
            );
            assert!(lines
                .take_while(|s| !s.is_empty())
                .any(|s| s.eq_ignore_ascii_case("x-api-key: example")));
            let headers = if status == 429 && body == "retry" {
                "Retry-After: 0\r\n"
            } else {
                ""
            };
            write!(socket, "HTTP/1.1 {status} Reply\r\n{headers}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (site, worker)
}

#[test]
fn validates_destinations_and_routes_cloud_separately() {
    for site in [CLOUD, "https://api.plane.so/"] {
        let s = Site::parse(site, "my-team").unwrap();
        assert_eq!(s.host, "plane:https://app.plane.so/my-team");
        assert_eq!(s.api(USER_PATH), "https://api.plane.so/api/v1/users/me/");
    }
    for site in [
        "https://work.test:8443/team",
        "http://localhost:3000",
        "http://[::1]:81",
    ] {
        let s = Site::parse(site, "my_team").unwrap();
        assert_eq!(s.api(USER_PATH), format!("{site}/api/v1/users/me/"));
    }
    for site in [
        "http://plane.test",
        "http://localhost.example.test",
        "https://work.test/api/v1/",
        "https://a@b.test",
        "https://work.test?key=value",
        "https://work.test/../",
        "https://work.test/%2e",
        "https:///bad",
        "https://work.test/#secret",
    ] {
        assert!(Site::parse(site, "trails").is_err());
    }
    for slug in [
        "",
        "..",
        "foo/bar",
        "trail?",
        "%2e",
        "team#slug",
        "two words",
    ] {
        assert!(Site::parse(CLOUD, slug).is_err());
    }
}

#[test]
fn authenticates_paginates_and_validates_selection_by_uuid() {
    tauri::async_runtime::block_on(async {
        let first = format!(
            r#"{{"results":[{PROJECT}],"next_page_results":true,"next_cursor":"1:1:0","total_results":2}}"#
        );
        let second = format!(
            r#"{{"results":[{}],"next_page_results":false,"total_results":2}}"#,
            PROJECT
                .replace("000000000001", "000000000002")
                .replace("MAP", "NAV")
        );
        let (site, worker) = server(vec![
            (USER_PATH.into(), 200, USER),
            (LIST.into(), 200, &first),
            (format!("{LIST}&cursor=1:1:0"), 200, &second),
            (ROOT.into(), 200, PROJECT),
            (
                ROOT.into(),
                200,
                &PROJECT.replace("000000000001", "000000000002"),
            ),
        ]);
        let result = serde_json::to_value(discover(&site, "example").await.unwrap()).unwrap();
        assert_eq!(result["host"], site.host);
        assert_eq!(result["account"]["login"], "reader");
        assert!(result["account"].get("email").is_none());
        assert_eq!(result["repositories"].as_array().unwrap().len(), 2);
        let row = &result["repositories"][0];
        assert_eq!(row["id"], ID.to_string());
        assert_eq!(row["full_name"], "trails/MAP");
        assert_eq!(row["private"], true);
        assert_eq!(
            repository(&site, "example", ID).await.unwrap(),
            "Trail Maps"
        );
        assert!(repository(&site, "example", ID).await.is_err());
        worker.join().unwrap();
    });
}

#[test]
fn keeps_html_inert_and_uuid_read_history_durable() {
    tauri::async_runtime::block_on(async {
        let members = r#"[{"id":"70000000-0000-4000-a000-000000000001","milestone":"60000000-0000-4000-a000-000000000001","issue":"20000000-0000-4000-a000-000000000001"}]"#;
        let (site, worker) = server(vec![
            (ROOT.into(), 200, PROJECT),
            (format!("{ROOT}work-items/{QUERY}"), 200, ITEMS),
            (format!("{ROOT}milestones/?per_page=100"), 200, MILESTONES),
            (format!("{ROOT}milestones/60000000-0000-4000-a000-000000000001/work-items/?per_page=100"), 200, members),
        ]);
        let (name, mut snapshot) = changes(&site, "example", ID).await.unwrap();
        worker.join().unwrap();
        let first = &snapshot.issues[0];
        assert_eq!(first.identifier.as_deref(), Some("MAP-42"));
        assert_eq!(first.author, "reader");
        assert_eq!(first.assignees, ["Riley"]);
        assert_eq!(first.labels[0].name, "Maps");
        assert_eq!(first.milestone_id, Some(snapshot.milestones[0].id));
        assert_eq!(snapshot.milestones[0].due.as_deref(), Some("2026-06-10"));
        for expected in [
            "## Offline maps",
            "**route**",
            "notes",
            "Open the map",
            "load_map()",
            "Diagram",
        ] {
            assert!(first.body.contains(expected), "missing {expected}");
        }
        for hidden in ["example.test", "ignoreMe", "<script"] {
            assert!(!first.body.contains(hidden));
        }
        assert!(!first.closed);
        assert_eq!(snapshot.issues[1].parent_id, Some(first.id));
        assert!(snapshot.issues[1].closed);
        assert_eq!(snapshot.issues[1].body, "Remove duplicates");
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.db");
        let db = storage::open(&path).await.unwrap();
        let remote = RemoteId::Uuid(ID);
        let id = storage::add(&db, &site.host, remote, &name).await.unwrap();
        let other = storage::add(&db, "plane:https://app.plane.so/trails", remote, &name)
            .await
            .unwrap();
        assert_ne!(id, other);
        storage::save(&db, id, &name, &snapshot, 100, true, 0)
            .await
            .unwrap();
        db.close().await;
        let db = storage::open(&path).await.unwrap();
        assert_eq!(
            storage::sync_target(&db, id)
                .await
                .unwrap()
                .unwrap()
                .remote_id,
            remote
        );
        assert_eq!(storage::projects(&db).await.unwrap()[0].remote_id, remote);
        let cached = storage::cached(&db, id).await.unwrap();
        for (number, group, name) in [
            (42, "started", "In progress"),
            (420, "cancelled", "Cancelled"),
        ] {
            let row = cached
                .issues
                .iter()
                .find(|r| r.issue.number == number)
                .unwrap();
            assert_eq!(row.issue.plane_group.as_deref(), Some(group));
            assert_eq!(row.workflow.name, name);
        }
        assert_eq!(cached.milestones[0].open_issues, 1);
        assert!(cached.issues.iter().all(|i| !i.unread));
        let item_id = first.id;
        let before = first.read_revision();
        snapshot.issues[0].body.push_str(" updated");
        storage::save(&db, id, &name, &snapshot, 200, true, 0)
            .await
            .unwrap();
        assert_eq!(storage::projects(&db).await.unwrap()[0].unread, 1);
        assert!(!storage::set_read(&db, id, item_id, &before, true)
            .await
            .unwrap());
        assert!(
            storage::set_read(&db, id, item_id, &snapshot.issues[0].read_revision(), true)
                .await
                .unwrap()
        );
        assert_eq!(storage::projects(&db).await.unwrap()[0].unread, 0);
        db.close().await;
    });
}

#[test]
fn supports_older_issue_routes_and_cycle_membership() {
    tauri::async_runtime::block_on(async {
        let (site, worker) = server(vec![
            (ROOT.into(), 200, PROJECT),
            (format!("{ROOT}work-items/{QUERY}"), 404, "unsupported"),
            (format!("{ROOT}issues/{QUERY}"), 200, ITEMS),
            (
                format!("{ROOT}milestones/?per_page=100"),
                404,
                "unsupported",
            ),
            (format!("{ROOT}cycles/?per_page=100"), 200, CYCLES),
            (
                format!(
                    "{ROOT}cycles/50000000-0000-4000-a000-000000000001/cycle-issues/?per_page=100"
                ),
                200,
                ITEMS,
            ),
        ]);
        let (_, data) = changes(&site, "example", ID).await.unwrap();
        worker.join().unwrap();
        assert_eq!(data.milestones[0].name, "Field test");
        assert_eq!(data.issues[1].milestone_id, Some(data.milestones[0].id));
    });
}

#[test]
fn rejects_failed_or_inconsistent_responses_without_exposing_provider_content() {
    tauri::async_runtime::block_on(async {
        for (status, expected) in [
            (401, "API key"),
            (403, "permissions"),
            (429, "rate limit"),
            (302, "redirected"),
            (500, "try again"),
        ] {
            let (site, worker) = server(vec![(USER_PATH.into(), status, "private detail")]);
            let message = discover(&site, "example").await.err().unwrap();
            assert!(message.to_lowercase().contains(&expected.to_lowercase()));
            assert!(!message.contains("private detail"));
            worker.join().unwrap();
        }
        for body in [
            ITEMS.replace("000000000002", "000000000001"),
            ITEMS.replace("10000000-", "11000000-"),
            ITEMS.replace("started", "other"),
            ITEMS.replace("\"total_results\": 2", "\"total_results\": 3"),
            ITEMS
                .replace(
                    "\"next_page_results\": false",
                    "\"next_page_results\": true",
                )
                .replace("100:1:0", "https://other.test"),
        ] {
            let (site, worker) = server(vec![
                (ROOT.into(), 200, PROJECT),
                (format!("{ROOT}work-items/{QUERY}"), 200, &body),
            ]);
            assert_eq!(changes(&site, "example", ID).await.err(), Some(INVALID));
            worker.join().unwrap();
        }
    });
}

#[test]
fn resolves_unexpanded_relations_for_self_hosted_versions() {
    tauri::async_runtime::block_on(async {
        let mut data: serde_json::Value = serde_json::from_str(ITEMS).unwrap();
        let item = &mut data["results"][0];
        let states =
            serde_json::json!({"results":[item["state"]], "next_page_results":false}).to_string();
        let labels =
            serde_json::json!({"results":item["labels"], "next_page_results":false}).to_string();
        let users = serde_json::json!([item["created_by"], item["assignees"][0]]).to_string();
        item["state"] = item["state"]["id"].clone();
        item["created_by"] = item["created_by"]["id"].clone();
        for field in ["labels", "assignees"] {
            item[field][0] = item[field][0]["id"].clone();
        }
        let (site, worker) = server(vec![
            (ROOT.into(), 200, &PROJECT.replace("true", "false")),
            (format!("{ROOT}work-items/{QUERY}"), 400, "no expand"),
            (
                format!("{ROOT}work-items/?per_page=100&order_by=created_at"),
                200,
                &data.to_string(),
            ),
            (format!("{ROOT}states/?per_page=100"), 200, &states),
            (format!("{ROOT}labels/?per_page=100"), 200, &labels),
            (format!("{ROOT}project-members/?per_page=100"), 200, &users),
            (format!("{ROOT}milestones/?per_page=100"), 200, "[]"),
        ]);
        let (_, data) = changes(&site, "example", ID).await.unwrap();
        worker.join().unwrap();
        let item = &data.issues[0];
        assert_eq!(item.author, "reader");
        assert_eq!(item.reason.as_deref(), Some("In progress"));
        assert_eq!(item.labels[0].name, "Maps");
        assert_eq!(item.assignees, ["Riley"]);
        assert!(data.milestones.is_empty());
    });
}

#[test]
fn retries_the_same_page_only_for_a_bounded_rate_window() {
    let mut headers = HeaderMap::new();
    headers.insert("x-ratelimit-reset", HeaderValue::from_static("120"));
    assert_eq!(retry_delay(&headers, 100), Some(Duration::from_secs(21)));
    assert_eq!(retry_delay(&headers, 10), None);
    headers.insert(RETRY_AFTER, HeaderValue::from_static("3600"));
    assert_eq!(retry_delay(&headers, 100), None);
    tauri::async_runtime::block_on(async {
        let (site, worker) = server(vec![
            (USER_PATH.into(), 200, USER),
            (LIST.into(), 429, "retry"),
            (
                LIST.into(),
                200,
                r#"{"results":[],"next_page_results":false}"#,
            ),
        ]);
        assert!(discover(&site, "example")
            .await
            .unwrap()
            .repositories
            .is_empty());
        worker.join().unwrap();
    });
}

#[test]
fn does_not_fall_back_or_publish_a_partial_list_if_a_later_page_disappears() {
    tauri::async_runtime::block_on(async {
        let first = ITEMS
            .replace("100:1:0", "2:1:0")
            .replace("\"total_results\": 2", "\"total_results\": 3")
            .replace(
                "\"next_page_results\": false",
                "\"next_page_results\": true",
            );
        let (site, worker) = server(vec![
            (ROOT.into(), 200, PROJECT),
            (format!("{ROOT}work-items/{QUERY}"), 200, &first),
            (
                format!("{ROOT}work-items/{QUERY}&cursor=2:1:0"),
                404,
                "interrupted",
            ),
        ]);
        assert_eq!(changes(&site, "example", ID).await.err(), Some(INVALID));
        worker.join().unwrap();
    });
}

#[test]
fn new_connections_use_the_verified_slug_for_credentials_and_project_identity() {
    tauri::async_runtime::block_on(async {
        let exact = "workspaces/Trails/projects/?per_page=100";
        let projects = format!(r#"{{"results":[{PROJECT}],"next_page_results":false}}"#);
        for status in [200, 403, 404] {
            let mut replies = vec![(USER_PATH.into(), 200, USER)];
            let slug = if status == 200 {
                replies.push((exact.into(), 200, &projects));
                "Trails"
            } else {
                replies.push((exact.into(), status, "denied"));
                replies.push((LIST.into(), 200, &projects));
                "trails"
            };
            let (server_site, worker) = server(replies);
            let site = Site::parse(&server_site.url, " Trails ").unwrap();
            let (resolved, result) = connect(site, "example").await.unwrap();
            worker.join().unwrap();
            assert_eq!(resolved.workspace, slug);
            assert_eq!(resolved.host, format!("plane:{}/{slug}", server_site.url));
            assert_eq!(result.workspace.as_deref(), Some(slug));
            assert_eq!(result.host.as_ref(), Some(&resolved.host));
            assert_eq!(result.repositories[0].full_name, format!("{slug}/MAP"));
        }
    });
}

#[test]
fn saved_credentials_and_unrelated_errors_never_switch_workspaces() {
    tauri::async_runtime::block_on(async {
        let exact = "workspaces/Trails/projects/?per_page=100";
        let (server_site, worker) = server(vec![
            (USER_PATH.into(), 200, USER),
            (exact.into(), 403, "denied"),
        ]);
        let site = Site::parse(&server_site.url, "Trails").unwrap();
        assert_eq!(discover(&site, "example").await.err(), Some(DENIED));
        worker.join().unwrap();

        let (server_site, worker) = server(vec![(USER_PATH.into(), 403, "denied")]);
        let site = Site::parse(&server_site.url, "Trails").unwrap();
        assert_eq!(connect(site, "example").await.err(), Some(DENIED));
        worker.join().unwrap();

        let first =
            format!(r#"{{"results":[{PROJECT}],"next_page_results":true,"next_cursor":"1:1:0"}}"#);
        let (server_site, worker) = server(vec![
            (USER_PATH.into(), 200, USER),
            (exact.into(), 200, &first),
            (format!("{exact}&cursor=1:1:0"), 403, "interrupted"),
        ]);
        let site = Site::parse(&server_site.url, "Trails").unwrap();
        assert_eq!(connect(site, "example").await.err(), Some(INVALID));
        worker.join().unwrap();
    });
}
