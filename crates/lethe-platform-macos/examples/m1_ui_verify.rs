//! Live UI + DOM + IPC + ErrorAction verification against real `chrome/` assets and `WKWebView`.
//! Run: `cargo run -p lethe-platform-macos --example m1_ui_verify`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::{
    DEFAULT_SEARCH_TEMPLATE,
    ipc::{Command, Event, TabId},
    tabs::{TabManager, security_for_url},
};
use lethe_platform_macos::{ErrorAction, ErrorKind, Ev, Views, cert_error};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc,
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

fn start_http_fixture() -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind http");
    let port = listener.local_addr().expect("addr").port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    listener.set_nonblocking(true).expect("nonblocking");
    thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0u8; 1024];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match path {
                            "/ok" => (
                                "200 OK",
                                "<!doctype html><title>First OK</title><p>alpha beta lethe</p>",
                            ),
                            _ => ("200 OK", "<!doctype html><title>Other</title><p>other</p>"),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    });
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
    WaitBoot,
    WaitSearchNavigate,
    WaitNewTabViaUi,
    WaitErrorFromFirstPage,
    WaitRetryAfterError,
    WaitBackAfterError,
    WaitFindUiMatch,
    WaitFindUiZero,
    WaitAsleepUi,
    Done,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let (port, stop_http) = start_http_fixture();
    let ok_url = format!("http://127.0.0.1:{port}/ok");
    // A server 404 is no longer replaced (01 OD-15), so the error-page buttons are tested on an
    // unreachable host, whose page keeps Retry and Go back.
    let unreachable_url = "https://nonexistent.invalid/";

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let (_menu, _menu_handle) = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe M1 UI Verify")
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&event_loop)?;

    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let t1 = tabs.open_tab(ok_url.clone());
    views.open_tab(&window, t1, &ok_url)?;

    let mut tab_errors: HashMap<TabId, (ErrorKind, String)> = HashMap::new();
    let mut chrome_ready = false;
    let mut t1_loaded = false;
    let mut err_tab: Option<TabId> = None;
    let mut pending_click_href: Option<&'static str> = None;
    let clicked_ack = Arc::new(AtomicBool::new(false));
    let mut stage = Stage::WaitBoot;
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let ui_dom_check = Arc::new(std::sync::Mutex::new(None::<String>));
    let deadline = t0 + Duration::from_secs(25);

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(25));
        if Instant::now() > deadline && stage != Stage::Done {
            eprintln!("UI_VERIFY TIMEOUT at stage={stage:?}");
            for (k, ok, msg) in &results {
                eprintln!("  [{ok}] {k}: {msg}");
            }
            stop_http.store(true, Ordering::Relaxed);
            std::process::exit(1);
        }

        let sync = |tabs: &TabManager, views: &Views, chrome_ready: bool| {
            if !chrome_ready {
                return;
            }
            let (list, active) = tabs.snapshot();
            let _ = views.push_chrome_event(&Event::TabsChanged { tabs: list, active });
            if let Some(t) = tabs.active() {
                let _ = views.push_chrome_event(&Event::NavState {
                    tab: t.id,
                    url: t.url.clone(),
                    title: t.title.clone(),
                    loading: t.loading,
                    can_back: t.can_back,
                    can_forward: t.can_forward,
                    security: t.security,
                });
            }
        };

        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(req), ..
            }) => match req.cmd {
                Command::ChromeReady { fcp_ms: None } => {
                    chrome_ready = true;
                    sync(&tabs, &views, chrome_ready);
                }
                Command::Navigate { input } => {
                    if let Some(url) = lethe_core::resolve_to_url(&input, DEFAULT_SEARCH_TEMPLATE)
                        && let Some(active) = tabs.active_id()
                    {
                        tabs.set_loading(active, true, Some(&url));
                        let _ = views.navigate_tab(active, &url);
                        sync(&tabs, &views, chrome_ready);
                    }
                }
                Command::TabNew { .. } => {
                    let id = tabs.open_tab(ok_url.clone());
                    let _ = views.open_tab(&window, id, &ok_url);
                    sync(&tabs, &views, chrome_ready);
                }
                Command::FindQuery {
                    query,
                    case_sensitive,
                } => {
                    if let Some(active) = tabs.active_id() {
                        let _ = views.find_in_tab(active, &query, case_sensitive, false);
                    }
                }
                Command::FindClear => {
                    if let Some(active) = tabs.active_id() {
                        let _ = views.clear_find(active);
                    }
                }
                _ => {}
            },
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, url }) => {
                tabs.set_loading(tab, started, Some(&url));
                tabs.set_security(tab, security_for_url(&url, false));
                let (cb, cf) = views.nav_capabilities(tab);
                tabs.set_nav_capabilities(tab, cb, cf);
                sync(&tabs, &views, chrome_ready);

                if !started {
                    match stage {
                        Stage::WaitBoot if tab == t1 && url == ok_url => {
                            t1_loaded = true;
                        }
                        Stage::WaitSearchNavigate if tab == t1 && url.contains("/other") => {
                            results.push(("UI-ADDR-SUBMIT", true, format!("navigated via UI form to {url}")));
                            stage = Stage::WaitNewTabViaUi;
                            // Click real #btn-new-tab in chrome DOM!
                            let _ = views.inspect_sidebar("document.getElementById('btn-new-tab').click(); 'ok'");
                        }
                        Stage::WaitNewTabViaUi if tab != t1 && url == ok_url => {
                            let (list, active) = tabs.snapshot();
                            let ok = list.len() == 2 && active == Some(tab);
                            results.push(("UI-NEW-TAB-BTN", ok, format!("tabs={} active={active:?}", list.len())));
                            // Navigate the new tab (fresh history) from /ok to an unreachable host to test Go back.
                            stage = Stage::WaitErrorFromFirstPage;
                            let _ = views.navigate_tab(tab, unreachable_url);
                        }
                        Stage::WaitBackAfterError if url == ok_url => {
                            results.push(("ERR-UNREACHABLE-GOBACK-CLICK", true, format!("returned to {url} via lethe://err/back click")));
                            stage = Stage::WaitFindUiMatch;
                            let _ = views.push_chrome_event(&Event::OpenFindBar);
                            let _ = views.inspect_sidebar(
                                "(() => { const fi = document.getElementById('find-input'); fi.value = 'lethe'; fi.dispatchEvent(new Event('input')); })()",
                            );
                        }
                        _ => {}
                    }
                }
            }
            TaoEvent::UserEvent(Ev::TitleChanged { tab, title }) => {
                tabs.set_title(tab, &title);
                sync(&tabs, &views, chrome_ready);
            }
            TaoEvent::UserEvent(Ev::NavigationFailed { tab, kind, url, .. }) => {
                tab_errors.insert(tab, (kind, url.clone()));
                let can_back = views.has_error_back_target(tab);
                let html = cert_error::render_error_html(kind, &url, can_back, false);
                let _ = views.show_error_page(tab, &html);
                if stage == Stage::WaitErrorFromFirstPage && kind == ErrorKind::UnreachableHost {
                    let has_enabled_back = html.contains(cert_error::ERR_BACK_URL);
                    results.push((
                        "ERR-UNREACHABLE-BACK-BTN-ENABLED",
                        has_enabled_back,
                        format!("can_back={can_back} has_enabled_back={has_enabled_back}"),
                    ));
                    err_tab = Some(tab);
                    clicked_ack.store(false, Ordering::SeqCst);
                    pending_click_href = Some(cert_error::ERR_RETRY_URL);
                    stage = Stage::WaitRetryAfterError;
                } else if stage == Stage::WaitRetryAfterError && kind == ErrorKind::UnreachableHost {
                    results.push((
                        "ERR-UNREACHABLE-RETRY-CLICK",
                        true,
                        "retry showed the unreachable page again".into(),
                    ));
                    err_tab = Some(tab);
                    clicked_ack.store(false, Ordering::SeqCst);
                    pending_click_href = Some(cert_error::ERR_BACK_URL);
                    stage = Stage::WaitBackAfterError;
                }
            }
            TaoEvent::UserEvent(Ev::FindStepDone {
                tab,
                query,
                case_sensitive,
                found,
            }) => {
                if found {
                    let _ = views.count_find_matches(tab, &query, case_sensitive);
                } else {
                    let _ = views.push_chrome_event(&Event::FindResult {
                        tab,
                        query,
                        active_match: 0,
                        total_matches: 0,
                    });
                    if stage == Stage::WaitFindUiZero {
                        let slot = ui_dom_check.clone();
                        let _ = views.inspect_sidebar_cb(
                            "JSON.stringify({count: document.getElementById('find-count').textContent, noMatch: document.getElementById('find-bar').classList.contains('no-matches')})",
                            move |res| {
                                *slot.lock().unwrap() = Some(res);
                            },
                        );
                    }
                }
            }
            TaoEvent::UserEvent(Ev::FindMatch {
                tab,
                query,
                active_match,
                total_matches,
            }) => {
                let _ = views.push_chrome_event(&Event::FindResult {
                    tab,
                    query,
                    active_match,
                    total_matches,
                });
                if stage == Stage::WaitFindUiMatch {
                    let slot = ui_dom_check.clone();
                    let _ = views.inspect_sidebar_cb(
                        "JSON.stringify({open: !document.getElementById('find-bar').hidden, count: document.getElementById('find-count').textContent, disabledNext: document.getElementById('btn-find-next').disabled})",
                        move |res| {
                            *slot.lock().unwrap() = Some(res);
                        },
                    );
                }
            }
            TaoEvent::UserEvent(Ev::ErrorAction { tab, action }) => {
                if let Some((_, failed_url)) = tab_errors.get(&tab).cloned() {
                    match action {
                        ErrorAction::Retry => {
                            tab_errors.remove(&tab);
                            let _ = views.navigate_tab(tab, &failed_url);
                        }
                        ErrorAction::Back => {
                            tab_errors.remove(&tab);
                            let _ = views.go_back(tab);
                        }
                        _ => {}
                    }
                }
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if clicked_ack.swap(false, Ordering::SeqCst) {
                    pending_click_href = None;
                }
                if let (Some(tab), Some(href)) = (err_tab, pending_click_href) {
                    let js = format!(
                        "(() => {{ const a = document.querySelector('a[href={}]'); if (a) {{ a.click(); return 'clicked'; }} return 'wait'; }})()",
                        serde_json::to_string(href).unwrap()
                    );
                    let ack = clicked_ack.clone();
                    let _ = views.inspect_tab(tab, &js, move |res| {
                        if res.contains("clicked") {
                            ack.store(true, Ordering::SeqCst);
                        }
                    });
                }
                if stage == Stage::WaitBoot && chrome_ready && t1_loaded {
                    // Verify Chrome UI DOM rendered tab 1 + address bar + security warning icon!
                    let slot = ui_dom_check.clone();
                    let _ = views.inspect_sidebar_cb(
                        r#"JSON.stringify({
                            tabs: document.querySelectorAll('#tab-list .tab-item').length,
                            addr: document.getElementById('address-input').value,
                            sec: document.getElementById('security-icon').getAttribute('aria-label'),
                            title: document.querySelector('#tab-list .tab-title')?.textContent
                        })"#,
                        move |res| {
                            *slot.lock().unwrap() = Some(res);
                        },
                    );
                    if let Some(dom) = ui_dom_check.lock().unwrap().take() {
                        let ok = dom.contains(r#"tabs\":1"#)
                            && dom.contains("Connection is not secure")
                            && dom.contains("First OK");
                        results.push(("UI-DOM-RENDER", ok, dom));
                        stage = Stage::WaitSearchNavigate;
                        let next_url = format!("http://127.0.0.1:{port}/other");
                        let script = format!(
                            "const inp = document.getElementById('address-input'); inp.value = {}; document.getElementById('address-form').dispatchEvent(new Event('submit', {{cancelable: true}}));",
                            serde_json::to_string(&next_url).unwrap()
                        );
                        let _ = views.inspect_sidebar(&script);
                    }
                } else if stage == Stage::WaitFindUiMatch {
                    if let Some(dom) = ui_dom_check.lock().unwrap().take() {
                        let ok = dom.contains(r#"open\":true"#)
                            && dom.contains("1 of 1")
                            && dom.contains(r#"disabledNext\":false"#);
                        results.push(("UI-FIND-MATCH-DOM", ok, dom));
                        stage = Stage::WaitFindUiZero;
                        let _ = views.inspect_sidebar(
                            "(() => { const fi = document.getElementById('find-input'); fi.value = 'zzzz'; fi.dispatchEvent(new Event('input')); })()",
                        );
                    }
                } else if stage == Stage::WaitFindUiZero {
                    if let Some(dom) = ui_dom_check.lock().unwrap().take() {
                        let ok = dom.contains("0 of 0") && dom.contains(r#"noMatch\":true"#);
                        results.push(("UI-FIND-ZERO-DOM", ok, dom));
                        stage = Stage::WaitAsleepUi;
                        // A background tab and a pinned tab are asleep; the active tab never
                        // looks asleep, even if it is marked so.
                        let (mut list, active) = tabs.snapshot();
                        for tab in &mut list {
                            tab.discarded = true;
                            // No icon of its own: the site's first letter stands in (U-12).
                            tab.url = "https://sleepy.example/".into();
                            tab.favicon = None;
                        }
                        let mut pinned = list[0].clone();
                        pinned.id = TabId(99);
                        pinned.pinned = true;
                        list.insert(0, pinned);
                        let _ = views.push_chrome_event(&Event::TabsChanged { tabs: list, active });
                        let slot = ui_dom_check.clone();
                        let _ = views.inspect_sidebar_cb(
                            r#"(() => {
                                const rows = [...document.querySelectorAll('#tab-list .tab-item')];
                                const pin = document.querySelector('.pinned-tile');
                                return JSON.stringify({
                                    rows: rows.map(r => r.classList.contains('asleep')),
                                    label: rows[0].getAttribute('aria-label'),
                                    activeLabel: rows[1].getAttribute('aria-label'),
                                    dim: getComputedStyle(rows[0].querySelector('.tab-icon-slot')).opacity,
                                    pin: pin.getAttribute('aria-label'),
                                    letter: rows[0].querySelector('.tab-letter')?.textContent,
                                    tip: rows[0].title.endsWith('Sleeping · Click to wake'),
                                    // A normal window shows neither the private banner nor the split bar.
                                    quiet: ['.private-banner', '.split-bar'].every(
                                        s => getComputedStyle(document.querySelector(s)).display === 'none')
                                });
                            })()"#,
                            move |res| {
                                *slot.lock().unwrap() = Some(res);
                            },
                        );
                    }
                } else if stage == Stage::WaitAsleepUi {
                    if let Some(dom) = ui_dom_check.lock().unwrap().take() {
                        let plain = dom.replace('\\', "");
                        let ok = plain.contains(r#""rows":[true,false]"#)
                            && plain.contains(r#", asleep","activeLabel":null"#)
                            && plain.contains(r#""dim":"0.5""#)
                            && plain.contains("pinned tab, asleep")
                            && plain.contains(r#""letter":"S","tip":true,"quiet":true"#);
                        results.push(("FR-TAB-13-ASLEEP-MARK", ok, dom));
                        stage = Stage::Done;
                    }
                } else if stage == Stage::Done {
                    let all_ok = results.iter().all(|(_, ok, _)| *ok);
                    for (name, ok, detail) in &results {
                        println!("UI_VERIFY check={name} pass={ok} detail={detail}");
                    }
                    stop_http.store(true, Ordering::Relaxed);
                    if all_ok {
                        *flow = ControlFlow::Exit;
                    } else {
                        std::process::exit(1);
                    }
                }
            }
            _ => {}
        }
    });
}
