use crate::{
    connection::Provider,
    domain::{Issue, Relation, RelationKind, RemoteId, Workflow},
    providers,
    storage::DB,
    sync::{Workspace, NETWORK},
};
use serde::Serialize;
use sqlx::{types::Json, SqlitePool};
use std::collections::HashMap;
use tauri::State;

#[derive(Serialize)]
pub struct Row {
    kind: RelationKind,
    item: Option<Summary>,
}

#[derive(Serialize)]
struct Summary {
    project: i64,
    id: RemoteId,
    number: i64,
    identifier: Option<String>,
    title: String,
    closed: bool,
    workflow: Workflow,
    #[serde(skip_serializing_if = "Option::is_none")]
    task: Option<Box<Issue>>,
}

impl Summary {
    fn new(project: i64, i: &Issue) -> Self {
        Self {
            project,
            id: i.id,
            number: i.number,
            identifier: i.identifier.clone(),
            title: i.title.clone(),
            closed: i.closed,
            workflow: i.workflow(),
            task: None,
        }
    }
}

#[derive(serde::Deserialize)]
pub struct Target {
    project: i64,
    issue: RemoteId,
    revision: String,
}

const CHANGED: &str = "Issue changed. Refresh to load its relationships.";

async fn store(
    pool: &SqlitePool,
    source: &Target,
    generation: i64,
    updated: &str,
    links: &[Relation],
) -> Result<(), &'static str> {
    // Do not hold a project lock while reading optional metadata. Reject late
    // responses after edits, removal or re-addition instead.
    let result = sqlx::query(
        "INSERT OR REPLACE INTO issue_relations
         SELECT i.project,i.remote_id,? FROM issues i JOIN projects p ON p.id=i.project
         WHERE i.project=? AND i.remote_id=? AND i.revision=? AND p.generation=?
           AND p.position IS NOT NULL AND json_extract(i.payload,'$.updated')=?",
    )
    .bind(Json(links))
    .bind(source.project)
    .bind(source.issue.to_string())
    .bind(&source.revision)
    .bind(generation)
    .bind(updated)
    .execute(pool)
    .await
    .map_err(|_| DB)?;
    if result.rows_affected() != 1 {
        return Err(CHANGED);
    }
    Ok(())
}

async fn cached(pool: &SqlitePool, source: &Target) -> sqlx::Result<Option<Vec<Row>>> {
    let mut tx = pool.begin().await?;
    let links = sqlx::query_scalar::<_, Json<Vec<Relation>>>(
        "SELECT payload FROM issue_relations WHERE project=? AND issue=?",
    )
    .bind(source.project)
    .bind(source.issue.to_string())
    .fetch_optional(&mut *tx)
    .await?;
    // An empty successful lookup supersedes any older parent hints.
    let Some(Json(links)) = links else {
        return Ok(None);
    };
    if links.is_empty() {
        return Ok(Some(vec![]));
    }
    // Resolve IDs only against current memberships on this exact site. Never
    // cache titles or bodies from a repository the reader hasn't added.
    let matches = sqlx::query_as::<_, (i64, Json<Issue>)>(
        "SELECT i.project, json_replace(i.payload,'$.body','')
         FROM projects p JOIN issues i ON i.project=p.id
         WHERE p.position IS NOT NULL AND p.host=(SELECT host FROM projects WHERE id=?)
           AND i.remote_id IN (SELECT value FROM json_each(?))",
    )
    .bind(source.project)
    .bind(Json(links.iter().map(|l| l.target).collect::<Vec<_>>()))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut index = HashMap::new();
    for (project, Json(issue)) in matches {
        index
            .entry(issue.id)
            .and_modify(|entry| *entry = None)
            .or_insert(Some((project, issue)));
    }
    Ok(Some(
        links
            .into_iter()
            .map(|link| Row {
                kind: link.kind,
                item: match index.get(&link.target) {
                    Some(Some((project, issue))) => Some(Summary::new(*project, issue)),
                    // A real project issue always wins over a hierarchy-only task.
                    None if link.kind == RelationKind::Child => link
                        .task
                        .filter(|task| {
                            task.id == link.target && task.parent_id == Some(source.issue)
                        })
                        .map(|task| {
                            let mut summary = Summary::new(source.project, &task);
                            summary.task = Some(task);
                            summary
                        }),
                    _ => None,
                },
            })
            .collect(),
    ))
}

#[tauri::command]
pub async fn issue_relations(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    target: Target,
    refresh: bool,
) -> Result<Option<Vec<Row>>, &'static str> {
    let pool = state.pool(&app).await?;
    if refresh {
        let _permit = NETWORK.acquire().await.map_err(|_| DB)?;
        let (host, remote, name, generation, Json(issue)) =
            sqlx::query_as::<_, (String, String, String, i64, Json<Issue>)>(
                "SELECT p.host,CAST(p.remote_id AS TEXT),p.name,p.generation,i.payload
                 FROM issues i JOIN projects p ON p.id=i.project
                 WHERE i.project=? AND i.remote_id=? AND i.revision=? AND p.position IS NOT NULL",
            )
            .bind(target.project)
            .bind(target.issue.to_string())
            .bind(&target.revision)
            .fetch_optional(pool)
            .await
            .map_err(|_| DB)?
            .ok_or(CHANGED)?;
        let session = Provider::for_host(&host).lock().read().await;
        let access = session
            .project_access(pool, &host)
            .await?
            .ok_or("Reconnect to refresh relationships.")?;
        let links =
            providers::relations::fetch(access, remote.try_into().map_err(|_| DB)?, &name, &issue)
                .await?;
        store(pool, &target, generation, &issue.updated, &links).await?;
    }
    cached(pool, &target).await.map_err(|_| DB)
}

#[test]
fn cached_links_use_exact_host_membership_and_reject_stale_replacements() {
    use crate::{
        domain::Snapshot,
        storage::{add, open, save},
    };
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("links.db");
        let db = open(&path).await.unwrap();
        let host = "https://git.example.test/base";
        let a = add(&db, host, 1, "team/a").await.unwrap();
        let b = add(&db, host, 2, "team/b").await.unwrap();
        let c = add(&db, "https://git.example.test/other", 2, "team/b")
            .await
            .unwrap();
        let sample = |id| Snapshot {
            issues: vec![serde_json::from_value(serde_json::json!({
                "id":id,"number":7,"title":"Map","author":"Dev","body":"private","closed":false,
                "labels":[],"assignees":[],"created":"a","updated":"b","url":"test"
            }))
            .unwrap()],
            milestones: vec![],
        };
        let source = sample(910);
        let target = Target {
            project: a,
            issue: 910.into(),
            revision: source.issues[0].read_revision(),
        };
        save(&db, a, "team/a", &source, 1, true, 0).await.unwrap();
        save(&db, b, "team/b", &sample(911), 1, true, 0)
            .await
            .unwrap();
        save(&db, c, "team/b", &sample(911), 1, true, 0)
            .await
            .unwrap();
        assert!(cached(&db, &target).await.unwrap().is_none());
        store(&db, &target, 0, "b", &[]).await.unwrap();
        assert!(cached(&db, &target).await.unwrap().unwrap().is_empty());
        store(
            &db,
            &target,
            0,
            "b",
            &[Relation::new(RelationKind::Child, 911.into())],
        )
        .await
        .unwrap();
        save(&db, a, "team/a", &source, 2, true, 0).await.unwrap();
        assert!(store(&db, &target, 1, "b", &[]).await.is_err());
        assert!(store(&db, &target, 0, "old", &[]).await.is_err());
        db.close().await;
        let db = open(&path).await.unwrap();
        let rows = cached(&db, &target).await.unwrap().unwrap();
        assert_eq!(rows[0].item.as_ref().unwrap().project, b);
        assert!(!serde_json::to_string(&rows).unwrap().contains("private"));
        // An upgraded ID-only row can resolve to a task without importing it
        // into the project's issue list or its personal reading history.
        let mut task = sample(912).issues.remove(0);
        task.parent_id = Some(target.issue);
        task.number = 47;
        task.body = "Task details".into();
        let mut relation = Relation::new(RelationKind::Child, task.id);
        store(&db, &target, 0, "b", std::slice::from_ref(&relation))
            .await
            .unwrap();
        assert!(cached(&db, &target).await.unwrap().unwrap()[0]
            .item
            .is_none());
        relation.task = Some(Box::new(task));
        store(
            &db,
            &target,
            0,
            "b",
            &[relation, Relation::new(RelationKind::Related, 911.into())],
        )
        .await
        .unwrap();
        db.close().await;
        let db = open(&path).await.unwrap();
        let rows = cached(&db, &target).await.unwrap().unwrap();
        let preview = rows[0].item.as_ref().unwrap();
        assert_eq!((preview.number, preview.project), (47, a));
        assert_eq!(preview.task.as_ref().unwrap().body, "Task details");
        assert_eq!(
            crate::storage::cached(&db, a).await.unwrap().issues.len(),
            1
        );
        save(&db, a, "team/a", &sample(912), 3, false, 0)
            .await
            .unwrap();
        let rows = cached(&db, &target).await.unwrap().unwrap();
        assert!(rows[0].item.as_ref().unwrap().task.is_none());
        crate::projects::change(&db, b, crate::projects::Change::Remove)
            .await
            .unwrap();
        assert!(cached(&db, &target).await.unwrap().unwrap()[1]
            .item
            .is_none());
        crate::projects::change(&db, a, crate::projects::Change::Remove)
            .await
            .unwrap();
        assert!(cached(&db, &target).await.unwrap().is_none());
    });
}
