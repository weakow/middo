use crate::domain::RemoteId;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub mod activity;
pub mod github;
pub mod gitlab;
pub mod issues;
pub mod milestones;
pub mod moves;
pub mod plane;
pub mod relations;

#[derive(Deserialize, Serialize)]
struct Account {
    id: RemoteId,
    login: String,
}

#[derive(Deserialize, Serialize)]
struct Repository {
    id: RemoteId,
    full_name: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    private: bool,
    archived: bool,
    description: Option<String>,
}

#[derive(Serialize)]
pub struct Discovery {
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    account: Account,
    repositories: Vec<Repository>,
}

impl Discovery {
    pub fn account_id(&self) -> Result<u64, &'static str> {
        Ok(self.account.id.git_id()? as u64)
    }

    fn new(account: Account, mut repositories: Vec<Repository>) -> Self {
        repositories.sort_by_key(|r| r.id);
        repositories.dedup_by_key(|r| r.id);
        repositories.sort_by_cached_key(|r| r.full_name.to_lowercase());
        Self {
            site: None,
            workspace: None,
            host: None,
            account,
            repositories,
        }
    }
}

fn client() -> Result<Client, &'static str> {
    Client::builder()
        .user_agent(concat!(env!("APP_NAME"), "/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "Cannot initialize HTTPS.")
}

fn site_url(raw: &str, allow_local_http: bool) -> Option<Url> {
    let raw = raw.trim();
    let (scheme, rest) = raw.split_once("://")?;
    if raw.len() > 1024
        || rest.starts_with('/')
        || rest.contains(['@', '\\', '?', '#', '%'])
        || rest.chars().any(|c| c.is_whitespace() || c.is_control())
        || rest.split('/').any(|part| matches!(part, "." | ".."))
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let local = allow_local_http
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !scheme.eq_ignore_ascii_case(url.scheme())
        || (url.scheme() != "https" && !local)
        || !url.has_host()
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path().contains('%')
    {
        return None;
    }
    Some(url)
}
