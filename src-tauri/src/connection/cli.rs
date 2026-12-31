use super::{github, gitlab, gitlab::Site, valid_token, Access, Provider};
use crate::storage::DB;
use sqlx::SqlitePool;
use std::{
    future::Future,
    path::PathBuf,
    process::{Command, Stdio},
};

const UNAVAILABLE: &str =
    "No CLI login available for this site. Check your CLI installation and login, or enter a token.";
const ROOT_ONLY: &str =
    "GitLab CLI requires an HTTPS hostname without a port or installation path. Use a token for this site.";
const INVALID: &str = "Invalid saved CLI connection. Edit the connection to reconnect.";
const CHANGED: &str = "The CLI account changed. Switch back and retry or edit the connection to confirm a new account.";

fn key(provider: Provider) -> Option<&'static str> {
    match provider {
        Provider::Github => Some("github"),
        Provider::Gitlab => Some("gitlab"),
        Provider::Plane => None,
    }
}

pub async fn remember(
    pool: &SqlitePool,
    provider: Provider,
    binding: Option<(&str, u64)>,
) -> Result<(), &'static str> {
    let Some(key) = key(provider) else {
        return if binding.is_none() {
            Ok(())
        } else {
            Err(INVALID)
        };
    };
    if let Some((host, account)) = binding {
        sqlx::query(
            "INSERT INTO cli_connections(provider,host,account_id) VALUES(?,?,?)
             ON CONFLICT(provider) DO UPDATE SET host=excluded.host, account_id=excluded.account_id",
        )
        .bind(key)
        .bind(host)
        .bind(i64::try_from(account).map_err(|_| INVALID)?)
        .execute(pool)
        .await
        .map_err(|_| DB)?;
    } else {
        sqlx::query("DELETE FROM cli_connections WHERE provider=?")
            .bind(key)
            .execute(pool)
            .await
            .map_err(|_| DB)?;
    }
    Ok(())
}

pub async fn restore(
    pool: &SqlitePool,
    provider: Provider,
) -> Result<Option<Access>, &'static str> {
    restore_with(pool, provider, |site| async move {
        let token = token(site.as_ref()).await?;
        match site {
            None => {
                let id = github::account_id(&token).await?;
                Ok((Access::Github(token), id))
            }
            Some(site) => {
                let id = gitlab::account_id(&site, &token).await?;
                Ok((Access::Gitlab(site, token), id))
            }
        }
    })
    .await
}

async fn restore_with<F: Future<Output = Result<(Access, u64), &'static str>>>(
    pool: &SqlitePool,
    provider: Provider,
    login: impl FnOnce(Option<Site>) -> F,
) -> Result<Option<Access>, &'static str> {
    let Some(key) = key(provider) else {
        return Ok(None);
    };
    let binding = sqlx::query_as::<_, (String, i64)>(
        "SELECT host, account_id FROM cli_connections WHERE provider=?",
    )
    .bind(key)
    .fetch_optional(pool)
    .await
    .map_err(|_| DB)?;
    let Some((host, expected)) = binding else {
        return Ok(None);
    };
    // Never infer a CLI destination from cached projects or use a different CLI account.
    let site = match provider {
        Provider::Github if host == "github.com" => None,
        Provider::Github | Provider::Plane => return Err(INVALID),
        Provider::Gitlab => {
            let site = Site::parse(&host).map_err(|_| INVALID)?;
            if site.as_str() != host || gitlab_host(&site).is_err() {
                return Err(INVALID);
            }
            Some(site)
        }
    };
    let (access, actual) = login(site).await?;
    if access.host() != host || expected <= 0 || actual != expected as u64 {
        return Err(CHANGED);
    }
    Ok(Some(access))
}

fn gitlab_host(site: &Site) -> Result<&str, &'static str> {
    let host = site.as_str().strip_prefix("https://").ok_or(ROOT_ONLY)?;
    if host.starts_with('-')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(ROOT_ONLY);
    }
    Ok(host)
}

fn credential(success: bool, stdout: Vec<u8>) -> Result<String, &'static str> {
    let token = String::from_utf8(stdout).map_err(|_| UNAVAILABLE)?;
    let token = token.trim_end_matches(['\r', '\n']);
    if !success || !valid_token(token) {
        return Err(UNAVAILABLE);
    }
    Ok(token.to_owned())
}

pub async fn token(site: Option<&Site>) -> Result<String, &'static str> {
    let host = site.map(gitlab_host).transpose()?.map(str::to_owned);
    tauri::async_runtime::spawn_blocking(move || {
        let (tool, args) = match host.as_deref() {
            Some(host) => ("glab", ["config", "get", "token", "--host", host]),
            None => (
                "gh",
                ["auth", "token", "--hostname", "github.com", "--no-refresh"],
            ),
        };
        let home = std::env::home_dir().ok_or(UNAVAILABLE)?;
        let executable = [
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            home.join(".local/bin"),
        ]
        .into_iter()
        .map(|dir| dir.join(tool))
        .find(|path| path.is_file())
        .ok_or(UNAVAILABLE)?;
        // Ignore ambient tokens, repository configuration and shell PATH overrides.
        let output = Command::new(executable)
            .args(args)
            .current_dir(&home)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| UNAVAILABLE)?;
        credential(output.status.success(), output.stdout)
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[test]
fn cli_login_is_bound_to_one_canonical_https_host() {
    let site = Site::parse("https://Code.Example.test:443/").unwrap();
    assert_eq!(gitlab_host(&site), Ok("code.example.test"));
    for raw in [
        "https://code.test/group",
        "https://code.test:8443",
        "https://-flag.test",
    ] {
        assert_eq!(gitlab_host(&Site::parse(raw).unwrap()), Err(ROOT_ONLY));
    }
}

#[test]
fn cli_failures_and_diagnostic_output_never_become_credentials_or_errors() {
    assert_eq!(credential(true, b"example\n".to_vec()).unwrap(), "example");
    for (ok, data) in [
        (true, ""),
        (true, "error: private"),
        (true, "one\ntwo"),
        (false, "private"),
    ] {
        assert_eq!(
            credential(ok, data.as_bytes().to_vec()).err(),
            Some(UNAVAILABLE)
        );
    }
}

#[test]
fn restart_restores_only_confirmed_cli_bindings_and_forgets_them_independently() {
    use crate::storage;
    tauri::async_runtime::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite3");
        let pool = storage::open(&path).await.unwrap();
        let host = "https://work.test";
        let gh = Provider::Github;
        let gl = Provider::Gitlab;
        let unexpected = |_| async { panic!("unapproved CLI lookup") };
        assert!(restore_with(&pool, Provider::Plane, unexpected)
            .await
            .unwrap()
            .is_none());
        assert!(remember(&pool, Provider::Plane, Some((host, 1)))
            .await
            .is_err());
        remember(&pool, Provider::Plane, None).await.unwrap();
        storage::add(&pool, host, 17, "team/tools").await.unwrap();
        assert!(restore_with(&pool, gl, unexpected).await.unwrap().is_none());
        remember(&pool, gh, Some(("github.com", 7))).await.unwrap();
        remember(&pool, gl, Some(("https://old.test", 8)))
            .await
            .unwrap();
        remember(&pool, gl, Some((host, 9))).await.unwrap();
        pool.close().await;

        let pool = storage::open(&path).await.unwrap();
        let gitlab = restore_with(&pool, gl, |site| async move {
            let site = site.unwrap();
            assert_eq!(gitlab_host(&site).unwrap(), "work.test");
            Ok((Access::Gitlab(site, "fresh-login".into()), 9))
        })
        .await
        .unwrap();
        assert!(matches!(gitlab, Some(Access::Gitlab(_, token)) if token == "fresh-login"));

        // Both disconnect and manual-token replacement forget this provider's binding.
        remember(&pool, gl, None).await.unwrap();
        assert!(restore_with(&pool, gl, unexpected).await.unwrap().is_none());
        let github = restore_with(&pool, gh, |site| async move {
            assert!(site.is_none());
            Ok((Access::Github("rotated".into()), 7))
        })
        .await
        .unwrap();
        assert!(matches!(github, Some(Access::Github(_))));
        remember(&pool, gh, None).await.unwrap();
        assert!(restore_with(&pool, gh, unexpected).await.unwrap().is_none());
        assert_eq!(storage::projects(&pool).await.unwrap().len(), 1);
    });
}

#[test]
fn invalid_destinations_never_launch_a_cli_and_changed_accounts_require_confirmation() {
    tauri::async_runtime::block_on(async {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        for (provider, host) in [
            (Provider::Github, "another.test"),
            (Provider::Gitlab, "https://work.test/path"),
            (Provider::Gitlab, "https://work.test:8443"),
            (Provider::Gitlab, "https://user@work.test"),
            (Provider::Gitlab, "http://work.test"),
        ] {
            remember(&pool, provider, Some((host, 7))).await.unwrap();
            assert_eq!(
                restore_with(&pool, provider, |_| async { panic!("invalid host") })
                    .await
                    .err(),
                Some(INVALID)
            );
        }
        let provider = Provider::Gitlab;
        remember(&pool, provider, Some(("https://work.test", 7)))
            .await
            .unwrap();
        let mut session = super::Session::new(provider);
        let changed = restore_with(&pool, provider, |site| async move {
            Ok((Access::Gitlab(site.unwrap(), "other".into()), 8))
        });
        assert_eq!(session.load(changed).await.err(), Some(CHANGED));
        assert_eq!(
            session
                .load(async { panic!("unexpected retry") })
                .await
                .err(),
            Some(CHANGED)
        );
        session.retry_failed_read();
        let missing = restore_with(&pool, provider, |_| async { Err(UNAVAILABLE) });
        assert_eq!(session.load(missing).await.err(), Some(UNAVAILABLE));
        session.retry_failed_read();
        let restored = restore_with(&pool, provider, |site| async move {
            Ok((Access::Gitlab(site.unwrap(), "current".into()), 7))
        });
        assert!(session.load(restored).await.unwrap().is_some());
        assert!(session
            .project_access(&pool, "https://other.test")
            .await
            .unwrap()
            .is_none());
    });
}
