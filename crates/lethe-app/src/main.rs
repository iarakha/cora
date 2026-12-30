mod downloads;
mod handlers;
mod passwords;
mod permissions;

use lethe_core::{
    DEFAULT_HOME_URL, archive,
    ipc::{
        Command, ErrorInfo, Event, IpcError, Request, SecurityState, TabId, TaskRow, ToastLevel,
        internal_page_address, internal_page_panel,
    },
    palette::{self, PaletteAction, SessionIndex},
    settings::{
        AddressBarPosition, OpenLinksIn, PerformanceSettings, Settings, SidebarAutoHide,
        StartupBehavior, TabCloseBehavior,
    },
    sleep::{Pressure, SleepPolicy, SleepTab, SleepTracker, SleepVerdict},
    tabs::{TabManager, TabRecord, security_for_url},
    ui_prefs::{self, UiPrefs},
};
use lethe_platform_macos::{
    ErrorAction, ErrorKind, Ev, MenuAction, MenuHandle, TOPBAR_H, Views,
    cert_error::{self, CertReport},
    web_ops,
};
use lethe_store::Store;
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
    platform::macos::{WindowBuilderExtMacOS, WindowExtMacOS},
    window::{Theme, Window, WindowBuilder, WindowId},
};

const AUDIO_POLL_INTERVAL: Duration = Duration::from_millis(900);
const DOWNLOAD_POLL_INTERVAL: Duration = Duration::from_millis(250);
const SESSION_DEBOUNCE: Duration = Duration::from_millis(500);
/// How often idle tabs are checked for sleep (FR-TAB-13). A tab can sleep up to this much early.
const SLEEP_SCAN_INTERVAL: Duration = Duration::from_secs(15);
const PRESSURE_CHECK_INTERVAL: Duration = Duration::from_secs(30);
const ARCHIVE_SCAN_FIRST: Duration = Duration::from_secs(20);
const ARCHIVE_SCAN_INTERVAL: Duration = Duration::from_secs(600);

/// Why the page check refused to let a tab sleep, in words for the user.
fn awake_reason(verdict: SleepVerdict) -> &'static str {
    match verdict {
        SleepVerdict::FormEdited => "It has text you have not submitted.",
        SleepVerdict::MediaPlaying => "It is playing audio or video.",
        SleepVerdict::InCall => "It is using the camera or microphone.",
        SleepVerdict::Safe | SleepVerdict::Unknown => "The page did not answer.",
    }
}

/// A tab showing one of Lethe's error pages: what failed, kept for the page's buttons.
#[derive(Clone)]
pub(crate) struct TabError {
    kind: ErrorKind,
    url: String,
    code: Option<String>,
    cert: Option<CertReport>,
}

/// The tabs of a window as the sleep rules see them.
fn sleep_candidates<'a>(
    live: &Views,
    tabs: &'a [lethe_core::ipc::TabView],
    active: Option<TabId>,
    secondary: Option<TabId>,
) -> Vec<SleepTab<'a>> {
    tabs.iter()
        .map(|t| SleepTab {
            id: t.id,
            url: &t.url,
            awake: live.has_tab_view(t.id) && !t.loading,
            in_use: Some(t.id) == active || Some(t.id) == secondary,
            audio_playing: t.audio_playing,
        })
        .collect()
}

pub(crate) struct WindowState {
    pub(crate) window: Window,
    pub(crate) tabs: TabManager,
    pub(crate) views: Views,
    pub(crate) chrome_ready: bool,
    pub(crate) private: bool,
    /// Zoom chosen in this private window, never written down (FR-SEC-06).
    pub(crate) private_zoom: HashMap<String, f64>,
    /// The link the interface was last told is under the pointer.
    hover_url: Option<String>,
    /// Where the pointer was when the page was last asked for that link.
    hover_pointer: Option<(i32, i32)>,
    /// The app's private download list, shown only in private windows.
    pub(crate) private_downloads: downloads::PrivateList,
    pub(crate) sidebar_collapsed: bool,
    /// Settings > Auto-hide sidebar is "Never": the sidebar cannot be collapsed (toggle button, shortcut, menu, palette).
    pub(crate) sidebar_locked: bool,
    /// Address bar sits above the page instead of in the sidebar (FR-NAV-09, FR-SET-14).
    pub(crate) address_top: bool,
    pub(crate) sidebar_peeking: bool,
    pub(crate) modal_overlay: bool,
    /// The overlay fills only the page area (History, Tab overview…), so the toolbar stays.
    page_overlay: bool,
    /// Panel name of the Lethe page showing, for Reload.
    internal_page: Option<String>,
    pub(crate) split_active: bool,
    pub(crate) split_secondary: Option<TabId>,
    pub(crate) split_ratio_pct: u16,
    pub(crate) split_focused_pane: u8,
    pub(crate) content_blocking: bool,
    /// Links to other sites in pinned tabs open a new tab (FR-SET-05).
    pub(crate) pinned_links_new_tab: bool,
    pub(crate) find_query: String,
    pub(crate) find_case_sensitive: bool,
    pub(crate) tab_errors: HashMap<TabId, TabError>,
    pub(crate) pending_https_upgrades: HashMap<TabId, String>,
    pub(crate) sleep: SleepTracker,
    /// Tabs the user asked to sleep from the task manager, waiting for the page's answer.
    pub(crate) manual_sleep: std::collections::HashSet<TabId>,
    /// Tabs whose sleep check was started because memory is short (FR-TAB-12).
    pub(crate) pressure_sleep: std::collections::HashSet<TabId>,
    pub(crate) cpu: lethe_core::task_stats::CpuMeter,
}

pub(crate) struct App {
    pub(crate) t0: Instant,
    pub(crate) tx: EventLoopProxy<Ev>,
    pub(crate) menu: MenuHandle,
    pub(crate) seq: Arc<AtomicU64>,
    pub(crate) bench: bool,
    /// `--developer` on the command line: developer mode for this run only (U-17).
    pub(crate) developer_flag: bool,
    pub(crate) initial_url: &'static str,
    pub(crate) ui_prefs_path: PathBuf,
    pub(crate) settings_path: PathBuf,
    pub(crate) settings: Settings,
    pub(crate) settings_read_only_version: Option<u32>,
    /// What the update banner remembers (`update_state.json`).
    pub(crate) updates: lethe_core::update::UpdateState,
    /// The release request in flight was made at launch, so its answer is silent.
    pub(crate) quiet_update_check: bool,
    pub(crate) store: Option<Store>,
    /// Shared folder: settings, profile list, UI prefs. A profile's own data sits below it.
    pub(crate) base_dir: PathBuf,
    pub(crate) profiles_path: PathBuf,
    pub(crate) profiles: lethe_core::profiles::ProfileList,
    /// This macOS can keep separate website data per profile (macOS 14 or later).
    pub(crate) profiles_supported: bool,
    /// Set by a profile switch: save the session and leave the event loop.
    pub(crate) quit_requested: bool,
    pub(crate) dirty_session_at: Option<Instant>,
    pub(crate) downloads: downloads::Downloads,
    pub(crate) session_index: SessionIndex,
    pub(crate) passwords: passwords::PasswordState,
    pub(crate) permissions: permissions::PermissionState,
    pub(crate) windows: HashMap<WindowId, WindowState>,
    pub(crate) focused_window: Option<WindowId>,
}

/// tao inset for the traffic lights. PRD 13.4 wants the Close left edge and vertical center at
/// (16, 26) with the sidebar open (including the top address bar) and (18, 22) collapsed
/// (including peek). Measured on the Mac with accessibility frames, tao puts the vertical
/// center 2 px above the y it is given, so y is PRD y + 2. Re-measure on each tested macOS
/// version; the system owns button size and spacing. While the hidden sidebar peeks in, the native buttons come back
/// over the peek card, 3 px further right than in the open sidebar so they sit 11 px in from the card edge like the
/// tab rows (button centre x 26, centre y 26).
fn traffic_light_inset(sidebar_collapsed: bool, peeking: bool) -> LogicalPosition<f64> {
    if sidebar_collapsed && peeking {
        LogicalPosition::new(19.0, 28.0)
    } else if sidebar_collapsed {
        LogicalPosition::new(18.0, 24.0)
    } else {
        LogicalPosition::new(16.0, 28.0)
    }
}

/// [`traffic_light_inset`] as tao has to be told it on this system (U-21).
fn window_button_inset(sidebar_collapsed: bool, peeking: bool) -> LogicalPosition<f64> {
    let at = traffic_light_inset(sidebar_collapsed, peeking);
    LogicalPosition::new(at.x, at.y + lethe_platform_macos::traffic_light_offset())
}

/// The width of the open sidebar, as the chrome and `ui_prefs.json` carry it.
fn live_sidebar_width() -> u32 {
    lethe_platform_macos::sidebar_width().round() as u32
}

pub(crate) fn build_browser_window(target: &EventLoopWindowTarget<Ev>) -> anyhow::Result<Window> {
    Ok(WindowBuilder::new()
        .with_title("Lethe")
        .with_theme(Some(Theme::Dark))
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(window_button_inset(false, false))
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        // Narrow enough for half of a 1440 pt screen, so macOS can tile the window beside another.
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        .build(target)?)
}

impl WindowState {
    /// Update which tabs are making sound. True when an icon has to change.
    fn refresh_audio_state(&mut self) -> bool {
        let mut changed = false;
        for tab in self.tabs.snapshot().0 {
            let playing = if self.views.has_tab_view(tab.id) {
                self.views.tab_playing_audio(tab.id)
            } else {
                Some(false)
            };
            match playing {
                Some(playing) => changed |= self.tabs.set_audio_playing(tab.id, playing),
                // The answer arrives as `Ev::AudioState`.
                None => {
                    let _ = self.views.poll_audio_state(tab.id);
                }
            }
        }
        changed
    }

    /// Ask the active page which link is under the pointer. Asking wakes the page's process, so it
    /// happens only while a link is shown or after the pointer has moved.
    fn poll_hover(&mut self) {
        let pointer = self
            .window
            .cursor_position()
            .ok()
            .map(|p| (p.x as i32, p.y as i32));
        if self.hover_url.is_none() && pointer == self.hover_pointer {
            return;
        }
        self.hover_pointer = pointer;
        if let Some(active) = self.tabs.active_id() {
            let _ = self.views.poll_hover_url(active);
        }
    }

    /// The zoom to use for `origin`: this private window's own choice, else the saved one, else
    /// the default zoom from Settings > Sites.
    pub(crate) fn site_zoom(&self, store: Option<&Store>, origin: &str, default: f64) -> f64 {
        self.private_zoom
            .get(origin)
            .copied()
            .or_else(|| store.and_then(|s| s.get_saved_site_zoom(origin).ok().flatten()))
            .unwrap_or(default)
    }

    /// Move tabs unused for `days` days into the archive (FR-TAB-16). Pinned tabs, the active tab,
    /// a split pane and tabs playing audio stay. A tab is only closed once it is saved, so nothing
    /// is lost when the store fails. Returns how many tabs were archived.
    pub(crate) fn archive_scan(
        &mut self,
        store: &Store,
        days: u32,
        menu: &MenuHandle,
        focused: bool,
    ) -> usize {
        if self.private {
            return 0;
        }
        let now = archive::now_ms();
        self.tabs.stamp_active(now);
        let secondary: Vec<TabId> = if self.split_active {
            self.split_secondary.into_iter().collect()
        } else {
            Vec::new()
        };
        let due = archive::select_for_archive(&self.tabs.archive_candidates(&secondary), now, days);
        let mut archived = 0;
        for id in due {
            let Some(tab) = self.tabs.get(id).cloned() else {
                continue;
            };
            if archive::is_worth_archiving(&tab.url) {
                if let Err(e) = store.archive_tab(&tab.url, &tab.title, now) {
                    tracing::warn!(%e, "archive_tab failed; keeping the tab");
                    continue;
                }
                archived += 1;
            }
            if let Err(e) = self.close_tab(id, menu, focused) {
                tracing::warn!(code = e.code, "closing archived tab failed");
            }
        }
        archived
    }

    /// Ask every tab that has been idle long enough whether it is safe to sleep (FR-TAB-13).
    /// The page answers later through `Ev::SleepCheck`; nothing is discarded here.
    pub(crate) fn sleep_scan(&mut self, perf: &PerformanceSettings, now: Instant) {
        let policy = SleepPolicy::from_settings(perf);
        let (views, active) = self.tabs.snapshot();
        let secondary = if self.split_active {
            self.split_secondary
        } else {
            None
        };
        let candidates = sleep_candidates(&self.views, &views, active, secondary);
        let due = self.sleep.due(&policy, &candidates, now);
        for id in due {
            self.sleep.begin_check(id, now);
            let _ = self.views.check_sleep(id);
        }
    }

    /// Memory is short: ask the least recently used background tabs whether they may sleep.
    pub(crate) fn pressure_scan(
        &mut self,
        perf: &PerformanceSettings,
        level: Pressure,
        now: Instant,
    ) {
        let policy = SleepPolicy::from_settings(perf);
        let (views, active) = self.tabs.snapshot();
        let secondary = if self.split_active {
            self.split_secondary
        } else {
            None
        };
        let candidates = sleep_candidates(&self.views, &views, active, secondary);
        for id in self
            .sleep
            .due_under_pressure(&policy, &candidates, now, level)
        {
            self.pressure_sleep.insert(id);
            self.sleep.begin_check(id, now);
            let _ = self.views.check_sleep(id);
        }
    }

    /// The page answered the sleep check. Returns `true` when the tab was put to sleep.
    /// Anything that changed while the check was in flight cancels it.
    pub(crate) fn on_sleep_check(
        &mut self,
        tab: TabId,
        verdict: SleepVerdict,
        perf: &PerformanceSettings,
        now: Instant,
    ) -> bool {
        let manual = self.manual_sleep.remove(&tab);
        // Memory pressure sleeps tabs even with time-based sleep switched off.
        let pressure = self.pressure_sleep.remove(&tab);
        if !self.sleep.finish_check(tab, verdict, now) {
            if manual {
                self.push_event(&Event::Toast {
                    level: ToastLevel::Info,
                    message: "Tab kept awake".into(),
                    detail: Some(awake_reason(verdict).into()),
                });
            }
            return false;
        }
        let policy = SleepPolicy::from_settings(perf);
        let secondary = if self.split_active {
            self.split_secondary
        } else {
            None
        };
        let Some(rec) = self.tabs.get(tab) else {
            return false;
        };
        // A tab the user put to sleep by hand skips the automatic rules, but never the page check.
        if (!manual && ((!policy.enabled && !pressure) || policy.exempt(&rec.url)))
            || rec.audio_playing
            || self.tabs.active_id() == Some(tab)
            || secondary == Some(tab)
            || !self.views.has_tab_view(tab)
        {
            return false;
        }
        // An error page has no real history worth restoring; everything else keeps its
        // back/forward list and scroll position.
        if !self.tab_errors.contains_key(&tab)
            && let Some(state) = self.views.capture_tab_state(tab)
        {
            self.sleep.stash_state(tab, state);
        }
        self.tabs.set_discarded(tab, true);
        let _ = self.views.discard_tab(tab);
        self.sleep.slept(tab);
        tracing::info!(tab = tab.0, "tab put to sleep");
        true
    }

    /// Task manager "Sleep": ask the page first, exactly like automatic sleep.
    pub(crate) fn request_manual_sleep(&mut self, tab: TabId, now: Instant) {
        let on_screen = self.tabs.active_id() == Some(tab)
            || (self.split_active && self.split_secondary == Some(tab));
        if on_screen || !self.views.has_tab_view(tab) {
            return;
        }
        self.manual_sleep.insert(tab);
        self.sleep.begin_check(tab, now);
        let _ = self.views.check_sleep(tab);
    }

    /// Task manager "Wake all": rebuild every sleeping tab, then show the same tab as before.
    pub(crate) fn wake_all_tabs(&mut self) {
        let (tabs, active) = self.tabs.snapshot();
        for tab in tabs {
            if !self.views.has_tab_view(tab.id)
                && let Err(e) = self.show_tab(tab.id)
            {
                tracing::warn!(code = e.code, "waking a tab failed");
            }
        }
        if let Some(active) = active
            && let Err(e) = self.show_tab(active)
        {
            tracing::warn!(code = e.code, "returning to the active tab failed");
        }
    }

    /// Send the task manager its rows (FR-TAB-15).
    pub(crate) fn push_task_stats(&mut self, perf: &PerformanceSettings, now: Instant) {
        let policy = SleepPolicy::from_settings(perf);
        let (tabs, active) = self.tabs.snapshot();
        let samples: Vec<_> = tabs
            .iter()
            .filter(|t| self.views.has_tab_view(t.id))
            .map(|t| (t, self.views.tab_process_sample(t.id)))
            .collect();
        let pids: Vec<i32> = samples
            .iter()
            .filter_map(|(_, s)| s.map(|s| s.pid))
            .collect();
        self.cpu.retain(&pids);
        let mut cpu_by_pid = HashMap::new();
        let rows = samples
            .iter()
            .map(|(tab, sample)| TaskRow {
                tab: tab.id,
                title: if tab.title.is_empty() {
                    tab.url.clone()
                } else {
                    tab.title.clone()
                },
                memory_bytes: sample.map(|s| s.footprint_bytes),
                cpu_pct: sample.and_then(|s| {
                    *cpu_by_pid
                        .entry(s.pid)
                        .or_insert_with(|| self.cpu.percent(s.pid, s.cpu_ns, now))
                }),
                active: Some(tab.id) == active,
                kept_awake: policy.exempt(&tab.url),
                shared: sample.is_some_and(|s| pids.iter().filter(|p| **p == s.pid).count() > 1),
            })
            .collect();
        self.push_event(&Event::TaskStats {
            rows,
            total_tabs: tabs.len(),
            sleeping: tabs.len() - samples.len(),
        });
    }

    pub(crate) fn target_tab_id(&self) -> Option<TabId> {
        if self.split_active
            && self.split_focused_pane == 2
            && let Some(sec) = self.split_secondary
            && self.tabs.get(sec).is_some()
        {
            return Some(sec);
        }
        self.tabs.active_id()
    }

    pub(crate) fn target_tab(&self) -> Option<&TabRecord> {
        self.target_tab_id().and_then(|id| self.tabs.get(id))
    }

    /// Move the split divider; the views keep both panes at their minimum width.
    pub(crate) fn set_split_ratio(&mut self, ratio_pct: u16) {
        if !self.split_active || ratio_pct == self.split_ratio_pct {
            return;
        }
        self.split_ratio_pct = ratio_pct.clamp(1, 99);
        if let Err(e) = self.views.set_split_state(
            &self.window,
            true,
            self.split_secondary,
            self.split_ratio_pct,
        ) {
            tracing::warn!(%e, "split resize failed");
        }
        self.push_split_state();
    }

    pub(crate) fn show_update_banner(&mut self, version: Option<String>) {
        if let Err(e) = self.views.set_update_strip(&self.window, version.is_some()) {
            tracing::warn!(%e, "update banner layout failed");
        }
        self.push_event(&Event::UpdateBanner { version });
    }

    pub(crate) fn push_split_state(&self) {
        if !self.split_active {
            self.push_event(&Event::SplitState {
                active: false,
                ratio_pct: self.split_ratio_pct,
                focused_pane: 1,
                secondary_url: None,
                secondary_title: None,
            });
            return;
        }
        let sec_info = self
            .split_secondary
            .and_then(|id| self.tabs.get(id))
            .map(|t| (t.url.clone(), t.title.clone()));
        self.push_event(&Event::SplitState {
            active: true,
            ratio_pct: self.split_ratio_pct,
            focused_pane: self.split_focused_pane,
            secondary_url: sec_info.as_ref().map(|s| s.0.clone()),
            secondary_title: sec_info.map(|s| s.1),
        });
    }

    fn clear_split_if_affected(&mut self, affected: TabId) {
        if self.split_active
            && (self.split_secondary == Some(affected) || self.tabs.active_id() == Some(affected))
        {
            self.split_active = false;
            self.split_secondary = None;
            self.split_focused_pane = 1;
            let _ = self
                .views
                .set_split_state(&self.window, false, None, self.split_ratio_pct);
            self.push_event(&Event::SplitState {
                active: false,
                ratio_pct: self.split_ratio_pct,
                focused_pane: 1,
                secondary_url: None,
                secondary_title: None,
            });
        }
    }

    fn sync_chrome(&self, menu: &MenuHandle, is_focused: bool) {
        let (views, _) = self.tabs.snapshot();
        self.views.set_link_out_tabs(
            views
                .iter()
                .filter(|t| self.pinned_links_new_tab && t.pinned)
                .map(|t| t.id),
        );
        if is_focused {
            let (can_back, can_forward) = self
                .target_tab()
                .map_or((false, false), |t| (t.can_back, t.can_forward));
            menu.sync(
                can_back,
                can_forward,
                self.tabs.has_closed_tabs(),
                !self.find_query.is_empty(),
            );
        }
        self.views
            .mark_focused_pane(self.split_active.then(|| self.target_tab_id()).flatten());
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
        if let Some(tab) = self.target_tab()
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

    pub(crate) fn push_event(&self, event: &Event) {
        if !self.chrome_ready {
            return;
        }
        // Notices have their own view above the page.
        let sent = match event {
            Event::Toast { .. } => self.views.show_toast(&self.window, event),
            _ => self.views.push_chrome_event(event),
        };
        if let Err(e) = sent {
            tracing::error!(%e, "push chrome event failed");
        }
    }

    /// The native window buttons show in a normal window with the sidebar open, and over the peek card while the hidden
    /// sidebar peeks in, so they are the same buttons in both. They stay hidden with the sidebar fully hidden. In native
    /// full screen the system owns the title bar, so the web chrome draws its own (the peek card, or the sidebar's top
    /// row) and the buttons and the full-screen reveal strip that carries them stay hidden. Showing the buttons again makes AppKit lay them out
    /// at their default spot, so the configured inset is applied after that (never in full screen, where the system
    /// owns the title bar).
    pub(crate) fn apply_window_buttons(&self) {
        let fullscreen = self.window.fullscreen().is_some();
        let hide = (self.sidebar_collapsed && !self.sidebar_peeking) || fullscreen;
        if let Err(e) = lethe_platform_macos::set_titlebar_hidden(&self.window, fullscreen) {
            tracing::warn!(%e, "title bar visibility failed");
        }
        if let Err(e) = lethe_platform_macos::set_window_buttons_hidden(&self.window, hide) {
            tracing::warn!(%e, "window buttons visibility failed");
        }
        if !hide {
            self.reapply_traffic_light_inset();
        }
    }

    /// tao stores the inset and only applies it on `drawRect:` (which the chrome web views never trigger) and after a
    /// title change, so re-set the title to apply it now.
    fn reapply_traffic_light_inset(&self) {
        self.window.set_traffic_light_inset(window_button_inset(
            self.sidebar_collapsed,
            self.sidebar_peeking,
        ));
        let title = self.window.title();
        self.window.set_title(&title);
    }

    /// Peek only changes how far the chrome view reaches. Skipping the traffic-light and title re-apply keeps the
    /// window buttons from flickering each time the pointer touches the left edge.
    pub(crate) fn apply_peek_layout(&mut self) -> Result<(), ErrorInfo> {
        let overlay = self.modal_overlay || (self.sidebar_collapsed && self.sidebar_peeking);
        self.apply_window_buttons();
        self.views
            .set_chrome_layout(&self.window, self.sidebar_collapsed, overlay)
            .map_err(|e| err_info("sidebar_layout_failed", e))?;
        self.push_event(&Event::SidebarState {
            collapsed: self.sidebar_collapsed,
            peeking: self.sidebar_peeking,
            width: live_sidebar_width(),
            locked: self.sidebar_locked,
        });
        Ok(())
    }

    pub(crate) fn apply_sidebar_layout(
        &mut self,
        prefs_path: Option<&Path>,
    ) -> Result<(), ErrorInfo> {
        // The window buttons (below) apply the inset once they are visible again.
        self.window.set_traffic_light_inset(window_button_inset(
            self.sidebar_collapsed,
            self.sidebar_peeking,
        ));
        let overlay = self.modal_overlay || (self.sidebar_collapsed && self.sidebar_peeking);
        self.apply_window_buttons();
        self.views
            .set_address_top(&self.window, self.address_top)
            .map_err(|e| err_info("address_layout_failed", e))?;
        self.views
            .set_chrome_layout(&self.window, self.sidebar_collapsed, overlay)
            .map_err(|e| err_info("sidebar_layout_failed", e))?;
        self.push_event(&Event::SidebarState {
            collapsed: self.sidebar_collapsed,
            peeking: self.sidebar_peeking,
            width: live_sidebar_width(),
            locked: self.sidebar_locked,
        });
        self.push_event(&Event::AddressBarPosition {
            top: self.address_top,
        });
        if let Some(path) = prefs_path {
            let prefs = UiPrefs {
                sidebar_collapsed: self.sidebar_collapsed,
                sidebar_width: live_sidebar_width(),
            };
            if let Err(e) = ui_prefs::save_ui_prefs(path, &prefs) {
                tracing::warn!(%e, "failed to save ui_prefs");
            }
        }
        Ok(())
    }

    pub(crate) fn open_tab(
        &mut self,
        url: String,
        menu: &MenuHandle,
        focused: bool,
    ) -> anyhow::Result<TabId> {
        let id = self.tabs.open_tab(url.clone());
        self.views.open_tab_with_options(
            &self.window,
            id,
            &url,
            self.private,
            self.content_blocking,
            None,
        )?;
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

    /// Record what the next overlay covers, before the layout is applied.
    pub(crate) fn set_page_overlay(&mut self, covers_page: bool, panel: Option<&str>) {
        let address = panel.and_then(internal_page_address);
        self.internal_page = address.and(panel).map(str::to_owned);
        self.page_overlay = covers_page || address.is_some();
        self.views.set_page_overlay(self.page_overlay);
        self.push_event(&Event::InternalPage {
            address: address.map(str::to_owned),
        });
    }

    /// Take down a page-area overlay before the tab under it is used.
    fn leave_page_overlay(&mut self) -> Result<(), ErrorInfo> {
        if self.page_overlay {
            self.push_event(&Event::ClosePanels);
            self.close_modal_overlay()?;
        }
        Ok(())
    }

    fn open_palette_overlay(&mut self, mode: &str) -> Result<(), ErrorInfo> {
        self.set_page_overlay(false, None);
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
        self.set_page_overlay(true, None);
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
            self.set_page_overlay(false, None);
            self.apply_sidebar_layout(None)?;
        }
        Ok(())
    }

    /// Closing a pinned tab keeps the pin: the page is unloaded and loads again from its address
    /// when the tile is clicked. Unpinning is the only way to remove it.
    fn close_pinned_tab(
        &mut self,
        tab: TabId,
        menu: &MenuHandle,
        focused: bool,
    ) -> Result<(), ErrorInfo> {
        self.clear_split_if_affected(tab);
        self.tab_errors.remove(&tab);
        if self.tabs.active_id() == Some(tab) {
            match self.tabs.last_used_unpinned() {
                Some(next) => self.activate_tab(next, menu, focused)?,
                None => {
                    self.open_tab(DEFAULT_HOME_URL.to_owned(), menu, focused)
                        .map_err(|e| err_info("tab_new_failed", e))?;
                }
            }
        }
        self.views
            .discard_tab(tab)
            .map_err(|e| err_info("tab_close_failed", e))?;
        self.sleep.close(tab);
        self.tabs.set_discarded(tab, true);
        self.sync_chrome(menu, focused);
        Ok(())
    }

    fn close_tab(&mut self, tab: TabId, menu: &MenuHandle, focused: bool) -> Result<(), ErrorInfo> {
        if self.tabs.get(tab).is_some_and(|t| t.pinned) {
            return self.close_pinned_tab(tab, menu, focused);
        }
        self.clear_split_if_affected(tab);
        self.tab_errors.remove(&tab);
        self.sleep.close(tab);
        let next = self.tabs.close_tab(tab);
        self.views
            .close_tab(tab)
            .map_err(|e| err_info("tab_close_failed", e))?;
        if let Some(next_id) = next {
            self.show_tab(next_id)?;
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
            self.clear_split_if_affected(id);
            self.tab_errors.remove(&id);
            self.sleep.close(id);
            self.views
                .close_tab(id)
                .map_err(|e| err_info("tab_close_failed", e))?;
        }
        if let Some(active) = self.tabs.active_id() {
            self.show_tab(active)?;
        }
        self.sync_chrome(menu, focused);
        Ok(())
    }

    fn reopen_tab(&mut self, menu: &MenuHandle, focused: bool) -> Result<(), ErrorInfo> {
        if let Some(closed) = self.tabs.pop_closed_tab() {
            let id = self.tabs.open_tab_at(closed.index, closed.url.clone());
            self.views
                .open_tab_with_options(
                    &self.window,
                    id,
                    &closed.url,
                    self.private,
                    self.content_blocking,
                    None,
                )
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
        let previous = self.tabs.active_id();
        if !self.tabs.activate(tab) {
            return Err(ErrorInfo {
                code: "unknown_tab",
                message: format!("unknown tab {}", tab.0),
            });
        }
        if let Some(prev) = previous.filter(|p| *p != tab) {
            self.sleep.touch(prev, Instant::now());
        }
        self.views.auto_pip_switch(previous, tab);
        self.show_tab(tab)?;
        self.sync_chrome(menu, focused);
        Ok(())
    }

    /// Make `tab` the visible one. A sleeping or restored tab has no WebView yet: build it from
    /// the saved page state (history, scroll) when there is one, else from its URL.
    fn show_tab(&mut self, tab: TabId) -> Result<(), ErrorInfo> {
        if !self.views.has_tab_view(tab)
            && let Some(rec) = self.tabs.get(tab).cloned()
        {
            self.tabs.set_discarded(tab, false);
            self.tabs.set_loading(tab, true, Some(&rec.url));
            let saved = self.sleep.take_state(tab);
            self.views
                .open_tab_with_options(
                    &self.window,
                    tab,
                    &rec.url,
                    self.private,
                    self.content_blocking,
                    saved.as_deref().filter(|b| !b.is_empty()),
                )
                .map_err(|e| err_info("tab_restore_failed", e))?;
        } else {
            self.views
                .activate_tab(&self.window, tab)
                .map_err(|e| err_info("tab_activate_failed", e))?;
        }
        self.sleep.touch(tab, Instant::now());
        Ok(())
    }

    fn handle_navigation_failed(
        &mut self,
        tab: TabId,
        error: TabError,
        menu: &MenuHandle,
        focused: bool,
    ) {
        let TabError {
            kind,
            url: raw_url,
            code,
            cert,
        } = error;
        // The secure address of an upgrade failed. A name that does not exist stays "can't be
        // reached"; otherwise the plain address is loaded (local) or offered with a warning.
        let name_unknown = code.as_deref().is_some_and(|c| c.ends_with("\u{2212}1003"));
        if let Some(plain) = self.pending_https_upgrades.remove(&tab)
            && kind == ErrorKind::UnreachableHost
            && !name_unknown
        {
            if lethe_core::https::plain_http_expected(&plain) {
                self.tabs.set_loading(tab, true, Some(&plain));
                let _ = self.views.navigate_tab(tab, &plain);
                self.sync_chrome(menu, focused);
            } else {
                let warning = TabError {
                    kind: ErrorKind::Insecure,
                    url: plain,
                    code: None,
                    cert: None,
                };
                self.handle_navigation_failed(tab, warning, menu, focused);
            }
            return;
        }
        let failed_url = if raw_url.is_empty() {
            self.tabs
                .get(tab)
                .map(|t| t.url.clone())
                .unwrap_or_default()
        } else {
            raw_url
        };
        self.tab_errors.insert(
            tab,
            TabError {
                kind,
                url: failed_url.clone(),
                code: code.clone(),
                cert: cert.clone(),
            },
        );
        self.tabs.set_loading(tab, false, Some(&failed_url));
        // Every error page shows the warning icon beside the address that failed.
        self.tabs.set_security(tab, SecurityState::Warning);
        self.tabs.set_title(tab, cert_error::error_title(kind));
        let can_back = self.views.has_error_back_target(tab);
        let (_, can_forward) = self.views.nav_capabilities(tab);
        self.tabs.set_nav_capabilities(tab, can_back, can_forward);
        let html = cert_error::render_error_page(
            kind,
            &failed_url,
            code.as_deref(),
            cert.as_ref(),
            can_back,
            false,
        );
        if let Err(e) = self.views.show_error_page(tab, &html) {
            tracing::error!(%e, "show_error_page failed");
        }
        self.sync_chrome(menu, focused);
    }

    fn handle_error_action(
        &mut self,
        tab: TabId,
        action: ErrorAction,
        search_template: &str,
        menu: &MenuHandle,
        focused: bool,
    ) {
        let Some(TabError {
            kind,
            url: failed_url,
            code,
            cert,
        }) = self.tab_errors.get(&tab).cloned()
        else {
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
            ErrorAction::SearchInstead => {
                let search_url = cert_error::search_url_for(search_template, &failed_url);
                self.tab_errors.remove(&tab);
                self.tabs.set_loading(tab, true, Some(&search_url));
                if let Err(e) = self.views.navigate_tab(tab, &search_url) {
                    tracing::error!(%e, "search instead navigate failed");
                }
                self.sync_chrome(menu, focused);
            }
            ErrorAction::CloseTab => {
                if let Err(e) = self.close_tab(tab, menu, focused) {
                    tracing::error!(message = %e.message, "close crashed tab failed");
                }
            }
            ErrorAction::Diagnose => {
                self.views
                    .start_diagnosis(tab, cert_error::extract_host(&failed_url));
            }
            ErrorAction::CertAdvanced => {
                let can_back = self.views.has_error_back_target(tab);
                let html = cert_error::render_error_page(
                    kind,
                    &failed_url,
                    code.as_deref(),
                    cert.as_ref(),
                    can_back,
                    true,
                );
                if let Err(e) = self.views.show_error_page(tab, &html) {
                    tracing::error!(%e, "show advanced cert page failed");
                }
            }
            ErrorAction::ContinueInsecure => {
                // Only from the warning page itself.
                if kind == ErrorKind::Insecure {
                    lethe_platform_macos::allow_http(&failed_url, self.private);
                    self.tab_errors.remove(&tab);
                    self.tabs.set_security(tab, SecurityState::Warning);
                    self.tabs.set_loading(tab, true, Some(&failed_url));
                    if let Err(e) = self.views.navigate_tab(tab, &failed_url) {
                        tracing::error!(%e, "continue to http failed");
                    }
                    self.sync_chrome(menu, focused);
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
        let Some(active) = self.target_tab_id() else {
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
    /// A click inside a split pane makes it the focused one, so the toolbar follows (FR-ADV-01).
    fn focus_clicked_pane(&mut self, ns_window: usize, x: f64, y: f64) {
        let clicked = self
            .windows
            .iter_mut()
            .find(|(_, win)| win.window.ns_window() as usize == ns_window);
        let Some((wid, win)) = clicked else {
            return;
        };
        let focused = self.focused_window == Some(*wid);
        let Some(tab) = win.views.pane_at(&win.window, x, y) else {
            return;
        };
        let pane = if win.split_secondary == Some(tab) {
            2
        } else {
            1
        };
        if pane == win.split_focused_pane {
            return;
        }
        win.split_focused_pane = pane;
        win.push_split_state();
        win.sync_chrome(&self.menu, focused);
    }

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

    /// Settings > General > Developer mode, or `--developer`, applied to every open page (U-17).
    pub(crate) fn apply_developer_mode(&self) {
        let on = self.developer_flag || self.settings.general.developer_mode;
        lethe_platform_macos::developer::set_developer_mode(on);
        self.menu.set_web_inspector_enabled(on);
        for win in self.windows.values() {
            win.views.set_developer_mode(on);
        }
    }

    /// Copy the tab choices from Settings into every window.
    pub(crate) fn apply_tab_preferences(&mut self) {
        let sidebar = &self.settings.sidebar;
        let previous = sidebar.close_behavior == TabCloseBehavior::Previous;
        let pinned_new_tab = sidebar.pinned_links_new_tab;
        lethe_platform_macos::set_auto_pip(sidebar.auto_pip);
        for (wid, win) in &mut self.windows {
            win.tabs.set_close_selects_previous(previous);
            win.pinned_links_new_tab = pinned_new_tab;
            win.sync_chrome(&self.menu, self.focused_window == Some(*wid));
        }
    }

    /// Open a web address that came from outside Lethe, where "Open links in" says (FR-SET-02).
    /// A private window is used only when there is no other.
    pub(crate) fn open_external_link(&mut self, url: &str) {
        if !(url.starts_with("http://")
            || url.starts_with("https://")
            || lethe_platform_macos::is_local_page(url))
        {
            return;
        }
        let normal = |w: &WindowState| !w.private;
        let Some(wid) = self
            .focused_window
            .filter(|id| self.windows.get(id).is_some_and(normal))
            .or_else(|| {
                self.windows
                    .iter()
                    .find(|(_, w)| normal(w))
                    .map(|(id, _)| *id)
            })
            .or_else(|| self.target_window_id())
        else {
            return;
        };
        let upgraded = handlers::maybe_upgrade_https(url, &self.settings);
        let current = self.settings.general.open_links_in == OpenLinksIn::CurrentTab;
        let Some(win) = self.windows.get_mut(&wid) else {
            return;
        };
        // A pinned tab that keeps its page is not replaced.
        let reuse = win
            .target_tab()
            .filter(|t| current && !(t.pinned && win.pinned_links_new_tab))
            .map(|t| t.id);
        if let Some(tab) = reuse {
            if upgraded != url {
                win.pending_https_upgrades.insert(tab, url.to_owned());
            }
            win.tabs.set_loading(tab, true, Some(&upgraded));
            let _ = win.views.navigate_tab(tab, &upgraded);
            win.sync_chrome(&self.menu, true);
        } else {
            let changed = upgraded != url;
            match win.open_tab(upgraded, &self.menu, true) {
                Ok(tab) if changed => {
                    win.pending_https_upgrades.insert(tab, url.to_owned());
                }
                Ok(_) => {}
                Err(e) => tracing::error!(%e, "open external link failed"),
            }
        }
        win.window.set_focus();
        self.mark_session_dirty();
    }

    fn mark_session_dirty(&mut self) {
        if !self.bench {
            self.dirty_session_at = Some(Instant::now() + SESSION_DEBOUNCE);
        }
    }

    fn flush_session_now(&mut self) {
        self.dirty_session_at = None;
        if let Some(store) = &mut self.store
            && let Some(win) = self.windows.values().find(|w| !w.private)
        {
            handlers::save_session(win, store);
        }
    }

    fn handle_menu(&mut self, action: MenuAction, target: &EventLoopWindowTarget<Ev>) {
        let Some(wid) = self.target_window_id() else {
            return;
        };
        let focused = self.focused_window == Some(wid);
        let default_pct =
            lethe_core::settings::normalize_zoom_pct(self.settings.sites.default_zoom);
        match action {
            MenuAction::NewPrivateWindow => {
                if let Err(e) = handlers::create_private_window(self, target) {
                    tracing::error!(?e, "private window failed");
                }
                return;
            }
            MenuAction::NewWindow => {
                if let Err(e) = handlers::create_normal_window(self, target) {
                    tracing::error!(?e, "new window failed");
                }
                return;
            }
            MenuAction::OpenTaskManager => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "task_manager",
                        None,
                    );
                }
                return;
            }
            MenuAction::OpenArchivedTabs => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "archived_tabs",
                        None,
                    );
                }
                return;
            }
            MenuAction::OpenHistory => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "history",
                        None,
                    );
                }
                return;
            }
            MenuAction::ClearData => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "clear_data",
                        None,
                    );
                }
                return;
            }
            MenuAction::AddBookmark => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "add_bookmark",
                        None,
                    );
                }
                return;
            }
            MenuAction::OpenBookmarks => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "bookmarks",
                        None,
                    );
                }
                return;
            }
            MenuAction::OpenDownloads => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "downloads",
                        None,
                    );
                }
                return;
            }
            MenuAction::ProfileSwitch(idx) => {
                let id = self
                    .profiles
                    .profiles
                    .get(usize::from(idx))
                    .map(|p| p.id.clone());
                if let Some(id) = id {
                    handlers::switch_profile_from_menu(self, &id);
                }
                return;
            }
            MenuAction::ProfileNew | MenuAction::ProfileManage => {
                // "profiles_new" opens Settings > Profiles with the New profile form showing.
                let section = if matches!(action, MenuAction::ProfileNew) {
                    "profiles_new"
                } else {
                    "profiles"
                };
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "settings",
                        Some(section),
                    );
                    handlers::push_profiles(win, &self.profiles, self.profiles_supported);
                }
                return;
            }
            MenuAction::OpenSettings => {
                let (store, settings, ro) = (
                    self.store.as_ref(),
                    &self.settings,
                    self.settings_read_only_version,
                );
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::open_panel(
                        win,
                        store,
                        settings,
                        &self.permissions,
                        ro,
                        "settings",
                        None,
                    );
                }
                return;
            }
            MenuAction::ZoomIn => {
                if let Some(win) = self.windows.get_mut(&wid) {
                    handlers::step_zoom(win, self.store.as_ref(), default_pct, None, 10);
                }
                return;
            }
            MenuAction::ZoomOut => {
                if let Some(win) = self.windows.get_mut(&wid) {
                    handlers::step_zoom(win, self.store.as_ref(), default_pct, None, -10);
                }
                return;
            }
            MenuAction::ZoomReset => {
                if let Some(win) = self.windows.get_mut(&wid) {
                    handlers::step_zoom(
                        win,
                        self.store.as_ref(),
                        default_pct,
                        Some(default_pct),
                        0,
                    );
                }
                return;
            }
            MenuAction::PrintPage => {
                if let Some(win) = self.windows.get(&wid)
                    && let Some(active) = win.target_tab_id()
                {
                    let _ = win.views.print_tab(active);
                }
                return;
            }
            MenuAction::SavePage => {
                if let Some(win) = self.windows.get(&wid)
                    && let Some(active) = win.target_tab_id()
                {
                    let _ = win.views.capture_tab_html(active);
                }
                return;
            }
            MenuAction::ViewSource => {
                if let Some(win) = self.windows.get(&wid)
                    && let Some(tab) = win.target_tab()
                {
                    let _ = win.views.capture_tab_source(tab.id, tab.url.clone());
                }
                return;
            }
            MenuAction::ToggleSplit => {
                if let Some(win) = self.windows.get_mut(&wid) {
                    let _ = handlers::toggle_split_view(win, &self.menu, focused);
                }
                return;
            }
            MenuAction::SplitResize(step) => {
                if let Some(win) = self.windows.get_mut(&wid)
                    && win.split_active
                {
                    let ratio = match step {
                        0 => 50,
                        step => win
                            .split_ratio_pct
                            .saturating_add_signed(i16::from(step))
                            .clamp(25, 75),
                    };
                    win.set_split_ratio(ratio);
                }
                return;
            }
            MenuAction::TogglePip => {
                if let Some(win) = self.windows.get(&wid)
                    && let Some(active) = win.target_tab_id()
                {
                    let _ = win.views.request_pip(active);
                }
                return;
            }
            _ => {}
        }
        let Some(win) = self.windows.get_mut(&wid) else {
            return;
        };
        let active = win.target_tab_id();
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
                .focus_address_view()
                .map(|()| win.push_event(&Event::FocusAddressBar))
                .map_err(Into::into),
            MenuAction::Find => win
                .views
                .focus_sidebar()
                .map(|()| win.push_event(&Event::OpenFindBar))
                .map_err(Into::into),
            MenuAction::FindNext => win.step_find(false).map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::FindPrev => win.step_find(true).map_err(|e| anyhow::anyhow!(e.message)),
            MenuAction::Back | MenuAction::Forward if win.internal_page.is_some() => {
                let _ = win.leave_page_overlay();
                Ok(())
            }
            MenuAction::ReloadNoCache | MenuAction::Stop | MenuAction::WebInspector
                if win.internal_page.is_some() =>
            {
                Ok(())
            }
            MenuAction::WebInspector => {
                if let Some(id) = active {
                    win.views.open_web_inspector(id);
                }
                Ok(())
            }
            MenuAction::ReloadNoCache => active
                .map(|id| win.views.reload_tab_from_origin(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::Stop => active
                .map(|id| win.views.stop_tab(id).map_err(Into::into))
                .unwrap_or(Ok(())),
            MenuAction::CopyLink => {
                let url = win.target_tab().map(|t| t.url.clone()).unwrap_or_default();
                if url.starts_with("http://") || url.starts_with("https://") {
                    let (level, message) =
                        match lethe_platform_macos::web_ops::copy_to_clipboard(&url) {
                            Ok(()) => (ToastLevel::Success, "Link copied"),
                            Err(_) => (ToastLevel::Warning, "Link not copied"),
                        };
                    win.push_event(&Event::Toast {
                        level,
                        message: message.into(),
                        detail: None,
                    });
                }
                Ok(())
            }
            MenuAction::Reload if win.internal_page.is_some() => Ok(()),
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
            MenuAction::ToggleSidebar if win.sidebar_locked => Ok(()),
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
            _ => Ok(()),
        };
        self.mark_session_dirty();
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
        let Some(win) = self.windows.get_mut(&source_wid) else {
            return Err(ErrorInfo {
                code: "unknown_window",
                message: "source window missing".into(),
            });
        };
        let is_private = win.private;
        let content_blocking = win.content_blocking;
        win.clear_split_if_affected(tab);
        let Some((record, next_active)) = win.tabs.detach_for_window(tab) else {
            return Err(ErrorInfo {
                code: "unknown_tab",
                message: format!("unknown tab {}", tab.0),
            });
        };
        let Some(detached) = win.views.detach_tab_for_window(tab) else {
            win.tabs.adopt_record(record);
            return Err(ErrorInfo {
                code: "detach_failed",
                message: "failed to detach tab webview".into(),
            });
        };
        let err_entry = win.tab_errors.remove(&tab);
        if let Some(next_id) = next_active {
            let _ = win.views.activate_tab(&win.window, next_id);
        }
        win.sync_chrome(&self.menu, false);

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
            private: is_private,
            private_zoom: HashMap::new(),
            hover_url: None,
            hover_pointer: None,
            private_downloads: self.downloads.private.clone(),
            sidebar_collapsed: false,
            sidebar_locked: self.settings.sidebar.auto_hide == SidebarAutoHide::Never,
            address_top: self.settings.appearance.address_bar_position == AddressBarPosition::Top,
            sidebar_peeking: false,
            modal_overlay: false,
            page_overlay: false,
            internal_page: None,
            split_active: false,
            split_secondary: None,
            split_ratio_pct: 50,
            split_focused_pane: 1,
            content_blocking,
            pinned_links_new_tab: self.settings.sidebar.pinned_links_new_tab,
            find_query: String::new(),
            find_case_sensitive: false,
            tab_errors,
            pending_https_upgrades: HashMap::new(),
            sleep: SleepTracker::default(),
            manual_sleep: Default::default(),
            pressure_sleep: Default::default(),
            cpu: Default::default(),
        };
        self.windows.insert(new_wid, state);
        self.focused_window = Some(new_wid);
        self.apply_tab_preferences();
        if self
            .windows
            .get(&source_wid)
            .is_some_and(|w| w.tabs.is_empty())
        {
            self.windows.remove(&source_wid);
        }
        Ok(())
    }

    /// Drag of the sidebar edge (U-14) or into icons (U-20): every window takes the new width; the end of the drag
    /// saves it in `settings.toml`.
    fn resize_sidebar(&mut self, width: u16, save: bool) {
        use lethe_core::settings::{
            MAX_SIDEBAR_WIDTH, SIDEBAR_ICON_WIDTH, normalize_sidebar_width,
        };
        // Frames of a glide between icons and the full sidebar pass through 84..220; only a saved width must be one
        // the sidebar can keep.
        let w = if save {
            normalize_sidebar_width(width)
        } else {
            width.clamp(SIDEBAR_ICON_WIDTH, MAX_SIDEBAR_WIDTH)
        };
        if lethe_platform_macos::set_sidebar_width(f64::from(w)) {
            for win in self.windows.values() {
                if let Err(e) = win.views.resize(&win.window) {
                    tracing::warn!(%e, "sidebar resize failed");
                }
                win.push_event(&Event::SidebarState {
                    collapsed: win.sidebar_collapsed,
                    peeking: win.sidebar_peeking,
                    width: u32::from(w),
                    locked: win.sidebar_locked,
                });
            }
        }
        if save && self.settings.appearance.sidebar_width != w {
            self.settings.appearance.sidebar_width = w;
            if self.settings_read_only_version.is_none()
                && let Err(e) = self.settings.save_atomic(&self.settings_path)
            {
                tracing::warn!(%e, "saving the sidebar width failed");
            }
        }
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
        // The notice view reads no responses.
        if let Command::ToastLayout { height } = req.cmd {
            if let Some(win) = self.windows.get(&wid)
                && let Err(e) = win.views.toast_layout(&win.window, height)
            {
                tracing::warn!(%e, "notice layout failed");
            }
            return;
        }
        // Sent many times while the edge is dragged; nothing waits for an answer.
        if let Command::SidebarResize { width, save } = req.cmd {
            self.resize_sidebar(width, save);
            return;
        }
        if let Command::TabMoveToNewWindow { tab } = req.cmd {
            let err = self.move_tab_to_new_window(wid, tab, target).err();
            if let Some(w) = self.windows.get(&wid) {
                w.send_response(req.id, err);
            }
            return;
        }
        if let Some(res) = handlers::handle_m3_m4_command(self, wid, req.cmd.clone(), target) {
            if let Some(w) = self.windows.get(&wid) {
                w.send_response(req.id, res.err());
            }
            self.mark_session_dirty();
            return;
        }
        let tpl = handlers::search_template(self);
        let settings_snapshot = self.settings.clone();
        let ro_ver = self.settings_read_only_version;
        let onboarding_done = self.settings.general.onboarding_done;
        let focused = self.focused_window == Some(wid);
        let mut dirty = false;
        let Some(win) = self.windows.get_mut(&wid) else {
            return;
        };
        let mut error: Option<ErrorInfo> = None;
        match req.cmd {
            Command::ChromeReady { fcp_ms } => {
                if let Some(fcp) = fcp_ms {
                    if self.bench {
                        eprintln!("LETHE_BENCH event=chrome_fcp_ipc fcp_ms={fcp:.1}");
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
                    win.push_event(&Event::PrivateMode {
                        private: win.private,
                    });
                    win.sync_chrome(&self.menu, focused);
                    handlers::push_bookmark_status(win, self.store.as_ref());
                    win.show_update_banner(handlers::banner_version(&self.updates, &self.settings));
                    handlers::push_profiles(win, &self.profiles, self.profiles_supported);
                    handlers::push_settings_state(
                        win,
                        self.store.as_ref(),
                        &settings_snapshot,
                        ro_ver,
                    );
                    if !win.private
                        && !self.bench
                        && !onboarding_done
                        && std::env::var_os("LETHE_SPIKE_AUTOEXIT_MS").is_none()
                    {
                        let _ = handlers::open_panel(
                            win,
                            self.store.as_ref(),
                            &settings_snapshot,
                            &self.permissions,
                            ro_ver,
                            "onboarding",
                            None,
                        );
                    }
                    // A report waits only if the user had opted in when Lethe failed.
                    if !win.private
                        && !self.bench
                        && onboarding_done
                        && settings_snapshot.privacy.crash_reports
                        && let Ok(text) = std::fs::read_to_string(handlers::crash_report_path(
                            &self.settings_path,
                        ))
                    {
                        let _ = handlers::open_panel(
                            win,
                            self.store.as_ref(),
                            &settings_snapshot,
                            &self.permissions,
                            ro_ver,
                            "crash_report",
                            None,
                        );
                        win.push_event(&Event::CrashReport { text });
                    }
                }
            }
            Command::TabNew { url } => {
                // A given address is shown as it is; only an empty new tab asks what to open.
                let opened = match url
                    .as_deref()
                    .and_then(|u| lethe_core::resolve_to_url(u, &tpl))
                {
                    Some(address) => {
                        let _ = win.leave_page_overlay();
                        win.open_tab(address, &self.menu, focused)
                    }
                    None => win.open_user_tab(DEFAULT_HOME_URL.to_owned(), &self.menu, focused),
                };
                if let Err(e) = opened {
                    error = Some(err_info("tab_new_failed", e));
                } else {
                    dirty = true;
                }
            }
            Command::TabActivate { tab } => {
                let _ = win.leave_page_overlay();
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
                    if let Err(e) = win.views.open_tab_with_options(
                        &win.window,
                        new_id,
                        &url,
                        win.private,
                        win.content_blocking,
                        None,
                    ) {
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
            Command::TabCloseOthers { keep, confirmed } => {
                let count = win.tabs.others_count(keep);
                if lethe_core::tabs::needs_close_confirm(
                    settings_snapshot.sidebar.confirm_close_many_tabs,
                    confirmed,
                    count,
                ) {
                    win.push_event(&Event::CloseTabsConfirm {
                        action: "others".into(),
                        tab: keep,
                        count,
                    });
                    let _ = handlers::open_panel(
                        win,
                        self.store.as_ref(),
                        &settings_snapshot,
                        &self.permissions,
                        ro_ver,
                        "close_tabs",
                        None,
                    );
                } else {
                    let closed = win.tabs.close_others(keep);
                    if let Err(err) = win.close_tab_list(closed, &self.menu, focused) {
                        error = Some(err);
                    }
                }
            }
            Command::TabCloseBelow { tab, confirmed } => {
                let count = win.tabs.below_count(tab);
                if lethe_core::tabs::needs_close_confirm(
                    settings_snapshot.sidebar.confirm_close_many_tabs,
                    confirmed,
                    count,
                ) {
                    win.push_event(&Event::CloseTabsConfirm {
                        action: "below".into(),
                        tab,
                        count,
                    });
                    let _ = handlers::open_panel(
                        win,
                        self.store.as_ref(),
                        &settings_snapshot,
                        &self.permissions,
                        ro_ver,
                        "close_tabs",
                        None,
                    );
                } else {
                    let closed = win.tabs.close_below(tab);
                    if let Err(err) = win.close_tab_list(closed, &self.menu, focused) {
                        error = Some(err);
                    }
                }
            }
            Command::TabMoveToNewWindow { .. } => unreachable!(),
            Command::Navigate { input } => {
                if let Some(panel) = internal_page_panel(&input) {
                    win.send_response(req.id, None);
                    let cmd = Command::OpenPanel {
                        panel: panel.into(),
                        section: None,
                    };
                    let _ = handlers::handle_m3_m4_command(self, wid, cmd, target);
                    return;
                }
                let _ = win.leave_page_overlay();
                let Some(raw_url) = lethe_core::resolve_to_url(&input, &tpl) else {
                    error = Some(ErrorInfo {
                        code: "invalid_url",
                        message: "unsupported or empty input".into(),
                    });
                    win.send_response(req.id, error);
                    return;
                };
                // An address typed with http:// is not upgraded: the warning page asks first.
                let url = raw_url;
                if let Some(active) = win.target_tab_id() {
                    match handlers::typed_fallback(&input, &url, &settings_snapshot) {
                        Some(plain) => win.pending_https_upgrades.insert(active, plain),
                        None => win.pending_https_upgrades.remove(&active),
                    };
                    win.tabs.set_loading(active, true, Some(&url));
                    if let Err(e) = win.views.navigate_tab(active, &url) {
                        error = Some(err_info("navigate_failed", e));
                    } else {
                        let _ = win.views.focus_tab(active);
                    }
                    win.sync_chrome(&self.menu, focused);
                    dirty = true;
                }
            }
            Command::NavBack => {
                // Back on History and the like returns to the page that was showing.
                let on_lethe_page = win.internal_page.is_some();
                let _ = win.leave_page_overlay();
                if !on_lethe_page
                    && let Some(active) = win.target_tab_id()
                    && let Err(e) = win.views.go_back(active)
                {
                    error = Some(err_info("nav_back_failed", e));
                }
            }
            Command::NavForward => {
                let _ = win.leave_page_overlay();
                if let Some(active) = win.target_tab_id()
                    && let Err(e) = win.views.go_forward(active)
                {
                    error = Some(err_info("nav_forward_failed", e));
                }
            }
            Command::Reload => {
                // On History and the like, Reload refreshes that page, not the tab under it.
                if let Some(panel) = win.internal_page.clone() {
                    win.send_response(req.id, None);
                    let cmd = Command::OpenPanel {
                        panel,
                        section: None,
                    };
                    let _ = handlers::handle_m3_m4_command(self, wid, cmd, target);
                    return;
                }
                let _ = win.leave_page_overlay();
                if let Some(active) = win.target_tab_id()
                    && let Err(e) = win.views.reload_tab(active)
                {
                    error = Some(err_info("reload_failed", e));
                }
            }
            Command::Stop => {
                if let Some(active) = win.target_tab_id() {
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
            Command::SidebarToggle if win.sidebar_locked => {}
            Command::SidebarToggle => {
                win.sidebar_collapsed = !win.sidebar_collapsed;
                win.sidebar_peeking = false;
                if let Err(err) = win.apply_sidebar_layout(Some(&self.ui_prefs_path)) {
                    error = Some(err);
                }
            }
            Command::SidebarSet { collapsed: true } if win.sidebar_locked => {}
            Command::SidebarSet { collapsed } => {
                win.sidebar_collapsed = collapsed;
                win.sidebar_peeking = false;
                if let Err(err) = win.apply_sidebar_layout(Some(&self.ui_prefs_path)) {
                    error = Some(err);
                }
            }
            Command::SidebarMenu { open: true } => {
                if !win.modal_overlay {
                    win.modal_overlay = true;
                    win.sidebar_peeking = false;
                    if let Err(err) = win.apply_peek_layout() {
                        error = Some(err);
                    }
                }
            }
            Command::SidebarMenu { open: false } => {
                if let Err(err) = win.close_modal_overlay() {
                    error = Some(err);
                }
            }
            Command::SidebarPeek { peeking } => {
                let next = win.sidebar_collapsed && peeking;
                if win.sidebar_peeking != next {
                    win.sidebar_peeking = next;
                    if let Err(err) = win.apply_peek_layout() {
                        error = Some(err);
                    }
                }
            }
            Command::WindowControl { action } => match action {
                lethe_core::ipc::WindowAction::Close => {
                    let _ = self.tx.send_event(Ev::Menu(MenuAction::CloseWindow));
                }
                lethe_core::ipc::WindowAction::Minimize => {
                    if win.window.fullscreen().is_none() {
                        win.window.set_minimized(true);
                    }
                }
                lethe_core::ipc::WindowAction::Maximize => {
                    if win.window.fullscreen().is_none() {
                        win.window.set_maximized(!win.window.is_maximized());
                    }
                }
                lethe_core::ipc::WindowAction::Zoom => {
                    if win.window.fullscreen().is_some() {
                        win.window.set_fullscreen(None);
                    } else {
                        win.window
                            .set_fullscreen(Some(tao::window::Fullscreen::Borderless(None)));
                    }
                }
            },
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
                if let PaletteAction::Navigate { ref input } = action
                    && let Some(panel) = internal_page_panel(input)
                {
                    win.send_response(req.id, None);
                    let cmd = Command::OpenPanel {
                        panel: panel.into(),
                        section: None,
                    };
                    let _ = handlers::handle_m3_m4_command(self, wid, cmd, target);
                    return;
                }
                if let PaletteAction::RunCommand { ref id } = action {
                    let mapped = match id.as_str() {
                        "open_settings" => Some(Command::OpenPanel {
                            panel: "settings".into(),
                            section: None,
                        }),
                        "clear_data" => Some(Command::OpenPanel {
                            panel: "clear_data".into(),
                            section: None,
                        }),
                        "new_private_window" => Some(Command::PrivateWindowNew),
                        "open_history" => Some(Command::OpenPanel {
                            panel: "history".into(),
                            section: None,
                        }),
                        "open_archived_tabs" => Some(Command::OpenPanel {
                            panel: "archived_tabs".into(),
                            section: None,
                        }),
                        "open_bookmarks" => Some(Command::OpenPanel {
                            panel: "bookmarks".into(),
                            section: None,
                        }),
                        "add_bookmark" => Some(Command::BookmarkPopoverOpen),
                        "open_downloads" => Some(Command::OpenPanel {
                            panel: "downloads".into(),
                            section: None,
                        }),
                        "toggle_split" => Some(Command::SplitToggle),
                        "toggle_pip" => Some(Command::PipToggle),
                        _ => None,
                    };
                    if let Some(cmd) = mapped {
                        win.send_response(req.id, None);
                        let _ = handlers::handle_m3_m4_command(self, wid, cmd, target);
                        return;
                    }
                }
                let ctx = PaletteExecCtx {
                    menu: &self.menu,
                    prefs_path: &self.ui_prefs_path,
                    search_tpl: &tpl,
                    settings: &settings_snapshot,
                    focused,
                };
                error = Self::execute_palette_action(win, &ctx, action, new_tab).err();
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
            _ => {}
        }
        win.send_response(req.id, error);
        if dirty {
            self.mark_session_dirty();
        }
    }

    fn execute_palette_action(
        win: &mut WindowState,
        ctx: &PaletteExecCtx<'_>,
        action: PaletteAction,
        new_tab: bool,
    ) -> Result<(), ErrorInfo> {
        match action {
            PaletteAction::Navigate { input } => {
                let raw_url =
                    lethe_core::resolve_to_url(&input, ctx.search_tpl).ok_or_else(|| {
                        ErrorInfo {
                            code: "invalid_url",
                            message: "unsupported or empty input".into(),
                        }
                    })?;
                let plain = handlers::typed_fallback(&input, &raw_url, ctx.settings);
                Self::open_or_navigate_url(win, ctx.menu, ctx.focused, raw_url, plain, new_tab)
            }
            PaletteAction::ActivateTab { tab } => win.activate_tab(tab, ctx.menu, ctx.focused),
            PaletteAction::OpenUrl { url, new_tab: nt } => {
                Self::open_or_navigate_url(win, ctx.menu, ctx.focused, url, None, new_tab || nt)
            }
            PaletteAction::RunCommand { id } => match id.as_str() {
                "toggle_sidebar" if win.sidebar_locked => Ok(()),
                "toggle_sidebar" => {
                    win.sidebar_collapsed = !win.sidebar_collapsed;
                    win.sidebar_peeking = false;
                    win.apply_sidebar_layout(Some(ctx.prefs_path))
                }
                "new_tab" => win
                    .open_user_tab(DEFAULT_HOME_URL.to_owned(), ctx.menu, ctx.focused)
                    .map(|_| ())
                    .map_err(|e| err_info("tab_new_failed", e)),
                "close_tab" => win
                    .target_tab_id()
                    .map(|t| win.close_tab(t, ctx.menu, ctx.focused))
                    .unwrap_or(Ok(())),
                "reload" => win
                    .target_tab_id()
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
                    .target_tab_id()
                    .map(|t| win.views.go_back(t).map_err(|e| err_info("back_failed", e)))
                    .unwrap_or(Ok(())),
                "nav_forward" => win
                    .target_tab_id()
                    .map(|t| {
                        win.views
                            .go_forward(t)
                            .map_err(|e| err_info("forward_failed", e))
                    })
                    .unwrap_or(Ok(())),
                _ => Ok(()),
            },
        }
    }

    fn open_or_navigate_url(
        win: &mut WindowState,
        menu: &MenuHandle,
        focused: bool,
        url: String,
        raw_fallback: Option<String>,
        new_tab: bool,
    ) -> Result<(), ErrorInfo> {
        if new_tab {
            let tab = win
                .open_tab(url, menu, focused)
                .map_err(|e| err_info("tab_new_failed", e))?;
            if let Some(plain) = raw_fallback {
                win.pending_https_upgrades.insert(tab, plain);
            }
            Ok(())
        } else if let Some(active) = win.target_tab_id() {
            if let Some(raw) = raw_fallback
                && raw != url
            {
                win.pending_https_upgrades.insert(active, raw);
            }
            win.tabs.set_loading(active, true, Some(&url));
            win.views
                .navigate_tab(active, &url)
                .map_err(|e| err_info("navigate_failed", e))?;
            let _ = win.views.focus_tab(active);
            win.sync_chrome(menu, focused);
            Ok(())
        } else {
            win.open_tab(url, menu, focused)
                .map(|_| ())
                .map_err(|e| err_info("tab_new_failed", e))
        }
    }
}

struct PaletteExecCtx<'a> {
    menu: &'a MenuHandle,
    prefs_path: &'a Path,
    search_tpl: &'a str,
    settings: &'a Settings,
    focused: bool,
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

fn resolve_home_page(url: &str, search_template: &str) -> Option<String> {
    let url = url.trim();
    if url == DEFAULT_HOME_URL {
        Some(url.to_owned())
    } else {
        lethe_core::resolve_to_url(url, search_template)
    }
}

fn close_window(app: &mut App, window_id: WindowId, flow: &mut ControlFlow) {
    let last_private = app.windows.get(&window_id).is_some_and(|w| w.private)
        && app.windows.values().filter(|w| w.private).count() == 1;
    if last_private {
        let unfinished = app.unfinished_private_downloads();
        if unfinished > 0 && !lethe_platform_macos::confirm_cancel_private_downloads(unfinished) {
            return;
        }
        app.drop_private_downloads(window_id);
        lethe_platform_macos::forget_private_http();
    }
    app.flush_session_now();
    app.windows.remove(&window_id);
    app.forget_private_permissions_if_done();
    if app.focused_window == Some(window_id) {
        app.focused_window = app.windows.keys().next().copied();
    }
    if app.windows.is_empty() {
        *flow = ControlFlow::Exit;
    }
}

/// After the usual panic output, leave a small report for the next launch if the user opted in.
fn install_crash_hook(path: PathBuf) {
    let os = web_ops::os_version();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let location = info.location().map(|l| (l.file(), l.line(), l.column()));
        let report =
            lethe_core::crash_report::format_report(handlers::APP_VERSION, &os, seconds, location);
        let enabled = handlers::CRASH_REPORTS_ON.load(std::sync::atomic::Ordering::Relaxed);
        let _ = lethe_core::crash_report::write_if_enabled(enabled, &path, &report);
    }));
}

fn main() -> anyhow::Result<()> {
    let t0 = Instant::now();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let exit_at = std::env::var("LETHE_SPIKE_AUTOEXIT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| t0 + Duration::from_millis(ms));
    let bench = std::env::var_os("LETHE_BENCH").is_some_and(|v| v == "1");
    let mark = move |ev: &str| {
        if bench {
            eprintln!(
                "LETHE_BENCH event={ev} ms={:.1}",
                t0.elapsed().as_secs_f64() * 1e3
            );
        }
    };
    let defer = bench && std::env::var_os("LETHE_BENCH_DEFER_CONTENT").is_some_and(|v| v == "1");
    let initial_url = if bench {
        "about:blank"
    } else {
        DEFAULT_HOME_URL
    };

    mark(&format!("main_entry pid={}", std::process::id()));
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let tx = event_loop.create_proxy();
    let (_menu, menu_handle) = lethe_platform_macos::install_menu(tx.clone())?;
    mark("event_loop_created");
    let main_window = build_browser_window(&event_loop)?;
    let main_wid = main_window.id();
    mark("window_built");

    let data_dir = handlers::data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    let settings_path = data_dir.join("settings.toml");
    let settings_load =
        Settings::load(&settings_path).unwrap_or_else(|_| lethe_core::settings::LoadResult {
            settings: Settings::default(),
            warnings: vec!["Failed to load settings.toml; using defaults".into()],
            read_only_future_schema: None,
        });
    for w in &settings_load.warnings {
        tracing::warn!(%w, "settings warning");
    }
    let settings = settings_load.settings;
    handlers::apply_crash_reporting(settings.privacy.crash_reports, &settings_path);
    install_crash_hook(handlers::crash_report_path(&settings_path));
    let profiles_path = data_dir.join("profiles.json");
    let mut profiles = lethe_core::profiles::ProfileList::load(&profiles_path);
    let profiles_supported = lethe_platform_macos::profiles_supported();
    if !profiles_supported && profiles.active_id() != lethe_core::profiles::DEFAULT_PROFILE_ID {
        // Separate website data needs macOS 14; without it a non-default profile would show the
        // default profile's cookies. Use the default profile and leave the file as it is.
        tracing::warn!("profiles need macOS 14; using the default profile");
        profiles.active = lethe_core::profiles::DEFAULT_PROFILE_ID.into();
    }
    let active_profile = profiles.active_id().to_owned();
    lethe_platform_macos::set_profile_data_store(lethe_core::profiles::data_store_identifier(
        &active_profile,
    ));
    let profile_dir = lethe_core::profiles::profile_dir(&data_dir, &active_profile)
        .unwrap_or_else(|| data_dir.clone());
    let _ = std::fs::create_dir_all(&profile_dir);
    let store = match Store::open(profile_dir.join("lethe.db")) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::error!(%e, "failed to open SQLite store");
            None
        }
    };

    let downloads = downloads::Downloads::new(&profile_dir);
    if let Some(store) = &store {
        // Nothing runs yet, so a row still "active" was cut off (a crash or a forced quit).
        let _ = store.pause_interrupted_downloads(downloads::WILL_RESTART);
    }
    handlers::apply_platform_settings(&settings);
    if let Some(store) = &store {
        lethe_platform_macos::set_newtab_search(&store.default_search_template());
    }
    handlers::cleanup_download_list(store.as_ref(), &settings);

    let prefs_path = data_dir.join("ui_prefs.json");
    let seq = Arc::new(AtomicU64::new(1));
    lethe_platform_macos::set_sidebar_width(f64::from(
        lethe_core::settings::normalize_sidebar_width(settings.appearance.sidebar_width),
    ));
    let developer_flag = std::env::args().any(|a| a == "--developer");
    let developer = developer_flag || settings.general.developer_mode;
    lethe_platform_macos::developer::set_developer_mode(developer);
    lethe_platform_macos::set_auto_pip(settings.sidebar.auto_pip);
    menu_handle.set_web_inspector_enabled(developer);
    let mut views = Views::new(&main_window, t0, tx.clone())?;
    menu_handle.set_sidebar_toggle_enabled(settings.sidebar.auto_hide != SidebarAutoHide::Never);
    // "Never" keeps the sidebar open and removes the toggle, so a collapsed state saved earlier must not carry over.
    let collapsed = match settings.sidebar.auto_hide {
        SidebarAutoHide::Never => false,
        SidebarAutoHide::OnHover => true,
    };
    views.set_chrome_layout(&main_window, collapsed, false)?;
    let mut main_state = WindowState {
        window: main_window,
        tabs: TabManager::with_shared_seq(seq.clone()),
        views,
        chrome_ready: false,
        private: false,
        private_zoom: HashMap::new(),
        hover_url: None,
        hover_pointer: None,
        private_downloads: Default::default(),
        sidebar_collapsed: collapsed,
        sidebar_locked: settings.sidebar.auto_hide == SidebarAutoHide::Never,
        address_top: settings.appearance.address_bar_position == AddressBarPosition::Top,
        sidebar_peeking: false,
        modal_overlay: false,
        page_overlay: false,
        internal_page: None,
        split_active: false,
        split_secondary: None,
        split_ratio_pct: 50,
        split_focused_pane: 1,
        content_blocking: settings.privacy.content_blocking,
        pinned_links_new_tab: settings.sidebar.pinned_links_new_tab,
        find_query: String::new(),
        find_case_sensitive: false,
        tab_errors: HashMap::new(),
        pending_https_upgrades: HashMap::new(),
        sleep: SleepTracker::default(),
        manual_sleep: Default::default(),
        pressure_sleep: Default::default(),
        cpu: Default::default(),
    };
    main_state.apply_window_buttons();
    let open_initial_tab = |main_state: &mut WindowState,
                            settings: &Settings,
                            store: &Option<Store>,
                            menu_handle: &MenuHandle|
     -> anyhow::Result<()> {
        let mut restored = false;
        if settings.general.startup == StartupBehavior::Restore
            && std::env::var_os("LETHE_SPIKE_AUTOEXIT_MS").is_none()
            && let Some(s) = store
            && let Ok(saved) = s.load_session()
            && !saved.is_empty()
        {
            let items: Vec<(String, String, bool, bool)> = saved
                .iter()
                .map(|r| (r.url.clone(), r.title.clone(), r.pinned, r.active))
                .collect();
            let (ids, active_id) = main_state.tabs.restore_tabs(items);
            if let Ok(clocks) = s.load_session_activity() {
                for (pos, id) in ids.iter().enumerate() {
                    if let Some((_, ms)) = clocks.iter().find(|(p, _)| *p == pos as i64)
                        && *ms > 0
                    {
                        main_state.tabs.set_last_active(*id, *ms);
                    }
                }
            }
            if let Ok(icons) = s.load_session_icons() {
                for (pos, icon) in icons {
                    if let Some(id) = usize::try_from(pos).ok().and_then(|p| ids.get(p)) {
                        main_state.tabs.restore_icon(*id, icon);
                    }
                }
            }
            if let Some(act_id) = active_id
                && let Some(act_rec) = main_state.tabs.get(act_id).cloned()
            {
                let blob = saved
                    .iter()
                    .find(|r| r.active)
                    .and_then(|r| r.interaction_state.as_deref());
                main_state.tabs.set_discarded(act_id, false);
                main_state.views.open_tab_with_options(
                    &main_state.window,
                    act_id,
                    &act_rec.url,
                    false,
                    settings.privacy.content_blocking,
                    blob,
                )?;
                restored = true;
            }
        }
        if !restored {
            let tpl = store.as_ref().map_or_else(
                || lethe_core::DEFAULT_SEARCH_TEMPLATE.to_owned(),
                Store::default_search_template,
            );
            let start_url = match settings.general.startup {
                StartupBehavior::Home => resolve_home_page(&settings.general.home_page, &tpl)
                    .unwrap_or_else(|| initial_url.to_owned()),
                _ => initial_url.to_owned(),
            };
            main_state.open_tab(start_url, menu_handle, true)?;
        }
        Ok(())
    };
    if !defer {
        open_initial_tab(&mut main_state, &settings, &store, &menu_handle)?;
    }

    let mut session_index = SessionIndex::new();
    if let Some(ref s) = store {
        handlers::load_palette_from_store(s, &mut session_index);
    }

    let mut app = App {
        t0,
        tx,
        menu: menu_handle,
        seq,
        bench,
        developer_flag,
        initial_url,
        ui_prefs_path: prefs_path,
        updates: lethe_core::update::UpdateState::load(&handlers::update_state_path(
            &settings_path,
        )),
        quiet_update_check: false,
        settings_path,
        settings,
        settings_read_only_version: settings_load.read_only_future_schema,
        store,
        base_dir: data_dir,
        profiles_path,
        profiles,
        profiles_supported,
        quit_requested: false,
        dirty_session_at: None,
        downloads,
        session_index,
        passwords: Default::default(),
        permissions: Default::default(),
        windows: HashMap::from([(main_wid, main_state)]),
        focused_window: Some(main_wid),
    };
    app.apply_tab_preferences();
    mark("window_created");
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "window+webviews created"
    );

    handlers::sync_profile_menu(&app);
    let mut initial_loads = 0u8;
    let mut steps: Vec<(Instant, f64, f64)> = vec![];
    let mut next_audio_poll = Instant::now() + AUDIO_POLL_INTERVAL;
    let mut next_download_poll = Instant::now();
    let mut next_sleep_scan = Instant::now() + SLEEP_SCAN_INTERVAL;
    let mut next_pressure_check = Instant::now() + PRESSURE_CHECK_INTERVAL;
    let mut next_archive_scan = Instant::now() + ARCHIVE_SCAN_FIRST;
    handlers::check_updates_at_launch(&mut app);
    event_loop.run(move |event, target, flow| {
        let next_tick = steps
            .first()
            .map(|s| s.0)
            .into_iter()
            .chain(exit_at)
            .chain(app.dirty_session_at)
            .chain(std::iter::once(next_audio_poll))
            .chain(app.downloads.any_running().then_some(next_download_poll))
            .chain(std::iter::once(next_sleep_scan))
            .chain(std::iter::once(next_pressure_check))
            .chain(std::iter::once(next_archive_scan))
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
                // The detail can quote values from the message, including a typed password.
                let kind = match err {
                    IpcError::TooLarge => "too large",
                    IpcError::InvalidJson(_) => "invalid json",
                    IpcError::UnsupportedVersion(_) => "unsupported version",
                };
                tracing::warn!(kind, "rejected invalid chrome ipc");
            }
            TaoEvent::UserEvent(Ev::Menu(MenuAction::CloseWindow)) => {
                if let Some(window_id) = app.target_window_id() {
                    close_window(&mut app, window_id, flow);
                }
            }
            TaoEvent::UserEvent(Ev::Menu(action)) => app.handle_menu(action, target),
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
            TaoEvent::UserEvent(Ev::ToolbarFinished(wid)) => {
                mark("page_finished pane=Toolbar");
                let focused = app.focused_window == Some(wid);
                if let Some(win) = app.windows.get_mut(&wid) {
                    win.sync_chrome(&app.menu, focused);
                    win.push_event(&Event::SidebarState {
                        collapsed: win.sidebar_collapsed,
                        peeking: win.sidebar_peeking,
                        width: live_sidebar_width(),
                        locked: win.sidebar_locked,
                    });
                    win.push_event(&Event::AddressBarPosition {
                        top: win.address_top,
                    });
                    handlers::push_bookmark_status(win, app.store.as_ref());
                    handlers::push_settings_state(
                        win,
                        app.store.as_ref(),
                        &app.settings,
                        app.settings_read_only_version,
                    );
                }
            }
            TaoEvent::UserEvent(Ev::PlainHttp { tab, url, clicked }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        // A clicked link is tried over HTTPS; anything else asks right away, so
                        // a site that redirects back to HTTP cannot loop.
                        if clicked && url.starts_with("http://") {
                            let secure = format!("https://{}", &url["http://".len()..]);
                            win.pending_https_upgrades.insert(tab, url);
                            win.tabs.set_loading(tab, true, Some(&secure));
                            let _ = win.views.navigate_tab(tab, &secure);
                            win.sync_chrome(&app.menu, focused);
                        } else {
                            win.pending_https_upgrades.remove(&tab);
                            let warning = TabError {
                                kind: ErrorKind::Insecure,
                                url,
                                code: None,
                                cert: None,
                            };
                            win.handle_navigation_failed(tab, warning, &app.menu, focused);
                        }
                    }
                }
            }
            TaoEvent::UserEvent(Ev::LatestRelease { status, body }) => {
                handlers::on_latest_release(&mut app, status, &body);
            }
            TaoEvent::UserEvent(Ev::PermissionRequest {
                tab,
                request_id,
                requester,
                top,
                camera,
                microphone,
                location,
            }) => app.on_permission_request(
                tab,
                request_id,
                requester,
                top,
                [camera, microphone, location],
            ),
            TaoEvent::UserEvent(Ev::SystemPermissionBlocked { what }) => {
                if let Some(win) = app.focused_window.and_then(|id| app.windows.get(&id)) {
                    permissions::warn_system_blocked(win, what);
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
                    let is_private = app.windows.get(&wid).is_some_and(|w| w.private);
                    let content_blocking = app.settings.privacy.content_blocking;
                    let spellcheck = app.settings.general.spellcheck;
                    let default_zoom = app.settings.sites.default_zoom_factor();
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.tab_errors.remove(&tab);
                        if !started {
                            win.pending_https_upgrades.remove(&tab);
                        }
                        win.tabs.set_loading(tab, started, Some(&url));
                        let sec = security_for_url(&url, win.views.is_insecure_url(&url));
                        win.tabs.set_security(tab, sec);
                        let (can_back, can_forward) = win.views.nav_capabilities(tab);
                        win.tabs.set_nav_capabilities(tab, can_back, can_forward);
                        if !started {
                            if !spellcheck {
                                let _ = win.views.set_page_spellcheck(tab, false);
                            }
                            let (origin, host) = handlers::origin_and_host(&url);
                            if let Some(ref s) = app.store {
                                let zoom = win.site_zoom(Some(s), &origin, default_zoom);
                                let _ = win.views.set_tab_zoom(tab, zoom);
                                let exempt = s.is_blocker_exempt(&host).unwrap_or(false);
                                let _ =
                                    win.views.sync_tab_blocker(tab, content_blocking && !exempt);
                            }
                            if !url.is_empty() && !is_private {
                                let title = win
                                    .tabs
                                    .get(tab)
                                    .map(|t| t.title.clone())
                                    .unwrap_or_else(|| url.clone());
                                app.session_index.record_visit(&url, &title);
                                if let Some(ref s) = app.store {
                                    let _ = s.record_visit(&url, &title);
                                }
                            }
                            handlers::push_bookmark_status(win, app.store.as_ref());
                        }
                        if win.split_active && win.split_secondary == Some(tab) {
                            win.push_split_state();
                        }
                        win.sync_chrome(&app.menu, focused);
                    }
                    if !started {
                        app.mark_session_dirty();
                    }
                }
            }
            TaoEvent::UserEvent(Ev::NavigationFailed {
                tab,
                kind,
                url,
                code,
                cert,
            }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        let error = TabError {
                            kind,
                            url,
                            code,
                            cert,
                        };
                        win.handle_navigation_failed(tab, error, &app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::ErrorAction { tab, action }) => {
                let search_template = handlers::search_template(&app);
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.handle_error_action(tab, action, &search_template, &app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::TitleChanged { tab, title }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    let is_private = app.windows.get(&wid).is_some_and(|w| w.private);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        win.tabs.set_title(tab, &title);
                        if let Some(t) = win.tabs.get(tab)
                            && !is_private
                        {
                            app.session_index.record_visit(&t.url, &t.title);
                            if let Some(ref s) = app.store {
                                let _ = s.record_visit(&t.url, &t.title);
                            }
                        }
                        if win.split_active && win.split_secondary == Some(tab) {
                            win.push_split_state();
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
                    // Icons are saved with the session and usually arrive after its last change.
                    app.mark_session_dirty();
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
            TaoEvent::UserEvent(Ev::Diagnosis { tab, report }) => {
                // Only if the tab still shows the error page the checks were started from.
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get_mut(&wid)
                    && win.tab_errors.contains_key(&tab)
                    && let Err(e) = win
                        .views
                        .show_error_page(tab, &cert_error::render_diagnosis_page(&report))
                {
                    tracing::error!(%e, "show diagnosis page failed");
                }
            }
            TaoEvent::UserEvent(Ev::LoginFieldFocused { tab, origin }) => {
                passwords::on_field_focused(&mut app, tab, origin);
            }
            TaoEvent::UserEvent(Ev::LoginSubmitted {
                tab,
                origin,
                username,
                password,
            }) => passwords::on_submitted(&mut app, tab, origin, username, password),
            TaoEvent::UserEvent(Ev::Authenticated { token, ok }) => {
                passwords::on_authenticated(&mut app, token, ok);
            }
            TaoEvent::UserEvent(Ev::SleepCheck { tab, verdict }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    let perf = app.settings.performance.clone();
                    if let Some(win) = app.windows.get_mut(&wid)
                        && win.on_sleep_check(tab, verdict, &perf, Instant::now())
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
            TaoEvent::UserEvent(Ev::Download(event)) => app.handle_download_event(event),
            TaoEvent::UserEvent(Ev::WebProcessTerminated { tab }) => {
                if let Some(wid) = app.window_for_tab(tab) {
                    let focused = app.focused_window == Some(wid);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        let url = win.tabs.get(tab).map(|t| t.url.clone()).unwrap_or_default();
                        let error = TabError {
                            kind: ErrorKind::Crashed,
                            url,
                            code: None,
                            cert: None,
                        };
                        win.handle_navigation_failed(tab, error, &app.menu, focused);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::SplitDivider { window, x }) => {
                if let Some(win) = app.windows.get_mut(&window) {
                    let ratio = match x {
                        Some(x) => win.views.divider_ratio(&win.window, x),
                        // Double click evens the panes.
                        None => Some(50),
                    };
                    if let Some(ratio) = ratio {
                        win.set_split_ratio(ratio);
                    }
                }
            }
            TaoEvent::UserEvent(Ev::PointerDown { ns_window, x, y }) => {
                app.focus_clicked_pane(ns_window, x, y);
            }
            TaoEvent::UserEvent(Ev::CookieCount { tab, count }) => {
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get(&wid)
                {
                    handlers::push_site_info(
                        win,
                        app.store.as_ref(),
                        &app.settings,
                        &app.permissions,
                        Some(count),
                    );
                }
            }
            TaoEvent::UserEvent(Ev::WebsiteDataCleared) => {
                tracing::info!("WebKit website data cleared");
                // An open browsing data page shows what is left.
                for win in app.windows.values() {
                    if win.internal_page.as_deref() == Some("clear_data") {
                        let _ = win.views.query_data_overview();
                    }
                }
            }
            TaoEvent::UserEvent(Ev::DataOverview {
                window,
                cache_bytes,
                site_bytes,
                sites,
            }) => {
                if let Some(win) = app.windows.get(&window) {
                    win.push_event(&Event::DataOverview {
                        cache_bytes,
                        site_bytes,
                        sites,
                    });
                }
            }
            TaoEvent::UserEvent(Ev::PageHtmlCaptured { tab, title, html }) => {
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get(&wid)
                {
                    match web_ops::save_html_to_downloads(&title, &html) {
                        Ok(path) => win.push_event(&Event::Toast {
                            level: ToastLevel::Success,
                            message: "Page saved to Downloads".into(),
                            detail: Some(path.to_string_lossy().into_owned()),
                        }),
                        Err(err) => win.push_event(&Event::Toast {
                            level: ToastLevel::Error,
                            message: "Save page failed".into(),
                            detail: Some(err),
                        }),
                    }
                }
            }
            TaoEvent::UserEvent(Ev::PageSourceCaptured { tab, url, source }) => {
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get_mut(&wid)
                {
                    win.set_page_overlay(false, None);
                    win.modal_overlay = true;
                    let _ = win.apply_sidebar_layout(None);
                    win.push_event(&Event::PageSource { url, source });
                }
            }
            TaoEvent::UserEvent(Ev::PipResult { tab, ok }) => {
                if !ok
                    && let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get(&wid)
                {
                    win.push_event(&Event::Toast {
                        level: ToastLevel::Info,
                        message: "No active video for Picture-in-Picture".into(),
                        detail: None,
                    });
                }
            }
            TaoEvent::UserEvent(Ev::HoverUrlChanged { tab, url }) => {
                // Every answer is drawn, so the label keeps out of the pointer's way on one link too.
                if let Some(wid) = app.window_for_tab(tab)
                    && let Some(win) = app.windows.get_mut(&wid)
                    && (win.tabs.active_id() == Some(tab) || win.split_secondary == Some(tab))
                    && (url.is_some() || win.hover_url.is_some())
                {
                    win.views.show_hover_url(&win.window, tab, url.as_deref());
                    win.hover_url = url;
                }
            }
            // `target=_blank`, `window.open`, and links leaving a pinned tab always get a new tab.
            TaoEvent::UserEvent(
                Ev::NewWindowRequested { source_tab, url }
                | Ev::PinnedLink {
                    tab: source_tab,
                    url,
                },
            ) => {
                if let Some(wid) = app.window_for_tab(source_tab) {
                    let focused = app.focused_window == Some(wid);
                    let upgraded = handlers::maybe_upgrade_https(&url, &app.settings);
                    if let Some(win) = app.windows.get_mut(&wid) {
                        let changed = upgraded != url;
                        match win.open_tab(upgraded, &app.menu, focused) {
                            Ok(tab) if changed => {
                                win.pending_https_upgrades.insert(tab, url);
                            }
                            Ok(_) => {}
                            Err(e) => tracing::error!(%e, "open link in new tab failed"),
                        }
                    }
                    app.mark_session_dirty();
                }
            }
            // Links handed to Lethe by macOS, for example when it is the default browser.
            TaoEvent::Opened { urls } => {
                for url in urls {
                    app.open_external_link(url.as_str());
                }
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();
                if exit_at.is_some_and(|t| now >= t) {
                    app.flush_session_now();
                    tracing::info!(ms = t0.elapsed().as_millis() as u64, "autoexit");
                    *flow = ControlFlow::Exit;
                } else if steps.first().is_some_and(|s| now >= s.0) {
                    let (_, w, h) = steps.remove(0);
                    tracing::info!(w, h, "set_inner_size");
                    if let Some(win) = app.windows.get(&main_wid) {
                        win.window.set_inner_size(LogicalSize::new(w, h));
                    }
                }
                if app.dirty_session_at.is_some_and(|t| now >= t) {
                    app.flush_session_now();
                }
                if now >= next_sleep_scan {
                    next_sleep_scan = now + SLEEP_SCAN_INTERVAL;
                    if !bench {
                        let perf = app.settings.performance.clone();
                        let wall = archive::now_ms();
                        for win in app.windows.values_mut() {
                            win.tabs.stamp_active(wall);
                            win.sleep_scan(&perf, now);
                        }
                    }
                }
                if now >= next_pressure_check {
                    next_pressure_check = now + PRESSURE_CHECK_INTERVAL;
                    let level = lethe_platform_macos::process_stats::memory_pressure_level()
                        .map_or(Pressure::Normal, Pressure::from_level);
                    if !bench
                        && level != Pressure::Normal
                        && app.settings.performance.discard_on_pressure
                    {
                        let perf = app.settings.performance.clone();
                        for win in app.windows.values_mut() {
                            win.pressure_scan(&perf, level, now);
                        }
                    }
                }
                if now >= next_archive_scan {
                    next_archive_scan = now + ARCHIVE_SCAN_INTERVAL;
                    if !bench && handlers::cleanup_download_list(app.store.as_ref(), &app.settings)
                    {
                        for win in app.windows.values() {
                            handlers::push_downloads(win, app.store.as_ref());
                        }
                    }
                    if !bench && let Some(store) = app.store.as_ref() {
                        let days = app.settings.sidebar.archive_after_days;
                        let focused_wid = app.focused_window;
                        let mut archived = 0;
                        for (wid, win) in &mut app.windows {
                            archived +=
                                win.archive_scan(store, days, &app.menu, focused_wid == Some(*wid));
                        }
                        if archived > 0 {
                            let message = if archived == 1 {
                                "1 inactive tab moved to Archived tabs".to_owned()
                            } else {
                                format!("{archived} inactive tabs moved to Archived tabs")
                            };
                            for win in app.windows.values() {
                                win.push_event(&Event::Toast {
                                    level: ToastLevel::Info,
                                    message: message.clone(),
                                    detail: Some("Open them from History > Archived Tabs".into()),
                                });
                            }
                        }
                    }
                }
                if app.downloads.any_running() && now >= next_download_poll {
                    next_download_poll = now + DOWNLOAD_POLL_INTERVAL;
                    app.poll_downloads();
                }
                if now >= next_audio_poll {
                    next_audio_poll = now + AUDIO_POLL_INTERVAL;
                    if !bench {
                        for (wid, win) in &mut app.windows {
                            // Every tab, so a background tab's speaker icon (and with it the
                            // sleep rules) stays true.
                            if win.refresh_audio_state() {
                                win.sync_chrome(&app.menu, app.focused_window == Some(*wid));
                            }
                            win.poll_hover();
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
                    // AppKit may lay the buttons out again when the window becomes key.
                    win.apply_window_buttons();
                    win.sync_chrome(&app.menu, true);
                    win.push_event(&Event::WindowFocus { active: true });
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } => {
                if let Some(win) = app.windows.get(&window_id) {
                    win.push_event(&Event::WindowFocus { active: false });
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => close_window(&mut app, window_id, flow),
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
                        if let Err(e) = win.apply_peek_layout() {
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
                if let Some(win) = app.windows.get(&window_id) {
                    if let Err(e) = win.views.resize(&win.window) {
                        tracing::error!(%e, "resize failed");
                    }
                    // Leaving full screen rebuilds the title bar, which shows the window buttons again.
                    win.apply_window_buttons();
                    win.push_event(&Event::WindowFullscreen {
                        active: win.window.fullscreen().is_some(),
                    });
                }
            }
            TaoEvent::LoopDestroyed => {
                app.suspend_downloads_for_quit();
                app.flush_session_now();
            }
            _ => {}
        }
        app.pump_permissions();
        if app.quit_requested {
            // A profile switch: the new process is already starting; leave cleanly.
            app.flush_session_now();
            *flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_light_inset_follows_sidebar_state() {
        assert_eq!(
            traffic_light_inset(false, false),
            LogicalPosition::new(16.0, 28.0)
        );
        assert_eq!(
            traffic_light_inset(true, false),
            LogicalPosition::new(18.0, 24.0)
        );
        assert_eq!(
            traffic_light_inset(true, true),
            LogicalPosition::new(19.0, 28.0)
        );
    }

    #[test]
    fn home_page_resolution_keeps_internal_newtab_and_rejects_chrome_origin() {
        assert_eq!(
            resolve_home_page(
                " lethe://newtab/index.html ",
                lethe_core::DEFAULT_SEARCH_TEMPLATE
            )
            .as_deref(),
            Some("lethe://newtab/index.html")
        );
        assert_eq!(
            resolve_home_page("lethe://ui/", lethe_core::DEFAULT_SEARCH_TEMPLATE),
            None
        );
    }
}
