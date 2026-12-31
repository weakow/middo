#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod connection;
mod domain;
mod platform;
mod projects;
mod providers;
mod relations;
mod review;
mod storage;
mod sync;

const APP_NAME: &str = env!("APP_NAME");

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum Profile {
    Sample,
    Local,
    LiveDev,
    Release,
}

impl Profile {
    fn select(dev_server: bool, debug: bool, live: bool, local: bool) -> Self {
        match (dev_server, debug, live) {
            (false, true, _) if local => Self::Local,
            (true, _, true) => Self::LiveDev,
            (true, _, _) | (_, true, _) => Self::Sample,
            _ => Self::Release,
        }
    }

    fn namespace(self) -> Option<&'static str> {
        match self {
            Self::Sample => None,
            Self::Local => Some("app.middo.desktop.local"),
            Self::LiveDev => Some("app.middo.desktop.dev"),
            Self::Release => Some("app.middo.desktop"),
        }
    }

    fn uses_keyring(self) -> bool {
        matches!(self, Self::LiveDev | Self::Release)
    }
}

// `tauri dev --release` still serves development content. Only a packaged
// release can use the original workspace. No webview command can change modes.
static PROFILE: std::sync::LazyLock<Profile> = std::sync::LazyLock::new(|| {
    Profile::select(
        tauri::is_dev(),
        cfg!(debug_assertions),
        std::env::args_os().any(|arg| arg == "--live-dev"),
        cfg!(all(target_os = "macos", feature = "local-workspace")),
    )
});

#[derive(serde::Serialize)]
struct AppInfo {
    version: &'static str,
    platform: &'static str,
    profile: Profile,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        profile: *PROFILE,
    }
}

#[cfg(target_os = "macos")]
fn macos_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Menu, SubmenuBuilder};

    // The default macOS labels can use the executable name in unbundled builds.
    let menu = Menu::default(app)?;
    let name = &app.package_info().name;
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };
    let app_menu = SubmenuBuilder::new(app, name)
        .about_with_text(format!("About {name}"), Some(about))
        .separator()
        .services()
        .separator()
        .hide_with_text(format!("Hide {name}"))
        .hide_others()
        .separator()
        .quit_with_text(format!("Quit {name}"))
        .build()?;
    menu.remove_at(0)?;
    menu.prepend(&app_menu)?;
    Ok(menu)
}

fn main() {
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows[0].title = context
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| APP_NAME.into());
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(macos_menu);
    let builder = if let Some(namespace) = PROFILE.namespace() {
        // Tauri uses this identifier for app_data_dir(), including SQLite.
        context.config_mut().identifier = namespace.into();
        builder
            .manage(sync::Workspace::default())
            .manage(platform::Picker::default())
            .invoke_handler(tauri::generate_handler![
                app_info,
                sync::list_projects,
                projects::change_project,
                platform::choose_directory,
                platform::link_directory,
                platform::open_directory,
                sync::add_project,
                sync::cached_project,
                sync::order_issues,
                sync::set_issue_read,
                review::inbox,
                review::mark_reviewed,
                sync::move_issue,
                sync::edit_issue,
                sync::create_issue,
                sync::save_milestone,
                sync::cached_activity,
                sync::refresh_activity,
                relations::issue_relations,
                sync::post_comment,
                sync::sync_project,
                connection::retry_credentials,
                connection::provider_connect,
                connection::provider_connect_cli,
                connection::provider_discover,
                connection::provider_disconnect
            ])
    } else {
        context.config_mut().identifier = "app.middo.desktop.sample".into();
        builder.invoke_handler(tauri::generate_handler![app_info])
    };
    builder
        .run(context)
        .expect(concat!(env!("APP_NAME"), " failed to start"));
}

#[test]
fn reports_build_metadata() {
    assert_eq!(app_info().version, env!("CARGO_PKG_VERSION"));
    assert!(!app_info().platform.is_empty());
}

#[test]
fn only_packaged_debug_builds_can_opt_into_a_session_only_workspace() {
    let local = Profile::select(false, true, false, true);
    assert_eq!(local.namespace(), Some("app.middo.desktop.local"));
    assert_eq!(serde_json::json!(local), "local");
    assert!(!local.uses_keyring());
    assert_eq!(Profile::select(true, true, false, true), Profile::Sample);
    assert_eq!(Profile::select(false, false, false, true), Profile::Release);
    assert!(Profile::Release.uses_keyring());
    assert!(Profile::LiveDev.uses_keyring());
}

#[test]
fn only_an_explicit_live_dev_launch_gets_an_isolated_workspace() {
    for debug in [true, false] {
        assert_eq!(Profile::select(true, debug, false, false).namespace(), None);
        let live = Profile::select(true, debug, true, false);
        assert_eq!(live.namespace(), Some("app.middo.desktop.dev"));
        assert_eq!(serde_json::json!(live), "liveDev");
    }
    for live in [true, false] {
        assert_eq!(Profile::select(false, true, live, false).namespace(), None);
        let release = Profile::select(false, false, live, false);
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(release.namespace(), config["identifier"].as_str());
        assert_eq!(release.namespace(), Some("app.middo.desktop"));
    }
}
