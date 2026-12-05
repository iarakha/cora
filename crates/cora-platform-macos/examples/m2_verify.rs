//! Live M2 verification: Figma Design System computed tokens + FR-TAB-03 pinned grid,
//! Pin/Unpin context menu, single-level drag reorder, and duplicate tab via real WKWebView.
//! Run: `cargo run -p cora-platform-macos --example m2_verify`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use cora_core::{ipc::Command, ipc::Event, tabs::TabManager};
use cora_platform_macos::{Ev, Views};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event as TaoEvent, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::WindowBuilderExtMacOS,
    window::{Theme, WindowBuilder},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    WaitChrome,
    CheckDsTokens,
    ContextPinTab2,
    ContextUnpinTab2,
    DragPinTab1,
    DragReorderPinned,
    DuplicatePinnedTab,
    Done,
}

fn sync(tabs: &TabManager, views: &Views) {
    let (list, active) = tabs.snapshot();
    let _ = views.push_chrome_event(&Event::TabsChanged { tabs: list, active });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let (_menu, _menu_handle) = cora_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = WindowBuilder::new()
        .with_title("Cora M2 Verify")
        .with_theme(Some(Theme::Dark))
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(16.0, 12.0))
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&event_loop)?;

    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let t1 = tabs.open_tab("about:blank");
    let t2 = tabs.open_tab("about:blank");
    let t3 = tabs.open_tab("about:blank");
    tabs.set_title(t1, "Alpha");
    tabs.set_title(t2, "Beta");
    tabs.set_title(t3, "Gamma");
    tabs.set_loading(t1, false, None);
    tabs.set_loading(t2, false, None);
    tabs.set_loading(t3, false, None);
    tabs.activate(t1);
    views.open_tab(&window, t1, "about:blank")?;

    let mut stage = Stage::WaitChrome;
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let dom_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let pending_check = Arc::new(AtomicBool::new(false));
    let mut step_started = Instant::now();

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(60));
        if Instant::now() > deadline {
            for (name, ok, detail) in &results {
                println!("M2_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("M2_VERIFY TIMEOUT at stage={stage:?}");
            std::process::exit(1);
        }

        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(req), ..
            }) => {
                match req.cmd {
                    Command::ChromeReady { fcp_ms: None } => {
                        sync(&tabs, &views);
                        if stage == Stage::WaitChrome {
                            stage = Stage::CheckDsTokens;
                            step_started = Instant::now();
                        }
                    }
                    Command::TabPin { tab, pinned } => {
                        tabs.set_pinned(tab, pinned);
                        sync(&tabs, &views);
                    }
                    Command::TabMove { tab, pinned, index } => {
                        tabs.move_tab(tab, pinned, index);
                        sync(&tabs, &views);
                    }
                    Command::TabDuplicate { tab } => {
                        if let Some((new_id, url)) = tabs.duplicate_tab(tab) {
                            let _ = views.open_tab(&window, new_id, &url);
                            sync(&tabs, &views);
                        }
                    }
                    _ => {}
                }
                let _ = views.push_chrome_event(&Event::Response {
                    id: req.id,
                    ok: true,
                    error: None,
                });
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if pending_check.load(Ordering::SeqCst) {
                    return;
                }
                match stage {
                    Stage::WaitChrome => {}
                    Stage::CheckDsTokens => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains("260")
                                && dom.contains("rgb(20, 20, 22)")
                                && dom.contains("ui-rounded")
                                && dom.contains(r#"hasLogo\":true"#);
                            results.push(("DS-TOKENS-COMPUTED", ok, dom));
                            stage = Stage::ContextPinTab2;
                            step_started = Instant::now();
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const rows = document.querySelectorAll('#tab-list .tab-item');
                                    rows[1].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 220 }));
                                    const btns = Array.from(document.querySelectorAll('#tab-context-menu .context-menu-btn'));
                                    const pinBtn = btns.find(b => b.textContent === 'Pin');
                                    if (pinBtn) pinBtn.click();
                                })()"#,
                            );
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80) {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const sb = document.getElementById('sidebar');
                                    const cs = getComputedStyle(sb);
                                    const rect = sb.getBoundingClientRect();
                                    return JSON.stringify({
                                        w: Math.round(rect.width),
                                        bg: cs.backgroundColor,
                                        font: cs.fontFamily,
                                        hasLogo: Boolean(document.querySelector('.brand-logo'))
                                    });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::ContextPinTab2 => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"pinned\":1"#)
                                && dom.contains(r#"normal\":2"#)
                                && dom.contains(r#"hasGlobe\":true"#)
                                && dom.contains(r#"pinnedTitle\":\"Beta"#);
                            results.push(("FR-TAB-03-CONTEXT-PIN", ok, dom));
                            stage = Stage::ContextUnpinTab2;
                            step_started = Instant::now();
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const tile = document.querySelector('#pinned-grid .pinned-tile');
                                    tile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 160 }));
                                    const btns = Array.from(document.querySelectorAll('#tab-context-menu .context-menu-btn'));
                                    const unpinBtn = btns.find(b => b.textContent === 'Unpin');
                                    if (unpinBtn) unpinBtn.click();
                                })()"#,
                            );
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80)
                            && tabs.get(t2).is_some_and(|t| t.pinned)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    pinned: document.querySelectorAll('#pinned-grid .pinned-tile').length,
                                    normal: document.querySelectorAll('#tab-list .tab-item').length,
                                    hasGlobe: Boolean(document.querySelector('#pinned-grid .pinned-tile .tab-globe')),
                                    pinnedTitle: document.querySelector('#pinned-grid .pinned-tile')?.getAttribute('title')
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::ContextUnpinTab2 => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"pinned\":0"#)
                                && dom.contains(r#"pinnedHidden\":true"#)
                                && dom.contains("Alpha,Beta,Gamma");
                            results.push(("FR-TAB-03-CONTEXT-UNPIN", ok, dom));
                            stage = Stage::DragPinTab1;
                            step_started = Instant::now();
                            // Dispatch dragstart on row 0 (Alpha) and drop onto #pinned-section
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const row = document.querySelector('#tab-list .tab-item');
                                    const ps = document.getElementById('pinned-section');
                                    row.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true }));
                                    ps.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true }));
                                    ps.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true }));
                                    row.dispatchEvent(new DragEvent('dragend', { bubbles: true }));
                                })()"#,
                            );
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80)
                            && tabs.get(t2).is_some_and(|t| !t.pinned)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    pinned: document.querySelectorAll('#pinned-grid .pinned-tile').length,
                                    pinnedHidden: document.getElementById('pinned-section').hidden,
                                    order: Array.from(document.querySelectorAll('#tab-list .tab-title')).map(el => el.textContent).join(',')
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::DragPinTab1 => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"pinned\":1"#) && dom.contains(r#"nested\":0"#);
                            results.push(("FR-TAB-03-DRAG-TO-PIN", ok, dom));
                            // Also pin Gamma cleanly, then drag Alpha onto Gamma to reorder single-level.
                            tabs.set_pinned(t3, true);
                            sync(&tabs, &views);
                            stage = Stage::DragReorderPinned;
                            step_started = Instant::now();
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    setTimeout(() => {
                                        const tiles = document.querySelectorAll('#pinned-grid .pinned-tile');
                                        tiles[0].dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true }));
                                        tiles[1].dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true }));
                                        tiles[1].dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true }));
                                        tiles[0].dispatchEvent(new DragEvent('dragend', { bubbles: true }));
                                    }, 40);
                                })()"#,
                            );
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80)
                            && tabs.get(t1).is_some_and(|t| t.pinned)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    pinned: document.querySelectorAll('#pinned-grid .pinned-tile').length,
                                    nested: document.querySelectorAll('#pinned-grid .pinned-tile .pinned-grid').length
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::DragReorderPinned => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains("Gamma,Alpha");
                            results.push(("FR-TAB-03-SINGLE-LEVEL-REORDER", ok, dom));
                            stage = Stage::DuplicatePinnedTab;
                            step_started = Instant::now();
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const tile = document.querySelector('#pinned-grid .pinned-tile');
                                    tile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 160 }));
                                    const btns = Array.from(document.querySelectorAll('#tab-context-menu .context-menu-btn'));
                                    const dupBtn = btns.find(b => b.textContent === 'Duplicate');
                                    if (dupBtn) dupBtn.click();
                                })()"#,
                            );
                            return;
                        }
                        let (snap, _) = tabs.snapshot();
                        if step_started.elapsed() > Duration::from_millis(120)
                            && snap.first().is_some_and(|t| t.id == t3)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    pinnedOrder: Array.from(document.querySelectorAll('#pinned-grid .pinned-tile')).map(el => el.getAttribute('title')).join(',')
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::DuplicatePinnedTab => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"pinned\":3"#) && dom.contains(r#"normal\":1"#);
                            results.push(("FR-TAB-03-DUPLICATE-PINNED", ok, dom));
                            stage = Stage::Done;
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80)
                            && tabs.snapshot().0.len() == 4
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    pinned: document.querySelectorAll('#pinned-grid .pinned-tile').length,
                                    normal: document.querySelectorAll('#tab-list .tab-item').length
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::Done => {
                        let all_ok = results.iter().all(|(_, ok, _)| *ok);
                        for (name, ok, detail) in &results {
                            println!("M2_VERIFY check={name} pass={ok} detail={detail}");
                        }
                        println!(
                            "M2_VERIFY_SUMMARY total={} pass={} ms={}",
                            results.len(),
                            results.iter().filter(|(_, ok, _)| *ok).count(),
                            t0.elapsed().as_millis()
                        );
                        if all_ok {
                            *flow = ControlFlow::Exit;
                        } else {
                            std::process::exit(1);
                        }
                    }
                }
            }
            _ => {}
        }
    });
}
