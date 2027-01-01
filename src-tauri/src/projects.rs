use crate::{storage::DB, sync::Workspace};
use sqlx::SqlitePool;

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Rename { alias: String },
    Up,
    Down,
    Unlink,
    Remove,
}

pub(crate) async fn change(pool: &SqlitePool, id: i64, action: Change) -> Result<(), &'static str> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(|_| DB)?;
    let position: i64 =
        sqlx::query_scalar("SELECT position FROM projects WHERE id=? AND position IS NOT NULL")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| DB)?
            .ok_or("Project is no longer in the workspace.")?;
    match action {
        Change::Rename { alias } => {
            let value = alias.trim();
            if value.chars().count() > 80 || value.chars().any(char::is_control) {
                return Err("Use a display name of up to 80 characters.");
            }
            sqlx::query("UPDATE projects SET alias=NULLIF(?,'') WHERE id=?")
                .bind(value)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|_| DB)?;
        }
        Change::Up | Change::Down => {
            let neighbor: Option<i64> = sqlx::query_scalar(if matches!(action, Change::Up) {
                "SELECT MAX(position) FROM projects WHERE position<?"
            } else {
                "SELECT MIN(position) FROM projects WHERE position>?"
            })
            .bind(position)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DB)?;
            if let Some(other) = neighbor {
                sqlx::query(
                    "UPDATE projects SET position=CASE position WHEN ?1 THEN ?2 ELSE ?1 END
  WHERE position IN (?1,?2)",
                )
                .bind(position)
                .bind(other)
                .execute(&mut *tx)
                .await
                .map_err(|_| DB)?;
            }
        }
        Change::Remove | Change::Unlink => {
            sqlx::query("DELETE FROM directory_links WHERE project=?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|_| DB)?;
            if matches!(action, Change::Remove) {
                // Keep the identity and read tables. Old refreshes cannot write to a re-added project.
                let statements = [
                    "DELETE FROM issue_activity WHERE project=?",
                    "DELETE FROM issue_relations WHERE project=?",
                    "DELETE FROM issues WHERE project=?",
                    "DELETE FROM milestones WHERE project=?",
                    "DELETE FROM sync_state WHERE project=?",
                    "UPDATE projects SET position=NULL,alias=NULL,name='',generation=generation+1 WHERE id=?",
                ];
                for statement in statements {
                    sqlx::query(statement)
                        .bind(id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|_| DB)?;
                }
            }
        }
    }
    tx.commit().await.map_err(|_| DB)
}

#[tauri::command]
pub async fn change_project(
    app: tauri::AppHandle,
    state: tauri::State<'_, Workspace>,
    id: i64,
    action: Change,
) -> Result<(), &'static str> {
    let _guard = if matches!(action, Change::Remove) {
        Some(state.lock_project(id).await?)
    } else {
        None
    };
    change(state.pool(&app).await?, id, action).await
}

#[test]
fn manage_projects_without_losing_personal_state() {
    use crate::{domain::Snapshot, storage::*};
    tauri::async_runtime::block_on(async {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.db");
        let db = open(&path).await.unwrap();
        let a = add(&db, "github.com", 12, "org/a").await.unwrap();
        let b = add(&db, "https://git.test/team", 13, "org/b")
            .await
            .unwrap();
        change(&db, b, Change::Up).await.unwrap();
        change(
            &db,
            b,
            Change::Rename {
                alias: "  Build tools ".into(),
            },
        )
        .await
        .unwrap();
        let data = Snapshot {
            issues: vec![],
            milestones: vec![],
        };
        save(&db, b, "org/renamed", &data, 100, true, 0)
            .await
            .unwrap();
        db.close().await;
        let db = open(&path).await.unwrap();
        let rows = projects(&db).await.unwrap();
        assert_eq!(rows[0].id, b);
        assert_eq!(rows[0].alias.as_deref(), Some("Build tools"));
        assert_eq!(rows[0].name, "org/renamed");
        change(&db, b, Change::Down).await.unwrap();
        assert_eq!(projects(&db).await.unwrap()[0].id, a);
        sqlx::query("INSERT INTO read_state VALUES(?,77,'read:v1:test')")
            .bind(b)
            .execute(&db)
            .await
            .unwrap();
        for statement in [
            "INSERT INTO issues VALUES(?,77,'{}','read:v1:test')",
            "INSERT INTO milestones VALUES(?,42,'{}')",
            "INSERT INTO directory_links VALUES(?,'/example','origin')",
        ] {
            sqlx::query(statement).bind(b).execute(&db).await.unwrap();
        }
        change(&db, b, Change::Remove).await.unwrap();
        assert!(sync_target(&db, b).await.unwrap().is_none());
        assert_eq!(projects(&db).await.unwrap().len(), 1);
        assert!(cached(&db, b).await.unwrap().issues.is_empty());
        assert!(cached(&db, b).await.unwrap().milestones.is_empty());
        assert_eq!(
            add(&db, "https://git.test/team", 13, "new/b")
                .await
                .unwrap(),
            b
        );
        let restored = projects(&db).await.unwrap().remove(1);
        assert!(
            restored.alias.is_none()
                && restored.directory.is_none()
                && restored.refreshed.is_none()
        );
        assert!(save(&db, b, "old/name", &data, 101, true, 0).await.is_err());
        save(&db, b, "new/b", &data, 102, true, 1).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM read_state WHERE project=?")
                .bind(b)
                .fetch_one(&db)
                .await
                .unwrap(),
            1
        );
        db.close().await;
    });
}
