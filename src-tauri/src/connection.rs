use crate::providers::{github, gitlab, plane, Discovery};
use crate::{sync::Workspace, Profile, PROFILE};
use keyring::{Entry, Error};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::future::Future;
use tauri::{AppHandle, State};
use tokio::sync::{OnceCell, RwLock};

mod cli;

const STORAGE: &str =
    "Cannot access the OS credential store. Check permissions or unlock it, then retry.";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Github,
    Gitlab,
    Plane,
}

impl Provider {
    // Existing GitHub projects use the bare domain. GitLab identities always
    // include the HTTPS site. Plane includes a provider prefix and workspace.
    pub fn for_host(host: &str) -> Self {
        if host == "github.com" {
            Self::Github
        } else if host.starts_with("plane:") {
            Self::Plane
        } else {
            Self::Gitlab
        }
    }

    fn entry_name(self) -> &'static str {
        match self {
            Self::Github => "github.com",
            Self::Gitlab => "gitlab.com",
            Self::Plane => "plane.so",
        }
    }

    pub fn lock(self) -> &'static RwLock<Session> {
        static GITHUB: RwLock<Session> = RwLock::const_new(Session::new(Provider::Github));
        static GITLAB: RwLock<Session> = RwLock::const_new(Session::new(Provider::Gitlab));
        static PLANE: RwLock<Session> = RwLock::const_new(Session::new(Provider::Plane));
        match self {
            Self::Plane => &PLANE,
            Self::Github => &GITHUB,
            Self::Gitlab => &GITLAB,
        }
    }

    async fn keyring<T: Send + 'static>(
        self,
        action: impl FnOnce(Entry) -> keyring::Result<T> + Send + 'static,
    ) -> Result<T, &'static str> {
        let service = crate::PROFILE.namespace().ok_or(STORAGE)?;
        tauri::async_runtime::spawn_blocking(move || {
            let entry = Entry::new(service, self.entry_name())?;
            action(entry)
        })
        .await
        .map_err(|_| STORAGE)?
        .map_err(|_| STORAGE)
    }

    fn restore(self, saved: String) -> Result<Access, &'static str> {
        match self {
            Self::Github => Ok(Access::Github(saved)),
            Self::Plane => {
                let credential: PlaneCredential =
                    serde_json::from_str(&saved).map_err(|_| STORAGE)?;
                if !valid_token(&credential.token) {
                    return Err(STORAGE);
                }
                let site = plane::Site::parse(&credential.site, &credential.workspace)
                    .map_err(|_| STORAGE)?;
                Ok(Access::Plane(site, credential.token))
            }
            Self::Gitlab => {
                let (site, token) = GitlabCredential::restore(saved)?;
                Ok(Access::Gitlab(site, token))
            }
        }
    }
}

pub struct Session {
    provider: Provider,
    // Cache the entire result: a denied read must also stop queued syncs from prompting.
    saved: OnceCell<Result<Option<Access>, &'static str>>,
}

impl Session {
    const fn new(provider: Provider) -> Self {
        Self {
            provider,
            saved: OnceCell::const_new(),
        }
    }

    async fn load(
        &self,
        read: impl Future<Output = Result<Option<Access>, &'static str>>,
    ) -> Result<Option<&Access>, &'static str> {
        self.saved
            .get_or_init(|| read)
            .await
            .as_ref()
            .map(Option::as_ref)
            .map_err(|e| *e)
    }

    async fn access(&self, pool: Option<&SqlitePool>) -> Result<Option<&Access>, &'static str> {
        self.load(async {
            if PROFILE.uses_keyring() {
                self.provider
                    .keyring(|e| optional(e.get_password()))
                    .await?
                    .map(|saved| self.provider.restore(saved))
                    .transpose()
            } else if *PROFILE == Profile::Local {
                cli::restore(pool.ok_or(crate::storage::DB)?, self.provider).await
            } else {
                Ok(None)
            }
        })
        .await
    }

    pub async fn project_access(
        &self,
        pool: &SqlitePool,
        host: &str,
    ) -> Result<Option<&Access>, &'static str> {
        Ok(self
            .access(Some(pool))
            .await?
            .filter(|access| access.host() == host))
    }

    fn retry_failed_read(&mut self) {
        if matches!(self.saved.get(), Some(Err(_))) {
            self.saved.take();
        }
    }

    fn replace(&mut self, access: Option<Access>) {
        self.saved = OnceCell::new_with(Some(Ok(access)));
    }
}

pub enum Access {
    Github(String),
    Gitlab(gitlab::Site, String),
    Plane(plane::Site, String),
}

impl Access {
    fn host(&self) -> &str {
        match self {
            Self::Github(_) => "github.com",
            Self::Gitlab(site, _) => site.as_str(),
            Self::Plane(site, _) => &site.host,
        }
    }
}

// Keep the site and secret in one keyring write so a saved PAT can never be
// paired with a newly edited URL, even if the app quits during replacement.
#[derive(Serialize, Deserialize)]
struct PlaneCredential {
    site: String,
    workspace: String,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct GitlabCredential {
    site: String,
    token: String,
}

impl GitlabCredential {
    fn restore(value: String) -> Result<(gitlab::Site, String), &'static str> {
        // Earlier versions stored a bare GitLab.com token in this slot.
        let credential = if value.starts_with('{') {
            serde_json::from_str::<Self>(&value).map_err(|_| STORAGE)?
        } else {
            Self {
                site: "https://gitlab.com".into(),
                token: value,
            }
        };
        if !valid_token(&credential.token) {
            return Err(STORAGE);
        }
        Ok((gitlab::Site::parse(&credential.site)?, credential.token))
    }
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 1024 && token.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum DiscoveryError {
    Message(&'static str),
    Credentials {
        credentials: &'static str,
    },
    Site {
        site: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        workspace: Option<String>,
        message: &'static str,
    },
}

fn optional<T>(result: keyring::Result<T>) -> keyring::Result<Option<T>> {
    match result {
        Err(Error::NoEntry) => Ok(None),
        other => other.map(Some),
    }
}

async fn local_pool<'a>(
    app: &AppHandle,
    state: &'a Workspace,
) -> Result<Option<&'a SqlitePool>, DiscoveryError> {
    if *PROFILE == Profile::Local {
        return state
            .pool(app)
            .await
            .map(Some)
            .map_err(DiscoveryError::Message);
    }
    Ok(None)
}

#[tauri::command]
pub async fn retry_credentials(
    app: AppHandle,
    state: State<'_, Workspace>,
    provider: Provider,
) -> Result<Option<String>, DiscoveryError> {
    let pool = local_pool(&app, &state).await?;
    let mut session = provider.lock().write().await;
    session.retry_failed_read();
    session
        .access(pool)
        .await
        .map(|access| access.map(|a| a.host().to_owned()))
        .map_err(|credentials| DiscoveryError::Credentials { credentials })
}

#[tauri::command]
pub async fn provider_discover(
    app: AppHandle,
    state: State<'_, Workspace>,
    provider: Provider,
) -> Result<Option<Discovery>, DiscoveryError> {
    let pool = local_pool(&app, &state).await?;
    let session = provider.lock().read().await;
    let Some(access) = session
        .access(pool)
        .await
        .map_err(|credentials| DiscoveryError::Credentials { credentials })?
    else {
        return Ok(None);
    };
    let result = match access {
        Access::Github(token) => github::discover(token)
            .await
            .map_err(DiscoveryError::Message)?,
        Access::Plane(site, token) => {
            plane::discover(site, token)
                .await
                .map_err(|message| DiscoveryError::Site {
                    site: site.url.clone(),
                    workspace: Some(site.workspace.clone()),
                    message,
                })?
        }
        Access::Gitlab(site, token) => {
            gitlab::discover(site, token)
                .await
                .map_err(|message| DiscoveryError::Site {
                    workspace: None,
                    site: site.as_str().to_owned(),
                    message,
                })?
        }
    };
    Ok(Some(result))
}

#[tauri::command]
pub async fn provider_connect(
    app: AppHandle,
    state: State<'_, Workspace>,
    provider: Provider,
    token: String,
    site: Option<String>,
    workspace: Option<String>,
) -> Result<Discovery, &'static str> {
    connect(&app, &state, provider, Some(token), site, workspace).await
}

#[tauri::command]
pub async fn provider_connect_cli(
    app: AppHandle,
    state: State<'_, Workspace>,
    provider: Provider,
    site: Option<String>,
) -> Result<Discovery, &'static str> {
    if *PROFILE != Profile::Local {
        return Err("CLI connections require Middo Local.");
    }
    connect(&app, &state, provider, None, site, None).await
}

async fn connect(
    app: &AppHandle,
    state: &Workspace,
    provider: Provider,
    token: Option<String>,
    site: Option<String>,
    workspace: Option<String>,
) -> Result<Discovery, &'static str> {
    let mut session = provider.lock().write().await;
    let from_cli = token.is_none();
    let gitlab_site = if matches!(provider, Provider::Gitlab) {
        Some(gitlab::Site::parse(site.as_deref().unwrap_or_default())?)
    } else {
        None
    };
    let token = match (token, provider) {
        (Some(token), _) => token,
        (None, Provider::Plane) => return Err("Plane requires an API key."),
        (None, _) => cli::token(gitlab_site.as_ref()).await?,
    };
    let token = token.trim();
    if !valid_token(token) {
        return Err("Enter a personal access token without spaces or line breaks.");
    }
    let (result, access) = match provider {
        Provider::Github => (
            github::discover(token).await?,
            Access::Github(token.to_owned()),
        ),
        Provider::Plane => {
            let site = plane::Site::parse(
                site.as_deref().unwrap_or_default(),
                workspace.as_deref().unwrap_or_default(),
            )?;
            let (site, result) = plane::connect(site, token).await?;
            (result, Access::Plane(site, token.to_owned()))
        }
        Provider::Gitlab => {
            let site = gitlab_site.ok_or("Enter the GitLab site URL.")?;
            let result = gitlab::discover(&site, token).await?;
            (result, Access::Gitlab(site, token.to_owned()))
        }
    };
    if *PROFILE == Profile::Local {
        // Only a successful CLI connection authorizes restoration on a future launch.
        let binding = if from_cli {
            Some((access.host(), result.account_id()?))
        } else {
            None
        };
        cli::remember(state.pool(app).await?, provider, binding).await?;
    } else if PROFILE.uses_keyring() {
        let credential = match &access {
            Access::Github(token) => token.clone(),
            Access::Plane(site, token) => serde_json::to_string(&PlaneCredential {
                site: site.url.clone(),
                workspace: site.workspace.clone(),
                token: token.clone(),
            })
            .map_err(|_| STORAGE)?,
            Access::Gitlab(site, token) => serde_json::to_string(&GitlabCredential {
                site: site.as_str().to_owned(),
                token: token.clone(),
            })
            .map_err(|_| STORAGE)?,
        };
        provider
            .keyring(move |e| e.set_password(&credential))
            .await?;
    }
    session.replace(Some(access));
    Ok(result)
}

#[tauri::command]
pub async fn provider_disconnect(
    app: AppHandle,
    state: State<'_, Workspace>,
    provider: Provider,
) -> Result<(), &'static str> {
    let mut session = provider.lock().write().await;
    if *PROFILE == Profile::Local {
        cli::remember(state.pool(&app).await?, provider, None).await?;
    } else if PROFILE.uses_keyring() {
        provider
            .keyring(|e| optional(e.delete_credential()))
            .await?;
    }
    session.replace(None);
    Ok(())
}

#[test]
fn separates_provider_credentials_and_operations() {
    let github: Provider = serde_json::from_str("\"github\"").unwrap();
    let gitlab: Provider = serde_json::from_str("\"gitlab\"").unwrap();
    assert_eq!(github.entry_name(), "github.com");
    assert_eq!(gitlab.entry_name(), "gitlab.com");
    assert!(serde_json::from_str::<Provider>("\"other\"").is_err());
    let _guard = gitlab.lock().try_write().unwrap();
    assert!(github.lock().try_read().is_ok());
    assert!(gitlab.lock().try_read().is_err());
}

#[test]
fn saved_tokens_are_bound_to_their_original_site() {
    let (site, token) = GitlabCredential::restore("legacy-example".into()).unwrap();
    assert_eq!(site.as_str(), "https://gitlab.com");
    assert_eq!(token, "legacy-example");
    let saved = serde_json::to_string(&GitlabCredential {
        site: "https://work.test:8443/scm".into(),
        token: "example".into(),
    })
    .unwrap();
    tauri::async_runtime::block_on(async {
        let pool = SqlitePool::connect_lazy("sqlite::memory:").unwrap();
        let mut session = Session::new(Provider::Gitlab);
        session
            .load(async { Provider::Gitlab.restore(saved).map(Some) })
            .await
            .unwrap();
        for host in [
            "https://work.test:8443",
            "https://work.test/scm",
            "https://another.test",
        ] {
            assert!(session.project_access(&pool, host).await.unwrap().is_none());
        }
        let host = "https://work.test:8443/scm";
        assert!(matches!(
            session.project_access(&pool, host).await,
            Ok(Some(Access::Gitlab(_, token))) if token == "example"
        ));
        session.replace(Some(
            Provider::Gitlab.restore("replacement".into()).unwrap(),
        ));
        assert!(session.project_access(&pool, host).await.unwrap().is_none());
        assert!(matches!(
            session.project_access(&pool, "https://gitlab.com").await,
            Ok(Some(Access::Gitlab(_, token))) if token == "replacement"
        ));
        session.replace(None);
        assert!(session
            .load(async { panic!("read after disconnect") })
            .await
            .unwrap()
            .is_none());
    });
    assert!(
        GitlabCredential::restore(r#"{"site":"http://bad.test","token":"example"}"#.into())
            .is_err()
    );
    assert!(GitlabCredential::restore(r#"{"token":"example"}"#.into()).is_err());
}

#[test]
fn concurrent_requests_share_one_read_even_if_access_is_denied() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    tauri::async_runtime::block_on(async {
        for denied in [false, true] {
            let session = Arc::new(Session::new(Provider::Github));
            let reads = Arc::new(AtomicUsize::new(0));
            let mut requests = Vec::new();
            for _ in 0..8 {
                let session = session.clone();
                let reads = reads.clone();
                requests.push(tokio::spawn(async move {
                    let result = session
                        .load(async {
                            reads.fetch_add(1, Ordering::Relaxed);
                            tokio::task::yield_now().await;
                            if denied {
                                Err(STORAGE)
                            } else {
                                Ok(Some(Access::Github("example".into())))
                            }
                        })
                        .await;
                    if denied {
                        assert!(matches!(result, Err(STORAGE)));
                    } else {
                        assert!(matches!(result, Ok(Some(Access::Github(_)))));
                    }
                }));
            }
            for request in requests {
                request.await.unwrap();
            }
            assert_eq!(reads.load(Ordering::Relaxed), 1);
        }
    });
}

#[test]
fn only_an_explicit_retry_can_repeat_a_failed_read() {
    tauri::async_runtime::block_on(async {
        let mut session = Session::new(Provider::Gitlab);
        for _ in 0..2 {
            assert!(matches!(
                session.load(async { Err(STORAGE) }).await,
                Err(STORAGE)
            ));
            assert!(matches!(
                session.load(async { panic!("automatic retry") }).await,
                Err(STORAGE)
            ));
            session.retry_failed_read();
        }
        session
            .load(async { Provider::Gitlab.restore("example".into()).map(Some) })
            .await
            .unwrap();
        session.retry_failed_read();
        assert!(matches!(
            session.load(async { panic!("already authorized") }).await,
            Ok(Some(Access::Gitlab(..)))
        ));
    });
}

#[test]
fn missing_credential_is_distinct_from_unavailable_storage() {
    assert!(optional::<String>(Err(Error::NoEntry)).unwrap().is_none());
    assert!(optional::<String>(Err(Error::BadEncoding(vec![]))).is_err());
}

#[test]
#[ignore = "requires an unlocked OS keyring"]
fn native_round_trip() {
    let service = format!(
        "app.middo.desktop.tests.{}.{}",
        std::process::id(),
        time::OffsetDateTime::now_utc().unix_timestamp_nanos()
    );
    let github = || Entry::new(&service, Provider::Github.entry_name()).unwrap();
    let gitlab = || Entry::new(&service, Provider::Gitlab.entry_name()).unwrap();
    assert!(matches!(github().get_password(), Err(Error::NoEntry)));
    assert!(matches!(gitlab().get_password(), Err(Error::NoEntry)));
    github().set_password("github smoke check").unwrap();
    gitlab().set_password("legacy-example").unwrap();
    let saved = serde_json::to_string(&GitlabCredential {
        site: "https://git.company.test:8443/gitlab".into(),
        token: "replacement-example".into(),
    })
    .unwrap();
    gitlab().set_password(&saved).unwrap();
    let replaced = gitlab().get_password();
    gitlab().delete_credential().unwrap();
    let retained = github().get_password();
    github().delete_credential().unwrap();
    let (site, token) = GitlabCredential::restore(replaced.unwrap()).unwrap();
    assert_eq!(site.as_str(), "https://git.company.test:8443/gitlab");
    assert_eq!(token, "replacement-example");
    assert_eq!(retained.unwrap(), "github smoke check");
    assert!(matches!(gitlab().get_password(), Err(Error::NoEntry)));
    assert!(matches!(github().get_password(), Err(Error::NoEntry)));
}

#[test]
fn plane_keys_do_not_cross_workspaces_sites_or_providers() {
    let provider: Provider = serde_json::from_str("\"plane\"").unwrap();
    assert_eq!(provider.entry_name(), "plane.so");
    assert!(matches!(
        Provider::for_host("plane:https://work.test/maps"),
        Provider::Plane
    ));
    assert!(matches!(
        Provider::for_host("https://work.test/maps"),
        Provider::Gitlab
    ));
    assert!(provider.restore("unbound-example".into()).is_err());
    assert!(provider
        .restore(r#"{"site":"https://work.test","token":"example","workspace":"../other"}"#.into())
        .is_err());
    tauri::async_runtime::block_on(async {
        let session = Session::new(provider);
        let saved = serde_json::to_string(&PlaneCredential {
            site: "https://work.test:8443/tools/".into(),
            workspace: "maps".into(),
            token: "example".into(),
        })
        .unwrap();
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        session
            .load(async { provider.restore(saved).map(Some) })
            .await
            .unwrap();
        let host = "plane:https://work.test:8443/tools/maps";
        assert!(
            matches!(session.project_access(&pool, host).await, Ok(Some(Access::Plane(_, key))) if key == "example")
        );
        for other in [
            "plane:https://work.test:8443/tools/team",
            "plane:https://work.test/tools/maps",
            "https://work.test:8443/tools/maps",
            "plane:https://app.plane.so/maps",
        ] {
            assert!(session
                .project_access(&pool, other)
                .await
                .unwrap()
                .is_none());
        }
    });
}
