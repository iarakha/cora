use cora_core::{
    DEFAULT_SEARCH_TEMPLATE,
    ipc::{Command, ErrorInfo, Event, Request, SecurityState, TabId},
    palette::{self, PaletteAction, SessionIndex},
    tabs::{TabManager, security_for_url},
    ui_prefs::{self, DEFAULT_SIDEBAR_WIDTH, UiPrefs},
};
use cora_platform_macos::{
    ErrorAction, ErrorKind, Ev, MenuAction, MenuHandle, TOPBAR_H, Views, cert_error,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU64},
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event as TaoEvent, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::macos::WindowBuilderExtMacOS,
    window::{Theme, Window, WindowBuilder, WindowId},
};

const DEFAULT_HOME_URL: &str = "cora://newtab/index.html";
const AUDIO_POLL_INTERVAL: Duration = Duration::from_millis(1200);

struct WindowState {
    window: Window,
    tabs: TabManager,
    views: Views,
    chrome_ready: bool,
    sidebar_collapsed: bool,
    sidebar_peeking: bool,
    modal_overlay: bool,
    find_query: String,
    find_case_sensitive: bool,
    tab_errors: HashMap<TabId, (ErrorKind, String)>,
}

struct App {
    t0: Instant,
    tx: EventLoopProxy<Ev>,
    menu: MenuHandle,
    seq: Arc<AtomicU64>,
    bench: bool,
    initial_url: &'static str,
    ui_prefs_path: PathBuf,
    session_index: SessionIndex,
    windows: HashMap<WindowId, WindowState>,
    focused_window: Option<WindowId>,
}

fn default_ui_prefs_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("CORA_STATE_DIR") {
        return PathBuf::from(dir).join("ui_prefs.json");
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("Cora")
        .join("ui_prefs.json")
}

fn build_browser_window(target: &EventLoopWindowTarget<Ev>) -> anyhow::Result<Window> {
    Ok(WindowBuilder::new()
        .with_title("Cora")
        .with_theme(Some(Theme::Dark))
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(16.0, 12.0))
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(target)?)
}

impl WindowState {
    fn sync_chrome(&self, menu: &MenuHandle, is_focused: bool) {
        if is_focused {
            let (can_back, can_forward) = self
                .tabs
                .active()
                .map_or((false, false), |t| (t.can_back, t.can_forward));
            menu.sync(
                can_back,
                can_forward,
                self.tabs.has_closed_tabs(),
                !self.find_query.is_empty(),
            );
        }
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

    fn apply_sidebar_layout(&mut self, prefs_path: Option<&Path>) -> Result<(), ErrorInfo> {
        let overlay = self.modal_overlay || (self.sidebar_collapsed && self.sidebar_peeking);
        self.views
            .set_chrome_layout(&self.window, self.sidebar_collapsed, overlay)
            .map_err(|e| err_info("sidebar_layout_failed", e))?;
        self.push_event(&Event::SidebarState {
            collapsed: self.sidebar_collapsed,
            peeking: self.sidebar_peeking,
            width: DEFAULT_SIDEBAR_WIDTH,
        });
        if let Some(path) = prefs_path {
            let prefs = UiPrefs {
                sidebar_collapsed: self.sidebar_collapsed,
                sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            };
            if let Err(e) = ui_prefs::save_ui_prefs(path, &prefs) {
                tracing::warn!(%e, "failed to save ui_prefs");
            }
        }
        Ok(())
    }

    fn open_tab(&mut self, url: String, menu: &MenuHandle, focused: bool) -> anyhow::Result<TabId> {
        let id = self.tabs.open_tab(url.clone());
        self.views.open_tab(&self.window, id, &url)?;
        self.sync_chrome(menu, focused);
        Ok(id)
    }

    fn open_user_tab(
        &mut self,
        url: String,
        menu: &MenuHandle,
        focused: bool,
    ) -> anyhow::Result<TabId> {
        let id = self.open_tab(url, menu, focused)?;
        self.open_palette_overlay("new_tab")
            .map_err(|e| anyhow::anyhow!(e.message))?;
        Ok(id)
    }

    fn open_palette_overlay(&mut self, mode: &str) -> Result<(), ErrorInfo> {
        self.modal_overlay = true;
        self.sidebar_peeking = false;
        self.apply_sidebar_layout(None)?;
        self.views
            .focus_sidebar()
            .map_err(|e| err_info("focus_sidebar_failed", e))?;
        self.push_event(&Event::OpenPalette {
            mode: mode.to_owned(),
        });
        Ok(())
    }

    fn open_overview_overlay(&mut self) -> Result<(), ErrorInfo> {
        self.modal_overlay = true;
        self.sidebar_peeking = false;
        self.apply_sidebar_layout(None)?;
        self.views
            .focus_sidebar()
            .map_err(|e| err_info("focus_sidebar_failed", e))?;
        self.push_event(&Event::OpenOverview);
        Ok(())
    }

    fn close_modal_overlay(&mut self) -> Result<(), ErrorInfo> {
        if self.modal_overlay {
            self.modal_overlay = false;
            self.apply_sidebar_layout(None)?;
        }
        Ok(())
    }

    fn close_tab(&mut self, tab: TabId, menu: &MenuHandle, focused: bool) -> Result<(), ErrorInfo> {
        self.tab_errors.remove(&tab);
        let next = self.tabs.close_tab(tab);
        self.views
            .close_tab(tab)
            .map_err(|e| err_info("tab_close_failed", e))?;
        if let Some(next_id) = next {
            self.views
                .activate_tab(&self.window, next_id)
                .map_err(|e| err_info("tab_activate_failed", e))?;
            self.sync_chrome(menu, focused);
        } else {
            self.open_tab(DEFAULT_HOME_URL.to_owned(), menu, focused)
                .map_err(|e| err_info("tab_new_failed", e))?;
        }
        Ok(())
    }

    fn close_tab_list(
        &mut self,
        closed: Vec<TabId>,
        menu: &MenuHandle,
        focused: bool,
    ) -> Result<(), ErrorInfo> {
        for id in closed {
            self.tab_errors.remove(&id);
            self.views
                .close_tab(id)
                .map_err(|e| err_info("tab_close_failed", e))?;
        }
        if let Some(active) = self.tabs.active_id() {
            self.views
                .activate_tab(&self.window, active)
                .map_err(|e| err_info("tab_activate_failed", e))?;
        }
        self.sync_chrome(menu, focused);
        Ok(())
    }

    fn reopen_tab(&mut self, menu: &MenuHandle, focused: bool) -> Result<(), ErrorInfo> {
        if let Some(closed) = self.tabs.pop_closed_tab() {
            let id = self.tabs.open_tab_at(closed.index, closed.url.clone());
            self.views
                .open_tab(&self.window, id, &closed.url)
                .map_err(|e| err_info("tab_reopen_failed", e))?;
            self.sync_chrome(menu, focused);
        }
        Ok(())
    }

    fn activate_tab(
        &mut self,
        tab: TabId,
        menu: &MenuHandle,
        focused: bool,
    ) -> Result<(), ErrorInfo> {
        if !self.tabs.activate(tab) {
            return Err(ErrorInfo {
                code: "unknown_tab",
                message: format!("unknown tab {}", tab.0),
            });
        }
        self.views
            .activate_tab(&self.window, tab)
            .map_err(|e| err_info("tab_activate_failed", e))?;
        self.sync_chrome(menu, focused);
        Ok(())
    }

    fn handle_navigation_failed(
        &mut self,
        tab: TabId,
        kind: ErrorKind,
        raw_url: String,
        menu: &MenuHandle,
        focused: bool,
    ) {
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
        self.sync_chrome(menu, focused);
    }

    fn handle_error_action(
        &mut self,
        tab: TabId,
        action: ErrorAction,
        menu: &MenuHandle,
        focused: bool,
    ) {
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
                self.sync_chrome(menu, focused);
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
                self.sync_chrome(menu, focused);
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

    fn send_response(&self, id: u64, error: Option<ErrorInfo>) {
        let ok = error.is_none();
        self.push_event(&Event::Response { id, ok, error });
    }
}

impl App {
    fn window_for_tab(&self, tab: TabId) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|(_, w)| w.tabs.get(tab).is_some())
            .map(|(id, _)| *id)
    }

    fn target_window_id(&self) -> Option<WindowId> {
        self.focused_window
            .filter(|id| self.windows.contains_key(id))
            .or_else(|| self.windows.keys().next().copied())
    }

    fn handle_menu(&mut self, action: MenuAction) {
        let Some(wid) = self.target_window_id() else {
            return;
        };
        let focused = self.focused_window == Some(wid);
        let Some(win) = self.windows.get_mut(&wid) else {
            return;
        };
        let active = win.tabs.active_id();
        let res: anyhow::Result<()> = match action {
            MenuAction::NewTab => win
                .open_user_tab(DEFAULT_HOME_URL.to_owned(), &self.menu, focused)
                .map(|_| ()),
            MenuAction::CloseTab => active
                .map(|id| {
                    win.close_tab(id, &self.menu, focused)
                        .map_err(|e| anyhow::anyhow!(e.message))
                })
                .unwrap_or(Ok(())),
            MenuAction::ReopenTab => win
                .reopen_tab(&self.menu, focused)
                .map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::FocusAddressBar => win
                .views
                .focus_sidebar()
                .map(|()| win.push_event(&Event::FocusAddressBar))
                .map_err(Into::into),
            MenuAction::SavePage => Ok(()),
            MenuAction::Find => win
                .views
                .focus_sidebar()
                .map(|()| win.push_event(&Event::OpenFindBar))
                .map_err(Into::into),
            MenuAction::FindNext => win.step_find(false).map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::FindPrev => win.step_find(true).map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::Reload => active
                .map(|id| win.views.reload_tab(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::Back => active
                .map(|id| win.views.go_back(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::Forward => active
                .map(|id| win.views.go_forward(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::TabJump(slot) => {
                if let Some(target) = win.tabs.jump_to(slot as usize) {
                    win.activate_tab(target, &self.menu, focused)
                        .map_err(|e| anyhow::anyhow!(e.message))
                } else {
                    Ok(())
                }
            }
            MenuAction::TabPrev => {
                if let Some(target) = win.tabs.step_relative(-1) {
                    win.activate_tab(target, &self.menu, focused)
                        .map_err(|e| anyhow::anyhow!(e.message))
                } else {
                    Ok(())
                }
            }
            MenuAction::TabNext => {
                if let Some(target) = win.tabs.step_relative(1) {
                    win.activate_tab(target, &self.menu, focused)
                        .map_err(|e| anyhow::anyhow!(e.message))
                } else {
                    Ok(())
                }
            }
            MenuAction::ToggleSidebar => {
                win.sidebar_collapsed = !win.sidebar_collapsed;
                win.sidebar_peeking = false;
                win.apply_sidebar_layout(Some(&self.ui_prefs_path))
                    .map_err(|e| anyhow::anyhow!(e.message))
            }
            MenuAction::CommandPalette => win
                .open_palette_overlay("default")
                .map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::TabOverview => win
                .open_overview_overlay()
                .map_err(|e| anyhow::anyhow!(e.message)),
        };
        if let Err(e) = res {
            tracing::error!(?action, %e, "menu action failed");
        }
    }

    fn move_tab_to_new_window(
        &mut self,
        source_wid: WindowId,
        tab: TabId,
        target: &EventLoopWindowTarget<Ev>,
    ) -> Result<(), ErrorInfo> {
        let Some(src) = self.windows.get_mut(&source_wid) else {
            return Err(ErrorInfo {
                code: "unknown_window",
                message: "source window missing".into(),
            });
        };
        let Some((record, next_active)) = src.tabs.detach_for_window(tab) else {
            return Err(ErrorInfo {
                code: "unknown_tab",
                message: format!("unknown tab {}", tab.0),
            });
        };
        let Some(detached) = src.views.detach_tab_for_window(tab) else {
            src.tabs.adopt_record(record);
            return Err(ErrorInfo {
                code: "detach_failed",
                message: "failed to detach tab webview".into(),
            });
        };
        let err_entry = src.tab_errors.remove(&tab);
        if let Some(next_id) = next_active {
            let _ = src.views.activate_tab(&src.window, next_id);
        }
        src.sync_chrome(&self.menu, false);

        let new_window =
            build_browser_window(target).map_err(|e| err_info("new_window_failed", e))?;
        let new_wid = new_window.id();
        let mut new_views = Views::new(&new_window, self.t0, self.tx.clone())
            .map_err(|e| err_info("new_views_failed", e))?;
        new_views
            .adopt_detached_tab(&new_window, tab, detached)
            .map_err(|e| err_info("adopt_tab_failed", e))?;
        let mut new_tabs = TabManager::with_shared_seq(self.seq.clone());
        new_tabs.adopt_record(record);
        let mut tab_errors = HashMap::new();
        if let Some(err) = err_entry {
            tab_errors.insert(tab, err);
        }
        let state = WindowState {
            window: new_window,
            tabs: new_tabs,
            views: new_views,
            chrome_ready: false,
            sidebar_collapsed: false,
            sidebar_peeking: false,
            modal_overlay: false,
            find_query: String::new(),
            find_case_sensitive: false,
            tab_errors,
        };
        self.windows.insert(new_wid, state);
        self.focused_window = Some(new_wid);
        if self
            .windows
            .get(&source_wid)
            .is_some_and(|w| w.tabs.is_empty())
        {
            self.windows.remove(&source_wid);
        }
        Ok(())
    }

    fn handle_request(
        &mut self,
        wid: WindowId,
        req: Request,
        target: &EventLoopWindowTarget<Ev>,
        mark: impl Fn(&str),
    ) {
        if matches!(req.cmd, Command::ChromeReady { fcp_ms: None }) {
            mark("chrome_ready_ipc");
        }
        if let Command::TabMoveToNewWindow { tab } = req.cmd {
            let err = self.move_tab_to_new_window(wid, tab, target).err();
            if let Some(w) = self.windows.get(&wid) {
                w.send_response(req.id, err);
            }
            return;
        }
        let focused = self.focused_window == Some(wid);
        let Some(win) = self.windows.get_mut(&wid) else {
            return;
        };
        let mut error: Option<ErrorInfo> = None;
        match req.cmd {
            Command::ChromeReady { fcp_ms } => {
                if let Some(fcp) = fcp_ms {
                    if self.bench {
                        eprintln!("CORA_BENCH event=chrome_fcp_ipc fcp_ms={fcp:.1}");
                    }
                } else {
                    win.chrome_ready = true;
                    if win.tabs.active_id().is_none()
                        && let Err(e) =
                            win.open_tab(self.initial_url.to_owned(), &self.menu, focused)
                    {
                        tracing::error!(%e, "deferred tab open failed");
                    }
                    let _ = win.apply_sidebar_layout(None);
                    win.sync_chrome(&self.menu, focused);
                }
            }
            Command::TabNew { url } => {
                let target_url = url
                    .as_deref()
                    .and_then(|u| cora_core::resolve_to_url(u, DEFAULT_SEARCH_TEMPLATE))
                    .unwrap_or_else(|| DEFAULT_HOME_URL.to_owned());
                if let Err(e) = win.open_user_tab(target_url, &self.menu, focused) {
                    error = Some(err_info("tab_new_failed", e));
                }
            }
            Command::TabActivate { tab } => {
                if let Err(err) = win.activate_tab(tab, &self.menu, focused) {
                    error = Some(err);
                }
            }
            Command::TabClose { tab } => {
                if let Err(err) = win.close_tab(tab, &self.menu, focused) {
                    error = Some(err);
                }
            }
            Command::TabReopen => {
                if let Err(err) = win.reopen_tab(&self.menu, focused) {
                    error = Some(err);
                }
            }
            Command::TabPin { tab, pinned } => {
                if win.tabs.set_pinned(tab, pinned) {
                    win.sync_chrome(&self.menu, focused);
                } else {
                    error = Some(unknown_tab(tab));
                }
            }
            Command::TabMove { tab, pinned, index } => {
                if win.tabs.move_tab(tab, pinned, index) {
                    win.sync_chrome(&self.menu, focused);
                } else {
                    error = Some(unknown_tab(tab));
                }
            }
            Command::TabDuplicate { tab } => {
                if let Some((new_id, url)) = win.tabs.duplicate_tab(tab) {
                    if let Err(e) = win.views.open_tab(&win.window, new_id, &url) {
                        error = Some(err_info("tab_duplicate_failed", e));
                    } else {
                        win.sync_chrome(&self.menu, focused);
                    }
                } else {
                    error = Some(unknown_tab(tab));
                }
            }
            Command::TabMuteToggle { tab } => {
                if let Some(muted) = win.tabs.toggle_mute(tab) {
                    if let Err(e) = win.views.set_tab_muted(tab, muted) {
                        error = Some(err_info("tab_mute_failed", e));
                    }
                    win.sync_chrome(&self.menu, focused);
                } else {
                    error = Some(unknown_tab(tab));
                }
            }
            Command::TabCloseOthers { keep } => {
                let closed = win.tabs.close_others(keep);
                if let Err(err) = win.close_tab_list(closed, &self.menu, focused) {
                    error = Some(err);
                }
            }
            Command::TabCloseBelow { tab } => {
                let closed = win.tabs.close_below(tab);
                if let Err(err) = win.close_tab_list(closed, &self.menu, focused) {
                    error = Some(err);
                }
            }
            Command::TabMoveToNewWindow { .. } => unreachable!(),
            Command::Navigate { input } => {
                let Some(url) = cora_core::resolve_to_url(&input, DEFAULT_SEARCH_TEMPLATE) else {
                    error = Some(ErrorInfo {
                        code: "invalid_url",
                        message: "unsupported or empty input".into(),
                    });
                    win.send_response(req.id, error);
                    return;
                };
                if let Some(active) = win.tabs.active_id() {
                    win.tabs.set_loading(active, true, Some(&url));
                    if let Err(e) = win.views.navigate_tab(active, &url) {
                        error = Some(err_info("navigate_failed", e));
                    } else {
                        let _ = win.views.focus_active_tab();
                    }
                    win.sync_chrome(&self.menu, focused);
                }
            }
            Command::NavBack => {
                if let Some(active) = win.tabs.active_id()
                    && let Err(e) = win.views.go_back(active)
                {
                    error = Some(err_info("nav_back_failed", e));
                }
            }
            Command::NavForward => {
                if let Some(active) = win.tabs.active_id()
                    && let Err(e) = win.views.go_forward(active)
                {
                    error = Some(err_info("nav_forward_failed", e));
                }
            }
            Command::Reload => {
                if let Some(active) = win.tabs.active_id()
                    && let Err(e) = win.views.reload_tab(active)
                {
                    error = Some(err_info("reload_failed", e));
                }
            }
            Command::Stop => {
                if let Some(active) = win.tabs.active_id() {
                    if let Err(e) = win.views.stop_tab(active) {
                        error = Some(err_info("stop_failed", e));
                    } else {
                        win.tabs.set_loading(active, false, None);
                        win.sync_chrome(&self.menu, focused);
                    }
                }
            }
            Command::FindQuery {
                query,
                case_sensitive,
            } => {
                win.find_query = query;
                win.find_case_sensitive = case_sensitive;
                win.sync_chrome(&self.menu, focused);
                if let Err(err) = win.step_find(false) {
                    error = Some(err);
                }
            }
            Command::FindNext => {
                if let Err(err) = win.step_find(false) {
                    error = Some(err);
                }
            }
            Command::FindPrev => {
                if let Err(err) = win.step_find(true) {
                    error = Some(err);
                }
            }
            Command::FindClear => {
                win.find_query.clear();
                win.sync_chrome(&self.menu, focused);
                if let Some(active) = win.tabs.active_id() {
                    if let Err(e) = win.views.clear_find(active) {
                        error = Some(err_info("find_clear_failed", e));
                    } else {
                        let _ = win.views.focus_active_tab();
                    }
                }
            }
            Command::FocusContent => {
                if let Err(e) = win.views.focus_active_tab() {
                    error = Some(err_info("focus_content_failed", e));
                }
            }
            Command::SidebarToggle => {
                win.sidebar_collapsed = !win.sidebar_collapsed;
                win.sidebar_peeking = false;
                if let Err(err) = win.apply_sidebar_layout(Some(&self.ui_prefs_path)) {
                    error = Some(err);
                }
            }
            Command::SidebarSet { collapsed } => {
                win.sidebar_collapsed = collapsed;
                win.sidebar_peeking = false;
                if let Err(err) = win.apply_sidebar_layout(Some(&self.ui_prefs_path)) {
                    error = Some(err);
                }
            }
            Command::SidebarPeek { peeking } => {
                let next = win.sidebar_collapsed && peeking;
                if win.sidebar_peeking != next {
                    win.sidebar_peeking = next;
                    if let Err(err) = win.apply_sidebar_layout(None) {
                        error = Some(err);
                    }
                }
            }
            Command::PaletteOpen { mode } => {
                if let Err(err) = win.open_palette_overlay(&mode) {
                    error = Some(err);
                }
            }
            Command::PaletteQuery { query } => {
                let (tabs, _) = win.tabs.snapshot();
                let groups = palette::query_palette(
                    &query,
                    &tabs,
                    self.session_index.history(),
                    self.session_index.bookmarks(),
                );
                win.push_event(&Event::PaletteResults { query, groups });
            }
            Command::PaletteExecute { action, new_tab } => {
                let _ = win.close_modal_overlay();
                error = Self::execute_palette_action(
                    win,
                    &self.menu,
                    &self.ui_prefs_path,
                    &mut self.session_index,
                    focused,
                    action,
                    new_tab,
                )
                .err();
            }
            Command::OverviewOpen => {
                if let Err(err) = win.open_overview_overlay() {
                    error = Some(err);
                }
            }
            Command::OverlayClose => {
                if let Err(err) = win.close_modal_overlay() {
                    error = Some(err);
                }
            }
            Command::AutocompleteQuery { prefix } => {
                let (tabs, _) = win.tabs.snapshot();
                let suggestion = palette::autocomplete_prefix(
                    &prefix,
                    &tabs,
                    self.session_index.history(),
                    self.session_index.bookmarks(),
                );
                win.push_event(&Event::AutocompleteSuggestion { suggestion });
            }
        }
        win.send_response(req.id, error);
    }

    fn execute_palette_action(
        win: &mut WindowState,
        menu: &MenuHandle,
        prefs_path: &Path,
        index: &mut SessionIndex,
        focused: bool,
        action: PaletteAction,
        new_tab: bool,
    ) -> Result<(), ErrorInfo> {
        match action {
            PaletteAction::Navigate { input } => {
                let url = cora_core::resolve_to_url(&input, DEFAULT_SEARCH_TEMPLATE).ok_or_else(
                    || ErrorInfo {
                        code: "invalid_url",
                        message: "unsupported or empty input".into(),
                    },
                )?;
                Self::open_or_navigate_url(win, menu, focused, url, new_tab)
            }
            PaletteAction::ActivateTab { tab } => win.activate_tab(tab, menu, focused),
            PaletteAction::OpenUrl { url, new_tab: nt } => {
                Self::open_or_navigate_url(win, menu, focused, url, new_tab || nt)
            }
            PaletteAction::RunCommand { id } => match id.as_str() {
                "toggle_sidebar" => {
                    win.sidebar_collapsed = !win.sidebar_collapsed;
                    win.sidebar_peeking = false;
                    win.apply_sidebar_layout(Some(prefs_path))
                }
                "new_tab" => win
                    .open_user_tab(DEFAULT_HOME_URL.to_owned(), menu, focused)
                    .map(|_| ())
                    .map_err(|e| err_info("tab_new_failed", e)),
                "close_tab" => win
                    .tabs
                    .active_id()
                    .map(|t| win.close_tab(t, menu, focused))
                    .unwrap_or(Ok(())),
                "reload" => win
                    .tabs
                    .active_id()
                    .map(|t| {
                        win.views
                            .reload_tab(t)
                            .map_err(|e| err_info("reload_failed", e))
                    })
                    .unwrap_or(Ok(())),
                "find" => {
                    win.views
                        .focus_sidebar()
                        .map_err(|e| err_info("focus_failed", e))?;
                    win.push_event(&Event::OpenFindBar);
                    Ok(())
                }
                "tab_overview" => win.open_overview_overlay(),
                "nav_back" => win
                    .tabs
                    .active_id()
                    .map(|t| win.views.go_back(t).map_err(|e| err_info("back_failed", e)))
                    .unwrap_or(Ok(())),
                "nav_forward" => win
                    .tabs
                    .active_id()
                    .map(|t| {
                        win.views
                            .go_forward(t)
                            .map_err(|e| err_info("forward_failed", e))
                    })
                    .unwrap_or(Ok(())),
                "clear_data" => {
                    index.clear_history();
                    Ok(())
                }
                _ => Ok(()),
            },
        }
    }

    fn open_or_navigate_url(
        win: &mut WindowState,
        menu: &MenuHandle,
        focused: bool,
        url: String,
        new_tab: bool,
    ) -> Result<(), ErrorInfo> {
        if new_tab {
            win.open_tab(url, menu, focused)
                .map(|_| ())
                .map_err(|e| err_info("tab_new_failed", e))
        } else if let Some(active) = win.tabs.active_id() {
            win.tabs.set_loading(active, true, Some(&url));
            win.views
                .navigate_tab(active, &url)
                .map_err(|e| err_info("navigate_failed", e))?;
            let _ = win.views.focus_active_tab();
            win.sync_chrome(menu, focused);
            Ok(())
        } else {
            win.open_tab(url, menu, focused)
                .map(|_| ())
                .map_err(|e| err_info("tab_new_failed", e))
        }
    }
}

fn unknown_tab(tab: TabId) -> ErrorInfo {
    ErrorInfo {
        code: "unknown_tab",
        message: format!("unknown tab {}", tab.0),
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
    let tx = event_loop.create_proxy();
    let (_menu, menu_handle) = cora_platform_macos::install_menu(tx.clone())?;
    mark("event_loop_created");
    let main_window = build_browser_window(&event_loop)?;
    let main_wid = main_window.id();
    mark("window_built");

    let prefs_path = default_ui_prefs_path();
    let prefs = ui_prefs::load_ui_prefs(&prefs_path);
    let seq = Arc::new(AtomicU64::new(1));
    let mut views = Views::new(&main_window, t0, tx.clone())?;
    views.set_chrome_layout(&main_window, prefs.sidebar_collapsed, false)?;
    let mut main_state = WindowState {
        window: main_window,
        tabs: TabManager::with_shared_seq(seq.clone()),
        views,
        chrome_ready: false,
        sidebar_collapsed: prefs.sidebar_collapsed,
        sidebar_peeking: false,
        modal_overlay: false,
        find_query: String::new(),
        find_case_sensitive: false,
        tab_errors: HashMap::new(),
    };
    if !defer {
        main_state.open_tab(initial_url.to_owned(), &menu_handle, true)?;
    }

    let mut session_index = SessionIndex::new();
    session_index.add_bookmark("https://example.com/", "Example Domain");

    let mut app = App {
        t0,
        tx,
        menu: menu_handle,
        seq,
        bench,
        initial_url,
        ui_prefs_path: prefs_path,
        session_index,
        windows: HashMap::from([(main_wid, main_state)]),
        focused_window: Some(main_wid),
    };
    mark("window_created");
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "window+webviews created"
    );

    let mut initial_loads = 0u8;
    let mut steps: Vec<(Instant, f64, f64)> = vec![];
    let mut next_audio_poll = Instant::now() + AUDIO_POLL_INTERVAL;
    event_loop.run(move |event, target, flow| {
        let next_tick = steps
            .first()
            .map(|s| s.0)
            .into_iter()
            .chain(exit_at)
            .chain(std::iter::once(next_audio_poll))
            .min();
        *flow = next_tick.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);

        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest {
                window: wid,
                result: Ok(req),
            }) => app.handle_request(wid, req, target, mark),
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Err(err), ..
            }) => {
                tracing::warn!(%err, "rejected invalid chrome ipc");
            }
            TaoEvent::UserEvent(Ev::Menu(action)) => app.handle_menu(action),
            TaoEvent::UserEvent(Ev::SidebarFinished(wid)) => {
                mark("page_finished pane=Sidebar");
                if wid == main_wid {
                    initial_loads = initial_loads.saturating_add(1);
                    if initial_loads == 2 && exit_at.is_some() {
                        let n = Instant::now();
                        steps = vec![
                            (n + Duration::from_millis(500), 1000.0, 700.0),
                            (n + Duration::from_millis(1500), 1400.0, 900.0),
                        ];
                    }
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, url }) => {
                if !started {
                    mark("page_finished pane=Content");
                    if let Some(wid) = app.window_for_tab(tab)
                        && let Some(win) = app.windows.get(&wid)
                    {
                        if !bench {
                            if let Err(e) = win.views.probe_tab(tab) {
                                tracing::error!(%e, "probe failed");
                            }
                            if url.starts_with("http")
                                && let Err(e) = win.views.fetch_favicon(tab)
                            {
                                tracing::error!(%e, "fetch_favicon failed");
                            }
                        }
                        if win.tabs.get(tab).is_some_and(|t| t.muted) {
                            let _ = win.views.set_tab_muted(tab, true);
                        }
                        let _ = win.views.poll_audio_state(tab);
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
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.tab_errors.remove(&tab);
                        win.tabs.set_loading(tab, started, Some(&url));
                        let sec = security_for_url(&url, win.views.is_insecure_url(&url));
                        win.tabs.set_security(tab, sec);
                        let (can_back, can_forward) = win.views.nav_capabilities(tab);
                        win.tabs.set_nav_capabilities(tab, can_back, can_forward);
                        if !started && !url.is_empty() {
                            let title = win
                                .tabs
                                .get(tab)
                                .map(|t| t.title.clone())
                                .unwrap_or_else(|| url.clone());
                            app.session_index.record_visit(&url, &title);
                        }
                        win.sync_chrome(&app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::NavigationFailed { tab, kind, url }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.handle_navigation_failed(tab, kind, url, &app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::ErrorAction { tab, action }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.handle_error_action(tab, action, &app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::TitleChanged { tab, title }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.tabs.set_title(tab, &title);
                        if let Some(t) = win.tabs.get(tab) {
                            app.session_index.record_visit(&t.url, &t.title);
                        }
                        win.sync_chrome(&app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::FaviconChanged { tab, favicon }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.tabs.set_favicon(tab, favicon);
                        win.sync_chrome(&app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::AudioState { tab, playing }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid)
                        && win.tabs.set_audio_playing(tab, playing)
                    {
                        win.sync_chrome(&app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::FindStepDone {
                tab,
                query,
                case_sensitive,
                found,
            }) => {
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get(&wid)
                {
                    if found {
                        if let Err(e) = win.views.count_find_matches(tab, &query, case_sensitive) {
                            tracing::error!(%e, "count_find_matches failed");
                        }
                    } else {
                        win.push_event(&Event::FindResult {
                            tab,
                            query,
                            active_match: 0,
                            total_matches: 0,
                        });
                    }
                }
            }
            TaoEvent::UserEvent(Ev::FindMatch {
                tab,
                query,
                active_match,
                total_matches,
            }) => {
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get(&wid)
                {
                    win.push_event(&Event::FindResult {
                        tab,
                        query,
                        active_match,
                        total_matches,
                    });
                }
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
                    if let Some(win) = app.windows.get(&main_wid) {
                        win.window.set_inner_size(LogicalSize::new(w, h));
                    }
                }
                if now >= next_audio_poll {
                    next_audio_poll = now + AUDIO_POLL_INTERVAL;
                    if !bench {
                        for win in app.windows.values() {
                            if let Some(active) = win.tabs.active_id() {
                                let _ = win.views.poll_audio_state(active);
                            }
                        }
                    }
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::Focused(true),
                ..
            } => {
                app.focused_window = Some(window_id);
                if let Some(win) = app.windows.get(&window_id) {
                    win.sync_chrome(&app.menu, true);
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.windows.remove(&window_id);
                if app.focused_window == Some(window_id) {
                    app.focused_window = app.windows.keys().next().copied();
                }
                if app.windows.is_empty() {
                    *flow = ControlFlow::Exit;
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::CursorMoved { position, .. },
                ..
            } => {
                if let Some(win) = app.windows.get_mut(&window_id)
                    && win.sidebar_collapsed
                    && !win.sidebar_peeking
                {
                    let pos = position.to_logical::<f64>(win.window.scale_factor());
                    if pos.x <= 8.0 && pos.y >= TOPBAR_H {
                        win.sidebar_peeking = true;
                        if let Err(e) = win.apply_sidebar_layout(None) {
                            tracing::error!(?e, "hover peek layout failed");
                        }
                    }
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::Resized(_),
                ..
            } => {
                if let Some(win) = app.windows.get(&window_id)
                    && let Err(e) = win.views.resize(&win.window)
                {
                    tracing::error!(%e, "resize failed");
                }
            }
            _ => {}
        }
    });
}
