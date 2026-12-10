//! Live M2 verification across Figma DS tokens + FR-TAB-03..11 + FR-CMD-01..04 + FR-NAV-05 + FR-ADV-04.
//! Run: `cargo run -p lethe-platform-macos --example m2_verify`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::{
    ipc::{Command, Event},
    palette::{self, PaletteAction, SessionIndex},
    tabs::TabManager,
};
use lethe_platform_macos::{Ev, Views};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::Event as TaoEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::WindowBuilderExtMacOS,
    window::Theme,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    WaitChrome,
    CheckNewTabPage,
    CheckDsTokens,
    ContextPinTab2,
    ContextUnpinTab2,
    DragPinTab1,
    DragReorderPinned,
    DuplicatePinnedTab,
    CheckUnreadAndContextMenu,
    CheckCollapseAndPeek,
    CheckPaletteAndAutocomplete,
    CheckOverview,
    Done,
}

fn sync(tabs: &TabManager, views: &Views) {
    let (list, active) = tabs.snapshot();
    let _ = views.push_chrome_event(&Event::TabsChanged { tabs: list, active });
}

fn parse_dom_json(raw: &str) -> serde_json::Value {
    if let Ok(serde_json::Value::String(inner)) = serde_json::from_str::<serde_json::Value>(raw)
        && let Ok(v) = serde_json::from_str(&inner)
    {
        return v;
    }
    serde_json::from_str(raw).unwrap_or(serde_json::Value::Null)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let (_menu, _menu_handle) = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe M2 Verify")
        .with_theme(Some(Theme::Dark))
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(16.0, 12.0))
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&event_loop)?;

    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let mut index = SessionIndex::new();
    index.add_bookmark("https://example.com/", "Example Domain");
    index.record_visit("https://gamma.test/docs", "Gamma Docs");

    let t1 = tabs.open_tab("about:blank");
    let t2 = tabs.open_tab("about:blank");
    let t3 = tabs.open_tab("https://gamma.test/docs");
    tabs.set_title(t1, "Alpha");
    tabs.set_title(t2, "Beta");
    tabs.set_title(t3, "Gamma");
    tabs.set_loading(t1, false, None);
    tabs.set_loading(t2, false, None);
    tabs.set_loading(t3, false, None);
    tabs.activate(t1);
    views.open_tab(&window, t1, "lethe://newtab/index.html")?;

    let mut stage = Stage::WaitChrome;
    // WebKit throttles timers in a window that is not on screen, so allow for slow steps.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let dom_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let pending_check = Arc::new(AtomicBool::new(false));
    let mut pending_since: Option<Instant> = None;
    let mut step_started = Instant::now();
    let mut collapsed = false;
    let mut newtab_loaded = false;
    let mut dispatched_substep = false;

    // WebKit wakes the loop about every 33 ms here, so the 60 ms step keeps its own due time: a
    // wait restarted by each event would never expire.
    let mut next_step = Instant::now();

    event_loop.run(move |event, _, flow| {
        let step_due = matches!(event, TaoEvent::NewEvents(_)) && Instant::now() >= next_step;
        if step_due {
            next_step = Instant::now() + Duration::from_millis(60);
        }
        *flow = ControlFlow::WaitUntil(next_step);
        if Instant::now() > deadline {
            for (name, ok, detail) in &results {
                println!("M2_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("M2_VERIFY TIMEOUT at stage={stage:?} newtab_loaded={newtab_loaded}");
            std::process::exit(1);
        }

        match event {
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, url }) => {
                if tab == t1 && !started && url.starts_with("lethe://newtab/") {
                    newtab_loaded = true;
                }
            }
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(req), ..
            }) => {
                match req.cmd {
                    Command::ChromeReady { fcp_ms: None } => {
                        sync(&tabs, &views);
                        if stage == Stage::WaitChrome {
                            stage = Stage::CheckNewTabPage;
                            step_started = Instant::now();
                        }
                    }
                    Command::TabPin { tab, pinned } => {
                        tabs.set_pinned(tab, pinned);
                        sync(&tabs, &views);
                    }
                    Command::TabMove { tab, pinned, index: idx } => {
                        tabs.move_tab(tab, pinned, idx);
                        sync(&tabs, &views);
                    }
                    Command::TabDuplicate { tab } => {
                        if let Some((new_id, _url)) = tabs.duplicate_tab(tab) {
                            let _ = views.open_tab(&window, new_id, "about:blank");
                            tabs.set_loading(new_id, false, None);
                            sync(&tabs, &views);
                        }
                    }
                    Command::TabMuteToggle { tab } => {
                        tabs.toggle_mute(tab);
                        sync(&tabs, &views);
                    }
                    Command::TabActivate { tab } => {
                        tabs.activate(tab);
                        sync(&tabs, &views);
                    }
                    Command::SidebarToggle => {
                        collapsed = !collapsed;
                        let _ = views.set_chrome_layout(&window, collapsed, false);
                        let _ = views.push_chrome_event(&Event::SidebarState {
                            collapsed,
                            peeking: false,
                            width: 260,
                            locked: false,
                        });
                    }
                    Command::SidebarPeek { peeking } => {
                        let _ = views.set_chrome_layout(&window, collapsed, collapsed && peeking);
                        let _ = views.push_chrome_event(&Event::SidebarState {
                            collapsed,
                            peeking: collapsed && peeking,
                            width: 260,
                            locked: false,
                        });
                    }
                    Command::PaletteQuery { query } => {
                        let (snap, _) = tabs.snapshot();
                        let groups = palette::query_palette(
                            &query,
                            &snap,
                            index.history(),
                            index.bookmarks(),
                        );
                        let _ = views.push_chrome_event(&Event::PaletteResults { query, groups });
                    }
                    Command::PaletteExecute { action, .. } => {
                        if let PaletteAction::ActivateTab { tab } = action {
                            tabs.activate(tab);
                            sync(&tabs, &views);
                        }
                        let _ = views.set_chrome_layout(&window, collapsed, false);
                    }
                    Command::OverlayClose => {
                        let _ = views.set_chrome_layout(&window, collapsed, false);
                    }
                    Command::AutocompleteQuery { prefix } => {
                        let (snap, _) = tabs.snapshot();
                        let suggestion = palette::autocomplete_prefix(
                            &prefix,
                            &snap,
                            index.history(),
                            index.bookmarks(),
                        );
                        let _ = views.push_chrome_event(&Event::AutocompleteSuggestion {
                            suggestion,
                        });
                    }
                    _ => {}
                }
                let _ = views.push_chrome_event(&Event::Response {
                    id: req.id,
                    ok: true,
                    error: None,
                });
            }
            TaoEvent::NewEvents(_) if step_due => {
                if pending_check.load(Ordering::SeqCst) {
                    if pending_since.is_some_and(|t| t.elapsed() > Duration::from_millis(600)) {
                        pending_check.store(false, Ordering::SeqCst);
                        pending_since = None;
                    } else {
                        return;
                    }
                } else {
                    pending_since = None;
                }
                match stage {
                    Stage::WaitChrome => {}
                    Stage::CheckDsTokens => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains("260")
                                && dom.contains("rgb(20, 20, 22)")
                                && dom.contains("ui-rounded")
                                && dom.contains(r#"noBrandRow\":true"#)
                                && dom.contains(r#"brandedChrome\":true"#);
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
                            pending_since = Some(Instant::now());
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
                                        noBrandRow: !document.querySelector('.brand-row') && !!document.getElementById('btn-sidebar-toggle') && !!document.getElementById('btn-new-tab'),
                                        brandedChrome: document.title === 'Lethe' && location.href === 'lethe://ui/index.html'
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
                            pending_since = Some(Instant::now());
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
                            pending_since = Some(Instant::now());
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
                            pending_since = Some(Instant::now());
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
                            pending_since = Some(Instant::now());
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
                            // Make background pinned tab t1 update title -> unread dot, then mute via context menu!
                            tabs.set_title(t1, "Alpha (2 new)");
                            sync(&tabs, &views);
                            stage = Stage::CheckUnreadAndContextMenu;
                            step_started = Instant::now();
                            dispatched_substep = false;
                            return;
                        }
                        if step_started.elapsed() > Duration::from_millis(80)
                            && tabs.snapshot().0.len() == 4
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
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
                    Stage::CheckUnreadAndContextMenu => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"unreadTiles\":1"#)
                                // A pinned tab: no "Close others/below", but "Close and unpin".
                                && dom.contains(r#"menuCount\":7"#)
                                && dom.contains(r#"hasMutedIcon\":true"#)
                                && dom.contains(r#"unmuteLabel\":true"#);
                            results.push(("FR-TAB-04/05-UNREAD-MUTE-MENU", ok, dom));
                            stage = Stage::CheckCollapseAndPeek;
                            step_started = Instant::now();
                            dispatched_substep = false;
                            let _ = views.inspect_sidebar(
                                "document.getElementById('btn-sidebar-toggle').click()",
                            );
                            return;
                        }
                        if !dispatched_substep && step_started.elapsed() > Duration::from_millis(80)
                        {
                            dispatched_substep = true;
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const tile = document.querySelector('#pinned-grid .pinned-tile.unread');
                                    window.__m2Unread = document.querySelectorAll('#pinned-grid .pinned-tile.unread').length;
                                    if (tile) {
                                        tile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 180 }));
                                        window.__m2MenuCount = document.querySelectorAll('#tab-context-menu .context-menu-btn').length;
                                        const muteBtn = Array.from(document.querySelectorAll('#tab-context-menu .context-menu-btn')).find(b => b.textContent === 'Mute');
                                        if (muteBtn) muteBtn.click();
                                    }
                                })()"#,
                            );
                        }
                        if dispatched_substep
                            && step_started.elapsed() > Duration::from_millis(200)
                            && tabs.get(t1).is_some_and(|t| t.muted)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"(() => {
                                    const mutedEl = document.querySelector('#pinned-grid .tab-audio[aria-label="Muted"]');
                                    const tile = mutedEl?.closest('.pinned-tile');
                                    let unmuteLabel = false;
                                    if (tile) {
                                        tile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 180 }));
                                        unmuteLabel = Array.from(document.querySelectorAll('#tab-context-menu .context-menu-btn')).some(b => b.textContent === 'Unmute');
                                        document.body.click();
                                    }
                                    return JSON.stringify({
                                        unreadTiles: window.__m2Unread || 0,
                                        menuCount: window.__m2MenuCount || 0,
                                        hasMutedIcon: Boolean(mutedEl),
                                        unmuteLabel
                                    });
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::CheckCollapseAndPeek => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom_json(&dom);
                            let ok = v["collapsedState"] == "collapsed"
                                && v["peekState"] == "true"
                                && v["peekShadow"]
                                    .as_str()
                                    .is_some_and(|s| !s.is_empty() && s != "none")
                                && v["expandedState"] == "open";
                            results.push(("FR-TAB-08-COLLAPSE-PEEK", ok, dom));
                            stage = Stage::CheckPaletteAndAutocomplete;
                            step_started = Instant::now();
                            dispatched_substep = false;
                            let _ = views.set_chrome_layout(&window, false, true);
                            let _ = views.push_chrome_event(&Event::OpenPalette {
                                mode: "default".into(),
                            });
                            return;
                        }
                        if !dispatched_substep && collapsed && step_started.elapsed() > Duration::from_millis(80)
                        {
                            dispatched_substep = true;
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    window.__m2Collapsed = document.body.dataset.sidebar;
                                    const hover = () => document.getElementById('sidebar').dispatchEvent(new MouseEvent('mousemove', { clientX: 4, clientY: 20, bubbles: true }));
                                    hover();
                                    const poll = () => {
                                        if (document.body.dataset.peek === 'true') {
                                            window.__m2Peek = 'true';
                                            // Since 1299939 the peek is a floating card: its shadow sits on .sidebar-body, not on #sidebar.
                                            window.__m2PeekShadow = getComputedStyle(document.querySelector('#sidebar .sidebar-body')).boxShadow;
                                            document.getElementById('btn-sidebar-toggle').click();
                                        } else {
                                            // The collapse event can arrive after the first hover; repeat it until peek shows.
                                            hover();
                                            setTimeout(poll, 20);
                                        }
                                    };
                                    setTimeout(poll, 20);
                                })()"#,
                            );
                        }
                        if dispatched_substep
                            && !collapsed
                            && step_started.elapsed() > Duration::from_millis(120)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    collapsedState: window.__m2Collapsed,
                                    peekState: window.__m2Peek,
                                    peekShadow: window.__m2PeekShadow,
                                    expandedState: document.body.dataset.sidebar
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::CheckPaletteAndAutocomplete => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let v = parse_dom_json(&dom);
                            if v["done"] == true {
                                let ok = v["groups"]
                                    .as_str()
                                    .is_some_and(|g| g.starts_with("Search,Open tabs"))
                                    && v["tabCountUnchanged"] == true
                                    && v["acValue"] == "gamma.test/docs"
                                    && v["acSel"] == true;
                                results.push(("FR-CMD-01..04/FR-NAV-05", ok, dom));
                                stage = Stage::CheckOverview;
                                step_started = Instant::now();
                                dispatched_substep = false;
                                let _ = views.set_chrome_layout(&window, false, true);
                                let _ = views.push_chrome_event(&Event::OpenOverview);
                                return;
                            }
                        }
                        if !dispatched_substep && step_started.elapsed() > Duration::from_millis(80)
                        {
                            dispatched_substep = true;
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    window.__m2PaletteDone = false;
                                    const beforeCount = document.querySelectorAll('#pinned-grid .pinned-tile, #tab-list .tab-item').length;
                                    const pi = document.getElementById('palette-input');
                                    pi.value = 'gamma';
                                    pi.dispatchEvent(new Event('input'));
                                    const waitResults = () => {
                                        const tabRow = Array.from(document.querySelectorAll('#palette-results .palette-row')).find(r => r.textContent.includes('Switch to tab'));
                                        if (!tabRow) {
                                            setTimeout(waitResults, 20);
                                            return;
                                        }
                                        window.__m2Groups = Array.from(document.querySelectorAll('#palette-results .palette-group-label')).map(e => e.textContent).join(',');
                                        tabRow.click();
                                        setTimeout(() => {
                                            const afterCount = document.querySelectorAll('#pinned-grid .pinned-tile, #tab-list .tab-item').length;
                                            window.__m2TabCountSame = (beforeCount === afterCount);
                                            const ai = document.getElementById('address-input');
                                            ai.focus();
                                            ai.value = 'gamma.test/d';
                                            ai.dispatchEvent(new Event('input'));
                                            const waitAc = () => {
                                                if (ai.value === 'gamma.test/docs' && ai.selectionEnd > ai.selectionStart) {
                                                    window.__m2PaletteDone = true;
                                                } else {
                                                    setTimeout(waitAc, 20);
                                                }
                                            };
                                            setTimeout(waitAc, 20);
                                        }, 50);
                                    };
                                    setTimeout(waitResults, 20);
                                })()"#,
                            );
                        }
                        if dispatched_substep && step_started.elapsed() > Duration::from_millis(120)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    done: Boolean(window.__m2PaletteDone),
                                    groups: window.__m2Groups || '',
                                    tabCountUnchanged: Boolean(window.__m2TabCountSame),
                                    acValue: document.getElementById('address-input').value,
                                    acSel: document.getElementById('address-input').selectionEnd > document.getElementById('address-input').selectionStart
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::CheckOverview => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"filtered\":1"#)
                                && dom.contains(r#"closed\":true"#);
                            results.push(("FR-TAB-11-OVERVIEW", ok, dom));
                            stage = Stage::Done;
                            return;
                        }
                        if !dispatched_substep && step_started.elapsed() > Duration::from_millis(80)
                        {
                            dispatched_substep = true;
                            let _ = views.inspect_sidebar(
                                r#"(() => {
                                    const os = document.getElementById('overview-search');
                                    os.value = 'Beta';
                                    os.dispatchEvent(new Event('input'));
                                    window.__m2OverviewFiltered = document.querySelectorAll('#overview-grid .overview-card').length;
                                    os.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
                                    window.__m2OverviewClosed = document.getElementById('overview-overlay').hidden;
                                })()"#,
                            );
                        }
                        if dispatched_substep && step_started.elapsed() > Duration::from_millis(160)
                        {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            let _ = views.inspect_sidebar_cb(
                                r#"JSON.stringify({
                                    filtered: window.__m2OverviewFiltered || 0,
                                    closed: Boolean(window.__m2OverviewClosed)
                                })"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            );
                        }
                    }
                    Stage::CheckNewTabPage => {
                        if let Some(dom) = dom_slot.lock().unwrap().take() {
                            let ok = dom.contains(r#"ipc\":\"undefined"#)
                                && dom.contains(r#"tiles\":6"#)
                                && dom.contains(r#"hasClock\":true"#)
                                && dom.contains(r#"hasBrandFavicon\":true"#)
                                && dom.contains(r#"invalidRejected\":true"#);
                            results.push(("FR-ADV-04-NEWTAB", ok, dom));
                            stage = Stage::CheckDsTokens;
                            step_started = Instant::now();
                            dispatched_substep = false;
                            return;
                        }
                        if newtab_loaded && step_started.elapsed() > Duration::from_millis(120) {
                            pending_check.store(true, Ordering::SeqCst);
                            pending_since = Some(Instant::now());
                            let slot = dom_slot.clone();
                            let flag = pending_check.clone();
                            if let Err(e) = views.inspect_tab(
                                t1,
                                r#"(() => {
                                    try {
                                        document.querySelector('.fav-edit-btn')?.click();
                                        document.getElementById('nt-edit-url').value = 'not a url';
                                        document.getElementById('nt-edit-form').dispatchEvent(new Event('submit', { cancelable: true }));
                                        const invalidRejected = !document.getElementById('nt-edit-error').hidden;
                                        document.getElementById('nt-edit-cancel').click();
                                        return JSON.stringify({
                                            ipc: typeof window.ipc,
                                            tiles: document.querySelectorAll('#nt-favorites .fav-card').length,
                                            hasClock: /^\d{2}:\d{2}$/.test(document.getElementById('nt-clock').textContent),
                                            hasGreeting: document.getElementById('nt-greeting').textContent.length > 0,
                                            hasBrandFavicon: document.querySelector('link[sizes="32x32"]')?.href === "lethe://newtab/lethe-favicon.svg",
                                            invalidRejected
                                        });
                                    } catch (err) {
                                        return JSON.stringify({ err: String(err), href: location.href, ready: document.readyState });
                                    }
                                })()"#,
                                move |res| {
                                    *slot.lock().unwrap() = Some(res);
                                    flag.store(false, Ordering::SeqCst);
                                },
                            ) {
                                eprintln!("inspect_tab error: {e}");
                            }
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
