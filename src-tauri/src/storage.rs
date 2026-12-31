use crate::domain::{CachedIssue, CachedProject, Entry, Issue, RemoteId, Snapshot};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    types::Json,
    SqlitePool,
};
use std::path::Path;

pub const DB: &str = concat!(
    "Cannot access ",
    env!("APP_NAME"),
    "’s local database. Check available disk space and permissions."
);
pub async fn open(path: &Path) -> Result<SqlitePool, &'static str> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .map_err(|_| DB)?;
    sqlx::migrate!()
        .run(&pool)
        .await
        .map_err(|_| concat!(env!("APP_NAME"), " database migration failed."))?;
    upgrade_read_state(&pool).await.map_err(|_| DB)?;
    crate::review::upgrade(&pool).await.map_err(|_| DB)?;
    Ok(pool)
}

// SQLite INTEGER affinity stores decimal keys as integers and hyphenated UUIDs as
// text. Cast on read so SQLx can decode either kind without rewriting history.
#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Project {
    pub id: i64,
    pub host: String,
    #[sqlx(try_from = "String")]
    pub remote_id: RemoteId,
    pub name: String,
    pub alias: Option<String>,
    pub directory: Option<String>,
    pub remote: Option<String>,
    pub unread: i64,
    pub refreshed: Option<i64>,
}

#[derive(sqlx::FromRow)]
pub struct SyncTarget {
    pub host: String,
    pub generation: i64,
    #[sqlx(try_from = "String")]
    pub remote_id: RemoteId,
    pub full_at: Option<i64>,
    pub cursor: Option<i64>,
}

pub async fn sync_target(pool: &SqlitePool, id: i64) -> sqlx::Result<Option<SyncTarget>> {
    sqlx::query_as(
        "SELECT host,CAST(remote_id AS TEXT) AS remote_id,full_at,cursor,generation FROM projects
         LEFT JOIN sync_state ON project=id WHERE id=? AND position IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn projects(pool: &SqlitePool) -> sqlx::Result<Vec<Project>> {
    sqlx::query_as(
        "SELECT id,host,CAST(remote_id AS TEXT) AS remote_id,name,refreshed,alias,d.path AS directory,d.remote,
        (SELECT COUNT(*) FROM issue_read_status WHERE project=projects.id AND unread) AS unread
        FROM projects LEFT JOIN sync_state s ON s.project=id LEFT JOIN directory_links d ON d.project=id WHERE position IS NOT NULL ORDER BY position",
    )
    .fetch_all(pool)
    .await
}

pub async fn add(
    pool: &SqlitePool,
    host: &str,
    remote: impl Into<RemoteId>,
    name: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO projects(host,remote_id,name,position)
 VALUES(?,?,?,(SELECT COALESCE(MAX(position),0)+1 FROM projects))
 ON CONFLICT(host,remote_id) DO UPDATE SET name=excluded.name,
 position=COALESCE(projects.position,excluded.position) RETURNING id",
    )
    .bind(host)
    .bind(remote.into().to_string())
    .bind(name)
    .fetch_one(pool)
    .await
}

// Safe to retry after interruption between the schema migration and this transaction.
async fn upgrade_read_state(pool: &SqlitePool) -> sqlx::Result<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let rows = sqlx::query_as::<_, (i64, Json<Issue>)>(
        "SELECT project,payload FROM issues WHERE revision IS NULL",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (project, Json(issue)) in rows {
        let revision = issue.read_revision();
        sqlx::query("UPDATE issues SET revision=? WHERE project=? AND remote_id=?")
            .bind(&revision)
            .bind(project)
            .bind(issue.id.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT OR IGNORE INTO read_state SELECT project,?,? FROM read_baselines WHERE project=?")
            .bind(issue.id.to_string()).bind(revision).bind(project).execute(&mut *tx).await?;
    }
    tx.commit().await
}

pub async fn set_read(
    pool: &SqlitePool,
    project: i64,
    issue: impl Into<RemoteId>,
    revision: &str,
    read: bool,
) -> sqlx::Result<bool> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let issue = issue.into().to_string();
    let current: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM issues WHERE project=? AND remote_id=? AND revision=?)",
    )
    .bind(project)
    .bind(&issue)
    .bind(revision)
    .fetch_one(&mut *tx)
    .await?;
    if current {
        if read {
            sqlx::query("INSERT OR REPLACE INTO read_state VALUES(?,?,?)")
                .bind(project)
                .bind(&issue)
                .bind(revision)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("DELETE FROM read_state WHERE project=? AND remote_id=?")
                .bind(project)
                .bind(&issue)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(current)
}

pub async fn cached(pool: &SqlitePool, id: i64) -> sqlx::Result<CachedProject> {
    let mut tx = pool.begin().await?;
    let mut issues: Vec<CachedIssue> = sqlx::query_as(
        "SELECT payload,revision,unread,p.position,r.current_revision,
            r.reviewed IS NOT NULL AND r.reviewed=r.current_revision FROM issue_read_status i
            LEFT JOIN review_state r ON r.project=i.project AND r.remote_id=i.remote_id
            LEFT JOIN issue_positions p ON p.project=i.project AND p.issue=i.remote_id
            AND p.milestone IS json_extract(i.payload,'$.milestone_id')
            AND p.closed=json_extract(i.payload,'$.closed') WHERE i.project=?",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(
        |(Json::<Issue>(issue), revision, unread, position, review_revision, reviewed)| {
            CachedIssue {
                workflow: issue.workflow(),
                issue,
                revision,
                review_revision,
                reviewed,
                unread,
                position,
            }
        },
    )
    .collect();
    let milestones=sqlx::query_scalar("SELECT payload FROM milestones WHERE project=? ORDER BY json_extract(payload,'$.closed'),remote_id").bind(id).fetch_all(&mut *tx).await?.into_iter().map(|Json(v)|v).collect();
    tx.commit().await?;
    // Parents and children can arrive in different deltas. Resolve only
    // same-repository references against the complete local snapshot.
    if issues.iter().any(|row| {
        row.issue
            .github_links
            .as_ref()
            .is_some_and(|l| l.local_parent_number.is_some())
    }) {
        let ids: std::collections::HashMap<_, _> = issues
            .iter()
            .map(|row| (row.issue.number, row.issue.id))
            .collect();
        for row in &mut issues {
            if let Some(n) = row
                .issue
                .github_links
                .as_ref()
                .and_then(|l| l.local_parent_number)
            {
                row.issue.parent_id = ids.get(&n).copied();
            }
        }
    }
    Ok(CachedProject { issues, milestones })
}

pub async fn activity(
    pool: &SqlitePool,
    project: i64,
    issue: i64,
) -> sqlx::Result<Option<Vec<Entry>>> {
    sqlx::query_scalar::<_, Json<Vec<Entry>>>(
        "SELECT payload FROM issue_activity WHERE project=? AND issue=?",
    )
    .bind(project)
    .bind(issue)
    .fetch_optional(pool)
    .await
    .map(|rows| rows.map(|v| v.0))
}

pub async fn save_activity(
    pool: &SqlitePool,
    project: i64,
    issue: i64,
    entries: &[Entry],
) -> sqlx::Result<()> {
    if sqlx::query("INSERT OR REPLACE INTO issue_activity SELECT project,remote_id,? FROM issues WHERE project=? AND remote_id=?")
        .bind(Json(entries)).bind(project).bind(issue).execute(pool).await?.rows_affected()!=1{
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}

pub async fn order_issues(
    pool: &SqlitePool,
    project: i64,
    milestone: Option<RemoteId>,
    closed: bool,
    ids: &[RemoteId],
) -> Result<(), &'static str> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(|_| DB)?;
    let current: Vec<String> = sqlx::query_scalar(
        "SELECT CAST(remote_id AS TEXT) FROM issues WHERE project=? AND json_extract(payload,'$.milestone_id') IS json_extract(?, '$')
         AND json_extract(payload,'$.closed')=? ORDER BY CAST(remote_id AS TEXT)")
        .bind(project).bind(Json(milestone)).bind(closed)
        .fetch_all(&mut *tx).await.map_err(|_| DB)?;
    let mut supplied: Vec<_> = ids.iter().map(ToString::to_string).collect();
    supplied.sort_unstable();
    if current.len() < 2 || supplied != current {
        return Err("The group changed. Check the latest issues and try again.");
    }
    sqlx::query(
        "INSERT OR REPLACE INTO issue_positions(project,issue,milestone,closed,position)
        SELECT ?,value,json_extract(?, '$'),?,key FROM json_each(?)",
    )
    .bind(project)
    .bind(Json(milestone))
    .bind(closed)
    .bind(Json(ids))
    .execute(&mut *tx)
    .await
    .map_err(|_| DB)?;
    tx.commit().await.map_err(|_| DB)
}

// The cursor and both collections become visible in one commit, only after all pages succeed.
pub async fn save(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    data: &Snapshot,
    started: i64,
    full: bool,
    generation: i64,
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    if sqlx::query(
        "UPDATE projects SET name=? WHERE id=? AND position IS NOT NULL AND generation=?",
    )
    .bind(name)
    .bind(id)
    .bind(generation)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 0
    {
        return Err(sqlx::Error::RowNotFound);
    }
    if full {
        sqlx::query("DELETE FROM issues WHERE project=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    let initial = full && crate::review::begin_baseline(&mut tx, id).await?;
    for issue in &data.issues {
        crate::review::record(&mut tx, id, issue, initial).await?;
        sqlx::query("INSERT OR REPLACE INTO issues VALUES(?,?,?,?)")
            .bind(id)
            .bind(issue.id.to_string())
            .bind(Json(issue))
            .bind(issue.read_revision())
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "DELETE FROM issue_positions AS p WHERE project=? AND NOT EXISTS(
        SELECT 1 FROM issues i WHERE i.project=p.project AND i.remote_id=p.issue
        AND json_extract(i.payload,'$.milestone_id') IS p.milestone
        AND json_extract(i.payload,'$.closed')=p.closed)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if full {
        sqlx::query("DELETE FROM issue_activity AS a WHERE project=? AND NOT EXISTS (SELECT 1 FROM issues i WHERE i.project=a.project AND i.remote_id=a.issue)")
            .bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM issue_relations AS a WHERE project=? AND NOT EXISTS (SELECT 1 FROM issues i WHERE i.project=a.project AND i.remote_id=a.issue)")
            .bind(id).execute(&mut *tx).await?;
        let first = sqlx::query("INSERT OR IGNORE INTO read_baselines VALUES(?)")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if first {
            sqlx::query("INSERT INTO read_state SELECT project,remote_id,revision FROM issues WHERE project=?")
                .bind(id).execute(&mut *tx).await?;
        }
    }
    sqlx::query("DELETE FROM milestones WHERE project=?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for m in &data.milestones {
        sqlx::query("INSERT OR REPLACE INTO milestones VALUES(?,?,?)")
            .bind(id)
            .bind(m.id.to_string())
            .bind(Json(m))
            .execute(&mut *tx)
            .await?;
    }
    // GitLab and Plane groups need per-project counts.
    // Recount after merging the delta so unchanged issues still contribute.
    if !data.milestones.is_empty() {
        sqlx::query(
            "WITH counts AS MATERIALIZED (
                SELECT json_extract(payload,'$.milestone_id') AS mid,
                       SUM(json_extract(payload,'$.closed')) AS done, COUNT(*) AS total
                FROM issues WHERE project=?1 GROUP BY mid
            )
            UPDATE milestones SET payload=json_set(payload,
                '$.closed_issues', COALESCE((SELECT done FROM counts WHERE mid=remote_id),0),
                '$.open_issues', COALESCE((SELECT total-done FROM counts WHERE mid=remote_id),0))
            WHERE project=?1 AND EXISTS (SELECT 1 FROM projects WHERE id=?1 AND host!='github.com')",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("INSERT INTO sync_state VALUES(?,unixepoch(),?,?) ON CONFLICT(project) DO UPDATE SET refreshed=excluded.refreshed,cursor=excluded.cursor,full_at=CASE WHEN ? THEN excluded.full_at ELSE full_at END").bind(id).bind(started).bind(started).bind(full).execute(&mut *tx).await?;
    tx.commit().await
}

#[test]
fn activity_survives_refresh_but_not_issue_removal() {
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.db");
        let db = open(&path).await.unwrap();
        let id = add(&db, "github.com", 7, "org/maps").await.unwrap();
        let mut data = Snapshot {
            issues: vec![serde_json::from_value(serde_json::json!({
                "id":9,"number":7,"title":"Issue","body":"","author":"a","closed":false,
                "labels":[],"assignees":[],"created":"a","updated":"b","url":"test"
            }))
            .unwrap()],
            milestones: vec![],
        };
        save(&db, id, "org/maps", &data, 1, true, 0).await.unwrap();
        let rows = [Entry {
            key: "n:1".into(),
            created: "a".into(),
            author: "a".into(),
            body: "Hello".into(),
            system: false,
        }];
        assert!(save_activity(&db, id, 8, &rows).await.is_err());
        save_activity(&db, id, 9, &rows).await.unwrap();
        save(&db, id, "org/maps", &data, 2, true, 0).await.unwrap();
        db.close().await;
        let db = open(&path).await.unwrap();
        assert_eq!(
            activity(&db, id, 9).await.unwrap().unwrap()[0].body,
            "Hello"
        );
        assert!(!cached(&db, id).await.unwrap().issues[0].unread);
        data.issues.clear();
        save(&db, id, "org/maps", &data, 3, true, 0).await.unwrap();
        assert!(activity(&db, id, 9).await.unwrap().is_none());
    })
}

#[test]
fn manual_positions_survive_sync_and_relaunch_but_cannot_mix_groups() {
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let db = open(&path).await.unwrap();
        let id = add(&db, "github.com", 7, "team/tools").await.unwrap();
        let rows=Snapshot{issues:(1..=4).map(|i|serde_json::from_value(serde_json::json!({
            "id":i,"number":i,"title":"test","author":"a","body":"","created":"a","updated":"b","url":"test",
            "labels":[],"assignees":[],"closed":i==3,"milestone_id":if i==4{Some(8)}else{None}
        })).unwrap()).collect(),milestones:vec![]};
        save(&db, id, "team/tools", &rows, 1, true, 0)
            .await
            .unwrap();
        order_issues(&db, id, None, false, &[2.into(), 1.into()])
            .await
            .unwrap();
        for ids in [[2, 2], [2, 3], [4, 1], [1, 9]] {
            assert!(order_issues(&db, id, None, false, &ids.map(Into::into))
                .await
                .is_err());
        }
        save(&db, id, "team/tools", &rows, 2, true, 0)
            .await
            .unwrap();
        db.close().await;
        let db = open(&path).await.unwrap();
        let cache = cached(&db, id).await.unwrap();
        assert!(cache.issues.iter().all(|i| !i.unread));
        assert_eq!(
            cache
                .issues
                .iter()
                .find(|r| r.issue.id == 2.into())
                .unwrap()
                .position,
            Some(0)
        );
    })
}

#[test]
fn upgrade_only_seeds_completed_projects() {
    tauri::async_runtime::block_on(async {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0001_workspace.sql"))
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO projects VALUES (1,'github.com',1,'a/b'),(2,'github.com',2,'a/c')",
        )
        .execute(&db)
        .await
        .unwrap();
        let (completed, pending) = (1_i64, 2_i64);
        sqlx::query("INSERT INTO sync_state VALUES(?,1,1,1)")
            .bind(completed)
            .execute(&db)
            .await
            .unwrap();
        for id in [completed, pending] {
            sqlx::query("INSERT INTO issues VALUES(?,3,?)").bind(id).bind(r#"{"id":3,"number":7,"title":"Title","body":"","author":"dev","closed":false,"labels":[],"assignees":[],"created":"a","updated":"b","url":"url"}"#).execute(&db).await.unwrap();
        }
        sqlx::raw_sql(include_str!("../migrations/0002_read_state.sql"))
            .execute(&db)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0003_project_settings.sql"))
            .execute(&db)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0007_review.sql"))
            .execute(&db)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0005_issue_positions.sql"))
            .execute(&db)
            .await
            .unwrap();
        upgrade_read_state(&db).await.unwrap();
        crate::review::upgrade(&db).await.unwrap();
        let row = cached(&db, completed).await.unwrap().issues.remove(0);
        assert!(row.review_revision.is_some() && !row.reviewed);
        assert!(cached(&db, pending).await.unwrap().issues[0]
            .review_revision
            .is_none());
        assert!(!row.unread);
        assert!(cached(&db, pending).await.unwrap().issues[0].unread);
        set_read(&db, completed, 3, &row.revision, false)
            .await
            .unwrap();
        upgrade_read_state(&db).await.unwrap();
        assert!(cached(&db, completed).await.unwrap().issues[0].unread);
    });
}
