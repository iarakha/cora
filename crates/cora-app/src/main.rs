use cora_core::{
    DEFAULT_SEARCH_TEMPLATE,
    ipc::{Command, ErrorInfo, Event, Request, SecurityState, TabId},
    tabs::{TabManager, security_for_url},
};
use cora_platform_macos::{ErrorAction, ErrorKind, Ev, MenuAction, MenuHandle, Views, cert_error};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event as TaoEvent, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::WindowBuilderExtMacOS,
    window::{Theme, Window, WindowBuilder},
};

const DEFAULT_HOME_URL: &str = "https://example.com/";

struct AppState {
    tabs: TabManager,
    views: Views,
    menu: MenuHandle,
    chrome_ready: bool,
    bench: bool,
    initial_url: &'static str,
    find_query: String,
    find_case_sensitive: bool,
    tab_errors: HashMap<TabId, (ErrorKind, String)>,
}

impl AppState {
    fn sync_chrome(&self) {
        let (can_back, can_forward) = self
            .tabs
            .active()
            .map_or((false, false), |t| (t.can_back, t.can_forward));
        self.menu.sync(
            can_back,
            can_forward,
            self.tabs.has_closed_tabs(),
            !self.find_query.is_empty(),
        );
        if !self.chrome_ready {
            return;
        }
        let (tabs, active) = self.tabs.snapshot();
        if let Err(e) = self
            .views
            .push_chrome_event(&Event::TabsChanged { tabs, active })
        {
            tracing::error!(%e, "push TabsChanged failed");
        }
        if let Some(tab) = self.tabs.active()
            && let Err(e) = self.views.push_chrome_event(&Event::NavState {
                tab: tab.id,
                url: tab.url.clone(),
                title: tab.title.clone(),
                loading: tab.loading,
                can_back: tab.can_back,
                can_forward: tab.can_forward,
                security: tab.security,
            })
        {
            tracing::error!(%e, "push NavState failed");
        }
    }

    fn push_event(&self, event: &Event) {
        if self.chrome_ready
            && let Err(e) = self.views.push_chrome_event(event)
        {
            tracing::error!(%e, "push chrome event failed");
        }
    }

    fn open_tab(&mut self, window: &Window, url: String) -> anyhow::Result<TabId> {
        let id = self.tabs.open_tab(url.clone());
        self.views.open_tab(window, id, &url)?;
        self.sync_chrome();
        Ok(id)
    }

    fn open_user_tab(&mut self, window: &Window, url: String) -> anyhow::Result<TabId> {
        let id = self.open_tab(window, url)?;
        self.views.focus_sidebar()?;
        self.push_event(&Event::FocusAddressBar);
        Ok(id)
    }

    fn close_tab(&mut self, window: &Window, tab: TabId) -> Result<(), ErrorInfo> {
        self.tab_errors.remove(&tab);
        let next = self.tabs.close_tab(tab);
        self.views
            .close_tab(tab)
            .map_err(|e| err_info("tab_close_failed", e))?;
        if let Some(next_id) = next {
            self.views
                .activate_tab(window, next_id)
                .map_err(|e| err_info("tab_activate_failed", e))?;
            self.sync_chrome();
        } else {
            self.open_tab(window, DEFAULT_HOME_URL.to_owned())
                .map_err(|e| err_info("tab_new_failed", e))?;
        }
        Ok(())
    }

    fn reopen_tab(&mut self, window: &Window) -> Result<(), ErrorInfo> {
        if let Some(closed) = self.tabs.pop_closed_tab() {
            let id = self.tabs.open_tab_at(closed.index, closed.url.clone());
            self.views
                .open_tab(window, id, &closed.url)
                .map_err(|e| err_info("tab_reopen_failed", e))?;
            self.sync_chrome();
        }
        Ok(())
    }

    fn handle_navigation_failed(&mut self, tab: TabId, kind: ErrorKind, raw_url: String) {
        let failed_url = if raw_url.is_empty() {
            self.tabs
                .get(tab)
                .map(|t| t.url.clone())
                .unwrap_or_default()
        } else {
            raw_url
        };
        self.tab_errors.insert(tab, (kind, failed_url.clone()));
        self.tabs.set_loading(tab, false, Some(&failed_url));
        let sec = if kind == ErrorKind::Certificate {
            SecurityState::Warning
        } else {
            security_for_url(&failed_url, self.views.is_insecure_url(&failed_url))
        };
        self.tabs.set_security(tab, sec);
        let title = match kind {
            ErrorKind::NoInternet => "No internet connection",
            ErrorKind::PageNotFound => "Page not found",
            ErrorKind::UnreachableHost => "Site can’t be reached",
            ErrorKind::Certificate => "Connection not private",
        };
        self.tabs.set_title(tab, title);
        let can_back = self.views.has_error_back_target(tab);
        let (_, can_forward) = self.views.nav_capabilities(tab);
        self.tabs.set_nav_capabilities(tab, can_back, can_forward);
        let html = cert_error::render_error_html(kind, &failed_url, can_back, false);
        if let Err(e) = self.views.show_error_page(tab, &html) {
            tracing::error!(%e, "show_error_page failed");
        }
        self.sync_chrome();
    }

    fn handle_error_action(&mut self, tab: TabId, action: ErrorAction) {
        let Some((kind, failed_url)) = self.tab_errors.get(&tab).cloned() else {
            return;
        };
        match action {
            ErrorAction::Retry => {
                self.tab_errors.remove(&tab);
                self.tabs.set_loading(tab, true, Some(&failed_url));
                if let Err(e) = self.views.navigate_tab(tab, &failed_url) {
                    tracing::error!(%e, "retry navigate failed");
                }
                self.sync_chrome();
            }
            ErrorAction::Back => {
                self.tab_errors.remove(&tab);
                if let Err(e) = self.views.go_back(tab) {
                    tracing::error!(%e, "error go_back failed");
                }
            }
            ErrorAction::CertAdvanced => {
                let can_back = self.views.has_error_back_target(tab);
                let html = cert_error::render_error_html(kind, &failed_url, can_back, true);
                if let Err(e) = self.views.show_error_page(tab, &html) {
                    tracing::error!(%e, "show advanced cert page failed");
                }
            }
            ErrorAction::CertProceed => {
                let host = cert_error::extract_host(&failed_url);
                self.views.allow_insecure_host(&host);
                self.tab_errors.remove(&tab);
                self.tabs.set_security(tab, SecurityState::Warning);
                self.tabs.set_loading(tab, true, Some(&failed_url));
                if let Err(e) = self.views.navigate_tab(tab, &failed_url) {
                    tracing::error!(%e, "proceed navigate failed");
                }
                self.sync_chrome();
            }
        }
    }

    fn step_find(&self, backwards: bool) -> Result<(), ErrorInfo> {
        let Some(active) = self.tabs.active_id() else {
            return Ok(());
        };
        self.views
            .find_in_tab(
                active,
                &self.find_query,
                self.find_case_sensitive,
                backwards,
            )
            .map_err(|e| err_info("find_failed", e))
    }

    fn handle_menu(&mut self, window: &Window, action: MenuAction) {
        let active = self.tabs.active_id();
        let res: anyhow::Result<()> = match action {
            MenuAction::NewTab => self
                .open_user_tab(window, DEFAULT_HOME_URL.to_owned())
                .map(|_| ()),
            MenuAction::CloseTab => active
                .map(|id| {
                    self.close_tab(window, id)
                        .map_err(|e| anyhow::anyhow!(e.message))
                })
                .unwrap_or(Ok(())),
            MenuAction::ReopenTab => self
                .reopen_tab(window)
                .map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::FocusAddressBar => self
                .views
                .focus_sidebar()
                .map(|()| {
                    self.push_event(&Event::FocusAddressBar);
                })
                .map_err(Into::into),
            MenuAction::Find => self
                .views
                .focus_sidebar()
                .map(|()| {
                    self.push_event(&Event::OpenFindBar);
                })
                .map_err(Into::into),
            MenuAction::FindNext => self
                .step_find(false)
                .map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::FindPrev => self.step_find(true).map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::Reload => active
                .map(|id| self.views.reload_tab(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::Back => active
                .map(|id| self.views.go_back(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::Forward => active
                .map(|id| self.views.go_forward(id).map_err(Into::into))
                .unwrap_or(Ok(())),
        };
        if let Err(e) = res {
            tracing::error!(?action, %e, "menu action failed");
        }
    }

    fn handle_request(&mut self, window: &Window, req: Request) {
        let mut error: Option<ErrorInfo> = None;
        match req.cmd {
            Command::ChromeReady { fcp_ms } => {
                if let Some(fcp) = fcp_ms {
                    if self.bench {
                        eprintln!("CORA_BENCH event=chrome_fcp_ipc fcp_ms={fcp:.1}");
                    }
                } else {
                    self.chrome_ready = true;
                    if self.tabs.active_id().is_none()
                        && let Err(e) = self.open_tab(window, self.initial_url.to_owned())
                    {
                        tracing::error!(%e, "deferred tab open failed");
                    }
                    self.sync_chrome();
                }
            }
            Command::TabNew { url } => {
                let target = url
                    .as_deref()
                    .and_then(|u| cora_core::resolve_to_url(u, DEFAULT_SEARCH_TEMPLATE))
                    .unwrap_or_else(|| DEFAULT_HOME_URL.to_owned());
                if let Err(e) = self.open_user_tab(window, target) {
                    error = Some(err_info("tab_new_failed", e));
                }
            }
            Command::TabActivate { tab } => {
                if self.tabs.activate(tab) {
                    if let Err(e) = self.views.activate_tab(window, tab) {
                        error = Some(err_info("tab_activate_failed", e));
                    } else {
                        self.sync_chrome();
                    }
                } else {
                    error = Some(ErrorInfo {
                        code: "unknown_tab",
                        message: format!("unknown tab {}", tab.0),
                    });
                }
            }
            Command::TabClose { tab } => {
                if let Err(err) = self.close_tab(window, tab) {
                    error = Some(err);
                }
            }
            Command::TabReopen => {
                if let Err(err) = self.reopen_tab(window) {
                    error = Some(err);
                }
            }
            Command::TabPin { tab, pinned } => {
                if self.tabs.set_pinned(tab, pinned) {
                    self.sync_chrome();
                } else {
                    error = Some(ErrorInfo {
                        code: "unknown_tab",
                        message: format!("unknown tab {}", tab.0),
                    });
                }
            }
            Command::TabMove { tab, pinned, index } => {
                if self.tabs.move_tab(tab, pinned, index) {
                    self.sync_chrome();
                } else {
                    error = Some(ErrorInfo {
                        code: "unknown_tab",
                        message: format!("unknown tab {}", tab.0),
                    });
                }
            }
            Command::TabDuplicate { tab } => {
                if let Some((new_id, url)) = self.tabs.duplicate_tab(tab) {
                    if let Err(e) = self.views.open_tab(window, new_id, &url) {
                        error = Some(err_info("tab_duplicate_failed", e));
                    } else {
                        self.sync_chrome();
                    }
                } else {
                    error = Some(ErrorInfo {
                        code: "unknown_tab",
                        message: format!("unknown tab {}", tab.0),
                    });
                }
            }
            Command::Navigate { input } => {
                let Some(url) = cora_core::resolve_to_url(&input, DEFAULT_SEARCH_TEMPLATE) else {
                    error = Some(ErrorInfo {
                        code: "invalid_url",
                        message: "unsupported or empty input".into(),
                    });
                    self.send_response(req.id, error);
                    return;
                };
                if let Some(active) = self.tabs.active_id() {
                    self.tabs.set_loading(active, true, Some(&url));
                    if let Err(e) = self.views.navigate_tab(active, &url) {
                        error = Some(err_info("navigate_failed", e));
                    } else {
                        let _ = self.views.focus_active_tab();
                    }
                    self.sync_chrome();
                }
            }
            Command::NavBack => {
                if let Some(active) = self.tabs.active_id()
                    && let Err(e) = self.views.go_back(active)
                {
                    error = Some(err_info("nav_back_failed", e));
                }
            }
            Command::NavForward => {
                if let Some(active) = self.tabs.active_id()
                    && let Err(e) = self.views.go_forward(active)
                {
                    error = Some(err_info("nav_forward_failed", e));
                }
            }
            Command::Reload => {
                if let Some(active) = self.tabs.active_id()
                    && let Err(e) = self.views.reload_tab(active)
                {
                    error = Some(err_info("reload_failed", e));
                }
            }
            Command::Stop => {
                if let Some(active) = self.tabs.active_id() {
                    if let Err(e) = self.views.stop_tab(active) {
                        error = Some(err_info("stop_failed", e));
                    } else {
                        self.tabs.set_loading(active, false, None);
                        self.sync_chrome();
                    }
                }
            }
            Command::FindQuery {
                query,
                case_sensitive,
            } => {
                self.find_query = query;
                self.find_case_sensitive = case_sensitive;
                self.sync_chrome();
                if let Err(err) = self.step_find(false) {
                    error = Some(err);
                }
            }
            Command::FindNext => {
                if let Err(err) = self.step_find(false) {
                    error = Some(err);
                }
            }
            Command::FindPrev => {
                if let Err(err) = self.step_find(true) {
                    error = Some(err);
                }
            }
            Command::FindClear => {
                self.find_query.clear();
                self.sync_chrome();
                if let Some(active) = self.tabs.active_id() {
                    if let Err(e) = self.views.clear_find(active) {
                        error = Some(err_info("find_clear_failed", e));
                    } else {
                        let _ = self.views.focus_active_tab();
                    }
                }
            }
            Command::FocusContent => {
                if let Err(e) = self.views.focus_active_tab() {
                    error = Some(err_info("focus_content_failed", e));
                }
            }
        }
        self.send_response(req.id, error);
    }

    fn send_response(&self, id: u64, error: Option<ErrorInfo>) {
        let ok = error.is_none();
        self.push_event(&Event::Response { id, ok, error });
    }
}

fn err_info(code: &'static str, err: impl std::fmt::Display) -> ErrorInfo {
    ErrorInfo {
        code,
        message: err.to_string(),
    }
}

fn main() -> anyhow::Result<()> {
    let t0 = Instant::now();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let exit_at = std::env::var("CORA_SPIKE_AUTOEXIT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| t0 + Duration::from_millis(ms));
    let bench = std::env::var_os("CORA_BENCH").is_some_and(|v| v == "1");
    let mark = move |ev: &str| {
        if bench {
            eprintln!(
                "CORA_BENCH event={ev} ms={:.1}",
                t0.elapsed().as_secs_f64() * 1e3
            );
        }
    };
    let defer = bench && std::env::var_os("CORA_BENCH_DEFER_CONTENT").is_some_and(|v| v == "1");
    let initial_url = if bench {
        "about:blank"
    } else {
        DEFAULT_HOME_URL
    };

    mark(&format!("main_entry pid={}", std::process::id()));
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let (_menu, menu_handle) = cora_platform_macos::install_menu(event_loop.create_proxy())?;
    mark("event_loop_created");
    let window = WindowBuilder::new()
        .with_title("Cora")
        .with_theme(Some(Theme::Dark))
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(16.0, 12.0))
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)?;
    mark("window_built");

    let views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut state = AppState {
        tabs: TabManager::new(),
        views,
        menu: menu_handle,
        chrome_ready: false,
        bench,
        initial_url,
        find_query: String::new(),
        find_case_sensitive: false,
        tab_errors: HashMap::new(),
    };
    if !defer {
        state.open_tab(&window, initial_url.to_owned())?;
    }
    mark("window_created");
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "window+webviews created"
    );

    let mut initial_loads = 0u8;
    let mut steps: Vec<(Instant, f64, f64)> = vec![];
    event_loop.run(move |event, _, flow| {
        let next = steps.first().map(|s| s.0).into_iter().chain(exit_at).min();
        *flow = next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest(Ok(req))) => {
                if matches!(req.cmd, Command::ChromeReady { fcp_ms: None }) {
                    mark("chrome_ready_ipc");
                }
                state.handle_request(&window, req);
            }
            TaoEvent::UserEvent(Ev::ChromeRequest(Err(err))) => {
                tracing::warn!(%err, "rejected invalid chrome ipc");
            }
            TaoEvent::UserEvent(Ev::Menu(action)) => {
                state.handle_menu(&window, action);
            }
            TaoEvent::UserEvent(Ev::SidebarFinished) => {
                mark("page_finished pane=Sidebar");
                initial_loads = initial_loads.saturating_add(1);
                if initial_loads == 2 && exit_at.is_some() {
                    let n = Instant::now();
                    steps = vec![
                        (n + Duration::from_millis(500), 1000.0, 700.0),
                        (n + Duration::from_millis(1500), 1400.0, 900.0),
                    ];
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, url }) => {
                if !started {
                    mark("page_finished pane=Content");
                    if !bench {
                        if let Err(e) = state.views.probe_tab(tab) {
                            tracing::error!(%e, "probe failed");
                        }
                        if url.starts_with("http")
                            && let Err(e) = state.views.fetch_favicon(tab)
                        {
                            tracing::error!(%e, "fetch_favicon failed");
                        }
                    }
                    initial_loads = initial_loads.saturating_add(1);
                    if initial_loads == 2 && exit_at.is_some() {
                        let n = Instant::now();
                        steps = vec![
                            (n + Duration::from_millis(500), 1000.0, 700.0),
                            (n + Duration::from_millis(1500), 1400.0, 900.0),
                        ];
                    }
                }
                state.tab_errors.remove(&tab);
                state.tabs.set_loading(tab, started, Some(&url));
                let sec = security_for_url(&url, state.views.is_insecure_url(&url));
                state.tabs.set_security(tab, sec);
                let (can_back, can_forward) = state.views.nav_capabilities(tab);
                state.tabs.set_nav_capabilities(tab, can_back, can_forward);
                state.sync_chrome();
            }
            TaoEvent::UserEvent(Ev::NavigationFailed { tab, kind, url }) => {
                state.handle_navigation_failed(tab, kind, url);
            }
            TaoEvent::UserEvent(Ev::ErrorAction { tab, action }) => {
                state.handle_error_action(tab, action);
            }
            TaoEvent::UserEvent(Ev::TitleChanged { tab, title }) => {
                state.tabs.set_title(tab, &title);
                state.sync_chrome();
            }
            TaoEvent::UserEvent(Ev::FaviconChanged { tab, favicon }) => {
                state.tabs.set_favicon(tab, favicon);
                state.sync_chrome();
            }
            TaoEvent::UserEvent(Ev::FindStepDone {
                tab,
                query,
                case_sensitive,
                found,
            }) => {
                if found {
                    if let Err(e) = state.views.count_find_matches(tab, &query, case_sensitive) {
                        tracing::error!(%e, "count_find_matches failed");
                    }
                } else {
                    state.push_event(&Event::FindResult {
                        tab,
                        query,
                        active_match: 0,
                        total_matches: 0,
                    });
                }
            }
            TaoEvent::UserEvent(Ev::FindMatch {
                tab,
                query,
                active_match,
                total_matches,
            }) => {
                state.push_event(&Event::FindResult {
                    tab,
                    query,
                    active_match,
                    total_matches,
                });
            }
            TaoEvent::UserEvent(Ev::Download(event)) => {
                use cora_platform_macos::DownloadEvent::*;
                match event {
                    Started { path, .. } => tracing::info!(?path, "download started"),
                    Rejected { reason, .. } => tracing::warn!(%reason, "download rejected"),
                    Completed { path, success, .. } => {
                        tracing::info!(?path, success, "download completed")
                    }
                }
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();
                if exit_at.is_some_and(|t| now >= t) {
                    tracing::info!(ms = t0.elapsed().as_millis() as u64, "autoexit");
                    *flow = ControlFlow::Exit;
                } else if steps.first().is_some_and(|s| now >= s.0) {
                    let (_, w, h) = steps.remove(0);
                    tracing::info!(w, h, "set_inner_size");
                    window.set_inner_size(LogicalSize::new(w, h));
                }
            }
            TaoEvent::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            TaoEvent::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                if let Err(e) = state.views.resize(&window) {
                    tracing::error!(%e, "resize failed");
                }
            }
            _ => {}
        }
    });
}
