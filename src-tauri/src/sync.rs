use crate::{
    connection::{Access, Provider},
    domain::{CachedProject, Entry, Issue, Milestone, RemoteId, Snapshot},
    providers::{
        activity, github, gitlab,
        issues::{Details, Repository},
        milestones, moves, plane,
    },
    storage::{self, Project, DB},
};
use sqlx::SqlitePool;
use std::collections::HashMap;
use tauri::{Manager, State};
use tokio::sync::{Mutex, OnceCell, OwnedMutexGuard, Semaphore};

#[derive(Default)]
pub struct Workspace {
    db: OnceCell<SqlitePool>,
    locks: Mutex<HashMap<i64, std::sync::Arc<Mutex<()>>>>,
}
pub(crate) static NETWORK: Semaphore = Semaphore::const_new(2);

impl Access {
    async fn repository(&self, remote: RemoteId) -> Result<String, &'static str> {
        match (self, remote) {
            (Self::Github(token), RemoteId::Number(n)) if n > 0 => {
                github::repository(token, n).await
            }
            (Self::Gitlab(site, token), RemoteId::Number(n)) if n > 0 => {
                gitlab::repository(site, token, n).await
            }
            (Self::Plane(site, token), RemoteId::Uuid(id)) if !id.is_nil() => {
                plane::repository(site, token, id).await
            }
            _ => Err("Invalid project. Refresh the project list."),
        }
    }

    async fn snapshot(
        &self,
        remote: i64,
        name: &str,
        cursor: Option<i64>,
    ) -> Result<Snapshot, &'static str> {
        match self {
            Self::Plane(..) => Err(plane::READ_ONLY),
            Self::Github(token) => github::changes(token, name, cursor).await,
            Self::Gitlab(site, token) => gitlab::changes(site, token, remote, cursor).await,
        }
    }
}

impl Workspace {
    pub async fn lock_project(&self, id: i64) -> Result<OwnedMutexGuard<()>, &'static str> {
        self.locks
            .lock()
            .await
            .entry(id)
            .or_default()
            .clone()
            .try_lock_owned()
            .map_err(|_| "Project is busy. Wait for the current operation to finish.")
    }

    pub async fn pool(&self, app: &tauri::AppHandle) -> Result<&SqlitePool, &'static str> {
        self.db
            .get_or_try_init(|| async {
                let dir = app.path().app_data_dir().map_err(|_| DB)?;
                std::fs::create_dir_all(&dir).map_err(|_| DB)?;
                storage::open(&dir.join("middo.sqlite3")).await
            })
            .await
    }
}

#[tauri::command]
pub async fn list_projects(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
) -> Result<Vec<Project>, &'static str> {
    storage::projects(state.pool(&app).await?)
        .await
        .map_err(|_| DB)
}

#[tauri::command]
pub async fn add_project(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    host: String,
    remote: RemoteId,
) -> Result<i64, &'static str> {
    let _permit = NETWORK
        .acquire()
        .await
        .map_err(|_| "Refresh unavailable.")?;
    let pool = state.pool(&app).await?;
    let session = Provider::for_host(&host).lock().read().await;
    let access = session
        .project_access(pool, &host)
        .await?
        .ok_or("Connection changed. Reconnect to the original site and retry.")?;
    let name = access.repository(remote).await?;
    storage::add(pool, &host, remote, &name)
        .await
        .map_err(|_| DB)
}

#[tauri::command]
pub async fn order_issues(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    milestone: Option<RemoteId>,
    closed: bool,
    ids: Vec<RemoteId>,
) -> Result<(), &'static str> {
    storage::order_issues(state.pool(&app).await?, project, milestone, closed, &ids).await
}

#[tauri::command]
pub async fn cached_project(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    id: i64,
) -> Result<CachedProject, &'static str> {
    storage::cached(state.pool(&app).await?, id)
        .await
        .map_err(|_| DB)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncResult {
    Synced,
    Disconnected,
    CredentialsUnavailable,
}

#[tauri::command]
pub async fn sync_project(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    id: i64,
    manual: bool,
) -> Result<SyncResult, &'static str> {
    let _guard = state.lock_project(id).await?;
    let _permit = NETWORK
        .acquire()
        .await
        .map_err(|_| "Refresh unavailable.")?;
    let pool = state.pool(&app).await?;
    let p = storage::sync_target(pool, id)
        .await
        .map_err(|_| DB)?
        .ok_or("Project not found.")?;
    let session = Provider::for_host(&p.host).lock().read().await;
    let access = match session.project_access(pool, &p.host).await {
        Ok(Some(access)) => access,
        Ok(None) => return Ok(SyncResult::Disconnected),
        Err(_) => return Ok(SyncResult::CredentialsUnavailable),
    };
    let started = time::OffsetDateTime::now_utc().unix_timestamp();
    let full = matches!(access, Access::Plane(..))
        || manual
        || p.cursor.is_none()
        || p.full_at
            .is_none_or(|t| started - t >= 86400 || t > started);
    let cursor = if full { None } else { p.cursor };
    let (name, data) = match (access, p.remote_id) {
        (Access::Plane(site, token), RemoteId::Uuid(remote)) => {
            plane::changes(site, token, remote).await?
        }
        (_, RemoteId::Number(remote)) => {
            let name = access.repository(p.remote_id).await?;
            let data = access.snapshot(remote, &name, cursor).await?;
            (name, data)
        }
        _ => return Err("Invalid project. Refresh the project list."),
    };
    storage::save(pool, id, &name, &data, started, full, p.generation)
        .await
        .map_err(|_| DB)?;
    Ok(SyncResult::Synced)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    Milestone(i64),
    Unassigned,
}

#[derive(serde::Deserialize)]
pub struct Move {
    project: i64,
    issue: i64,
    revision: String,
    destination: Destination,
}

impl Move {
    fn validate<'a>(
        &self,
        cache: &'a CachedProject,
    ) -> Result<(&'a Issue, Option<i64>), &'static str> {
        let row = cache
            .issues
            .iter()
            .find(|row| row.issue.id == self.issue.into() && row.revision == self.revision)
            .ok_or("The issue changed. Refresh before moving it.")?;
        let target = match self.destination {
            Destination::Milestone(id)
                if id > 0 && cache.milestones.iter().any(|m| m.id == id.into()) =>
            {
                Some(id)
            }
            Destination::Milestone(_) => {
                return Err("Milestone not found in this project. Refresh and try again.")
            }
            Destination::Unassigned => None,
        };
        if target.map(RemoteId::from) == row.issue.milestone_id {
            return Err("The issue is already in this milestone.");
        }
        Ok((&row.issue, target))
    }
}

#[tauri::command]
pub async fn move_issue(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    action: Move,
) -> Result<(), &'static str> {
    let id = action.project;
    let _guard = state.lock_project(id).await?;
    let _permit = NETWORK.acquire().await.map_err(|_| "Move unavailable.")?;
    let pool = state.pool(&app).await?;
    let p = storage::sync_target(pool, id)
        .await
        .map_err(|_| DB)?
        .ok_or("Project not found.")?;
    let session = Provider::for_host(&p.host).lock().read().await;
    let access = session
        .project_access(pool, &p.host)
        .await?
        .ok_or("Reconnect this project before moving issues.")?;
    let remote = p.remote_id.git_id()?;
    let cache = storage::cached(pool, id).await.map_err(|_| DB)?;
    let (issue, target) = action.validate(&cache)?;
    let name = access.repository(p.remote_id).await?;
    moves::assign(access, remote, &name, issue, target).await?;

    // The remote change has committed. Never replay it on refresh failure.
    const REFRESH: &str = "Move accepted remotely. Refresh to load the latest project data.";
    let started = time::OffsetDateTime::now_utc().unix_timestamp();
    let data = access
        .snapshot(remote, &name, None)
        .await
        .map_err(|_| REFRESH)?;
    if !data
        .issues
        .iter()
        .any(|i| i.id == issue.id && i.milestone_id == target.map(RemoteId::from))
        || target.is_some_and(|id| !data.milestones.iter().any(|m| m.id == id.into()))
    {
        return Err(REFRESH);
    }
    storage::save(pool, id, &name, &data, started, true, p.generation)
        .await
        .map_err(|_| REFRESH)
}

struct Operation<'a> {
    repo: Repository<'a>,
    pool: &'a SqlitePool,
    project: i64,
    generation: i64,
    cache: CachedProject,
}

impl Operation<'_> {
    async fn reconcile(&self, message: &'static str) -> Result<Snapshot, &'static str> {
        let started = time::OffsetDateTime::now_utc().unix_timestamp();
        let data = self
            .repo
            .access
            .snapshot(self.repo.remote, self.repo.name, None)
            .await
            .map_err(|_| message)?;
        storage::save(
            self.pool,
            self.project,
            self.repo.name,
            &data,
            started,
            true,
            self.generation,
        )
        .await
        .map_err(|_| message)?;
        Ok(data)
    }

    fn displayed(&self, issue: i64, revision: &str) -> Result<&Issue, &'static str> {
        self.cache
            .issues
            .iter()
            .find(|i| i.issue.id == issue.into() && i.revision == revision)
            .map(|i| &i.issue)
            .ok_or("The issue changed. Refresh before continuing.")
    }
}

async fn with_repository<T>(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    run: impl AsyncFnOnce(Operation<'_>) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let _guard = state.lock_project(project).await?;
    let _permit = NETWORK
        .acquire()
        .await
        .map_err(|_| "Network unavailable.")?;
    let pool = state.pool(&app).await?;
    let p = storage::sync_target(pool, project)
        .await
        .map_err(|_| DB)?
        .ok_or("Project not found.")?;
    let session = Provider::for_host(&p.host).lock().read().await;
    let access = session
        .project_access(pool, &p.host)
        .await?
        .ok_or("Reconnect this project before continuing.")?;
    let remote = p.remote_id.git_id()?;
    let cache = storage::cached(pool, project).await.map_err(|_| DB)?;
    let name = access.repository(p.remote_id).await?;
    let repo = Repository::new(access, remote, &name)?;
    run(Operation {
        repo,
        pool,
        project,
        generation: p.generation,
        cache,
    })
    .await
}

#[tauri::command]
pub async fn edit_issue(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    issue: i64,
    revision: String,
    details: Details,
) -> Result<(), &'static str> {
    with_repository(app, state, project, async move |op| {
        op.repo
            .edit(op.displayed(issue, &revision)?, &details)
            .await?;
        let data = op
            .reconcile("The provider accepted the request. Refresh and check the latest data.")
            .await?;
        if !data
            .issues
            .iter()
            .any(|i| i.id == issue.into() && details.matches(i))
        {
            return Err("Some fields were not applied. Refresh and check write permissions.");
        }
        Ok(())
    })
    .await
}

#[derive(serde::Serialize)]
pub struct Created {
    id: i64,
    number: i64,
    milestone_id: Option<RemoteId>,
    partial: bool,
}

#[tauri::command]
pub async fn create_issue(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    milestone: Option<i64>,
    details: Details,
) -> Result<Created, &'static str> {
    with_repository(app, state, project, async move |op| {
        if milestone
            .is_some_and(|id| id <= 0 || !op.cache.milestones.iter().any(|m| m.id == id.into()))
        {
            return Err("Milestone unavailable. Refresh this project.");
        }
        let (id, number) = op.repo.create(&details, milestone).await?;
        const CHECK: &str =
            "Change accepted. Refresh and check for the new issue before creating another.";
        let data = op.reconcile(CHECK).await?;
        let issue = data
            .issues
            .iter()
            .find(|i| i.id == id.into() && i.number == number)
            .ok_or(CHECK)?;
        Ok(Created {
            id,
            number,
            milestone_id: issue.milestone_id,
            partial: issue.milestone_id != milestone.map(RemoteId::from) || !details.matches(issue),
        })
    })
    .await
}

#[tauri::command]
pub async fn save_milestone(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    displayed: Option<Milestone>,
    draft: milestones::Draft,
) -> Result<i64, &'static str> {
    with_repository(app, state, project, async move |op| {
        let old = displayed
            .as_ref()
            .map(|m| milestones::current(&op.cache.milestones, m))
            .transpose()?;
        let id = op.repo.save_milestone(old, &draft).await?;
        const CHECK: &str = "Change accepted. Refresh and check the milestone before trying again.";
        let data = op.reconcile(CHECK).await?;
        if !data
            .milestones
            .iter()
            .any(|m| m.id == id.into() && draft.matches(m))
        {
            return Err(CHECK);
        }
        Ok(id)
    })
    .await
}

#[tauri::command]
pub async fn cached_activity(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    issue: i64,
) -> Result<Option<Vec<Entry>>, &'static str> {
    storage::activity(state.pool(&app).await?, project, issue)
        .await
        .map_err(|_| DB)
}

#[derive(serde::Deserialize)]
pub struct Displayed {
    project: i64,
    issue: i64,
    revision: String,
}

async fn update_activity(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    target: Displayed,
    body: Option<String>,
) -> Result<Vec<Entry>, &'static str> {
    with_repository(app, state, target.project, async move |op| {
        let issue = op.displayed(target.issue, &target.revision)?;
        let entries = op.repo.activity(issue, body.as_deref()).await?;
        storage::save_activity(op.pool, op.project, target.issue, &entries)
            .await
            .map_err(|_| if body.is_some() { activity::CHECK } else { DB })?;
        Ok(entries)
    })
    .await
}

#[tauri::command]
pub async fn refresh_activity(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    target: Displayed,
) -> Result<Vec<Entry>, &'static str> {
    update_activity(app, state, target, None).await
}

#[tauri::command]
pub async fn post_comment(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    target: Displayed,
    body: String,
) -> Result<Vec<Entry>, &'static str> {
    update_activity(app, state, target, Some(body)).await
}

#[tauri::command]
pub async fn set_issue_read(
    app: tauri::AppHandle,
    state: State<'_, Workspace>,
    project: i64,
    issue: RemoteId,
    revision: String,
    read: bool,
) -> Result<(), &'static str> {
    if storage::set_read(state.pool(&app).await?, project, issue, &revision, read)
        .await
        .map_err(|_| DB)?
    {
        Ok(())
    } else {
        Err("The issue changed during refresh. Check the latest version and try again.")
    }
}

#[test]
fn moves_require_the_displayed_revision_and_a_different_project_milestone() {
    use serde_json::json;
    let issue: Issue = serde_json::from_value(json!({"id":910,"number":7,"title":"Issue","body":"","author":"a",
        "closed":false,"milestone_id":42,"labels":[],"assignees":[],"created":"a","updated":"b","url":"url"})).unwrap();
    let cache = CachedProject {
        issues: vec![crate::domain::CachedIssue {
            workflow: issue.workflow(),
            issue,
            revision: "displayed".into(),
            review_revision:None,
            reviewed:false,
            position: None,
            unread:false,
        }],
        milestones: vec![42,43].into_iter().map(|id| serde_json::from_value(json!({"id":id,"name":"Release","closed":true,"open_issues":0,"closed_issues":0})).unwrap()).collect(),
    };
    let action = |revision: &str, destination| {
        serde_json::from_value::<Move>(
            json!({"project":1,"issue":910,"revision":revision,"destination":destination}),
        )
        .unwrap()
    };
    for id in [42, 44, 0] {
        assert!(action("displayed", json!({"milestone":id}))
            .validate(&cache)
            .is_err());
    }
    assert!(action("old", json!("unassigned")).validate(&cache).is_err());
    assert_eq!(
        action("displayed", json!("unassigned"))
            .validate(&cache)
            .unwrap()
            .1,
        None
    );
    assert_eq!(
        action("displayed", json!({"milestone":43}))
            .validate(&cache)
            .unwrap()
            .1,
        Some(43)
    );
    tauri::async_runtime::block_on(async {
        let workspace = Workspace::default();
        let _guard = workspace.lock_project(1).await.unwrap();
        assert!(workspace.lock_project(1).await.is_err());
        assert!(workspace.lock_project(2).await.is_ok());
    });
}
