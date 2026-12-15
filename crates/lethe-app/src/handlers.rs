//! M3 & M4 application feature handlers (persistence, downloads, site info, settings, share, split, private).

use crate::{
    App, DEFAULT_HOME_URL, WindowState, build_browser_window, err_info,
    permissions::PermissionState,
};
use lethe_core::{
    DEFAULT_SEARCH_TEMPLATE,
    ipc::{
        ArchivedTabView, BookmarkView, CertificateView, Command, DownloadView, ErrorInfo, Event,
        FolderView, HistoryItemView, ProfileView, SearchEngineView, SitePermissionView,
        SiteSettingsView, TabId, ToastLevel,
    },
    palette::{BookmarkEntry, HistoryEntry, SessionIndex},
    passwords::SecretStore,
    qr,
    settings::{
        AddressBarPosition, Density, MAX_SLEEP_AFTER_MINUTES, MIN_SLEEP_AFTER_MINUTES, OpenLinksIn,
        Settings, SidebarAutoHide, StartupBehavior, TabCloseBehavior,
    },
    sleep::SleepTracker,
    tabs::TabManager,
};
use lethe_platform_macos::{
    DownloadConfig, Ev, Views, blocker, cert_error, set_download_config, set_https_first,
    set_newtab_search, web_ops,
};
use lethe_store::{
    ClearRange, DownloadState, PermissionDecision, PermissionKind, SessionTab, Store,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tao::{event_loop::EventLoopWindowTarget, window::WindowId};

/// Notices for the code and icons built into Lethe (scripts/third_party_licenses.py).
const THIRD_PARTY_LICENSES: &str = include_str!("../../../THIRD_PARTY_LICENSES.txt");

/// "owner/name" of the repository whose releases are checked, set when a release is built.
/// Unset until the public repository is named: no request is made then.
const RELEASE_REPO: Option<&str> = option_env!("LETHE_RELEASE_REPO");
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where crash report drafts are addressed. Not decided yet (01 OD-17): the draft opens with an
/// empty "To" until it is set here.
const CRASH_REPORT_EMAIL: Option<&str> = None;

/// Mirrors `privacy.crash_reports` for the panic hook, which cannot reach the settings.
pub(crate) static CRASH_REPORTS_ON: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn crash_report_path(settings_path: &std::path::Path) -> std::path::PathBuf {
    settings_path.with_file_name(lethe_core::crash_report::FILE_NAME)
}

/// Keep the hook in step with the setting. Turning reports off also drops a waiting one.
pub(crate) fn apply_crash_reporting(enabled: bool, settings_path: &std::path::Path) {
    CRASH_REPORTS_ON.store(enabled, std::sync::atomic::Ordering::Relaxed);
    if !enabled {
        let _ = std::fs::remove_file(crash_report_path(settings_path));
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = ["LETHE_DATA_DIR", "LETHE_STATE_DIR"]
        .into_iter()
        .find_map(std::env::var_os)
    {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("Lethe")
}

pub fn load_palette_from_store(store: &Store, index: &mut SessionIndex) {
    if let Ok(hist) = store.query_history("", 500) {
        let entries = hist
            .into_iter()
            .map(|h| HistoryEntry {
                url: h.url,
                title: h.title,
                visits: u32::try_from(h.visit_count).unwrap_or(1),
            })
            .collect();
        index.replace_history(entries);
    }
    if let Ok(bkms) = store.list_bookmarks(None, "") {
        let entries = bkms
            .into_iter()
            .map(|b| BookmarkEntry {
                url: b.url,
                title: b.title,
            })
            .collect();
        index.replace_bookmarks(entries);
    }
}

/// Settings > Sites (U-27): sites with a stored answer or zoom, and hosts with the blocker off.
pub fn push_sites(win: &WindowState, store: Option<&Store>, default_zoom: f64) {
    let Some(store) = store else {
        win.push_event(&Event::SitesList { sites: Vec::new() });
        return;
    };
    let exceptions = store.list_blocker_exceptions().unwrap_or_default();
    let mut sites: Vec<SiteSettingsView> = store
        .list_changed_sites()
        .unwrap_or_default()
        .into_iter()
        .map(|(origin, answers, zoom)| {
            let host = url::Url::parse(&origin)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| origin.clone());
            SiteSettingsView {
                permissions: answers
                    .into_iter()
                    .map(|r| SitePermissionView {
                        origin: origin.clone(),
                        site: None,
                        permission: r.permission.as_str().to_owned(),
                        decision: r.decision.as_str().to_owned(),
                    })
                    .collect(),
                zoom_pct: (zoom.unwrap_or(default_zoom) * 100.0).round() as u16,
                blocker_off: exceptions.contains(&host),
                origin,
                host,
            }
        })
        .collect();
    for host in exceptions {
        if !sites.iter().any(|s| s.host == host) {
            sites.push(SiteSettingsView {
                origin: format!("https://{host}"),
                host,
                permissions: Vec::new(),
                zoom_pct: (default_zoom * 100.0).round() as u16,
                blocker_off: true,
            });
        }
    }
    sites.sort_by(|a, b| a.host.cmp(&b.host));
    win.push_event(&Event::SitesList { sites });
}

pub fn origin_and_host(raw_url: &str) -> (String, String) {
    let host = cert_error::extract_host(raw_url);
    let origin = url::Url::parse(raw_url)
        .ok()
        .and_then(|u| match u.scheme() {
            "http" | "https" => Some(u.origin().ascii_serialization()),
            _ => None,
        })
        .unwrap_or_else(|| host.clone());
    (origin, host)
}

pub fn maybe_upgrade_https(url: &str, settings: &Settings) -> String {
    if !settings.privacy.https_first || !url.starts_with("http://") {
        return url.to_owned();
    }
    if lethe_core::https::plain_http_expected(url) {
        return url.to_owned();
    }
    format!("https://{}", &url["http://".len()..])
}

/// A host typed without a scheme is loaded over HTTPS; this is the plain address to offer if
/// that fails (FR-NAV-07). `None` for searches and for addresses typed with a scheme.
pub fn typed_fallback(input: &str, url: &str, settings: &Settings) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let bare = !input.contains("://")
        && matches!(
            lethe_core::resolve_input(input),
            Some(lethe_core::Target::Url(_))
        );
    (settings.privacy.https_first && bare).then(|| format!("http://{rest}"))
}

pub fn search_template(app: &App) -> String {
    app.store.as_ref().map_or_else(
        || DEFAULT_SEARCH_TEMPLATE.to_owned(),
        Store::default_search_template,
    )
}

pub fn save_session(win: &WindowState, store: &mut Store) {
    if win.private {
        return;
    }
    let (views, active) = win.tabs.snapshot();
    let snapshot_ids: Vec<TabId> = views.iter().map(|t| t.id).collect();
    let mut rows = Vec::with_capacity(views.len());
    for (idx, t) in views.into_iter().enumerate() {
        let interaction_state = if Some(t.id) == active {
            win.views.capture_tab_state(t.id)
        } else {
            None
        };
        rows.push(SessionTab {
            id: t.id.0 as i64,
            url: t.url,
            title: t.title,
            pinned: t.pinned,
            position: idx as i64,
            active: Some(t.id) == active,
            interaction_state,
        });
    }
    if let Err(e) = store.save_session(&rows) {
        tracing::warn!(%e, "save_session failed");
        return;
    }
    if let Err(e) = store.save_session_icons(&win.tabs.saved_icons()) {
        tracing::warn!(%e, "session icons not saved");
    }
    let clocks: Vec<i64> = snapshot_ids
        .iter()
        .map(|id| win.tabs.last_active_ms(*id))
        .collect();
    if let Err(e) = store.save_session_activity(&clocks) {
        tracing::warn!(%e, "save_session_activity failed");
    }
}

pub fn push_bookmark_status(win: &WindowState, store: Option<&Store>) {
    let Some(active) = win.target_tab() else {
        return;
    };
    let Some(s) = store else {
        return;
    };
    let folders = folder_views(s);
    let found = s.find_bookmark_by_url(&active.url).ok().flatten();
    let bookmarked = found.is_some();
    let bookmark = found.map(|b| BookmarkView {
        id: b.id,
        folder_id: b.folder_id,
        folder_name: b.folder_name,
        title: b.title,
        url: b.url,
    });
    win.push_event(&Event::BookmarkStatus {
        url: active.url.clone(),
        bookmarked,
        bookmark,
        folders,
        last_folder: s.ui_state(LAST_FOLDER).and_then(|id| id.parse().ok()),
    });
}

fn folder_views(store: &Store) -> Vec<FolderView> {
    store
        .list_bookmark_folders()
        .unwrap_or_default()
        .into_iter()
        .map(|f| FolderView {
            id: f.id,
            name: f.name,
            count: f.count,
            parent_id: f.parent_id,
        })
        .collect()
}

fn bookmark_view(b: lethe_store::bookmarks::Bookmark) -> BookmarkView {
    BookmarkView {
        id: b.id,
        folder_id: b.folder_id,
        folder_name: b.folder_name,
        title: b.title,
        url: b.url,
    }
}

/// The sidebar's tree: every folder, and every bookmark in the order it sits in its folder.
pub fn push_bookmark_tree(win: &WindowState, store: Option<&Store>) {
    let Some(s) = store else {
        return;
    };
    let Ok(root) = s.default_bookmark_folder() else {
        return;
    };
    let folders = folder_views(s);
    let mut bookmarks: Vec<_> = s.list_bookmarks(None, "").unwrap_or_default();
    bookmarks.sort_by_key(|b| (b.position, std::cmp::Reverse(b.id)));
    let open = s
        .ui_state(OPEN_FOLDERS)
        .map(|list| list.split(',').filter_map(|id| id.parse().ok()).collect())
        .unwrap_or_default();
    win.push_event(&Event::BookmarkTree {
        root,
        folders,
        bookmarks: bookmarks.into_iter().map(bookmark_view).collect(),
        expanded: s.ui_state(SECTION_OPEN).as_deref() == Some("1"),
        open,
    });
}

const SECTION_OPEN: &str = "bookmarks_expanded";
const OPEN_FOLDERS: &str = "bookmarks_open_folders";
const LAST_FOLDER: &str = "bookmarks_last_folder";

/// After any change: every window gets the new tree, and the command palette the new list.
fn bookmarks_changed(app: &mut App) {
    if let Some(s) = &app.store {
        load_palette_from_store(s, &mut app.session_index);
    }
    for win in app.windows.values() {
        push_bookmark_tree(win, app.store.as_ref());
    }
}

pub fn push_bookmarks_data(
    win: &WindowState,
    store: Option<&Store>,
    folder_id: Option<i64>,
    query: &str,
) {
    let Some(s) = store else {
        return;
    };
    let folders = folder_views(s);
    let bookmarks = s
        .list_bookmarks(folder_id, query)
        .unwrap_or_default()
        .into_iter()
        .map(bookmark_view)
        .collect();
    win.push_event(&Event::BookmarksData { folders, bookmarks });
}

pub fn push_downloads(win: &WindowState, store: Option<&Store>) {
    // A private window lists its own downloads first; a normal window never sees them.
    let own = if win.private {
        win.private_downloads.borrow().clone()
    } else {
        Vec::new()
    };
    let items = own
        .into_iter()
        .chain(
            store
                .and_then(|s| s.list_downloads().ok())
                .unwrap_or_default(),
        )
        .map(|d| {
            let state = match d.state {
                DownloadState::Active => "active",
                DownloadState::Paused => "paused",
                DownloadState::Completed => "completed",
                DownloadState::Failed => "failed",
                DownloadState::Cancelled => "cancelled",
            }
            .to_owned();
            DownloadView {
                id: d.id,
                source_url: d.source_url,
                target_path: d.target_path,
                filename: d.filename.clone(),
                total_bytes: d.total_bytes,
                received_bytes: d.received_bytes,
                state,
                error: d.error,
                is_executable: blocker::is_executable_filename(&d.filename),
                private: d.id < 0,
            }
        })
        .collect();
    win.push_event(&Event::DownloadsList { items });
}

pub fn push_site_info(
    win: &WindowState,
    store: Option<&Store>,
    settings: &Settings,
    permissions: &PermissionState,
    cookie_count_override: Option<usize>,
) {
    let Some(tab) = win.target_tab() else {
        return;
    };
    let (origin, host) = origin_and_host(&tab.url);
    let default_zoom = settings.sites.default_zoom_factor();
    let zoom = win.site_zoom(store, &origin, default_zoom);
    let mut exempt = false;
    if let Some(s) = store {
        exempt = s.is_blocker_exempt(&host).unwrap_or(false);
    }
    let perms = permissions.rows(store, win.private, &origin);
    let cert_summary = match tab.security {
        lethe_core::ipc::SecurityState::Secure => "Verified TLS certificate".into(),
        lethe_core::ipc::SecurityState::Warning => {
            if win.views.is_insecure_url(&tab.url) {
                "Proceeded with invalid certificate override".into()
            } else {
                "Unencrypted HTTP connection".into()
            }
        }
        lethe_core::ipc::SecurityState::Neutral => "Internal Lethe page".into(),
    };
    if cookie_count_override.is_none() && !host.is_empty() {
        let _ = win.views.fetch_cookie_count(tab.id, host.clone());
    }
    let certificate = win.views.page_certificate(tab.id).map(certificate_view);
    win.push_event(&Event::SiteInfo {
        origin,
        host,
        security: tab.security,
        cert_summary,
        certificate,
        cookie_count: cookie_count_override.unwrap_or(0),
        zoom_pct: (zoom * 100.0).round() as u16,
        default_zoom_pct: (default_zoom * 100.0).round() as u16,
        blocker_enabled: settings.privacy.content_blocking && !exempt,
        blocker_exempt: exempt,
        permissions: perms,
    });
}

fn certificate_view(certificate: lethe_platform_macos::PageCertificate) -> CertificateView {
    let details = certificate.details;
    let unknown = || "Not stated".to_owned();
    CertificateView {
        subject: details.subject.unwrap_or_else(unknown),
        issuer: details.issuer.unwrap_or_else(unknown),
        valid_from_ms: details.not_before.saturating_mul(1000),
        valid_until_ms: details.not_after.saturating_mul(1000),
        names: details.names,
        fingerprint: certificate.fingerprint,
    }
}

pub fn push_settings_state(
    win: &WindowState,
    store: Option<&Store>,
    settings: &Settings,
    read_only_schema: Option<u32>,
) {
    let engines = store
        .and_then(|s| s.list_search_engines().ok())
        .unwrap_or_default()
        .into_iter()
        .map(|e| SearchEngineView {
            name: e.name,
            keyword: e.keyword,
            url_template: e.url_template,
            is_default: e.is_default,
        })
        .collect();
    let exceptions = store
        .and_then(|s| s.list_blocker_exceptions().ok())
        .unwrap_or_default();
    let val = serde_json::to_value(settings).unwrap_or(serde_json::Value::Null);
    win.push_event(&Event::SettingsState {
        settings: val,
        search_engines: engines,
        blocker_exceptions: exceptions,
        is_default_browser: web_ops::is_default_browser(),
        read_only_schema,
        app_version: APP_VERSION.to_owned(),
        blocked_count: 0,
    });
}

pub fn open_panel(
    win: &mut WindowState,
    store: Option<&Store>,
    settings: &Settings,
    permissions: &PermissionState,
    read_only_schema: Option<u32>,
    panel: &str,
    section: Option<&str>,
) -> Result<(), ErrorInfo> {
    win.set_page_overlay(false, Some(panel));
    win.modal_overlay = true;
    win.sidebar_peeking = false;
    win.apply_sidebar_layout(None)?;
    let _ = win.views.focus_sidebar();
    match panel {
        "add_bookmark" => push_bookmark_status(win, store),
        "bookmarks" => push_bookmarks_data(win, store, None, ""),
        "history" => push_history(win, store, ""),
        "archived_tabs" => push_archived_tabs(win, store, ""),
        "downloads" => push_downloads(win, store),
        "site_info" | "page_actions" => {
            push_site_info(win, store, settings, permissions, None);
        }
        "settings" => push_settings_state(win, store, settings, read_only_schema),
        "share" => {
            if let Some(tab) = win.target_tab() {
                let mat = qr::encode_url_qr(&tab.url);
                win.push_event(&Event::ShareQrCode {
                    url: tab.url.clone(),
                    title: tab.title.clone(),
                    size: mat.size,
                    path_d: mat.path_d,
                });
            }
        }
        _ => {}
    }
    win.push_event(&Event::OpenPanel {
        panel: panel.to_owned(),
        section: section.map(str::to_owned),
    });
    Ok(())
}

pub fn push_profiles(
    win: &WindowState,
    app_profiles: &lethe_core::profiles::ProfileList,
    supported: bool,
) {
    let active = app_profiles.active_id().to_owned();
    let profiles = app_profiles
        .profiles
        .iter()
        .map(|p| ProfileView {
            id: p.id.clone(),
            name: p.name.clone(),
            is_active: p.id == active,
            is_default: p.id == lethe_core::profiles::DEFAULT_PROFILE_ID,
            icon: p.icon.clone(),
            color: p.color,
        })
        .collect();
    win.push_event(&Event::Profiles {
        profiles,
        supported,
    });
}

fn toast_all(app: &App, level: ToastLevel, message: &str, detail: Option<String>) {
    for win in app.windows.values() {
        win.push_event(&Event::Toast {
            level,
            message: message.to_owned(),
            detail: detail.clone(),
        });
    }
}

/// Write `lethe-bookmarks.html` and `lethe-settings.toml` into a new `lethe-backup` folder inside
/// `base` (a numbered one when that name is taken, so nothing is overwritten).
fn export_backup(app: &App, base: &Path) -> Result<(PathBuf, usize), String> {
    let mut dir = base.join("lethe-backup");
    let mut n = 2;
    while dir.exists() {
        dir = base.join(format!("lethe-backup-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let items: Vec<lethe_core::backup::BackupItem> = match &app.store {
        Some(store) => store
            .list_bookmarks(None, "")
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|b| lethe_core::backup::BackupItem {
                folders: b
                    .folder_id
                    .and_then(|id| store.bookmark_folder_path(id).ok())
                    .unwrap_or_default(),
                title: b.title,
                url: b.url,
            })
            .collect(),
        None => Vec::new(),
    };
    std::fs::write(
        dir.join("lethe-bookmarks.html"),
        lethe_core::backup::bookmarks_to_html(&items),
    )
    .map_err(|e| e.to_string())?;
    app.settings
        .save_atomic(&dir.join("lethe-settings.toml"))
        .map_err(|e| e.to_string())?;
    Ok((dir, items.len()))
}

/// Restore from a bookmarks `.html` or a settings `.toml` file; returns the toast message.
fn import_backup_file(app: &mut App, path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read the file: {e}"))?;
    match ext.as_str() {
        "html" | "htm" => {
            let items = lethe_core::backup::parse_bookmarks_html(&raw);
            if items.is_empty() {
                return Err("No bookmarks found in that file".into());
            }
            let store = app.store.as_ref().ok_or("No profile database is open")?;
            for item in &items {
                let folder = store.bookmark_folder_for_path(&item.folders).ok().flatten();
                let _ = store.save_bookmark(&item.url, &item.title, folder);
            }
            bookmarks_changed(app);
            Ok(format!("Imported {} bookmarks", items.len()))
        }
        "toml" => {
            if app.settings_read_only_version.is_some() {
                return Err(
                    "Settings are read-only because the file is from a newer version".into(),
                );
            }
            let loaded = Settings::from_toml_str(&raw);
            if loaded.read_only_future_schema.is_some() {
                return Err("That settings file is from a newer version of Lethe".into());
            }
            app.settings = loaded.settings;
            app.settings
                .save_atomic(&app.settings_path)
                .map_err(|e| e.to_string())?;
            apply_restored_settings(app);
            Ok("Settings restored".into())
        }
        _ => Err("Choose a bookmarks .html file or a settings .toml file".into()),
    }
}

/// Apply restored settings to the running windows and tell the chrome.
fn apply_restored_settings(app: &mut App) {
    apply_platform_settings(&app.settings);
    let enabled = app.settings.privacy.content_blocking;
    let top = app.settings.appearance.address_bar_position == AddressBarPosition::Top;
    let collapsed = app.settings.sidebar.auto_hide != SidebarAutoHide::Never;
    app.menu.set_sidebar_toggle_enabled(collapsed);
    for win in app.windows.values_mut() {
        win.content_blocking = enabled;
        if let Some(tab) = win.target_tab_id() {
            let _ = win.views.sync_tab_blocker(tab, enabled);
        }
        win.address_top = top;
        win.sidebar_collapsed = collapsed;
        win.sidebar_locked = !collapsed;
        win.sidebar_peeking = false;
        let _ = win.apply_sidebar_layout(Some(&app.ui_prefs_path));
    }
    for win in app.windows.values() {
        push_settings_state(
            win,
            app.store.as_ref(),
            &app.settings,
            app.settings_read_only_version,
        );
    }
}

/// Switch to another profile: save this one's tabs, start a new copy of the app on the other
/// profile and ask the event loop to exit. A failed launch reverts the choice and keeps running.
pub fn switch_profile(app: &mut App, id: &str) -> Result<(), ErrorInfo> {
    if id == app.profiles.active_id() {
        return Ok(());
    }
    if app.profiles.get(id).is_none() {
        return Err(err_info("profile_switch_failed", "profile not found"));
    }
    if !app.profiles_supported && id != lethe_core::profiles::DEFAULT_PROFILE_ID {
        return Err(err_info(
            "profiles_unsupported",
            "Profiles need macOS 14 or later",
        ));
    }
    let previous = app.profiles.clone();
    if let Err(e) = app.profiles.set_active(id) {
        return Err(err_info("profile_switch_failed", e));
    }
    if let Err(e) = app.profiles.save_atomic(&app.profiles_path) {
        app.profiles = previous;
        return Err(err_info("profile_switch_failed", e));
    }
    // Save this profile's tabs first, then start the new process; windows only close
    // once the new one is up so a failed launch leaves the app running.
    app.flush_session_now();
    if let Err(e) = relaunch_self() {
        app.profiles = previous;
        let _ = app.profiles.save_atomic(&app.profiles_path);
        return Err(err_info("profile_switch_failed", e));
    }
    app.quit_requested = true;
    Ok(())
}

/// Menu bar entry point for switching: errors become a toast because there is no reply channel.
pub fn switch_profile_from_menu(app: &mut App, id: &str) {
    if let Err(e) = switch_profile(app, id) {
        profile_toast(app, ToastLevel::Error, &e.message, None);
    }
}

/// Keep the native Profiles menu in step with the profile list.
pub fn sync_profile_menu(app: &App) {
    let active = app.profiles.active_id();
    let rows: Vec<(String, bool)> = app
        .profiles
        .profiles
        .iter()
        .map(|p| (p.name.clone(), p.id == active))
        .collect();
    app.menu.set_profiles(&rows);
}

fn push_profiles_all(app: &App) {
    sync_profile_menu(app);
    for win in app.windows.values() {
        push_profiles(win, &app.profiles, app.profiles_supported);
    }
}

fn profile_toast(app: &App, level: ToastLevel, message: &str, detail: Option<String>) {
    for win in app.windows.values() {
        win.push_event(&Event::Toast {
            level,
            message: message.to_owned(),
            detail: detail.clone(),
        });
    }
}

/// Create a profile: list entry, data folder and, when asked, a copy of the bookmarks.
fn create_profile(
    app: &mut App,
    name: &str,
    copy_bookmarks: bool,
    appearance: Option<(&str, u8)>,
) -> Result<String, ErrorInfo> {
    use lethe_core::profiles::{new_profile_id, profile_dir};
    if !app.profiles_supported {
        return Err(err_info(
            "profiles_unsupported",
            "Profiles need macOS 14 or later",
        ));
    }
    let now = lethe_core::archive::now_ms();
    let mut candidate = app.profiles.clone();
    let profile = candidate
        .create(name, new_profile_id(), now)
        .map_err(|e| err_info("profile_create_failed", e))?;
    if let Some((icon, color)) = appearance {
        // A choice the profile cannot show leaves the person in a free color.
        let _ = candidate.set_appearance(&profile.id, icon, color);
    }
    let dir = profile_dir(&app.base_dir, &profile.id)
        .ok_or_else(|| err_info("profile_create_failed", "invalid profile id"))?;
    std::fs::create_dir_all(&dir).map_err(|e| err_info("profile_create_failed", e))?;
    let fresh =
        Store::open(dir.join("lethe.db")).map_err(|e| err_info("profile_create_failed", e))?;
    if copy_bookmarks
        && let Some(current) = &app.store
        && let Err(e) = current.copy_bookmarks_to(&fresh)
    {
        tracing::warn!(%e, "copying bookmarks to the new profile failed");
    }
    drop(fresh);
    candidate
        .save_atomic(&app.profiles_path)
        .map_err(|e| err_info("profile_create_failed", e))?;
    app.profiles = candidate;
    Ok(profile.id)
}

/// The `.app` folder that contains `exe` (`X.app/Contents/MacOS/bin`), if it runs from a bundle.
fn bundle_of(exe: &std::path::Path) -> Option<PathBuf> {
    let app = exe.ancestors().nth(3)?;
    (app.extension().is_some_and(|e| e == "app")).then(|| app.to_path_buf())
}

/// Start a fresh copy of this app and report whether it launched. From a bundle it goes through
/// LaunchServices (`open -n`) so the new copy is independent of this process and comes to the
/// front; a development run (no bundle) starts the binary directly.
fn relaunch_self() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    if let Some(bundle) = bundle_of(&exe) {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.arg("-n");
        for key in ["LETHE_DATA_DIR", "LETHE_STATE_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                let mut pair = std::ffi::OsString::from(format!("{key}="));
                pair.push(value);
                cmd.arg("--env").arg(pair);
            }
        }
        let status = cmd.arg(bundle).status()?;
        return if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other("open -n failed"))
        };
    }
    std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map(|_| ())
}

pub fn push_archived_tabs(win: &WindowState, store: Option<&Store>, query: &str) {
    let items = store
        .and_then(|s| s.list_archived_tabs(query, 200).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|t| ArchivedTabView {
            id: t.id,
            url: t.url,
            title: t.title,
            archived_at: t.archived_at,
        })
        .collect();
    let total = store
        .and_then(|s| s.count_archived_tabs().ok())
        .unwrap_or(0);
    win.push_event(&Event::ArchivedTabs {
        items,
        total,
        query: query.to_owned(),
    });
}

pub fn push_history(win: &WindowState, store: Option<&Store>, query: &str) {
    let entries = store
        .and_then(|s| s.query_history(query, 200).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|h| HistoryItemView {
            id: h.id,
            url: h.url,
            title: h.title,
            visited_at: h.visited_at,
            visit_count: h.visit_count,
        })
        .collect();
    win.push_event(&Event::HistoryList { entries });
}

/// Open tabs of `origin` in normal windows go back to the default zoom (its own zoom was removed).
fn reset_site_zoom_in_tabs(app: &App, origin: &str) {
    let zoom = app.settings.sites.default_zoom_factor();
    for win in app.windows.values().filter(|w| !w.private) {
        let (tabs, _) = win.tabs.snapshot();
        for tab in tabs {
            if origin_and_host(&tab.url).0 == origin {
                let _ = win.views.set_tab_zoom(tab.id, zoom);
            }
        }
    }
}

/// The default zoom changed: every open tab without its own zoom follows it.
fn apply_default_zoom(app: &App) {
    let default = app.settings.sites.default_zoom_factor();
    for win in app.windows.values() {
        let (tabs, _) = win.tabs.snapshot();
        for tab in tabs {
            let (origin, _) = origin_and_host(&tab.url);
            let zoom = win.site_zoom(app.store.as_ref(), &origin, default);
            let _ = win.views.set_tab_zoom(tab.id, zoom);
        }
    }
}

pub fn step_zoom(
    win: &mut WindowState,
    store: Option<&Store>,
    default_pct: u16,
    target_pct: Option<u16>,
    delta: i16,
) {
    let Some(tab) = win.target_tab() else {
        return;
    };
    let (origin, _) = origin_and_host(&tab.url);
    let tab_id = tab.id;
    let default = f64::from(default_pct) / 100.0;
    let cur = win.site_zoom(store, &origin, default);
    let cur_pct = (cur * 100.0).round() as i16;
    let next_pct = target_pct.unwrap_or((cur_pct + delta).clamp(50, 300) as u16);
    let next_zoom = f64::from(next_pct) / 100.0;
    if win.private {
        // A private window leaves no trace of which sites it showed.
        win.private_zoom.insert(origin, next_zoom);
    } else if let Some(s) = store {
        let _ = s.set_site_zoom_from(&origin, next_zoom, default);
    }
    let _ = win.views.set_tab_zoom(tab_id, next_zoom);
    win.push_event(&Event::Toast {
        level: ToastLevel::Info,
        message: format!("Zoom: {next_pct}%"),
        detail: None,
    });
}

pub fn toggle_split_view(
    win: &mut WindowState,
    menu: &lethe_platform_macos::MenuHandle,
    focused: bool,
) -> Result<(), ErrorInfo> {
    if win.split_active {
        win.split_active = false;
        win.split_secondary = None;
        win.views
            .set_split_state(&win.window, false, None, win.split_ratio_pct)
            .map_err(|e| err_info("split_failed", e))?;
        win.push_event(&Event::SplitState {
            active: false,
            ratio_pct: win.split_ratio_pct,
            focused_pane: 1,
            secondary_url: None,
            secondary_title: None,
        });
        return Ok(());
    }
    if !win.views.split_fits(&win.window) {
        win.push_event(&Event::Toast {
            level: ToastLevel::Info,
            message: "The window is too narrow for split view".into(),
            detail: Some("Make it wider, or hide the sidebar.".into()),
        });
        return Ok(());
    }
    let Some(active) = win.target_tab_id() else {
        return Ok(());
    };
    let (tabs, _) = win.tabs.snapshot();
    let other = tabs.iter().find(|t| t.id != active).map(|t| t.id);
    let sec_id = if let Some(oid) = other {
        oid
    } else {
        win.open_tab(DEFAULT_HOME_URL.to_owned(), menu, focused)
            .map_err(|e| err_info("split_open_failed", e))?
    };
    if let Some(sec_tab) = win.tabs.get(sec_id).cloned() {
        if !win.views.has_tab_view(sec_id) {
            win.views
                .open_tab_with_options(
                    &win.window,
                    sec_id,
                    &sec_tab.url,
                    win.private,
                    win.content_blocking,
                    None,
                )
                .map_err(|e| err_info("split_open_failed", e))?;
        }
        let _ = win.tabs.activate(active);
        let _ = win.views.activate_tab(&win.window, active);
        win.split_active = true;
        win.split_secondary = Some(sec_id);
        win.split_focused_pane = 1;
        win.views
            .set_split_state(&win.window, true, Some(sec_id), win.split_ratio_pct)
            .map_err(|e| err_info("split_failed", e))?;
        win.push_event(&Event::SplitState {
            active: true,
            ratio_pct: win.split_ratio_pct,
            focused_pane: 1,
            secondary_url: Some(sec_tab.url.clone()),
            secondary_title: Some(sec_tab.title.clone()),
        });
    }
    Ok(())
}

pub fn create_private_window(
    app: &mut App,
    target: &EventLoopWindowTarget<Ev>,
) -> Result<(), ErrorInfo> {
    let win = build_browser_window(target).map_err(|e| err_info("private_window_failed", e))?;
    let wid = win.id();
    let mut views = Views::new(&win, app.t0, app.tx.clone())
        .map_err(|e| err_info("private_views_failed", e))?;
    let mut tabs = TabManager::with_shared_seq(app.seq.clone());
    let t1 = tabs.open_tab(DEFAULT_HOME_URL.to_owned());
    views
        .open_tab_with_options(
            &win,
            t1,
            DEFAULT_HOME_URL,
            true,
            app.settings.privacy.content_blocking,
            None,
        )
        .map_err(|e| err_info("private_tab_failed", e))?;
    let state = WindowState {
        window: win,
        tabs,
        views,
        chrome_ready: false,
        private: true,
        private_zoom: HashMap::new(),
        hover_url: None,
        hover_pointer: None,
        private_downloads: app.downloads.private.clone(),
        sidebar_collapsed: false,
        sidebar_locked: app.settings.sidebar.auto_hide == SidebarAutoHide::Never,
        address_top: app.settings.appearance.address_bar_position == AddressBarPosition::Top,
        sidebar_peeking: false,
        modal_overlay: false,
        page_overlay: false,
        internal_page: None,
        split_active: false,
        split_secondary: None,
        split_ratio_pct: 50,
        split_focused_pane: 1,
        content_blocking: app.settings.privacy.content_blocking,
        pinned_links_new_tab: app.settings.sidebar.pinned_links_new_tab,
        find_query: String::new(),
        find_case_sensitive: false,
        tab_errors: HashMap::new(),
        pending_https_upgrades: HashMap::new(),
        sleep: SleepTracker::default(),
        manual_sleep: Default::default(),
        pressure_sleep: Default::default(),
        cpu: Default::default(),
    };
    app.windows.insert(wid, state);
    app.focused_window = Some(wid);
    app.apply_tab_preferences();
    Ok(())
}

/// A new normal window (U-11, Cmd+N). Its first tab opens once its chrome has loaded, like the
/// first window's.
pub fn create_normal_window(
    app: &mut App,
    target: &EventLoopWindowTarget<Ev>,
) -> Result<(), ErrorInfo> {
    let win = build_browser_window(target).map_err(|e| err_info("new_window_failed", e))?;
    let wid = win.id();
    let views =
        Views::new(&win, app.t0, app.tx.clone()).map_err(|e| err_info("new_views_failed", e))?;
    let state = WindowState {
        window: win,
        tabs: TabManager::with_shared_seq(app.seq.clone()),
        views,
        chrome_ready: false,
        private: false,
        private_zoom: HashMap::new(),
        hover_url: None,
        hover_pointer: None,
        private_downloads: app.downloads.private.clone(),
        sidebar_collapsed: false,
        sidebar_locked: app.settings.sidebar.auto_hide == SidebarAutoHide::Never,
        address_top: app.settings.appearance.address_bar_position == AddressBarPosition::Top,
        sidebar_peeking: false,
        modal_overlay: false,
        page_overlay: false,
        internal_page: None,
        split_active: false,
        split_secondary: None,
        split_ratio_pct: 50,
        split_focused_pane: 1,
        content_blocking: app.settings.privacy.content_blocking,
        pinned_links_new_tab: app.settings.sidebar.pinned_links_new_tab,
        find_query: String::new(),
        find_case_sensitive: false,
        tab_errors: HashMap::new(),
        pending_https_upgrades: HashMap::new(),
        sleep: SleepTracker::default(),
        manual_sleep: Default::default(),
        pressure_sleep: Default::default(),
        cpu: Default::default(),
    };
    app.windows.insert(wid, state);
    app.focused_window = Some(wid);
    app.apply_tab_preferences();
    Ok(())
}

/// Push the folder and "ask each time" choice to the download handler (FR-SET-11).
/// What the release answer means, as (is there something newer, message).
fn release_outcome(status: u16, body: &str, current: &str) -> (Option<String>, String) {
    let tag = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("tag_name")?.as_str().map(str::to_owned));
    match (status, tag) {
        (200, Some(tag)) => match lethe_core::update::is_newer(&tag, current) {
            Some(true) => {
                let message = format!("Lethe {tag} is available");
                (Some(tag), message)
            }
            Some(false) => (None, format!("Lethe v{current} is up to date")),
            None => (None, "Could not read the latest version".into()),
        },
        (404, _) => (None, "No releases are published yet".into()),
        _ => (None, "Could not reach the update server".into()),
    }
}

pub(crate) fn update_state_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("update_state.json")
}

/// The release to announce, if the user lets Lethe look for updates.
pub(crate) fn banner_version(
    state: &lethe_core::update::UpdateState,
    settings: &Settings,
) -> Option<String> {
    state
        .banner(APP_VERSION)
        .filter(|_| settings.updates.check_enabled)
        .map(str::to_owned)
}

pub(crate) fn refresh_update_banner(app: &mut App) {
    let version = banner_version(&app.updates, &app.settings);
    for win in app.windows.values_mut().filter(|w| w.chrome_ready) {
        win.show_update_banner(version.clone());
    }
}

fn save_update_state(app: &App) {
    if let Err(e) = app.updates.save(&update_state_path(&app.settings_path)) {
        tracing::warn!(%e, "update state not saved");
    }
}

fn release_page() -> Option<String> {
    RELEASE_REPO.map(|repo| format!("https://github.com/{repo}/releases/latest"))
}

fn release_api() -> Option<String> {
    RELEASE_REPO.map(|repo| format!("https://api.github.com/repos/{repo}/releases/latest"))
}

/// Opt-in, once a day at most, and only in builds that name a release repository (FR-MENU-03).
pub(crate) fn check_updates_at_launch(app: &mut App) {
    let now = lethe_core::archive::now_ms();
    if !app.settings.updates.check_enabled || !app.updates.due(now) {
        return;
    }
    let (Some(url), Some(win)) = (release_api(), app.windows.values().next()) else {
        return;
    };
    if win.views.fetch_latest_release(&url) {
        app.quiet_update_check = true;
        app.updates.last_check_ms = now;
        save_update_state(app);
    }
}

pub fn on_latest_release(app: &mut App, status: u16, body: &str) {
    let (newer, message) = release_outcome(status, body, APP_VERSION);
    if status == 200 {
        app.updates.available.clone_from(&newer);
        save_update_state(app);
        refresh_update_banner(app);
    }
    if std::mem::take(&mut app.quiet_update_check) {
        return;
    }
    let level = if status == 200 || status == 404 {
        ToastLevel::Info
    } else {
        ToastLevel::Error
    };
    if let Some(win) = app.focused_window.and_then(|id| app.windows.get(&id)) {
        win.push_event(&Event::Toast {
            level,
            message,
            detail: newer
                .is_some()
                .then(|| "The release page opened in a new tab.".to_owned()),
        });
    }
    if newer.is_some()
        && let Some(url) = release_page()
    {
        app.open_external_link(&url);
    }
}

pub fn apply_platform_settings(settings: &Settings) {
    lethe_platform_macos::youtube_ads::set_enabled(settings.privacy.youtube_ads_blocked());
    set_https_first(settings.privacy.https_first);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let directory = home
        .as_deref()
        .and_then(|h| settings.downloads.resolve_directory(h));
    set_download_config(DownloadConfig {
        directory,
        ask_each_time: settings.downloads.ask_each_time,
    });
}

/// Drop finished downloads older than the retention period from the list when the setting is on.
/// Files on disk stay. Returns `true` when at least one row was removed.
pub fn cleanup_download_list(store: Option<&Store>, settings: &Settings) -> bool {
    if !settings.downloads.cleanup_list {
        return false;
    }
    let Some(store) = store else {
        return false;
    };
    let cutoff = lethe_core::archive::now_ms()
        - lethe_core::settings::DOWNLOAD_LIST_RETENTION_DAYS * lethe_core::archive::MS_PER_DAY;
    match store.purge_finished_downloads_before(cutoff) {
        Ok(n) => n > 0,
        Err(e) => {
            tracing::warn!(%e, "download list cleanup failed");
            false
        }
    }
}

/// Bring bookmarks, and history when asked, over from another browser. Its files are only read;
/// nothing there is changed (FR-ONB-02, FR-BKM-03).
fn import_from_browser(
    app: &mut App,
    wid: WindowId,
    source: &str,
    with_history: bool,
    restore: bool,
) {
    let mut problems = Vec::new();
    let mut imported = 0;
    let mut already = 0;
    let mut moved = 0;
    let found = if source == "file" {
        let Some(path) = lethe_platform_macos::choose_bookmarks_file() else {
            if let Some(win) = app.windows.get(&wid) {
                win.push_event(&Event::ImportResult {
                    source: source.to_owned(),
                    imported: 0,
                    already: 0,
                    moved: 0,
                    history: None,
                    error: None,
                    cancelled: true,
                });
            }
            return;
        };
        read_bookmarks_file(&path)
    } else if web_ops::is_gecko(source) {
        read_gecko_bookmarks(app, source)
    } else {
        web_ops::import_bookmarks(source)
    };
    match found {
        Ok(items) => {
            let total = items.len();
            if let Some(s) = &app.store {
                (imported, already, moved) = merge_bookmarks(s, items, restore);
            }
            if imported + already < total {
                problems.push(format!(
                    "{} bookmarks could not be saved",
                    total - imported - already
                ));
            }
        }
        Err(message) => problems.push(message),
    }
    let history = (with_history && source != "file").then(|| {
        import_history(app, source).unwrap_or_else(|message| {
            problems.push(message);
            0
        })
    });
    bookmarks_changed(app);
    let Some(win) = app.windows.get(&wid) else {
        return;
    };
    let error = (!problems.is_empty()).then(|| problems.join(". "));
    win.push_event(&Event::ImportResult {
        source: source.to_owned(),
        imported,
        already,
        moved,
        history,
        error: error.clone(),
        cancelled: false,
    });
    push_bookmarks_data(win, app.store.as_ref(), None, "");
    let mut summary = format!("Imported {imported} bookmarks");
    if restore {
        summary = match (moved, imported) {
            (0, 0) => "Folders already match".to_owned(),
            (0, _) => format!("{imported} bookmarks added"),
            (_, 0) => format!("{moved} bookmarks moved into their folders"),
            _ => format!("{moved} bookmarks moved into their folders, {imported} added"),
        };
    } else if already > 0 {
        summary.push_str(&format!(" ({already} already here)"));
    }
    if let Some(count) = history {
        summary.push_str(&format!(" and {count} history entries"));
    }
    win.push_event(&match error {
        Some(detail) if imported + already == 0 && history.unwrap_or(0) == 0 => Event::Toast {
            level: ToastLevel::Warning,
            message: "Import unavailable".into(),
            detail: Some(detail),
        },
        detail => Event::Toast {
            level: ToastLevel::Success,
            message: summary,
            detail,
        },
    });
}

/// Add the bookmarks that are not there yet. Returns how many were added, how many were there
/// already and, with `restore`, how many of those moved into the source's folders.
fn merge_bookmarks(
    s: &Store,
    items: Vec<(Vec<String>, String, String)>,
    restore: bool,
) -> (usize, usize, usize) {
    let (mut imported, mut already, mut moved) = (0, 0, 0);
    let mut left_behind = Vec::new();
    for (path, title, url) in items {
        // A bookmark that is already here keeps its title, and its folder unless the person
        // asked for the source's folders back.
        if let Some(existing) = s.find_bookmark_by_url(&url).ok().flatten() {
            already += 1;
            if restore
                && let Some(folder) = s
                    .bookmark_folder_for_path(&path)
                    .ok()
                    .and_then(|f| f.or_else(|| s.default_bookmark_folder().ok()))
                && existing.folder_id != Some(folder)
                && s.move_bookmark(existing.id, folder, None).is_ok()
            {
                moved += 1;
                left_behind.extend(existing.folder_id);
            }
            continue;
        }
        let folder = s.bookmark_folder_for_path(&path).ok().flatten();
        if s.save_bookmark(&url, &title, folder).is_ok() {
            imported += 1;
        }
    }
    if let Err(e) = s.prune_empty_bookmark_folders(&left_behind) {
        tracing::warn!(%e, "empty folders not removed");
    }
    (imported, already, moved)
}

/// The profile a browser profile goes into.
fn target_name(browser: &str, index: usize, profile: &web_ops::BrowserProfile) -> String {
    lethe_core::profiles::import_name(&profile.name, &format!("{browser} profile {}", index + 1))
}

fn push_import_sources(app: &App, wid: WindowId) {
    let Some(win) = app.windows.get(&wid) else {
        return;
    };
    let sources = web_ops::import_sources()
        .into_iter()
        .map(|s| {
            let found = if app.profiles_supported {
                web_ops::browser_profiles(s.id)
            } else {
                Vec::new()
            };
            let profiles = found
                .iter()
                .enumerate()
                .filter(|_| found.len() > 1)
                .map(|(index, p)| {
                    let name = target_name(s.name, index, p);
                    lethe_core::ipc::ImportProfileView {
                        folder: p.folder.clone(),
                        exists: app.profiles.find_by_name(&name).is_some(),
                        name,
                        bookmarks: p.bookmarks,
                        history: p.history,
                    }
                })
                .collect();
            lethe_core::ipc::ImportSourceView {
                id: s.id.to_owned(),
                name: s.name.to_owned(),
                detail: s.detail,
                blocked: s.blocked,
                profiles,
            }
        })
        .collect();
    let current = app
        .profiles
        .get(app.profiles.active_id())
        .map(|p| p.name.clone())
        .unwrap_or_default();
    win.push_event(&Event::ImportSources {
        sources,
        current,
        room: lethe_core::profiles::MAX_PROFILES.saturating_sub(app.profiles.profiles.len()),
    });
}

/// Bring each chosen browser profile into the Lethe profile of its name, making it if needed.
/// Nothing already saved is changed, in this profile or any other.
fn import_into_profiles(
    app: &mut App,
    wid: WindowId,
    source: &str,
    folders: &[String],
    with_history: bool,
) {
    let Some(browser) = web_ops::browser_name(source) else {
        return;
    };
    let active = app.profiles.active_id().to_owned();
    // The history copy stays inside Lethe's own folder until removed.
    let scratch = app.settings_path.with_file_name("import-tmp");
    let (mut done, mut problems) = (Vec::new(), Vec::new());
    let (mut created, mut copy_here, mut added) = (0, false, 0);
    for (index, profile) in web_ops::browser_profiles(source).iter().enumerate() {
        if !folders.contains(&profile.folder) {
            continue;
        }
        let name = target_name(browser, index, profile);
        let items = match web_ops::profile_bookmarks(source, &profile.folder) {
            Ok(items) => items,
            Err(message) => {
                problems.push(format!("{name}: {message}"));
                continue;
            }
        };
        let id = match app.profiles.find_by_name(&name).map(|p| p.id.clone()) {
            Some(id) => id,
            None => match create_profile(app, &name, false, None) {
                Ok(id) => {
                    created += 1;
                    id
                }
                Err(e) => {
                    problems.push(format!("{name}: {}", e.message));
                    continue;
                }
            },
        };
        copy_here |= id != active
            && app.store.as_ref().is_some_and(|current| {
                items
                    .iter()
                    .any(|(_, _, url)| current.find_bookmark_by_url(url).ok().flatten().is_some())
            });
        let mut opened;
        let store = if id == active {
            app.store.as_mut()
        } else {
            opened = lethe_core::profiles::profile_dir(&app.base_dir, &id)
                .and_then(|dir| Store::open(dir.join("lethe.db")).ok());
            opened.as_mut()
        };
        let Some(store) = store else {
            problems.push(format!("{name}: its data could not be opened"));
            continue;
        };
        let (imported, ..) = merge_bookmarks(store, items, false);
        let mut visits = 0;
        if with_history && profile.history {
            let file = web_ops::profile_history_file(source, &profile.folder);
            match add_history(store, source, file.into_iter().collect(), &scratch) {
                Ok(count) => visits = count,
                Err(message) => problems.push(format!("{name}: {message}")),
            }
        }
        added += imported + visits;
        done.push(match (imported, visits) {
            (0, 0) => format!("{name} (nothing new)"),
            (0, _) => format!("{name} (history)"),
            (n, _) => format!("{name} ({n})"),
        });
    }
    push_profiles_all(app);
    bookmarks_changed(app);
    push_import_sources(app, wid);
    if let Some(win) = app.windows.get(&wid) {
        push_bookmarks_data(win, app.store.as_ref(), None, "");
    }
    let message = match (created, done.len()) {
        (_, 0) => "Nothing was imported".to_owned(),
        (0, _) if added == 0 => format!("Already up to date with {browser}"),
        (0, n) => format!("Imported into {n} profiles from {browser}"),
        (1, _) => format!("Created 1 profile from {browser}"),
        (n, _) => format!("Created {n} profiles from {browser}"),
    };
    let level = if done.is_empty() {
        ToastLevel::Warning
    } else {
        ToastLevel::Success
    };
    let mut detail = Vec::new();
    if !done.is_empty() {
        detail.push(format!(
            "{}. Switch from the profile chip in the sidebar.",
            done.join(", ")
        ));
    }
    if copy_here && let Some(here) = app.profiles.get(&active) {
        detail.push(format!(
            "{} still has its own copy. Remove it yourself if you no longer need it.",
            here.name
        ));
    }
    detail.extend(problems);
    if let Some(win) = app.windows.get(&wid) {
        win.push_event(&Event::Toast {
            level,
            message,
            detail: (!detail.is_empty()).then(|| detail.join(" ")),
        });
    }
}

fn bookmark_edit(
    app: &mut App,
    done: Option<Result<(), lethe_store::Error>>,
) -> Result<(), ErrorInfo> {
    bookmarks_changed(app);
    match done {
        Some(Err(e)) => {
            toast_all(
                app,
                ToastLevel::Warning,
                "Bookmarks not changed",
                Some(e.to_string()),
            );
            Err(err_info("bookmark_edit_failed", e))
        }
        _ => Ok(()),
    }
}

/// Show the tab already on that address, or open one. In the background the current tab stays.
fn open_bookmark(
    app: &mut App,
    wid: WindowId,
    url: String,
    background: bool,
    focused: bool,
) -> Result<(), ErrorInfo> {
    let Some(win) = app.windows.get_mut(&wid) else {
        return Ok(());
    };
    let current = win.tabs.active_id();
    let open = win.tabs.find_by_url(&url);
    match open {
        Some(tab) if !background => win.activate_tab(tab, &app.menu, focused)?,
        Some(_) => {}
        None => {
            win.open_tab(url, &app.menu, focused)
                .map_err(|e| err_info("bookmark_open_failed", e))?;
            if background && let Some(current) = current {
                win.activate_tab(current, &app.menu, focused)?;
            }
        }
    }
    app.mark_session_dirty();
    Ok(())
}

fn read_bookmarks_file(path: &Path) -> Result<Vec<(Vec<String>, String, String)>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read the file: {e}"))?;
    let items = lethe_core::backup::parse_bookmarks_html(&raw);
    if items.is_empty() {
        return Err("No bookmarks found in that file".into());
    }
    Ok(items
        .into_iter()
        .map(|item| (item.folders, item.title, item.url))
        .collect())
}

/// Bookmarks of every profile of Firefox, Zen and the like (U-26), each address once.
fn read_gecko_bookmarks(
    app: &App,
    source: &str,
) -> Result<Vec<(Vec<String>, String, String)>, String> {
    let name = web_ops::browser_name(source).unwrap_or(source);
    let files = web_ops::gecko_places_files(source);
    if files.is_empty() {
        return Err(format!("{name} has no bookmarks on this Mac"));
    }
    // The copy holds browsing data, so it stays inside Lethe's own folder until removed.
    let scratch = app.settings_path.with_file_name("import-tmp");
    let mut items = Vec::new();
    let mut read_any = false;
    for file in files {
        match lethe_store::import::read_firefox_bookmarks(&file, &scratch) {
            Ok(found) => {
                read_any = true;
                items.extend(found);
            }
            Err(e) => tracing::warn!(%e, "gecko bookmarks not read"),
        }
    }
    if !read_any {
        return Err(format!("Could not read {name}'s bookmarks"));
    }
    let mut seen = std::collections::HashSet::new();
    items.retain(|(_, _, url)| seen.insert(url.clone()));
    Ok(items)
}

fn history_unreadable(source: &str) -> &'static str {
    if web_ops::is_safari(source) {
        "History could not be read (Safari needs Full Disk Access)"
    } else {
        "History could not be read"
    }
}

fn import_history(app: &mut App, source: &str) -> Result<usize, String> {
    // The copy holds browsing history, so it stays inside Lethe's own folder until removed.
    let scratch = app.settings_path.with_file_name("import-tmp");
    let store = app.store.as_mut().ok_or(history_unreadable(source))?;
    add_history(store, source, web_ops::history_files(source), &scratch)
}

/// Read the history in `files` into `store`; returns how many addresses were added.
fn add_history(
    store: &mut Store,
    source: &str,
    files: Vec<PathBuf>,
    scratch: &Path,
) -> Result<usize, String> {
    use lethe_store::import::{HistoryFormat, read_history};
    let format = if web_ops::is_safari(source) {
        HistoryFormat::Safari
    } else if web_ops::is_gecko(source) {
        HistoryFormat::Firefox
    } else {
        HistoryFormat::Chromium
    };
    let mut visits = Vec::new();
    let mut read_any = false;
    for file in files {
        match read_history(format, &file, scratch, lethe_core::archive::now_ms()) {
            Ok(found) => {
                read_any = true;
                visits.extend(found);
            }
            Err(e) => tracing::warn!(%e, "history import failed"),
        }
    }
    if !read_any {
        return Err(history_unreadable(source).to_owned());
    }
    // Several profiles: newest first, each address once, within the same limit.
    visits.sort_by_key(|visit| std::cmp::Reverse(visit.visited_at_ms));
    let mut seen = std::collections::HashSet::new();
    visits.retain(|visit| seen.insert(visit.url.clone()));
    visits.truncate(lethe_store::import::MAX_VISITS);
    store.import_history(&visits).map_err(|e| {
        tracing::warn!(%e, "history import not saved");
        "History could not be saved".to_owned()
    })
}

pub fn handle_m3_m4_command(
    app: &mut App,
    wid: WindowId,
    cmd: Command,
    target: &EventLoopWindowTarget<Ev>,
) -> Option<Result<(), ErrorInfo>> {
    let focused = app.focused_window == Some(wid);
    match cmd {
        Command::PrivateWindowNew => {
            return Some(create_private_window(app, target));
        }
        Command::OpenPanel { panel, section } => {
            let store = app.store.as_ref();
            let settings = &app.settings;
            let ro = app.settings_read_only_version;
            let win = app.windows.get_mut(&wid)?;
            return Some(open_panel(
                win,
                store,
                settings,
                &app.permissions,
                ro,
                &panel,
                section.as_deref(),
            ));
        }
        Command::BookmarkPopoverOpen => {
            let store = app.store.as_ref();
            let settings = &app.settings;
            let ro = app.settings_read_only_version;
            let win = app.windows.get_mut(&wid)?;
            return Some(open_panel(
                win,
                store,
                settings,
                &app.permissions,
                ro,
                "add_bookmark",
                None,
            ));
        }
        Command::ArchivedTabsQuery { query } => {
            let win = app.windows.get(&wid)?;
            push_archived_tabs(win, app.store.as_ref(), &query);
            return Some(Ok(()));
        }
        Command::ArchivedTabRestore { id } => {
            let row = app
                .store
                .as_ref()
                .and_then(|s| s.take_archived_tab(id).ok().flatten());
            let win = app.windows.get_mut(&wid)?;
            let result = match row {
                Some(tab) => {
                    let opened = win.open_tab(tab.url.clone(), &app.menu, focused);
                    if opened.is_err()
                        && let Some(s) = &app.store
                    {
                        // Opening failed: put the row back so the tab is not lost.
                        let _ = s.archive_tab(&tab.url, &tab.title, tab.archived_at);
                    }
                    opened
                        .map(|_| ())
                        .map_err(|e| err_info("archived_restore_failed", e))
                }
                None => Ok(()),
            };
            push_archived_tabs(win, app.store.as_ref(), "");
            return Some(result);
        }
        Command::HistoryQuery { query } => {
            let win = app.windows.get(&wid)?;
            push_history(win, app.store.as_ref(), &query);
            return Some(Ok(()));
        }
        Command::HistoryDelete { id } => {
            if let Some(s) = &app.store {
                let _ = s.delete_history_entry(id);
                load_palette_from_store(s, &mut app.session_index);
            }
            if let Some(win) = app.windows.get(&wid) {
                push_history(win, app.store.as_ref(), "");
            }
            return Some(Ok(()));
        }
        Command::DataOverviewQuery => {
            if let Err(e) = app.windows.get(&wid)?.views.query_data_overview() {
                tracing::warn!(%e, "browsing data not read");
            }
            return Some(Ok(()));
        }
        Command::SiteDataRemove { site } => {
            if let Err(e) = app.windows.get(&wid)?.views.remove_site_data(site) {
                tracing::warn!(%e, "site data not removed");
            }
            return Some(Ok(()));
        }
        Command::ClearData {
            range,
            history,
            cache,
            cookies,
            passwords,
        } => {
            let r = match range.as_str() {
                "hour" => ClearRange::Hour,
                "day" => ClearRange::Day,
                "week" => ClearRange::Week,
                _ => ClearRange::All,
            };
            if history && let Some(s) = &app.store {
                let _ = s.clear_history(r);
                load_palette_from_store(s, &mut app.session_index);
            }
            if (cache || cookies)
                && let Some(win) = app.windows.get(&wid)
            {
                let since = r
                    .cutoff_ms(lethe_store::now_epoch_ms())
                    .map_or(0.0, |ms| (ms as f64) / 1000.0);
                let _ = win.views.clear_website_data(since, cache, cookies);
            }
            // Saved passwords have no time range: the switch removes all of this profile's.
            let passwords_failed = passwords
                && lethe_platform_macos::keychain::KeychainStore::new(app.profiles.active_id())
                    .delete_all()
                    .is_err();
            if let Some(win) = app.windows.get(&wid) {
                push_history(win, app.store.as_ref(), "");
                push_site_info(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    &app.permissions,
                    None,
                );
                if passwords_failed {
                    win.push_event(&Event::Toast {
                        level: ToastLevel::Warning,
                        message: "Saved passwords were not removed".into(),
                        detail: Some("The system password store refused access.".into()),
                    });
                    return Some(Ok(()));
                }
                win.push_event(&Event::Toast {
                    level: ToastLevel::Success,
                    message: "Browsing data cleared".into(),
                    detail: None,
                });
            }
            return Some(Ok(()));
        }
        Command::BookmarkSave {
            title,
            url,
            folder_id,
            new_folder,
        } => {
            if let Some(s) = &app.store {
                let fid = new_folder
                    .as_deref()
                    .and_then(|n| s.create_bookmark_folder(n).ok())
                    .or(folder_id);
                if let Ok(saved) = s.save_bookmark(&url, &title, fid)
                    && let Some(folder) = saved.folder_id
                {
                    let _ = s.set_ui_state(LAST_FOLDER, &folder.to_string());
                }
            }
            bookmarks_changed(app);
            if let Some(win) = app.windows.get(&wid) {
                push_bookmark_status(win, app.store.as_ref());
                push_bookmarks_data(win, app.store.as_ref(), None, "");
                win.push_event(&Event::Toast {
                    level: ToastLevel::Success,
                    message: "Bookmark saved".into(),
                    detail: Some(title),
                });
            }
            return Some(Ok(()));
        }
        Command::BookmarkRemove { id, url } => {
            if let Some(s) = &app.store {
                if let Some(bid) = id {
                    let _ = s.remove_bookmark(bid);
                } else if let Some(u) = url {
                    let _ = s.remove_bookmark_by_url(&u);
                }
            }
            bookmarks_changed(app);
            if let Some(win) = app.windows.get(&wid) {
                push_bookmark_status(win, app.store.as_ref());
                push_bookmarks_data(win, app.store.as_ref(), None, "");
            }
            return Some(Ok(()));
        }
        Command::BookmarksQuery { folder_id, query } => {
            if let Some(win) = app.windows.get(&wid) {
                push_bookmarks_data(win, app.store.as_ref(), folder_id, &query);
            }
            return Some(Ok(()));
        }
        Command::BookmarkTreeQuery => {
            if let Some(win) = app.windows.get(&wid) {
                push_bookmark_tree(win, app.store.as_ref());
            }
            return Some(Ok(()));
        }
        Command::BookmarkTreeView { expanded, open } => {
            // A private window leaves no trace.
            if app.windows.get(&wid).is_some_and(|w| !w.private)
                && let Some(s) = &app.store
            {
                let open: Vec<String> = open.iter().take(500).map(i64::to_string).collect();
                let _ = s.set_ui_state(SECTION_OPEN, if expanded { "1" } else { "0" });
                let _ = s.set_ui_state(OPEN_FOLDERS, &open.join(","));
            }
            return Some(Ok(()));
        }
        Command::BookmarkOpen { id, background } => {
            let url = app
                .store
                .as_ref()
                .and_then(|s| s.list_bookmarks(None, "").ok())
                .and_then(|all| all.into_iter().find(|b| b.id == id))
                .map(|b| b.url);
            let Some(url) = url else {
                return Some(Ok(()));
            };
            return Some(open_bookmark(app, wid, url, background, focused));
        }
        Command::BookmarkRename { id, title } => {
            let done = app.store.as_ref().map(|s| s.rename_bookmark(id, &title));
            return Some(bookmark_edit(app, done));
        }
        Command::BookmarkMove {
            id,
            folder_id,
            before,
        } => {
            let done = app
                .store
                .as_ref()
                .map(|s| s.move_bookmark(id, folder_id, before));
            return Some(bookmark_edit(app, done));
        }
        Command::BookmarkFolderNew { parent, name } => {
            let done = app
                .store
                .as_ref()
                .map(|s| s.create_bookmark_folder_in(parent, &name).map(|_| ()));
            return Some(bookmark_edit(app, done));
        }
        Command::BookmarkFolderRename { id, name } => {
            let done = app
                .store
                .as_ref()
                .map(|s| s.rename_bookmark_folder(id, &name));
            return Some(bookmark_edit(app, done));
        }
        Command::BookmarkFolderMove { id, parent, before } => {
            let done = app
                .store
                .as_ref()
                .map(|s| s.move_bookmark_folder(id, parent, before));
            return Some(bookmark_edit(app, done));
        }
        Command::BookmarkFolderDelete { id } => {
            let done = app.store.as_ref().map(|s| s.delete_bookmark_folder(id));
            return Some(bookmark_edit(app, done));
        }
        Command::ImportSourcesQuery => {
            push_import_sources(app, wid);
            return Some(Ok(()));
        }
        Command::ImportProfiles {
            source,
            folders,
            history,
        } => {
            import_into_profiles(app, wid, &source, &folders, history);
            return Some(Ok(()));
        }
        Command::BookmarkFoldersRemoveEmpty => {
            let removed = app.store.as_ref().map(Store::remove_empty_bookmark_folders);
            bookmarks_changed(app);
            if let Some(win) = app.windows.get(&wid) {
                push_bookmarks_data(win, app.store.as_ref(), None, "");
                if let Some(Ok(count)) = removed {
                    win.push_event(&Event::Toast {
                        level: ToastLevel::Success,
                        message: format!(
                            "Removed {count} empty {}",
                            if count == 1 { "folder" } else { "folders" }
                        ),
                        detail: None,
                    });
                }
            }
            return Some(Ok(()));
        }
        Command::BookmarksImport {
            source,
            history,
            restore,
        } => {
            import_from_browser(app, wid, &source, history, restore);
            return Some(Ok(()));
        }
        Command::DownloadsQuery => {
            if let Some(win) = app.windows.get(&wid) {
                push_downloads(win, app.store.as_ref());
            }
            return Some(Ok(()));
        }
        Command::DownloadShowInFinder { id } => {
            if let Some(dl) = app
                .store
                .as_ref()
                .and_then(|s| s.list_downloads().ok())
                .and_then(|v| v.into_iter().find(|d| d.id == id))
            {
                let _ = web_ops::show_in_finder(&dl.target_path);
            }
            return Some(Ok(()));
        }
        Command::DownloadOpen {
            id,
            confirmed_executable,
        } => {
            if let Some(dl) = app
                .store
                .as_ref()
                .and_then(|s| s.list_downloads().ok())
                .and_then(|v| v.into_iter().find(|d| d.id == id))
            {
                if app.settings.downloads.warn_executables
                    && !confirmed_executable
                    && blocker::is_executable_filename(&dl.filename)
                {
                    if let Some(win) = app.windows.get(&wid) {
                        win.push_event(&Event::ExecutableDownloadPrompt {
                            id: dl.id,
                            filename: dl.filename,
                            path: dl.target_path,
                        });
                    }
                } else {
                    let _ = web_ops::open_downloaded_file(&dl.target_path);
                }
            }
            return Some(Ok(()));
        }
        Command::DownloadRetry { id } | Command::DownloadResume { id } => {
            app.resume_download(wid, id);
            return Some(Ok(()));
        }
        Command::DownloadPause { id } => {
            app.pause_download(wid, id);
            return Some(Ok(()));
        }
        Command::DownloadCancel { id } => {
            app.cancel_download(wid, id);
            return Some(Ok(()));
        }
        Command::BackupExport => {
            let Some(base) = lethe_platform_macos::choose_export_folder() else {
                return Some(Ok(()));
            };
            match export_backup(app, &base) {
                Ok((dir, count)) => toast_all(
                    app,
                    ToastLevel::Success,
                    "Backup saved",
                    Some(format!(
                        "{count} bookmarks and settings in {}",
                        dir.display()
                    )),
                ),
                Err(msg) => toast_all(app, ToastLevel::Error, "Export failed", Some(msg)),
            }
            return Some(Ok(()));
        }
        Command::BackupImport => {
            let Some(path) = lethe_platform_macos::choose_backup_file() else {
                return Some(Ok(()));
            };
            match import_backup_file(app, &path) {
                Ok(message) => {
                    for win in app.windows.values() {
                        push_bookmarks_data(win, app.store.as_ref(), None, "");
                    }
                    toast_all(app, ToastLevel::Success, &message, None);
                }
                Err(msg) => toast_all(app, ToastLevel::Error, "Import failed", Some(msg)),
            }
            return Some(Ok(()));
        }
        Command::ProfilesQuery => {
            let win = app.windows.get(&wid)?;
            push_profiles(win, &app.profiles, app.profiles_supported);
            return Some(Ok(()));
        }
        Command::ProfileCreate {
            name,
            copy_bookmarks,
            icon,
            color,
        } => {
            let result = create_profile(app, &name, copy_bookmarks, icon.as_deref().zip(color));
            push_profiles_all(app);
            if result.is_ok() {
                profile_toast(app, ToastLevel::Success, "Profile created", Some(name));
            }
            return Some(result.map(|_| ()));
        }
        Command::ProfileAppearanceSet { id, icon, color } => {
            let mut candidate = app.profiles.clone();
            if let Err(e) = candidate.set_appearance(&id, &icon, color) {
                return Some(Err(err_info("profile_appearance_failed", e)));
            }
            if let Err(e) = candidate.save_atomic(&app.profiles_path) {
                return Some(Err(err_info("profile_appearance_failed", e)));
            }
            app.profiles = candidate;
            push_profiles_all(app);
            return Some(Ok(()));
        }
        Command::ProfileSwitch { id } => {
            return Some(switch_profile(app, &id));
        }
        Command::ProfileDelete { id, confirmed } => {
            if !confirmed {
                return Some(Err(err_info(
                    "profile_delete_unconfirmed",
                    "Deleting a profile needs confirmation",
                )));
            }
            let mut candidate = app.profiles.clone();
            let removed = match candidate.delete(&id) {
                Ok(p) => p,
                Err(e) => return Some(Err(err_info("profile_delete_failed", e))),
            };
            if let Err(e) = candidate.save_atomic(&app.profiles_path) {
                return Some(Err(err_info("profile_delete_failed", e)));
            }
            app.profiles = candidate;
            if let Some(dir) = lethe_core::profiles::profile_dir(&app.base_dir, &removed.id)
                && removed.id != lethe_core::profiles::DEFAULT_PROFILE_ID
                && let Err(e) = std::fs::remove_dir_all(&dir)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%e, "could not remove profile folder");
            }
            if let Some(store_id) = lethe_core::profiles::data_store_identifier(&removed.id) {
                lethe_platform_macos::remove_profile_data_store(store_id);
            }
            if let Err(e) =
                lethe_platform_macos::keychain::KeychainStore::new(&removed.id).delete_all()
            {
                tracing::warn!(%e, "could not remove the profile's saved passwords");
            }
            push_profiles_all(app);
            profile_toast(app, ToastLevel::Info, "Profile deleted", Some(removed.name));
            return Some(Ok(()));
        }
        Command::DownloadsChooseFolder => {
            if app.settings_read_only_version.is_some() {
                return Some(Ok(()));
            }
            let home = std::env::var_os("HOME").map(PathBuf::from);
            let start = home
                .as_deref()
                .and_then(|h| app.settings.downloads.resolve_directory(h));
            if let Some(dir) = lethe_platform_macos::choose_folder(start.as_deref())
                && let Some(text) = dir.to_str()
            {
                app.settings.downloads.directory = text.to_owned();
                let _ = app.settings.save_atomic(&app.settings_path);
                apply_platform_settings(&app.settings);
            }
            if let Some(win) = app.windows.get(&wid) {
                push_settings_state(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    app.settings_read_only_version,
                );
            }
            return Some(Ok(()));
        }
        Command::DownloadsClear => {
            if app.windows.get(&wid).is_some_and(|w| w.private) {
                app.downloads
                    .private
                    .borrow_mut()
                    .retain(|d| matches!(d.state, DownloadState::Active | DownloadState::Paused));
            }
            if let Some(s) = &app.store {
                let _ = s.clear_completed_downloads();
            }
            if let Some(win) = app.windows.get(&wid) {
                push_downloads(win, app.store.as_ref());
            }
            return Some(Ok(()));
        }
        Command::SiteInfoQuery => {
            if let Some(win) = app.windows.get(&wid) {
                push_site_info(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    &app.permissions,
                    None,
                );
            }
            return Some(Ok(()));
        }
        Command::SitePermissionSet {
            origin,
            permission,
            decision,
        } => {
            if let Some(kind) = PermissionKind::parse(&permission) {
                let private = app.windows.get(&wid).is_some_and(|w| w.private);
                app.permissions.set(
                    app.store.as_ref(),
                    private,
                    &origin,
                    kind,
                    PermissionDecision::parse(&decision),
                );
            }
            if let Some(win) = app.windows.get(&wid) {
                push_site_info(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    &app.permissions,
                    None,
                );
            }
            return Some(Ok(()));
        }
        Command::SiteBlockerToggle { host, enabled } => {
            if let Some(s) = &app.store {
                let _ = s.set_blocker_exempt(&host, !enabled);
            }
            if let Some(win) = app.windows.get(&wid) {
                if let Some(tab) = win.target_tab_id() {
                    let _ = win
                        .views
                        .sync_tab_blocker(tab, app.settings.privacy.content_blocking && enabled);
                    let _ = win.views.reload_tab(tab);
                }
                push_site_info(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    &app.permissions,
                    None,
                );
            }
            return Some(Ok(()));
        }
        Command::SiteZoomStep { delta_pct } => {
            let store = app.store.as_ref();
            let settings = &app.settings;
            if let Some(win) = app.windows.get_mut(&wid) {
                step_zoom(win, store, settings.sites.default_zoom, None, delta_pct);
                push_site_info(win, store, settings, &app.permissions, None);
            }
            return Some(Ok(()));
        }
        Command::SiteZoomReset => {
            let store = app.store.as_ref();
            let settings = &app.settings;
            if let Some(win) = app.windows.get_mut(&wid) {
                let default_pct = settings.sites.default_zoom;
                step_zoom(win, store, default_pct, Some(default_pct), 0);
                push_site_info(win, store, settings, &app.permissions, None);
            }
            return Some(Ok(()));
        }
        Command::SitesQuery => {
            if let Some(win) = app.windows.get(&wid) {
                push_sites(
                    win,
                    app.store.as_ref(),
                    app.settings.sites.default_zoom_factor(),
                );
            }
            return Some(Ok(()));
        }
        Command::SiteReset { origin } => {
            if let Some(s) = &app.store {
                let _ = s.reset_site(&origin);
                let host = url::Url::parse(&origin)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned));
                if let Some(host) = host {
                    let _ = s.set_blocker_exempt(&host, false);
                }
            }
            reset_site_zoom_in_tabs(app, &origin);
            if let Some(win) = app.windows.get(&wid) {
                push_sites(
                    win,
                    app.store.as_ref(),
                    app.settings.sites.default_zoom_factor(),
                );
            }
            return Some(Ok(()));
        }
        Command::SiteBlockerSet { host, enabled } => {
            if let Some(s) = &app.store {
                let _ = s.set_blocker_exempt(&host, !enabled);
            }
            let on = app.settings.privacy.content_blocking && enabled;
            for win in app.windows.values() {
                let (tabs, _) = win.tabs.snapshot();
                for tab in tabs {
                    if origin_and_host(&tab.url).1 == host {
                        let _ = win.views.sync_tab_blocker(tab.id, on);
                        let _ = win.views.reload_tab(tab.id);
                    }
                }
            }
            if let Some(win) = app.windows.get(&wid) {
                push_sites(
                    win,
                    app.store.as_ref(),
                    app.settings.sites.default_zoom_factor(),
                );
            }
            return Some(Ok(()));
        }
        Command::SiteZoomClear { origin } => {
            let default = app.settings.sites.default_zoom_factor();
            if let Some(s) = &app.store {
                let _ = s.set_site_zoom_from(&origin, default, default);
            }
            reset_site_zoom_in_tabs(app, &origin);
            if let Some(win) = app.windows.get(&wid) {
                push_sites(
                    win,
                    app.store.as_ref(),
                    app.settings.sites.default_zoom_factor(),
                );
            }
            return Some(Ok(()));
        }
        Command::PermissionPromptRespond {
            request_id,
            decision,
        } => {
            app.respond_permission(request_id, &decision);
            return Some(Ok(()));
        }
        Command::PagePrint => {
            if let Some(win) = app.windows.get(&wid)
                && let Some(active) = win.target_tab_id()
            {
                let _ = win.views.print_tab(active);
            }
            return Some(Ok(()));
        }
        Command::PageSave => {
            if let Some(win) = app.windows.get(&wid)
                && let Some(active) = win.target_tab_id()
            {
                let _ = win.views.capture_tab_html(active);
            }
            return Some(Ok(()));
        }
        Command::PageViewSource => {
            if let Some(win) = app.windows.get(&wid)
                && let Some(tab) = win.target_tab()
            {
                let _ = win.views.capture_tab_source(tab.id, tab.url.clone());
            }
            return Some(Ok(()));
        }
        Command::CopyText { text } => {
            if let Some(win) = app.windows.get(&wid) {
                match web_ops::copy_to_clipboard(&text) {
                    Ok(()) => win.push_event(&Event::Toast {
                        level: ToastLevel::Success,
                        message: "Link copied".into(),
                        detail: None,
                    }),
                    Err(e) => win.push_event(&Event::Toast {
                        level: ToastLevel::Error,
                        message: "Copy failed".into(),
                        detail: Some(e),
                    }),
                }
            }
            return Some(Ok(()));
        }
        Command::ShareAction { service } => {
            if let Some(win) = app.windows.get(&wid)
                && let Some(tab) = win.target_tab()
            {
                match service.as_str() {
                    "copy_link" => match web_ops::copy_to_clipboard(&tab.url) {
                        Ok(()) => win.push_event(&Event::Toast {
                            level: ToastLevel::Success,
                            message: "Link copied".into(),
                            detail: None,
                        }),
                        Err(e) => win.push_event(&Event::Toast {
                            level: ToastLevel::Error,
                            message: "Copy failed".into(),
                            detail: Some(e),
                        }),
                    },
                    "copy_markdown" => {
                        let md = format!("[{}]({})", tab.title, tab.url);
                        match web_ops::copy_to_clipboard(&md) {
                            Ok(()) => win.push_event(&Event::Toast {
                                level: ToastLevel::Success,
                                message: "Markdown link copied".into(),
                                detail: None,
                            }),
                            Err(e) => win.push_event(&Event::Toast {
                                level: ToastLevel::Error,
                                message: "Copy failed".into(),
                                detail: Some(e),
                            }),
                        }
                    }
                    "mail" => {
                        let subj = web_ops::percent_encode(&tab.title);
                        let body = web_ops::percent_encode(&tab.url);
                        let _ =
                            web_ops::open_os_target(&format!("mailto:?subject={subj}&body={body}"));
                    }
                    "messages" => {
                        let body = web_ops::percent_encode(&tab.url);
                        let _ = web_ops::open_os_target(&format!("sms:&body={body}"));
                    }
                    "airdrop" => {
                        if let Err(err) =
                            web_ops::share_via_macos("com.apple.share.AirDrop.send", &tab.url)
                        {
                            win.push_event(&Event::Toast {
                                level: ToastLevel::Warning,
                                message: "AirDrop unavailable".into(),
                                detail: Some(err),
                            });
                        }
                    }
                    "qr" => {
                        let mat = qr::encode_url_qr(&tab.url);
                        win.push_event(&Event::ShareQrCode {
                            url: tab.url.clone(),
                            title: tab.title.clone(),
                            size: mat.size,
                            path_d: mat.path_d,
                        });
                    }
                    _ => {}
                }
            }
            return Some(Ok(()));
        }
        Command::SettingsQuery => {
            if let Some(win) = app.windows.get(&wid) {
                push_settings_state(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    app.settings_read_only_version,
                );
            }
            return Some(Ok(()));
        }
        Command::SettingsUpdate { patch } => {
            if app.settings_read_only_version.is_none() {
                apply_settings_patch(&mut app.settings, &patch);
                let _ = app.settings.save_atomic(&app.settings_path);
                if patch
                    .get("general")
                    .and_then(|g| g.get("home_page"))
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| !lethe_core::is_home_page(v))
                {
                    toast_all(
                        app,
                        ToastLevel::Error,
                        "Home page not saved",
                        Some("Enter a web address.".into()),
                    );
                }
                if patch.get("sidebar").is_some() {
                    app.apply_tab_preferences();
                    refresh_update_banner(app);
                }
                if patch
                    .get("general")
                    .and_then(|g| g.get("spellcheck"))
                    .is_some()
                {
                    let on = app.settings.general.spellcheck;
                    for win in app.windows.values() {
                        for tab in win.tabs.snapshot().0 {
                            let _ = win.views.set_page_spellcheck(tab.id, on);
                        }
                    }
                }
                if patch
                    .get("general")
                    .and_then(|g| g.get("developer_mode"))
                    .is_some()
                {
                    app.apply_developer_mode();
                }
                if patch
                    .get("sites")
                    .and_then(|x| x.get("default_zoom"))
                    .is_some()
                {
                    apply_default_zoom(app);
                }
                if patch.get("privacy").is_some() {
                    let youtube = app.settings.privacy.youtube_ads_blocked();
                    if lethe_platform_macos::youtube_ads::set_enabled(youtube) {
                        for win in app.windows.values() {
                            win.views.set_youtube_ads_blocked(youtube);
                        }
                    }
                    apply_platform_settings(&app.settings);
                    apply_crash_reporting(app.settings.privacy.crash_reports, &app.settings_path);
                }
                if patch.get("downloads").is_some() {
                    apply_platform_settings(&app.settings);
                    if cleanup_download_list(app.store.as_ref(), &app.settings) {
                        for win in app.windows.values() {
                            push_downloads(win, app.store.as_ref());
                        }
                    }
                }
                if let Some(g) = patch.get("privacy").and_then(|p| p.get("content_blocking"))
                    && g.is_boolean()
                {
                    let enabled = app.settings.privacy.content_blocking;
                    for win in app.windows.values_mut() {
                        win.content_blocking = enabled;
                        if let Some(tab) = win.target_tab_id() {
                            let _ = win.views.sync_tab_blocker(tab, enabled);
                        }
                    }
                }
                if patch
                    .get("appearance")
                    .and_then(|a| a.get("address_bar_position"))
                    .is_some()
                {
                    let top =
                        app.settings.appearance.address_bar_position == AddressBarPosition::Top;
                    for win in app.windows.values_mut() {
                        win.address_top = top;
                        let _ = win.apply_sidebar_layout(None);
                    }
                }
                if patch
                    .get("sidebar")
                    .and_then(|s| s.get("auto_hide"))
                    .is_some()
                {
                    let auto_collapsed = app.settings.sidebar.auto_hide != SidebarAutoHide::Never;
                    app.menu.set_sidebar_toggle_enabled(auto_collapsed);
                    for win in app.windows.values_mut() {
                        win.sidebar_collapsed = auto_collapsed;
                        win.sidebar_locked = !auto_collapsed;
                        win.sidebar_peeking = false;
                        let _ = win.apply_sidebar_layout(Some(&app.ui_prefs_path));
                    }
                }
            }
            if let Some(win) = app.windows.get(&wid) {
                push_settings_state(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    app.settings_read_only_version,
                );
            }
            return Some(Ok(()));
        }
        Command::SearchEngineAdd { name, url_template } => {
            if let Some(s) = &app.store {
                match s.add_custom_search_engine(&name, &url_template) {
                    Ok(_) => {
                        if let Some(win) = app.windows.get(&wid) {
                            win.push_event(&Event::Toast {
                                level: ToastLevel::Success,
                                message: "Search engine added".into(),
                                detail: Some(name),
                            });
                        }
                    }
                    Err(e) => {
                        if let Some(win) = app.windows.get(&wid) {
                            win.push_event(&Event::Toast {
                                level: ToastLevel::Error,
                                message: "Invalid search engine".into(),
                                detail: Some(e.to_string()),
                            });
                        }
                    }
                }
            }
            if let Some(win) = app.windows.get(&wid) {
                push_settings_state(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    app.settings_read_only_version,
                );
            }
            return Some(Ok(()));
        }
        Command::SearchEngineSetDefault { keyword } => {
            if let Some(s) = &app.store {
                let _ = s.set_default_search_engine(&keyword);
                set_newtab_search(&s.default_search_template());
            }
            app.settings.search.default_engine = keyword;
            if app.settings_read_only_version.is_none() {
                let _ = app.settings.save_atomic(&app.settings_path);
            }
            if let Some(win) = app.windows.get(&wid) {
                push_settings_state(
                    win,
                    app.store.as_ref(),
                    &app.settings,
                    app.settings_read_only_version,
                );
            }
            return Some(Ok(()));
        }
        Command::CheckForUpdates => {
            if let Some(win) = app.windows.get(&wid) {
                let current = format!("You have Lethe v{APP_VERSION}.");
                match RELEASE_REPO {
                    None => win.push_event(&Event::Toast {
                        level: ToastLevel::Info,
                        message: "Update checks aren't available in this build".into(),
                        detail: Some(current),
                    }),
                    Some(_) if !app.settings.updates.check_enabled => {
                        win.push_event(&Event::Toast {
                            level: ToastLevel::Warning,
                            message: "Update check is opt-in (disabled)".into(),
                            detail: Some(
                                "Enable opt-in update checks in About to allow network checks."
                                    .into(),
                            ),
                        });
                    }
                    Some(_) => {
                        app.quiet_update_check = false;
                        if let Some(url) = release_api() {
                            win.views.fetch_latest_release(&url);
                        }
                        win.push_event(&Event::Toast {
                            level: ToastLevel::Info,
                            message: "Checking for updates…".into(),
                            detail: None,
                        });
                    }
                }
            }
            return Some(Ok(()));
        }
        Command::UpdateBannerOpen => {
            if let Some(url) = release_page() {
                app.open_external_link(&url);
            }
            return Some(Ok(()));
        }
        Command::UpdateBannerDismiss => {
            app.updates.dismiss();
            save_update_state(app);
            refresh_update_banner(app);
            return Some(Ok(()));
        }
        Command::LicensesQuery => {
            if let Some(win) = app.windows.get(&wid) {
                win.push_event(&Event::Licenses {
                    text: THIRD_PARTY_LICENSES.to_owned(),
                });
            }
            return Some(Ok(()));
        }
        Command::SetDefaultBrowser => {
            let asked = web_ops::request_default_browser();
            if !asked {
                // Not the installed app (a development run): the person picks it by hand.
                let _ = web_ops::open_os_target(
                    "x-apple.systempreferences:com.apple.Desktop-Settings.extension",
                );
            }
            if let Some(win) = app.windows.get(&wid) {
                win.push_event(&Event::Toast {
                    level: ToastLevel::Info,
                    message: if asked {
                        "Confirm in the macOS dialog".into()
                    } else {
                        "Select Lethe in macOS System Settings".into()
                    },
                    detail: None,
                });
            }
            return Some(Ok(()));
        }
        Command::SplitToggle => {
            if let Some(win) = app.windows.get_mut(&wid) {
                return Some(toggle_split_view(win, &app.menu, focused));
            }
            return Some(Ok(()));
        }
        Command::SplitFocusPane { pane } => {
            if let Some(win) = app.windows.get_mut(&wid)
                && win.split_active
            {
                win.split_focused_pane = if pane == 2 { 2 } else { 1 };
                if let Some(target_id) = win.target_tab_id() {
                    let _ = win.views.focus_tab(target_id);
                }
                win.push_split_state();
                win.sync_chrome(&app.menu, focused);
            }
            return Some(Ok(()));
        }
        Command::PipToggle => {
            if let Some(win) = app.windows.get(&wid)
                && let Some(active) = win.target_tab_id()
            {
                let _ = win.views.request_pip(active);
            }
            return Some(Ok(()));
        }
        cmd @ (Command::PasswordsQuery
        | Command::PasswordPut { .. }
        | Command::PasswordDelete { .. }
        | Command::PasswordReveal { .. }
        | Command::PasswordCopy { .. }
        | Command::PasswordFill { .. }
        | Command::PasswordSaveDecide { .. }
        | Command::PasswordNeverRemove { .. }
        | Command::PasswordsImportChoose
        | Command::PasswordsImportConfirm
        | Command::PasswordsImportCancel
        | Command::PasswordsImportReveal
        | Command::PasswordsImportTrash) => {
            return Some(crate::passwords::handle_command(app, wid, cmd));
        }
        Command::OnboardingFinish => {
            app.settings.general.onboarding_done = true;
            if app.settings_read_only_version.is_none() {
                let _ = app.settings.save_atomic(&app.settings_path);
            }
            return Some(Ok(()));
        }
        Command::CrashReportSend => {
            let report = crash_report_path(&app.settings_path);
            let sent = report.with_file_name("crash-report-last-sent.txt");
            // Mail reads the attachment later, so the file is moved aside, not deleted.
            if std::fs::rename(&report, &sent).is_ok()
                && let Err(e) = web_ops::compose_mail(
                    CRASH_REPORT_EMAIL,
                    &format!("Lethe {APP_VERSION} crash report"),
                    "A crash report from Lethe is attached. Add what you were doing, if you like.",
                    &sent,
                )
                && let Some(win) = app.windows.get(&wid)
            {
                win.push_event(&Event::Toast {
                    level: ToastLevel::Warning,
                    message: "Could not open a mail draft".into(),
                    detail: Some(format!("{e}. The report is saved at {}", sent.display())),
                });
            }
            return Some(Ok(()));
        }
        Command::CrashReportDiscard => {
            let _ = std::fs::remove_file(crash_report_path(&app.settings_path));
            return Some(Ok(()));
        }
        Command::TaskStatsQuery => {
            let perf = app.settings.performance.clone();
            if let Some(win) = app.windows.get_mut(&wid) {
                win.push_task_stats(&perf, std::time::Instant::now());
            }
            return Some(Ok(()));
        }
        Command::TaskSleep { tab } => {
            if let Some(win) = app.windows.get_mut(&wid) {
                win.request_manual_sleep(tab, std::time::Instant::now());
            }
            return Some(Ok(()));
        }
        Command::TaskWakeAll => {
            if let Some(win) = app.windows.get_mut(&wid) {
                win.wake_all_tabs();
                win.sync_chrome(&app.menu, focused);
            }
            return Some(Ok(()));
        }
        Command::TabMemoryQuery { tab } => {
            if app.settings.performance.memory_on_hover
                && let Some(win) = app.windows.get(&wid)
                && let Some(sample) = win.views.tab_process_sample(tab)
            {
                win.push_event(&Event::TabMemory {
                    tab,
                    bytes: sample.footprint_bytes,
                });
            }
            return Some(Ok(()));
        }
        Command::TabDiscard { tab } => {
            if let Some(win) = app.windows.get_mut(&wid)
                && win.tabs.active_id() != Some(tab)
            {
                win.tabs.set_discarded(tab, true);
                let _ = win.views.discard_tab(tab);
                win.sync_chrome(&app.menu, focused);
            }
            return Some(Ok(()));
        }
        _ => {}
    }
    None
}

fn apply_settings_patch(s: &mut Settings, patch: &serde_json::Value) {
    if let Some(g) = patch.get("general") {
        if let Some(v) = g.get("startup").and_then(|x| x.as_str()) {
            s.general.startup = match v {
                "newtab" => StartupBehavior::Newtab,
                "home" => StartupBehavior::Home,
                _ => StartupBehavior::Restore,
            };
        }
        if let Some(v) = g.get("home_page").and_then(|x| x.as_str())
            && lethe_core::is_home_page(v)
        {
            s.general.home_page = v.trim().to_owned();
        }
        if let Some(v) = g.get("open_links_in").and_then(|x| x.as_str()) {
            s.general.open_links_in = if v == "current_tab" {
                OpenLinksIn::CurrentTab
            } else {
                OpenLinksIn::NewTab
            };
        }
        if let Some(b) = g.get("spellcheck").and_then(|x| x.as_bool()) {
            s.general.spellcheck = b;
        }
        if let Some(b) = g.get("developer_mode").and_then(|x| x.as_bool()) {
            s.general.developer_mode = b;
        }
    }
    if let Some(a) = patch.get("appearance") {
        if let Some(v) = a.get("density").and_then(|x| x.as_str()) {
            s.appearance.density = if v == "compact" {
                Density::Compact
            } else {
                Density::Comfortable
            };
        }
        // The address bar always sits in the header above the page; a patch for its position is ignored.
        if let Some(b) = a.get("show_full_url").and_then(|x| x.as_bool()) {
            s.appearance.show_full_url = b;
        }
    }
    if let Some(sites) = patch.get("sites") {
        if let Some(v) = sites.get("default_zoom").and_then(|x| x.as_u64()) {
            s.sites.default_zoom =
                lethe_core::settings::normalize_zoom_pct(u16::try_from(v).unwrap_or(u16::MAX));
        }
        let get = |k: &str| sites.get(k).and_then(|x| x.as_bool());
        if let Some(b) = get("block_camera") {
            s.sites.block_camera = b;
        }
        if let Some(b) = get("block_microphone") {
            s.sites.block_microphone = b;
        }
        if let Some(b) = get("block_location") {
            s.sites.block_location = b;
        }
    }
    if let Some(sb) = patch.get("sidebar") {
        if let Some(v) = sb.get("auto_hide").and_then(|x| x.as_str()) {
            s.sidebar.auto_hide = match v {
                "on_hover" | "always" => SidebarAutoHide::OnHover,
                _ => SidebarAutoHide::Never,
            };
        }
        if let Some(b) = sb.get("confirm_close_many_tabs").and_then(|x| x.as_bool()) {
            s.sidebar.confirm_close_many_tabs = b;
        }
        if let Some(b) = sb.get("auto_pip").and_then(|x| x.as_bool()) {
            s.sidebar.auto_pip = b;
        }
        if let Some(b) = sb.get("pinned_links_new_tab").and_then(|x| x.as_bool()) {
            s.sidebar.pinned_links_new_tab = b;
        }
        if let Some(v) = sb.get("close_behavior").and_then(|x| x.as_str()) {
            s.sidebar.close_behavior = match v {
                "previous" => TabCloseBehavior::Previous,
                "none" => TabCloseBehavior::None,
                _ => TabCloseBehavior::Next,
            };
        }
    }
    if let Some(p) = patch.get("privacy") {
        if let Some(b) = p.get("content_blocking").and_then(|x| x.as_bool()) {
            s.privacy.content_blocking = b;
        }
        if let Some(b) = p.get("block_youtube_ads").and_then(|x| x.as_bool()) {
            s.privacy.block_youtube_ads = b;
        }
        if let Some(b) = p.get("https_first").and_then(|x| x.as_bool()) {
            s.privacy.https_first = b;
        }
        if let Some(b) = p.get("crash_reports").and_then(|x| x.as_bool()) {
            s.privacy.crash_reports = b;
        }
    }
    if let Some(b) = patch
        .get("passwords")
        .and_then(|p| p.get("offer_to_save"))
        .and_then(|x| x.as_bool())
    {
        s.passwords.offer_to_save = b;
    }
    if let Some(p) = patch.get("performance") {
        if let Some(b) = p.get("memory_on_hover").and_then(|x| x.as_bool()) {
            s.performance.memory_on_hover = b;
        }
        if let Some(b) = p.get("sleep_enabled").and_then(|x| x.as_bool()) {
            s.performance.sleep_enabled = b;
        }
        if let Some(m) = p.get("sleep_after_minutes").and_then(|x| x.as_u64()) {
            s.performance.sleep_after_minutes = u32::try_from(m)
                .unwrap_or(MAX_SLEEP_AFTER_MINUTES)
                .clamp(MIN_SLEEP_AFTER_MINUTES, MAX_SLEEP_AFTER_MINUTES);
        }
        if let Some(b) = p.get("discard_on_pressure").and_then(|x| x.as_bool()) {
            s.performance.discard_on_pressure = b;
        }
        if let Some(b) = p.get("keep_localhost_awake").and_then(|x| x.as_bool()) {
            s.performance.keep_localhost_awake = b;
        }
        if let Some(list) = p.get("never_sleep").and_then(|x| x.as_array()) {
            let raw: Vec<String> = list
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            s.performance.never_sleep = lethe_core::sleep::normalize_site_list(&raw);
        }
    }
    if let Some(d) = patch.get("downloads") {
        if let Some(b) = d.get("warn_executables").and_then(|x| x.as_bool()) {
            s.downloads.warn_executables = b;
        }
        if let Some(b) = d.get("ask_each_time").and_then(|x| x.as_bool()) {
            s.downloads.ask_each_time = b;
        }
        if let Some(b) = d.get("notify_on_complete").and_then(|x| x.as_bool()) {
            s.downloads.notify_on_complete = b;
        }
        if let Some(b) = d.get("cleanup_list").and_then(|x| x.as_bool()) {
            s.downloads.cleanup_list = b;
        }
    }
    if let Some(u) = patch.get("updates")
        && let Some(b) = u.get("check_enabled").and_then(|x| x.as_bool())
    {
        s.updates.check_enabled = b;
    }
}

#[cfg(test)]
mod relaunch_tests {
    use super::bundle_of;
    use std::path::Path;

    #[test]
    fn finds_the_app_bundle_only_for_bundled_executables() {
        assert_eq!(
            bundle_of(Path::new("/Apps/Lethe.app/Contents/MacOS/lethe-app")),
            Some(Path::new("/Apps/Lethe.app").to_path_buf())
        );
        assert_eq!(bundle_of(Path::new("/repo/target/debug/lethe-app")), None);
        assert_eq!(bundle_of(Path::new("/lethe-app")), None);
    }
}

#[cfg(test)]
mod release_tests {
    use super::release_outcome;

    #[test]
    fn only_a_readable_newer_tag_offers_an_update() {
        let body = r#"{"tag_name":"v9.0.0"}"#;
        assert_eq!(
            release_outcome(200, body, "0.0.1").0.as_deref(),
            Some("v9.0.0")
        );
        assert_eq!(
            release_outcome(200, body, "9.0.0").1,
            "Lethe v9.0.0 is up to date"
        );
        assert_eq!(
            release_outcome(404, "", "0.0.1").1,
            "No releases are published yet"
        );
        for (status, body) in [(0, ""), (500, body), (200, "<html>")] {
            let (newer, message) = release_outcome(status, body, "0.0.1");
            assert!(
                newer.is_none() && !message.contains("up to date"),
                "{status} {message}"
            );
        }
    }
}
