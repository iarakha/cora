//! Automated live WKWebView + DOM E2E verification for Milestone M3 & M4 (Store, Settings,
//! History, Bookmarks, Downloads, SiteInfo/Cookies/Blocker, Share/QR/Toasts, Crash, Find case,
//! Private window, Split view, Onboarding, Tab discard/restore, Hover URL).
//! Run: `cargo run -p lethe-platform-macos --example m3_m4_verify`. Exit 0 PASS, 1 FAIL.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::{
    ipc::{
        BookmarkView, Command, DownloadView, Event, FolderView, HistoryItemView, SearchEngineView,
        SecurityState, SitePermissionView, TabId,
    },
    qr,
    settings::Settings,
    tabs::TabManager,
};
use lethe_platform_macos::{ErrorKind, Ev, Views, blocker, cert_error};
use lethe_store::{DownloadState, PermissionDecision, PermissionKind, Store};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event as TaoEvent, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};

fn start_fixture() -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture");
    let port = listener.local_addr().expect("addr").port();
    let stop = Arc::new(AtomicBool::new(false));
    let bg = stop.clone();
    listener.set_nonblocking(true).expect("nonblocking");
    thread::spawn(move || {
        while !bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let mut buf = [0u8; 1024];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = match path {
                        "/beta" => "<!doctype html><title>Beta Split</title><p>Split Pane 2</p>",
                        _ => {
                            "<!doctype html><title>Alpha</title><p>LETHE lethe Lethe</p><a href=\"https://example.com/target\">Target Link</a>"
                        }
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nSet-Cookie: lethe_test=1; Path=/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break,
            }
        }
    });
    (port, stop)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    WaitChrome,
    VerifyCaseFind,
    VerifyHistoryAndBookmarks,
    VerifyDownloadsAndExecWarn,
    VerifySiteInfoShareToast,
    VerifySettingsPrivateSplitOnboarding,
    VerifySearchAboutClearOnboarding,
    VerifyCrashDiscardAndState,
    Done,
}

fn parse_dom(raw: &str) -> serde_json::Value {
    serde_json::from_str::<String>(raw)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .or_else(|| serde_json::from_str::<serde_json::Value>(raw).ok())
        .unwrap_or(serde_json::Value::Null)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let (port, stop) = start_fixture();
    let alpha_url = format!("http://127.0.0.1:{port}/alpha");
    let beta_url = format!("http://127.0.0.1:{port}/beta");

    let db_path = std::env::temp_dir().join(format!("lethe-m3m4-verify-{}.db", std::process::id()));
    let settings_path =
        std::env::temp_dir().join(format!("lethe-m3m4-settings-{}.toml", std::process::id()));
    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(&settings_path);
    let store = Store::open(&db_path)?;
    store.record_visit(&alpha_url, "Alpha Page")?;
    store.record_visit(&beta_url, "Beta Page")?;
    let fid = store.create_bookmark_folder("Dev")?;
    store.save_bookmark(&alpha_url, "Alpha Bookmark", Some(fid))?;
    let dl1 = store.record_download_started(&alpha_url, "/tmp/Lethe.pkg", "Lethe.pkg")?;
    store.finish_download(dl1, DownloadState::Completed, Some("/tmp/Lethe.pkg"), None)?;
    store.set_permission(
        "http://127.0.0.1",
        PermissionKind::Camera,
        PermissionDecision::Allow,
    )?;
    store.set_site_zoom("http://127.0.0.1", 1.25)?;

    let mut cfg = Settings::default();
    cfg.privacy.content_blocking = true;
    cfg.save_atomic(&settings_path)?;
    let reloaded_cfg = Settings::load(&settings_path)?;
    assert!(reloaded_cfg.settings.privacy.content_blocking);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe M3+M4 Verify")
        .with_inner_size(LogicalSize::new(1200.0, 820.0))
        .build(&event_loop)?;

    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let t1 = tabs.open_tab(alpha_url.clone());
    let t2 = tabs.open_tab(beta_url.clone());
    let t_priv = tabs.open_tab(alpha_url.clone());
    let _ = tabs.activate(t1);
    views.open_tab_with_options(&window, t1, &alpha_url, false, true, None)?;
    views.open_tab_with_options(&window, t2, &beta_url, false, true, None)?;
    views.open_tab_with_options(&window, t_priv, &alpha_url, true, true, None)?;
    views.activate_tab(&window, t1)?;

    let mut stage = Stage::WaitChrome;
    let mut chrome_ok = false;
    let mut t1_loaded = false;
    let mut saw_cookie_cb = false;
    let mut sent: Vec<String> = Vec::new();
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let dom_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let pending = Arc::new(AtomicBool::new(false));
    let mut step_started = Instant::now();
    let mut dispatched = false;
    let mut reported = false;
    let deadline = t0 + Duration::from_secs(30);

    let _t1_copy: TabId = t1;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        if Instant::now() > deadline {
            for (k, ok, msg) in &results {
                println!("M3_M4_VERIFY check={k} pass={ok} detail={msg}");
            }
            eprintln!("M3_M4_VERIFY TIMEOUT at stage={stage:?}");
            std::process::exit(1);
        }

        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(req), ..
            }) => {
                sent.push(format!("{:?}", req.cmd));
                if matches!(req.cmd, Command::ChromeReady { fcp_ms: None }) {
                    chrome_ok = true;
                    let (snap, act) = tabs.snapshot();
                    let _ = views.push_chrome_event(&Event::TabsChanged {
                        tabs: snap,
                        active: act,
                    });
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, .. }) => {
                if tab == t1 && !started {
                    t1_loaded = true;
                }
            }
            TaoEvent::UserEvent(Ev::CookieCount { tab, .. }) if tab == t1 => {
                saw_cookie_cb = true;
            }
            TaoEvent::UserEvent(Ev::FindStepDone {
                tab,
                query,
                case_sensitive,
                found,
            }) if tab == t1 && stage == Stage::VerifyCaseFind => {
                if found {
                    let _ = views.count_find_matches(tab, &query, case_sensitive);
                }
            }
            TaoEvent::UserEvent(Ev::FindMatch {
                tab,
                active_match,
                total_matches,
                ..
            }) if tab == t1 && stage == Stage::VerifyCaseFind => {
                let find_case_ok = active_match == 1 && total_matches == 1;
                results.push((
                    "FR-FIND-02-CASE-SENSITIVE",
                    find_case_ok,
                    format!("{active_match} of {total_matches}"),
                ));
                stage = Stage::VerifyHistoryAndBookmarks;
                step_started = Instant::now();
                dispatched = false;
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. })
            | TaoEvent::MainEventsCleared => {
                if pending.load(Ordering::SeqCst) {
                    return;
                }
                match stage {
                    Stage::WaitChrome => {
                        if chrome_ok && t1_loaded {
                            stage = Stage::VerifyCaseFind;
                            step_started = Instant::now();
                            let _ = views.find_in_tab(t1, "LETHE", true, false);
                        }
                    }
                    Stage::VerifyCaseFind => {}
                    Stage::VerifyHistoryAndBookmarks => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom(&dom);
                            let ok = v["histRows"] == 2
                                && v["todayGrp"] == true
                                && v["bkmRows"] == 1
                                && v["starActive"] == true;
                            results.push(("FR-HIS-BKM-PANELS", ok, dom));
                            stage = Stage::VerifyDownloadsAndExecWarn;
                            step_started = Instant::now();
                            dispatched = false;
                            return;
                        }
                        if !dispatched && step_started.elapsed() > Duration::from_millis(50) {
                            dispatched = true;
                            let hist: Vec<HistoryItemView> = store
                                .query_history("", 50)
                                .unwrap()
                                .into_iter()
                                .map(|h| HistoryItemView {
                                    id: h.id,
                                    url: h.url,
                                    title: h.title,
                                    visited_at: h.visited_at,
                                    visit_count: h.visit_count,
                                })
                                .collect();
                            let folders: Vec<FolderView> = store
                                .list_bookmark_folders()
                                .unwrap()
                                .into_iter()
                                .map(|f| FolderView {
                                    id: f.id,
                                    name: f.name,
                                    count: f.count,
                                    parent_id: f.parent_id,
                                })
                                .collect();
                            let bookmarks: Vec<BookmarkView> = store
                                .list_bookmarks(None, "")
                                .unwrap()
                                .into_iter()
                                .map(|b| BookmarkView {
                                    id: b.id,
                                    folder_id: b.folder_id,
                                    folder_name: b.folder_name,
                                    title: b.title,
                                    url: b.url,
                                })
                                .collect();
                            let _ = views.set_chrome_layout(&window, false, true);
                            let _ = views.push_chrome_event(&Event::BookmarkStatus {
                                url: alpha_url.clone(),
                                bookmarked: true,
                                bookmark: bookmarks.first().cloned(),
                                folders: folders.clone(),
                                last_folder: None,
                            });
                            let _ = views.push_chrome_event(&Event::HistoryList { entries: hist });
                            let _ = views.push_chrome_event(&Event::OpenPanel {
                                panel: "history".into(),
                                section: None,
                            });
                            let _ = views.push_chrome_event(&Event::BookmarksData {
                                folders,
                                bookmarks,
                            });
                        }
                        if dispatched && step_started.elapsed() > Duration::from_millis(160) {
                            pending.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const histRows = document.querySelectorAll('#panel-modal .panel-list-row').length;
                                    const todayGrp = Array.from(document.querySelectorAll('#panel-modal .page-group-label')).some(e => e.textContent.startsWith('Today'));
                                    const starActive = document.getElementById('btn-bookmark').classList.contains('active');
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'bookmarks' });
                                    const bkmRows = document.querySelectorAll('#panel-modal .panel-list-row').length;
                                    return JSON.stringify({ histRows, todayGrp, bkmRows, starActive });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::VerifyDownloadsAndExecWarn => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom(&dom);
                            let ok = v["dlRows"] == 1 && v["execPrompt"] == true;
                            results.push(("FR-DL-01..04-EXEC-WARN", ok, dom));
                            stage = Stage::VerifySiteInfoShareToast;
                            step_started = Instant::now();
                            dispatched = false;
                            return;
                        }
                        if !dispatched && step_started.elapsed() > Duration::from_millis(50) {
                            dispatched = true;
                            let items: Vec<DownloadView> = store
                                .list_downloads()
                                .unwrap()
                                .into_iter()
                                .map(|d| DownloadView {
                                    id: d.id,
                                    source_url: d.source_url,
                                    target_path: d.target_path,
                                    filename: d.filename.clone(),
                                    total_bytes: d.total_bytes,
                                    received_bytes: d.received_bytes,
                                    state: "completed".into(),
                                    error: d.error,
                                    is_executable: blocker::is_executable_filename(&d.filename),
                                    private: false,
                                })
                                .collect();
                            let _ = views.push_chrome_event(&Event::DownloadsList { items });
                            let _ = views.push_chrome_event(&Event::OpenPanel {
                                panel: "downloads".into(),
                                section: None,
                            });
                            let _ = views.push_chrome_event(&Event::ExecutableDownloadPrompt {
                                id: dl1,
                                filename: "Lethe.pkg".into(),
                                path: "/tmp/Lethe.pkg".into(),
                            });
                        }
                        if dispatched && step_started.elapsed() > Duration::from_millis(160) {
                            pending.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    dlRows: document.querySelectorAll('#panel-modal .panel-dl-row').length,
                                    execPrompt: Boolean(document.querySelector('#panel-modal .panel-warn-box'))
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::VerifySiteInfoShareToast => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom(&dom);
                            let ok = v["zoom125"] == true
                                && v["qrRendered"] == true
                                && saw_cookie_cb;
                            results.push(("FR-SEC-01/MENU-02/03-QR", ok, dom.clone()));
                            let new_ui = v["certRows"] == 4
                                && v["certNames"] == true
                                && v["fingerprint"] == true
                                && v["bannerShown"] == true
                                && v["bannerGone"] == true
                                && v["historyOff"] == true
                                && v["splitButtons"] == 3;
                            results.push(("FR-SEC-01/MENU-03/BKM-03/ADV-01-NEW-UI", new_ui, dom));
                            stage = Stage::VerifySettingsPrivateSplitOnboarding;
                            step_started = Instant::now();
                            dispatched = false;
                            return;
                        }
                        if !dispatched && step_started.elapsed() > Duration::from_millis(50) {
                            dispatched = true;
                            let _ = views.fetch_cookie_count(t1, "127.0.0.1".into());
                            let _ = views.set_tab_zoom(t1, 1.25);
                            let _ = views.sync_tab_blocker(t1, true);
                            let mat = qr::encode_url_qr(&alpha_url);
                            let _ = views.push_chrome_event(&Event::SiteInfo {
                                origin: "http://127.0.0.1".into(),
                                host: "127.0.0.1".into(),
                                security: SecurityState::Warning,
                                cert_summary: "HTTP fixture".into(),
                                certificate: None,
                                cookie_count: 1,
                                zoom_pct: 125,
                                default_zoom_pct: 100,
                                blocker_enabled: true,
                                blocker_exempt: false,
                                permissions: vec![SitePermissionView {
                                    origin: "https://example.com".into(),
                                    site: None,
                                    permission: "camera".into(),
                                    decision: "allow".into(),
                                }],
                            });
                            let _ = views.push_chrome_event(&Event::OpenPanel {
                                panel: "site_info".into(),
                                section: None,
                            });
                            let _ = views.push_chrome_event(&Event::ShareQrCode {
                                url: alpha_url.clone(),
                                title: "Alpha".into(),
                                size: mat.size,
                                path_d: mat.path_d,
                            });
                        }
                        if dispatched && step_started.elapsed() > Duration::from_millis(200) {
                            pending.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const modal = document.getElementById('panel-modal');
                                    const zoom125 = modal.textContent.includes('Zoom (125%)');
                                    // Certificate facts in Site info (FR-SEC-01).
                                    window.lethe.onEvent({ type: 'site_info', origin: 'https://a.example', host: 'a.example', security: 'secure', cert_summary: 'Verified', certificate: { subject: 'a.example', issuer: 'Fixture CA', valid_from_ms: 1700000000000, valid_until_ms: 1800000000000, names: 3, fingerprint: 'AA:BB' }, cookie_count: 0, zoom_pct: 100, default_zoom_pct: 100, blocker_enabled: true, blocker_exempt: false, permissions: [] });
                                    const certRows = modal.querySelectorAll('.cert-row').length;
                                    const certNames = modal.textContent.includes('a.example (+2 more)');
                                    const showFp = [...modal.querySelectorAll('.cert-block button')].find((b) => b.textContent === 'Show fingerprint');
                                    showFp?.click();
                                    const fingerprint = modal.querySelector('.cert-fingerprint')?.textContent === 'SHA-256 AA:BB';
                                    // Update banner (FR-MENU-03).
                                    const banner = document.getElementById('update-banner');
                                    window.lethe.onEvent({ type: 'update_banner', version: 'v9.9.9' });
                                    const bannerShown = !banner.hidden && banner.getBoundingClientRect().height > 0 && banner.textContent.includes('Lethe v9.9.9 is available');
                                    window.lethe.onEvent({ type: 'update_banner', version: null });
                                    const bannerGone = banner.hidden;
                                    // History import stays off until ticked (FR-BKM-03).
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'bookmarks' });
                                    const historyBox = modal.querySelector('.import-history input');
                                    const historyOff = historyBox !== null && !historyBox.checked;
                                    // The divider replaced the resize buttons (FR-ADV-01).
                                    const splitButtons = document.querySelectorAll('#split-bar button').length;
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'share' });
                                    const qrRendered = Boolean(document.querySelector('#panel-modal .qr-svg path'));
                                    return JSON.stringify({ zoom125, qrRendered, certRows, certNames, fingerprint, bannerShown, bannerGone, historyOff, splitButtons });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::VerifySettingsPrivateSplitOnboarding => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom(&dom);
                            println!("PEEK_GEOM {}", v["peekRects"]);
                            let ok = v["profRows"] == 3
                                && v["backupBtns"] == 2
                                && v["chipShown"] == true
                                && v["chipPopover"] == true
                                && v["closeTabsDialog"] == true
                                && v["profSwitch"] == true
                                && v["profNoDeleteActive"] == true
                                && v["profConfirm"] == true
                                && v["avatarMenu"] == true
                                && v["peekCard"] == true
                                && v["winLights"] == true
                                && v["fsLights"] == true
                                && v["winNoLights"] == true
                                && v["peekNoLights"] == true
                                && v["peekLeave"] == true
                                && v["profUnsupported"] == true
                                && v["dlChecks"] == 4
                                && v["dlChoose"] == true
                                && v["archEmpty"] == true
                                && v["archRows"] == 1
                                && v["archRestore"] == true
                                && v["archNoMatch"] == true
                                && v["appearanceRows"] == 3
                                && v["appearanceSelects"] == 1
                                && v["appearancePos"] == "density"
                                && v["topHidesNav"] == true
                                && v["sidebarShowsNav"] == true
                                && v["settingsNav"] == 14
                                && v["perfRows"] == 7
                                && v["perfDelay"] == "30"
                                && v["aboutIconLoaded"] == true
                                && v["licensesShown"] == true
                                && v["privateBanner"] == true
                                && v["splitBar"] == true
                                && v["sourcePre"] == true
                                && v["onbVisible"] == true;
                            results.push(("FR-SET/SEC-06/ADV-01/ONB-01/NAV-08", ok, dom));
                            stage = Stage::VerifySearchAboutClearOnboarding;
                            step_started = Instant::now();
                            dispatched = false;
                            return;
                        }
                        if !dispatched && step_started.elapsed() > Duration::from_millis(50) {
                            dispatched = true;
                            let _ = views.set_split_state(&window, true, Some(t2), 50);
                            let engines: Vec<SearchEngineView> = store
                                .list_search_engines()
                                .unwrap()
                                .into_iter()
                                .map(|e| SearchEngineView {
                                    name: e.name,
                                    keyword: e.keyword,
                                    url_template: e.url_template,
                                    is_default: e.is_default,
                                })
                                .collect();
                            let _ = views.push_chrome_event(&Event::SettingsState {
                                settings: serde_json::to_value(&cfg).unwrap(),
                                search_engines: engines,
                                blocker_exceptions: vec![],
                                is_default_browser: false,
                                read_only_schema: None,
                                app_version: "0.0.1".into(),
                                blocked_count: 0,
                            });
                            let _ = views.push_chrome_event(&Event::OpenPanel {
                                panel: "settings".into(),
                                section: Some("about".into()),
                            });
                            let _ = views.push_chrome_event(&Event::PrivateMode { private: true });
                            let _ = views.push_chrome_event(&Event::SplitState {
                                active: true,
                                ratio_pct: 50,
                                focused_pane: 1,
                                secondary_url: Some(beta_url.clone()),
                                secondary_title: Some("Beta".into()),
                            });
                        }
                        if dispatched && step_started.elapsed() > Duration::from_millis(160) {
                            pending.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const settingsNav = document.querySelectorAll('#panel-modal .panel-nav-item').length;
                                    const aboutIcon = document.querySelector('#panel-modal img[src="lethe://ui/lethe-app-icon.svg"]');
                                    const aboutIconLoaded = Boolean(aboutIcon?.complete && aboutIcon.naturalWidth > 0);
                                    // Third-party notices open in About and show what the app sends (T-503).
                                    document.querySelector('#panel-modal button[aria-label="Open source licenses"]')?.click();
                                    window.lethe.onEvent({ type: 'licenses', text: 'Lucide icons - fixture notice' });
                                    const licensesShown = document.querySelector('#panel-modal pre.licenses')?.textContent === 'Lucide icons - fixture notice';
                                    const appNav = Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Appearance');
                                    appNav?.click();
                                    const appearanceRows = document.querySelectorAll('#panel-modal .setting-row').length;
                                    const appearanceSelects = document.querySelectorAll('#panel-modal .segmented').length;
                                    const appearancePos = document.querySelector('#panel-modal .segmented-item.active')?.textContent === 'Comfortable' ? 'density' : 'other';
                                    window.lethe.onEvent({ type: 'address_bar_position', top: true });
                                    const topHidesNav = getComputedStyle(document.querySelector('.nav-row')).display === 'none'
                                        && getComputedStyle(document.querySelector('.address-wrap')).display === 'none';
                                    window.lethe.onEvent({ type: 'address_bar_position', top: false });
                                    const sidebarShowsNav = getComputedStyle(document.querySelector('.nav-row')).display !== 'none';
                                    const perfNav = Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Performance');
                                    perfNav?.click();
                                    const perfRows = document.querySelectorAll('#panel-modal .setting-row').length;
                                    const perfDelay = document.querySelector('#panel-modal select')?.value;
                                    const profNav = Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Profiles');
                                    profNav?.click();
                                    window.lethe.onEvent({ type: 'profiles', supported: true, profiles: [
                                        { id: 'default', name: 'Default', is_active: true, is_default: true },
                                        { id: 'aa'.repeat(16), name: 'Work', is_active: false, is_default: false } ] });
                                    const profRows = document.querySelectorAll('#panel-modal .setting-row').length;
                                    // Backup moved from Profiles to Settings > Import (U-27).
                                    Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Import')?.click();
                                    const backupBtns = document.querySelectorAll('#panel-modal button[aria-label="Export data"], #panel-modal button[aria-label="Import data"]').length;
                                    const chip = document.getElementById('btn-profile');
                                    const chipShown = !chip.hidden && chip.textContent.includes('Default');
                                    chip.click();
                                    const pop = document.getElementById('profile-popover');
                                    const chipPopover = !pop.hidden
                                        && pop.querySelectorAll('.profile-row').length === 2
                                        && Boolean(pop.querySelector('.profile-row.active'))
                                        && pop.textContent.includes('New profile')
                                        && pop.textContent.includes('Manage profiles')
                                        && pop.textContent.includes('restarts Lethe');
                                    chip.click();
                                    Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Profiles')?.click();
                                    const profSwitch = Boolean(document.querySelector('#panel-modal button[aria-label="Switch to Work"]'));
                                    const profNoDeleteActive = !document.querySelector('#panel-modal button[aria-label="Delete Default"]');
                                    document.querySelector('#panel-modal button[aria-label="Delete Work"]')?.click();
                                    const dlg = document.querySelector('#panel-overlay .dlg-card');
                                    const profConfirm = Boolean(dlg) && dlg.textContent.includes('cannot be undone') && dlg.textContent.includes('Delete profile');
                                    if (dlg) dlg.querySelector('.panel-btn').click();
                                    window.lethe.onEvent({ type: 'profiles', supported: false, profiles: [] });
                                    const profUnsupported = document.getElementById('panel-modal').textContent.includes('macOS 14');
                                    const dlNav2 = Array.from(document.querySelectorAll('#panel-modal .panel-nav-item')).find((b) => b.textContent === 'Downloads');
                                    dlNav2?.click();
                                    const dlChecks = document.querySelectorAll('#panel-modal input[type=checkbox]').length;
                                    const dlChoose = Boolean(document.querySelector('#panel-modal button[aria-label="Choose download folder"]'));
                                    const privateBanner = !document.getElementById('private-banner').hidden;
                                    const splitBar = !document.getElementById('split-bar').hidden;
                                    window.lethe.onEvent({ type: 'page_source', url: 'https://example.com/', source: '<html></html>' });
                                    const sourcePre = Boolean(document.querySelector('#panel-modal .source-pre'));
                                    window.lethe.onEvent({ type: 'archived_tabs', items: [], total: 0, query: '' });
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'archived_tabs' });
                                    const archEmpty = document.getElementById('panel-modal').textContent.includes('No archived tabs');
                                    window.lethe.onEvent({ type: 'archived_tabs', items: [{ id: 1, url: 'https://a.test/', title: 'Alpha', archived_at: Date.now() }], total: 1, query: '' });
                                    const archRows = document.querySelectorAll('#panel-modal .panel-list-row').length;
                                    const archRestore = Boolean(document.querySelector('#panel-modal button[aria-label="Restore Alpha"]'));
                                    window.lethe.onEvent({ type: 'archived_tabs', items: [], total: 1, query: 'zzz' });
                                    const archNoMatch = document.getElementById('panel-modal').textContent.includes('No matching archived tabs');
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'onboarding' });
                                    const onbVisible = document.getElementById('panel-modal').textContent.includes('Welcome to Lethe');
                                    window.lethe.onEvent({ type: 'close_tabs_confirm', action: 'others', tab: 1, count: 5 });
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'close_tabs' });
                                    const ct = document.getElementById('panel-modal');
                                    const closeTabsDialog = ct.textContent.includes('Close 5 tabs?')
                                        && ct.textContent.includes('Pinned tabs stay open')
                                        && ct.textContent.includes('ask again')
                                        && Array.from(ct.querySelectorAll('button')).some((b) => b.textContent === 'Close tabs')
                                        && Array.from(ct.querySelectorAll('button')).some((b) => b.textContent === 'Cancel');
                                    window.lethe.onEvent({ type: 'profiles', supported: true, profiles: [
                                        { id: 'default', name: 'Default', is_active: true, is_default: true },
                                        { id: 'aa'.repeat(16), name: 'Work', is_active: false, is_default: false } ] });
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'profile_menu' });
                                    const pm = document.getElementById('panel-modal');
                                    const avatarMenu = pm.querySelectorAll('.profile-row').length === 2
                                        && document.getElementById('panel-overlay').classList.contains('is-popover-tr')
                                        && !document.getElementById('btn-avatar') && !document.getElementById('btn-avatar-tb');
                                    document.body.dataset.sidebar = 'collapsed';
                                    document.body.dataset.peek = 'true';
                                    document.body.dataset.fullscreen = 'true';
                                    document.getAnimations().forEach((a) => { try { a.finish(); } catch (e) {} });
                                    const rect = (sel) => { const e = document.querySelector(sel); if (!e) return null; const b = e.getBoundingClientRect(); return [b.left, b.top, b.width, b.height].map((n) => Math.round(n * 10) / 10); };
                                    const peekRects = {};
                                    ['.sidebar-body', '.address-wrap', '#btn-share', '#btn-bookmark', '#btn-win-close', '#btn-win-min', '#btn-win-zoom', '#btn-sidebar-toggle', '#btn-back', '#btn-forward', '#btn-reload', '.pinned-section', '.pinned-tile', '.tab-scroll', '#tab-list .tab', '#btn-new-tab', '.sidebar-footer', '#btn-downloads', '#btn-history', '#btn-settings', '#btn-profile'].forEach((k) => { peekRects[k] = rect(k); });
                                    document.body.dataset.fullscreen = 'false';
                                    const card = document.querySelector('.sidebar-body');
                                    const peekCard = getComputedStyle(card).position === 'fixed'
                                        && !card.querySelector('.address-wrap, .nav-row')
                                        && Boolean(card.querySelector('#tab-list'))
                                        && getComputedStyle(document.getElementById('address-form')).display !== 'none'
                                        && getComputedStyle(document.getElementById('btn-history')).display !== 'none'
                                        && !document.getElementById('btn-bookmarks')
                                        && getComputedStyle(card).animationName.includes('peek-slide-in')
                                        && Math.abs(card.getBoundingClientRect().bottom - (window.innerHeight - 8)) <= 2
                                        && getComputedStyle(document.getElementById('btn-sidebar-toggle')).position === 'fixed'
                                        && getComputedStyle(document.querySelector('.address-wrap')).position !== 'fixed'
                                        && Math.abs(document.querySelector('.address-wrap').getBoundingClientRect().left - 148) <= 1
                                        && Math.abs(document.querySelector('.address-wrap').getBoundingClientRect().top - 14) <= 1
                                        && document.querySelector('.address-wrap').getBoundingClientRect().width >= 400
                                        && Math.abs(card.getBoundingClientRect().top - 8) <= 1
                                        && !document.getElementById('btn-downloads-tb')
                                        && getComputedStyle(document.getElementById('btn-downloads')).display !== 'none'
                                        && getComputedStyle(document.getElementById('win-lights')).display === 'none'
                                        && getComputedStyle(document.querySelector('.traffic-spacer')).display === 'none';
                                    document.body.dataset.fullscreen = 'true';
                                    const lights = document.getElementById('win-lights');
                                    const lightsCs = getComputedStyle(lights);
                                    const lightBox = document.getElementById('btn-win-close').getBoundingClientRect();
                                    const winLights = lightsCs.display === 'flex' && lightsCs.position === 'fixed'
                                        && lightsCs.left === '19px' && Math.abs(lightBox.top + lightBox.height / 2 - 26) <= 1
                                        && getComputedStyle(document.getElementById('btn-win-min')).pointerEvents === 'none'
                                        && getComputedStyle(document.getElementById('btn-win-close')).backgroundColor === 'rgb(252, 87, 83)'
                                        && getComputedStyle(document.getElementById('btn-win-zoom')).backgroundColor === 'rgb(54, 200, 75)'
                                        && lightBox.width === 14 && lightBox.height === 14
                                        && ['#btn-back', '#btn-forward', '#btn-reload'].every((id) => getComputedStyle(document.querySelector(id)).visibility === 'hidden');
                                    document.body.dataset.sidebar = 'open';
                                    document.body.dataset.peek = 'false';
                                    document.body.dataset.fullscreen = 'true';
                                    const fsBox = document.getElementById('btn-win-close').getBoundingClientRect();
                                    const fsCs = getComputedStyle(document.getElementById('win-lights'));
                                    const fsLights = fsCs.display === 'flex' && fsCs.position === 'fixed'
                                        && fsBox.width === 14 && fsBox.height === 14
                                        && Math.abs(fsBox.left - 16) <= 1 && Math.abs(fsBox.top + fsBox.height / 2 - 26) <= 1
                                        && Math.abs(document.getElementById('btn-win-min').getBoundingClientRect().left - fsBox.left - 23) <= 1;
                                    document.body.dataset.fullscreen = 'false';
                                    const winNoLights = getComputedStyle(document.getElementById('win-lights')).display === 'none';
                                    document.body.dataset.sidebar = 'collapsed';
                                    document.body.dataset.peek = 'true';
                                    const peekNoLights = getComputedStyle(document.getElementById('win-lights')).display === 'none';
                                    document.body.dataset.peekLeaving = 'true';
                                    const peekLeave = getComputedStyle(card).animationName.includes('peek-slide-out');
                                    delete document.body.dataset.peekLeaving;
                                    document.body.dataset.sidebar = 'open';
                                    document.body.dataset.peek = 'false';
                                    return JSON.stringify({ peekRects, peekCard, winLights, fsLights, winNoLights, peekNoLights, peekLeave, avatarMenu, backupBtns, chipShown, chipPopover, closeTabsDialog, profRows, profSwitch, profNoDeleteActive, profConfirm, profUnsupported, dlChecks, dlChoose, archEmpty, archRows, archRestore, archNoMatch, appearanceRows, appearanceSelects, appearancePos, topHidesNav, sidebarShowsNav, settingsNav, perfRows, perfDelay, aboutIconLoaded, licensesShown, privateBanner, splitBar, sourcePre, onbVisible });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::VerifySearchAboutClearOnboarding => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom(&dom);
                            for (name, keys) in [
                                ("FR-SET-04-GOOGLE-DEFAULT", &["googleDefault"][..]),
                                ("FR-SET-02-05-TAB-CHOICES", &["tabChoices"][..]),
                                ("FR-SET-07-ABOUT-ARCH", &["aboutArch", "updateOff"][..]),
                                ("FR-HIS-03-CLEAR-DATA-PAGE", &["clearRange", "clearSwitches", "clearDisabled", "dataPage"][..]),
                                ("FR-TAB-15-PANEL", &["taskPanel"][..]),
                                ("FR-BKM-02-NARROW-PAGE", &["bkmNarrow"][..]),
                                ("FR-SEC-07-PAGE", &["pwPage", "pwAdd", "pwConfirm"][..]),
                                ("FR-SEC-07-REVEAL-SHOWS-ONE-ROW", &["pwReveal"][..]),
                                ("FR-SEC-07-DIALOGS", &["pwOffer", "pwFill"][..]),
                                ("NFR-A11Y-01-CONTROL-NAMES", &["labelled"][..]),
                                ("FR-SEC-08-REPORT-DIALOG", &["crashDialog"][..]),
                                ("FR-SET-13-ABOUT-LINKS", &["aboutLinks"][..]),
                                ("FR-ONB-02-IMPORT-STATES", &["bkmImport", "impRunning", "impFailed", "impDone"][..]),
                                ("FR-ONB-01-SKIP-PRIVACY", &["onbSkip", "onbPrivacy", "onbPolicy", "settingsPrivacy"][..]),
                            ] {
                                let ok = keys.iter().all(|k| v[*k] == true);
                                results.push((name, ok, dom.clone()));
                            }
                            stage = Stage::VerifyCrashDiscardAndState;
                            step_started = Instant::now();
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(100) {
                            pending.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const modal = () => document.getElementById('panel-modal');
                                    const button = (label) => Array.from(modal().querySelectorAll('button')).find((b) => b.textContent === label);
                                    const nav = (label) => Array.from(modal().querySelectorAll('.panel-nav-item')).find((b) => b.textContent === label)?.click();
                                    const row = (title) => Array.from(modal().querySelectorAll('.setting-row')).find((r) => r.querySelector('.setting-row-title')?.textContent === title);
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'settings', section: 'search' });
                                    nav('Search');
                                    const googleDefault = row('Google')?.textContent.includes('Default') === true
                                        && !row('Google').querySelector('button');
                                    nav('About');
                                    const aboutArch = modal().textContent.includes('Rust · Wry · WebKit (WKWebView) · HTML/CSS interface');
                                    const updateOff = modal().querySelector('input[aria-label="Manual update checks"]')?.checked === false;
                                    const aboutLinks = ['View code', 'Report', 'Read guide'].every((l) => Boolean(button(l)))
                                        && modal().textContent.includes('macOS today');
                                    button('Report').click();
                                    window.lethe.onEvent({ type: 'open_panel', panel: 'settings', section: 'privacy' });
                                    nav('Privacy & Security');
                                    const settingsPrivacy = modal().querySelector('input[aria-label="Send crash reports"]')?.checked === false;

                                    window.lethe.onEvent({ type: 'open_panel', panel: 'task_manager' });
                                    window.lethe.onEvent({ type: 'task_stats', total_tabs: 3, sleeping: 1, rows: [
                                        { tab: 1, title: 'Alpha', memory_bytes: 52428800, cpu_pct: 6, active: true, kept_awake: false, shared: false },
                                        { tab: 2, title: 'Beta', memory_bytes: null, cpu_pct: null, active: false, kept_awake: true, shared: false } ] });
                                    const taskPanel = modal().textContent.includes('3 tabs · 50.0 MB used by pages · 1 sleeping')
                                        && modal().textContent.includes('CPU 6%')
                                        && modal().textContent.includes('Memory not available · kept awake')
                                        && Boolean(modal().querySelector('button[aria-label="Sleep Beta"]'))
                                        && !modal().querySelector('button[aria-label="Sleep Alpha"]')
                                        && Boolean(button('Wake all'));
                                    modal().querySelector('button[aria-label="Sleep Beta"]').click();
                                    button('Wake all').click();

                                    window.lethe.onEvent({ type: 'open_panel', panel: 'crash_report' });
                                    window.lethe.onEvent({ type: 'crash_report', text: 'Failed at: crates/a/src/b.rs:1:1' });
                                    const crashDialog = modal().textContent.includes('Lethe quit unexpectedly')
                                        && modal().querySelector('pre')?.textContent.includes('crates/a/src/b.rs')
                                        && Boolean(button('Email report')) && Boolean(button('Discard'));
                                    button('Discard').click();

                                    window.lethe.onEvent({ type: 'open_panel', panel: 'clear_data' });
                                    const clearRange = modal().querySelector('.panel-seg-btn.active')?.textContent === '7 days';
                                    const boxes = Array.from(modal().querySelectorAll('input[type=checkbox]'));
                                    const clearSwitches = boxes.length === 4 && boxes.slice(0, 3).every((b) => b.checked) && !boxes[3].checked;
                                    boxes.slice(0, 3).forEach((b) => b.click());
                                    const clearDisabled = button('Clear data').disabled === true;
                                    boxes[0].click();
                                    button('Clear data').click();
                                    // It asks first (U-15), then the page lists what sites keep.
                                    const clearAsks = Boolean(modal().querySelector('[role=alertdialog]'));
                                    button('Clear').click();
                                    window.lethe.onEvent({ type: 'data_overview', cache_bytes: 2097152, site_bytes: 1024,
                                        sites: [ { site: 'github.com', types: ['Cookies', 'local storage'] } ] });
                                    const dataPage = clearAsks && modal().textContent.includes('2.0 MB')
                                        && modal().textContent.includes('1 site keeps data')
                                        && Boolean(modal().querySelector('button[aria-label="Remove data of github.com"]'))
                                        && Boolean(button('Remove all site data'));

                                    window.lethe.onEvent({ type: 'open_panel', panel: 'bookmarks' });
                                    window.lethe.onEvent({ type: 'import_sources', sources: [
                                        { id: 'dia', name: 'Dia', detail: '86 bookmarks' },
                                        { id: 'file', name: 'Bookmarks file', detail: 'HTML exported from any browser' } ] });
                                    const menu = document.querySelector('select[aria-label="Import bookmarks from"]');
                                    const bkmImport = Array.from(menu?.options || []).map((o) => o.value).join('|') === '|dia|file|restore:dia|restore:file';
                                    if (menu) { menu.value = 'dia'; menu.dispatchEvent(new Event('change')); }

                                    // The page area of a 720 pt window with a 260 pt sidebar.
                                    modal().style.width = '444px';
                                    const inside = (node) => Boolean(node)
                                        && node.getBoundingClientRect().right <= modal().getBoundingClientRect().right + 0.5;
                                    const bkmScroll = modal().querySelector('.page-scroll');
                                    const bkmNarrow = inside(menu) && inside(modal().querySelector('.page-search'))
                                        && bkmScroll.scrollWidth <= bkmScroll.clientWidth;
                                    modal().style.width = '';

                                    window.lethe.onEvent({ type: 'open_panel', panel: 'onboarding' });
                                    const onbSkip = Boolean(button('Skip')) && Boolean(button('Get started'));
                                    window.lethe.onEvent({ type: 'import_sources', sources: [
                                        { id: 'chrome', name: 'Google Chrome', detail: 'No bookmarks, history only' },
                                        { id: 'dia', name: 'Dia', detail: '86 bookmarks' },
                                        { id: 'file', name: 'Bookmarks file', detail: 'HTML exported from any browser' } ] });
                                    button('Get started').click();
                                    const radios = () => Array.from(modal().querySelectorAll('[role=radio]'));
                                    const listed = radios().length === 3 && modal().textContent.includes('86 bookmarks');
                                    radios()[2].click();
                                    button('Import').click();
                                    window.lethe.onEvent({ type: 'import_result', source: 'file', imported: 0, already: 0, error: null, cancelled: true });
                                    const cancelled = listed && radios().length === 3;
                                    radios()[0].click();
                                    button('Import').click();
                                    const impRunning = cancelled && modal().textContent.includes('Importing from Google Chrome');
                                    window.lethe.onEvent({ type: 'import_result', source: 'chrome', imported: 0, error: 'Could not open file' });
                                    const impFailed = modal().textContent.includes('Nothing in your old browser was changed')
                                        && Boolean(button('Try again')) && Boolean(button('Skip'));
                                    button('Try again').click();
                                    window.lethe.onEvent({ type: 'import_result', source: 'chrome', imported: 214, error: null });
                                    const impDone = modal().textContent.includes('Everything is here')
                                        && modal().textContent.includes('214 imported');
                                    button('Continue').click();
                                    button('Continue').click();
                                    const onbPrivacy = modal().textContent.includes('Crash reports are off unless you turn them on')
                                        && modal().textContent.includes('By continuing you accept the open-source license and privacy policy.')
                                        && modal().querySelector('input[aria-label="Send crash reports"]')?.checked === false;
                                    button('Read privacy policy').click();
                                    const onbPolicy = modal().querySelector('.privacy-policy')?.textContent.includes('No telemetry') === true;
                                    modal().querySelector('input[aria-label="Send crash reports"]').click();

                                    const dlg = () => document.querySelector('.dlg-card');
                                    const inDlg = (label) => Array.from(dlg().querySelectorAll('button')).find((b) => b.textContent === label);
                                    const open = (panel, event) => {
                                        window.lethe.onEvent({ type: 'open_panel', panel });
                                        if (event) window.lethe.onEvent(event);
                                    };
                                    open('passwords', { type: 'passwords', locked: false, never: ['https://never.example'], items: [
                                        { origin: 'https://example.com', site: 'example.com', username: 'test-user' },
                                        { origin: 'http://localhost:3000', site: 'localhost:3000', username: 'admin' } ] });
                                    const search = modal().querySelector('input[aria-label="Search passwords"]');
                                    search.value = 'local';
                                    search.dispatchEvent(new Event('input'));
                                    const searched = !modal().textContent.includes('test-user') && modal().textContent.includes('admin');
                                    const pwPage = searched && Boolean(button('Add password')) && modal().textContent.includes('never.example');
                                    modal().querySelector('button[aria-label="Edit login for localhost:3000"]').click();
                                    const secretField = dlg().querySelector('input[aria-label="Password"]');
                                    const hidden = secretField.type === 'password' && secretField.value === '';
                                    inDlg('Show').click();
                                    window.lethe.onEvent({ type: 'password_revealed', origin: 'https://example.com', username: 'other', password: 'wrong-row' });
                                    const ignored = secretField.value === '';
                                    window.lethe.onEvent({ type: 'password_revealed', origin: 'http://localhost:3000', username: 'admin', password: 'test-value' });
                                    const pwReveal = hidden && ignored && secretField.value === 'test-value' && secretField.type === 'text';
                                    inDlg('Delete').click();
                                    const pwConfirm = dlg().textContent.includes('cannot be undone');
                                    inDlg('Cancel').click();
                                    button('Add password').click();
                                    const addDisabled = inDlg('Save').disabled === true;
                                    for (const [label, value] of [['Site', 'example.org'], ['Password', 'test-value']]) {
                                        const input = dlg().querySelector(`input[aria-label="${label}"]`);
                                        input.value = value;
                                        input.dispatchEvent(new Event('input'));
                                    }
                                    const pwAdd = addDisabled && inDlg('Save').disabled === false;
                                    inDlg('Save').click();

                                    open('password_save', { type: 'password_save_offer', site: 'example.com', username: 'test-user', update: false });
                                    const pwOffer = modal().textContent.includes('Save password for example.com?')
                                        && ['Never', 'Not now', 'Save'].every((l) => Boolean(button(l)));
                                    button('Not now').click();
                                    open('password_fill', { type: 'password_accounts', site: 'example.com', accounts: ['first', 'second'] });
                                    const pwFill = modal().textContent.includes('Choose an account to fill')
                                        && modal().querySelectorAll('input[type=radio]').length === 2;
                                    modal().querySelectorAll('input[type=radio]')[1].click();
                                    button('Fill').click();
                                    // Every control needs a name that VoiceOver can read (NFR-A11Y-01).
                                    const named = (c) => Boolean((c.textContent || '').trim() || c.getAttribute('aria-label')
                                        || c.getAttribute('title') || c.getAttribute('placeholder')
                                        || (c.labels && Array.from(c.labels).some((l) => l.textContent.trim())));
                                    const unnamed = new Set();
                                    const audit = (where) => document.querySelectorAll('button, input, select, textarea, [role="button"]').forEach((c) => {
                                        if (!named(c)) unnamed.add(`${where}:${c.tagName}.${c.className}#${c.id}`);
                                    });
                                    for (const panel of ['history', 'bookmarks', 'archived_tabs', 'downloads', 'add_bookmark', 'clear_data',
                                        'page_actions', 'site_info', 'share', 'task_manager', 'onboarding']) {
                                        open(panel);
                                        audit(panel);
                                    }
                                    open('settings');
                                    Array.from(modal().querySelectorAll('.panel-nav-item')).map((b) => b.textContent).forEach((label) => {
                                        nav(label);
                                        audit(`settings ${label}`);
                                    });
                                    const choice = (section, name) => { nav(section); return Boolean(modal().querySelector(`[aria-label="${name}"]`)); };
                                    open('settings');
                                    const tabChoices = choice('General', 'Open links in')
                                        && choice('Sidebar & Tabs', 'Open links from pinned tabs in a new tab')
                                        && choice('Sidebar & Tabs', 'When closing the active tab');
                                    const unnamedControls = Array.from(unnamed).slice(0, 12);
                                    const labelled = unnamed.size === 0;
                                    return JSON.stringify({ tabChoices, labelled, unnamedControls, pwPage, pwReveal, pwConfirm, pwAdd, pwOffer, pwFill, googleDefault, aboutArch, updateOff, settingsPrivacy, clearRange, clearSwitches, clearDisabled, dataPage, aboutLinks, onbSkip, onbPrivacy, onbPolicy, bkmImport, bkmNarrow, impRunning, impFailed, impDone, taskPanel, crashDialog });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::VerifyCrashDiscardAndState => {
                        // Give the commands the dialogs sent time to arrive.
                        if step_started.elapsed() < Duration::from_millis(200) {
                            return;
                        }
                        let cleared = sent.iter().find(|c| c.starts_with("ClearData")).cloned();
                        results.push((
                            "FR-HIS-03-CLEAR-SENDS",
                            cleared.as_deref().is_some_and(|c| {
                                c.contains("week")
                                    && c.contains("history: true")
                                    && c.contains("cookies: false")
                            }),
                            format!("{cleared:?}"),
                        ));
                        let report = sent
                            .iter()
                            .find(|c| c.starts_with("TabNew") && c.contains("/issues/new"))
                            .cloned();
                        results.push((
                            "FR-SET-13-REPORT-OPENS-ON-CLICK",
                            report.as_deref().is_some_and(|c| c.contains("0.0.1"))
                                && sent.iter().filter(|c| c.starts_with("TabNew")).count() == 1,
                            format!("{report:?}"),
                        ));
                        let sample = views.tab_process_sample(t1);
                        results.push((
                            "FR-TAB-15-PROCESS-SAMPLE",
                            sample.is_some_and(|s| s.footprint_bytes > 1_000_000 && s.cpu_ns > 0),
                            format!("{sample:?}"),
                        ));
                        results.push((
                            "FR-TAB-15-SENDS",
                            ["TaskStatsQuery", "TaskSleep", "TaskWakeAll"]
                                .iter()
                                .all(|name| sent.iter().any(|c| c.starts_with(name))),
                            String::new(),
                        ));
                        let has = |name: &str, part: &str| {
                            sent.iter()
                                .any(|c| c.starts_with(name) && c.contains(part))
                        };
                        results.push((
                            "FR-SEC-07-SENDS",
                            has("PasswordSaveDecide", "not_now")
                                && has("PasswordFill", "second")
                                && has("PasswordReveal", "admin")
                                && has("PasswordPut", "example.org")
                                && has("PasswordPut", "Secret(…)")
                                && !sent.iter().any(|c| c.contains("test-value"))
                                && !has("PasswordDelete", ""),
                            String::new(),
                        ));
                        let opted_in = sent
                            .iter()
                            .any(|c| c.starts_with("SettingsUpdate") && c.contains("crash_reports"));
                        results.push(("FR-ONB-01-OPT-IN-SENDS", opted_in, String::new()));
                        let crash_html = cert_error::render_error_html(
                            ErrorKind::Crashed,
                            &alpha_url,
                            false,
                            false,
                        );
                        let _ = views.show_error_page(t1, &crash_html);
                        let captured = views.capture_tab_state(t1);
                        let _ = views.set_split_state(&window, false, None, 50);
                        let _ = views.discard_tab(t2);
                        let discarded_ok = !views.has_tab_view(t2);
                        let state_ok = captured.as_ref().is_some_and(|b| !b.is_empty());
                        let crash_ok = crash_html.contains("This tab crashed")
                            && crash_html.contains(cert_error::ERR_RETRY_URL);
                        results.push((
                            "FR-ERR-03/TAB-10/TAB-12",
                            crash_ok && state_ok && discarded_ok,
                            format!("crash={crash_ok} state_bytes={} discarded={discarded_ok}", captured.map_or(0, |b| b.len())),
                        ));
                        stage = Stage::Done;
                    }
                    Stage::Done => {
                        if !reported {
                            reported = true;
                            let all_ok = results.iter().all(|(_, ok, _)| *ok);
                            for (name, ok, detail) in &results {
                                println!("M3_M4_VERIFY check={name} pass={ok} detail={detail}");
                            }
                            println!(
                                "M3_M4_VERIFY_SUMMARY total={} pass={} ms={}",
                                results.len(),
                                results.iter().filter(|r| r.1).count(),
                                t0.elapsed().as_millis()
                            );
                            stop.store(true, Ordering::Relaxed);
                            for ext in ["", "-wal", "-shm"] {
                                let _ = std::fs::remove_file(format!("{}{ext}", db_path.display()));
                            }
                            let _ = std::fs::remove_file(&settings_path);
                            if all_ok {
                                *flow = ControlFlow::Exit;
                            } else {
                                std::process::exit(1);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    });
}
