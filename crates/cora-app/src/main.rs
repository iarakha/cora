use cora_core::{
    DEFAULT_SEARCH_TEMPLATE,
    ipc::{Command, ErrorInfo, Event, Request, TabId},
    tabs::TabManager,
};
use cora_platform_macos::{Ev, Views};
use std::time::{Duration, Instant};
use tao::{
    dpi::LogicalSize,
    event::{Event as TaoEvent, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};

const DEFAULT_HOME_URL: &str = "https://example.com/";

struct AppState {
    tabs: TabManager,
    views: Views,
    chrome_ready: bool,
    bench: bool,
    initial_url: &'static str,
}

impl AppState {
    fn sync_chrome(&self) {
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
            })
        {
            tracing::error!(%e, "push NavState failed");
        }
    }

    fn open_tab(&mut self, window: &Window, url: String) -> anyhow::Result<TabId> {
        let id = self.tabs.open_tab(url.clone());
        self.views.open_tab(window, id, &url)?;
        self.sync_chrome();
        Ok(id)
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
                if let Err(e) = self.open_tab(window, target) {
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
                let next = self.tabs.close_tab(tab);
                if let Err(e) = self.views.close_tab(tab) {
                    error = Some(err_info("tab_close_failed", e));
                } else if let Some(next_id) = next {
                    if let Err(e) = self.views.activate_tab(window, next_id) {
                        error = Some(err_info("tab_activate_failed", e));
                    }
                    self.sync_chrome();
                } else if let Err(e) = self.open_tab(window, DEFAULT_HOME_URL.to_owned()) {
                    error = Some(err_info("tab_new_failed", e));
                }
            }
            Command::TabReopen => {
                if let Some(url) = self.tabs.pop_closed_url()
                    && let Err(e) = self.open_tab(window, url)
                {
                    error = Some(err_info("tab_reopen_failed", e));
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
        }
        self.send_response(req.id, error);
    }

    fn send_response(&self, id: u64, error: Option<ErrorInfo>) {
        if !self.chrome_ready {
            return;
        }
        let ok = error.is_none();
        if let Err(e) = self
            .views
            .push_chrome_event(&Event::Response { id, ok, error })
        {
            tracing::error!(%e, "push Response failed");
        }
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
    mark("event_loop_created");
    let window = WindowBuilder::new()
        .with_title("Cora")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)?;
    mark("window_built");

    let views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut state = AppState {
        tabs: TabManager::new(),
        views,
        chrome_ready: false,
        bench,
        initial_url,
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
                    if !bench && let Err(e) = state.views.probe_tab(tab) {
                        tracing::error!(%e, "probe failed");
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
                state.tabs.set_loading(tab, started, Some(&url));
                let (can_back, can_forward) = state.views.nav_capabilities(tab);
                state.tabs.set_nav_capabilities(tab, can_back, can_forward);
                state.sync_chrome();
            }
            TaoEvent::UserEvent(Ev::TitleChanged { tab, title }) => {
                state.tabs.set_title(tab, &title);
                state.sync_chrome();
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
