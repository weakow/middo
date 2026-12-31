use crate::{
    domain::{Issue, RemoteId, Workflow},
    storage::DB,
    sync::Workspace,
};
use sqlx::{types::Json, Row as _, SqliteConnection, SqlitePool};
use tauri::State;

#[derive(serde::Serialize)]
pub struct Row {
    project: i64,
    issue: RemoteId,
    #[serde(skip_serializing_if = "Option::is_none")]
    identifier: Option<String>,
    number: i64,
    title: String,
    updated: String,
    closed: bool,
    workflow: Workflow,
    reason: String,
}

pub async fn begin_baseline(db: &mut SqliteConnection, project: i64) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("INSERT OR IGNORE INTO review_baselines VALUES(?)")
            .bind(project)
            .execute(db)
            .await?
            .rows_affected()
            == 1,
    )
}

pub async fn record(
    db: &mut SqliteConnection,
    project: i64,
    issue: &Issue,
    initial: bool,
) -> sqlx::Result<()> {
    let revision = issue.review_revision();
    sqlx::query(
        "INSERT INTO review_state(project,remote_id,baseline,current_revision) VALUES(?,?,?,?)
        ON CONFLICT(project,remote_id) DO UPDATE SET current_revision=excluded.current_revision",
    )
    .bind(project)
    .bind(issue.id.to_string())
    .bind(initial.then_some(&revision))
    .bind(&revision)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn upgrade(pool: &SqlitePool) -> sqlx::Result<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let projects: Vec<i64> = sqlx::query_scalar(
        "SELECT project FROM sync_state EXCEPT SELECT project FROM review_baselines",
    )
    .fetch_all(&mut *tx)
    .await?;
    for project in projects {
        begin_baseline(&mut tx, project).await?;
        let rows: Vec<Json<Issue>> =
            sqlx::query_scalar("SELECT payload FROM issues WHERE project=?")
                .bind(project)
                .fetch_all(&mut *tx)
                .await?;
        for Json(issue) in rows {
            record(&mut tx, project, &issue, true).await?;
        }
    }
    tx.commit().await
}

async fn list(pool: &SqlitePool) -> sqlx::Result<Vec<Row>> {
    sqlx::query(
        "SELECT r.project, r.reason, json_replace(i.payload,'$.body','') AS summary
         FROM review_inbox r JOIN issues i ON r.project=i.project AND r.issue=i.remote_id
         ORDER BY julianday(r.updated) DESC,r.project,r.number DESC",
    )
    .try_map(|row: sqlx::sqlite::SqliteRow| {
        let Json(i): Json<Issue> = row.try_get("summary")?;
        Ok(Row {
            project: row.try_get("project")?,
            reason: row.try_get("reason")?,
            workflow: i.workflow(),
            issue: i.id,
            identifier: i.identifier,
            number: i.number,
            title: i.title,
            updated: i.updated,
            closed: i.closed,
        })
    })
    .fetch_all(pool)
    .await
}

#[tauri::command]
pub async fn inbox(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
) -> Result<Vec<Row>, &'static str> {
    list(state.pool(&app).await?).await.map_err(|_| DB)
}

#[derive(serde::Deserialize)]
pub struct Review {
    project: i64,
    issue: RemoteId,
    revision: String,
    review_revision: String,
}

async fn mark(pool: &SqlitePool, action: &Review) -> Result<(), &'static str> {
    let valid = |s: &str, prefix: &str| {
        s.strip_prefix(prefix)
            .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
    };
    if !valid(&action.revision, "read:v1:") || !valid(&action.review_revision, "review:v1:") {
        return Err("Invalid revision. Refresh the issue.");
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(|_| DB)?;
    // Record only the displayed fingerprints. An older window cannot replace a newer, current review.
    let changed=sqlx::query("UPDATE review_state SET reviewed=?1,read_at_review=?2
        WHERE project=?3 AND remote_id=?4 AND (reviewed IS NOT current_revision OR current_revision=?1)
        AND EXISTS(SELECT 1 FROM issues WHERE project=?3 AND remote_id=?4)")
        .bind(&action.review_revision).bind(&action.revision).bind(action.project).bind(action.issue.to_string())
        .execute(&mut *tx).await.map_err(|_|DB)?.rows_affected();
    if changed != 1 {
        return Err("Issue unavailable or already reviewed. Check the latest revision.");
    }
    tx.commit().await.map_err(|_| DB)
}

#[tauri::command]
pub async fn mark_reviewed(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    action: Review,
) -> Result<(), &'static str> {
    mark(state.pool(&app).await?, &action).await
}

#[test]
fn reviews_follow_content_not_reading_or_metadata_and_survive_removal() {
    use crate::{
        domain::Snapshot,
        projects::{change, Change},
        storage::*,
    };
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("review.db");
        let db = open(&file).await.unwrap();
        let a = add(&db, "github.com", 42, "org/maps").await.unwrap();
        let b = add(&db, "https://git.test", 42, "org/maps").await.unwrap();
        let mut snapshot = Snapshot {
            issues: vec![serde_json::from_value(serde_json::json!({
            "id":7,"number":3,"title":"First","author":"Alex","body":"Original","closed":false,
            "labels":[],"assignees":[],"created":"2026-01-01","updated":"2026-02-01","url":"test"
        })).unwrap()],
            milestones: vec![],
        };
        save(&db, a, "org/maps", &snapshot, 1, true, 0)
            .await
            .unwrap();
        save(
            &db,
            b,
            "org/maps",
            &Snapshot {
                issues: vec![],
                milestones: vec![],
            },
            1,
            true,
            0,
        )
        .await
        .unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        snapshot.issues[0].assignees.push("casey".into());
        snapshot.issues[0].labels.push(crate::domain::Label {
            id: 1.into(),
            name: "status::in progress".into(),
            color: "abc".into(),
        });
        snapshot.issues[0].milestone_id = Some(8.into());
        save(&db, a, "org/maps", &snapshot, 2, false, 0)
            .await
            .unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        snapshot.issues[0].body = "Revised".into();
        for id in [a, b] {
            save(&db, id, "org/maps", &snapshot, 3, false, 0)
                .await
                .unwrap();
        }
        let rows = list(&db).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].reason, "Changed");
        assert_eq!(rows[1].reason, "New");
        assert_eq!(rows[0].workflow.name, "In Progress");
        assert_eq!(
            rows[1].workflow,
            cached(&db, b).await.unwrap().issues[0].workflow
        );
        let displayed = |i: &Issue| Review {
            project: a,
            issue: i.id,
            revision: i.read_revision(),
            review_revision: i.review_revision(),
        };
        let old = displayed(&snapshot.issues[0]);
        set_read(&db, a, 7, &old.revision, true).await.unwrap();
        assert_eq!(list(&db).await.unwrap().len(), 2);
        snapshot.issues[0].closed = true;
        save(&db, a, "org/maps", &snapshot, 4, true, 0)
            .await
            .unwrap();
        mark(&db, &old).await.unwrap();
        let rows = list(&db).await.unwrap();
        assert_eq!(rows[0].reason, "Changed since review");
        assert_eq!(rows[0].workflow.name, "Closed");
        mark(&db, &displayed(&snapshot.issues[0])).await.unwrap();
        assert!(mark(&db, &old).await.is_err());
        assert!(cached(&db, a).await.unwrap().issues[0].unread);
        assert_eq!(list(&db).await.unwrap()[0].project, b);
        change(&db, b, Change::Remove).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        change(&db, a, Change::Remove).await.unwrap();
        db.close().await;
        let db = open(&file).await.unwrap();
        assert_eq!(add(&db, "github.com", 42, "org/maps").await.unwrap(), a);
        save(&db, a, "org/maps", &snapshot, 5, true, 1)
            .await
            .unwrap();
        assert!(cached(&db, a).await.unwrap().issues[0].reviewed);
        snapshot.issues[0].reason = Some("completed".into());
        save(&db, a, "org/maps", &snapshot, 6, false, 1)
            .await
            .unwrap();
        assert_eq!(list(&db).await.unwrap()[0].reason, "Changed since review");
    })
}

#[test]
fn plane_order_and_review_follow_uuids_through_snapshot_replacement() {
    use crate::{domain::Snapshot, storage::*};
    use uuid::Uuid;
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("review.db");
        let db = open(&path).await.unwrap();
        let uuid = |n| RemoteId::Uuid(Uuid::from_u128(n));
        let project = add(&db, "plane:https://work.test/trails", uuid(1), "Maps")
            .await
            .unwrap();
        let mut data = Snapshot {
            issues: (2..=3).map(|n| serde_json::from_value(serde_json::json!({
                "id":uuid(n),"number":n,"identifier":format!("MAP-{n}"),"title":"Map","author":"Alex",
                "body":"Original","closed":false,"milestone_id":uuid(4),"labels":[],"assignees":[],
                "created":"2026-01-01","updated":"2026-01-02","url":"test"
            })).unwrap()).collect(),
            milestones: vec![],
        };
        save(&db, project, "Maps", &data, 1, true, 0).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        let ids = [uuid(3), uuid(2)];
        assert!(order_issues(&db, project, None, false, &ids).await.is_err());
        order_issues(&db, project, Some(uuid(4)), false, &ids)
            .await
            .unwrap();
        data.issues[1].body.push_str(" update");
        save(&db, project, "Maps", &data, 2, true, 0).await.unwrap();
        let rows = list(&db).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].issue, uuid(3));
        assert_eq!(rows[0].identifier.as_deref(), Some("MAP-3"));
        mark(
            &db,
            &Review {
                project,
                issue: rows[0].issue,
                revision: data.issues[1].read_revision(),
                review_revision: data.issues[1].review_revision(),
            },
        )
        .await
        .unwrap();
        db.close().await;
        let db = open(&path).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        let cache = cached(&db, project).await.unwrap();
        let item = cache
            .issues
            .iter()
            .find(|row| row.issue.id == uuid(3))
            .unwrap();
        assert_eq!(item.position, Some(0));
        assert!(item.reviewed && item.unread);
    })
}
