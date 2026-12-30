//! wry/WKWebView host. The only crate allowed to use unsafe (docs/03 7.1), with SAFETY notes.
#![allow(unsafe_code)]

use lethe_core::ipc::{self, Event, IpcError, Request, TabId};
use lethe_core::sleep::SleepVerdict;
use objc2::rc::Retained;
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::EventLoopProxy,
    window::{Window, WindowId},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder,
    http::{Response, Uri, header::CONTENT_TYPE},
};

mod appearance;
pub mod autofill;
pub mod blocker;
pub mod cert_error;
mod cert_trust;
pub mod developer;
pub use cert_trust::PageCertificate;
pub mod diagnose;
mod dialogs;
mod download;
mod download_native;
mod favicon;
mod find;
#[cfg(debug_assertions)]
mod harness;
#[cfg(target_os = "macos")]
mod hover;
mod https_first;
pub mod keychain;
pub mod menu;
mod navigation;
mod permissions;
mod print;
pub mod process_stats;
pub mod profile;
mod split;
mod toast;
mod update;
mod user_agent;
mod web_data;
pub mod web_ops;
pub mod youtube_ads;
pub use cert_error::{ErrorAction, ErrorKind};

/// Hide or show the native window buttons (see `appearance::set_window_buttons_hidden`).
pub fn set_window_buttons_hidden(window: &tao::window::Window, hidden: bool) -> Result<(), Error> {
    appearance::set_window_buttons_hidden(window, hidden)
}

pub use appearance::traffic_light_offset;

/// Hide or show the title-bar container (see `appearance::set_titlebar_hidden`).
pub fn set_titlebar_hidden(window: &tao::window::Window, hidden: bool) -> Result<(), Error> {
    appearance::set_titlebar_hidden(window, hidden)
}

pub use dialogs::{
    choose_backup_file, choose_bookmarks_file, choose_export_folder, choose_passwords_file,
    move_to_trash,
};
pub use download::{DownloadConfig, DownloadEvent, choose_folder, set_download_config};
#[cfg(debug_assertions)]
pub use harness::{Mouse, background_window, draw_unseen, post_mouse};
pub use https_first::{allow_http, forget_private_http, set_https_first};
pub use web_ops::mute_script;

/// An id for a download the app resumes after a restart.
pub fn new_download_id() -> u64 {
    download_native::new_id()
}

/// (id, received, total) of every running download.
pub fn download_progress() -> Vec<(u64, u64, Option<u64>)> {
    download_native::progress()
}

/// At quit: stop every download and wait briefly for its resume data.
pub fn suspend_downloads(wait: std::time::Duration) -> Vec<(u64, Option<Vec<u8>>)> {
    download_native::suspend_all(wait)
}

/// Ask whether closing the last private window may stop its downloads.
pub fn confirm_cancel_private_downloads(count: usize) -> bool {
    dialogs::confirm_cancel_downloads(count)
}
pub use menu::{MenuAction, MenuHandle, install_menu};
pub use permissions::{is_permission_waiting, system_capture_refused};
pub use profile::{profiles_supported, remove_profile_data_store, set_profile_data_store};
use wry::WebViewExtMacOS;

/// Default sidebar width; the live width can be dragged (U-14) and is read with [`sidebar_width`].
pub const SIDEBAR_W: f64 = 260.0;

/// The width the open sidebar takes in every window, as `f64` bits. One value for all windows, like the setting.
static SIDEBAR_W_BITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0x4070_4000_0000_0000); // 260.0

/// The width of the open sidebar in points.
pub fn sidebar_width() -> f64 {
    f64::from_bits(SIDEBAR_W_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

/// Set the width of the open sidebar; true when it changed. Lay out each window again with [`Views::resize`].
static AUTO_PIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Settings > Sidebar & Tabs > Picture in Picture when switching tabs (U-16).
pub fn auto_pip() -> bool {
    AUTO_PIP.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_auto_pip(on: bool) {
    AUTO_PIP.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn set_sidebar_width(w: f64) -> bool {
    let bits = w.to_bits();
    SIDEBAR_W_BITS.swap(bits, std::sync::atomic::Ordering::Relaxed) != bits
}
pub const TOPBAR_H: f64 = 48.0;
pub const CARD_INSET: f64 = 8.0;
pub const CARD_RADIUS: f64 = 12.0;
/// Card corners inside a macOS 26 window, whose own corners are 26 pt (U-21). `tokens.css` and
/// `sidebar_builder` carry the same value for the card edges the chrome draws.
pub const TAHOE_CARD_RADIUS: f64 = 18.0;

const CHROME_HTML: &str = include_str!("../../../chrome/index.html");
const CHROME_TOKENS_CSS: &str = include_str!("../../../chrome/tokens.css");
const CHROME_CSS: &str = include_str!("../../../chrome/style.css");
const CHROME_JS: &str = include_str!("../../../chrome/app.js");
const CHROME_PANELS_JS: &str = include_str!("../../../chrome/panels.js");
const CHROME_TREE_JS: &str = include_str!("../../../chrome/tree.js");
const TOAST_HTML: &str = include_str!("../../../chrome/toast.html");
const TOAST_JS: &str = include_str!("../../../chrome/toast.js");
const NEWTAB_HTML: &str = include_str!("../../../chrome/newtab.html");
const NEWTAB_CSS: &str = include_str!("../../../chrome/newtab.css");
const NEWTAB_JS: &str = include_str!("../../../chrome/newtab.js");
/// Runs in a tab that is due to sleep. Returns "edited" (a form field, checkbox, file input or
/// editable area differs from what the page loaded with, same-origin frames included), "media"
/// (an audible audio or video element is playing), "ok", or "error". Cross-origin frames and
/// Web Audio contexts are not visible to it.
pub const SLEEP_CHECK_JS: &str = r#"(() => {
  try {
    const editedIn = (doc, depth) => {
      for (const e of doc.querySelectorAll('input,textarea,select')) {
        const tag = e.tagName;
        if (tag === 'SELECT') {
          for (const o of e.options) { if (o.selected !== o.defaultSelected) return true; }
        } else if (tag === 'TEXTAREA') {
          if (e.value !== e.defaultValue) return true;
        } else {
          const t = (e.type || 'text').toLowerCase();
          if (t === 'checkbox' || t === 'radio') { if (e.checked !== e.defaultChecked) return true; }
          else if (t === 'file') { if (e.files && e.files.length > 0) return true; }
          else if (!['hidden', 'button', 'submit', 'reset', 'image'].includes(t)) {
            if (e.value !== e.defaultValue) return true;
          }
        }
      }
      for (const e of doc.querySelectorAll('[contenteditable]')) {
        const v = (e.getAttribute('contenteditable') || '').toLowerCase();
        if ((v === '' || v === 'true' || v === 'plaintext-only') && (e.textContent || '').trim().length > 0) return true;
      }
      if (doc.designMode === 'on' && doc.body && (doc.body.textContent || '').trim().length > 0) return true;
      if (depth < 3) {
        for (const f of doc.querySelectorAll('iframe')) {
          try { const d = f.contentDocument; if (d && editedIn(d, depth + 1)) return true; } catch (_) {}
        }
      }
      return false;
    };
    const mediaIn = (doc, depth) => {
      for (const e of doc.querySelectorAll('audio,video')) {
        if (!e.paused && !e.ended && e.readyState > 0 && !e.muted && e.volume > 0) return true;
      }
      if (depth < 3) {
        for (const f of doc.querySelectorAll('iframe')) {
          try { const d = f.contentDocument; if (d && mediaIn(d, depth + 1)) return true; } catch (_) {}
        }
      }
      return false;
    };
    if (editedIn(document, 0)) return 'edited';
    if (mediaIn(document, 0)) return 'media';
    return 'ok';
  } catch (_) { return 'error'; }
})()"#;

const CHROME_CSP: &str = "default-src 'none'; script-src lethe://ui; style-src lethe://ui; font-src lethe://ui; img-src lethe://ui https: http: data:";
const NEWTAB_CSP: &str = "default-src 'none'; script-src lethe://newtab; style-src lethe://newtab; img-src lethe://newtab https: http: data:";

/// Events sent from platform WebViews to the app event loop.
#[derive(Debug, Clone)]
pub enum Ev {
    /// The split divider was dragged to `x` (window coordinates), or double-clicked (`None`).
    SplitDivider {
        window: WindowId,
        x: Option<f64>,
    },
    /// The mouse went down in a window of this app (window coordinates, from the bottom left).
    PointerDown {
        ns_window: usize,
        x: f64,
        y: f64,
    },
    /// A page wants the camera, microphone or location; answer with `Views::answer_permission`.
    PermissionRequest {
        tab: TabId,
        request_id: u64,
        requester: String,
        top: String,
        camera: bool,
        microphone: bool,
        location: bool,
    },
    /// The site was allowed, but macOS refuses Lethe itself (System Settings > Privacy).
    SystemPermissionBlocked {
        what: &'static str,
    },
    /// The answer to a manual update check; status 0 when the server could not be reached.
    LatestRelease {
        status: u16,
        body: String,
    },
    /// A page was about to load over plain HTTP and was stopped. `clicked` for a link.
    PlainHttp {
        tab: TabId,
        url: String,
        clicked: bool,
    },
    /// A login field got focus on a page whose origin may hold passwords.
    LoginFieldFocused {
        tab: TabId,
        origin: String,
    },
    /// The user submitted a login form; the app decides whether to offer saving it.
    LoginSubmitted {
        tab: TabId,
        origin: String,
        username: String,
        password: lethe_core::passwords::Secret,
    },
    /// A link to another site was clicked in a pinned tab; the tab stays where it is.
    PinnedLink {
        tab: TabId,
        url: String,
    },
    /// Answer to `autofill::authenticate`.
    Authenticated {
        token: u64,
        ok: bool,
    },
    ChromeRequest {
        window: WindowId,
        result: Result<Request, IpcError>,
    },
    Menu(MenuAction),
    /// Result of the network checks started for the error page in `tab`.
    Diagnosis {
        tab: TabId,
        report: diagnose::Diagnosis,
    },
    SidebarFinished(WindowId),
    /// The page-top toolbar chrome view (FR-NAV-09) finished loading.
    ToolbarFinished(WindowId),
    PageLoad {
        tab: TabId,
        started: bool,
        url: String,
    },
    TitleChanged {
        tab: TabId,
        title: String,
    },
    FaviconChanged {
        tab: TabId,
        favicon: Option<String>,
    },
    AudioState {
        tab: TabId,
        playing: bool,
    },
    /// Answer to `Views::check_sleep` (FR-TAB-13).
    SleepCheck {
        tab: TabId,
        verdict: SleepVerdict,
    },
    NavigationFailed {
        tab: TabId,
        kind: ErrorKind,
        url: String,
        /// The code WebKit reported, such as `NSURLErrorDomain −1003`.
        code: Option<String>,
        /// Why the certificate failed, for certificate errors that came with the server's chain.
        cert: Option<cert_error::CertReport>,
    },
    ErrorAction {
        tab: TabId,
        action: ErrorAction,
    },
    FindStepDone {
        tab: TabId,
        query: String,
        case_sensitive: bool,
        found: bool,
    },
    FindMatch {
        tab: TabId,
        query: String,
        active_match: usize,
        total_matches: usize,
    },
    Download(DownloadEvent),
    WebProcessTerminated {
        tab: TabId,
    },
    CookieCount {
        tab: TabId,
        count: usize,
    },
    WebsiteDataCleared,
    DataOverview {
        window: WindowId,
        cache_bytes: u64,
        site_bytes: u64,
        sites: Vec<ipc::SiteDataView>,
    },
    PageHtmlCaptured {
        tab: TabId,
        title: String,
        html: String,
    },
    PageSourceCaptured {
        tab: TabId,
        url: String,
        source: String,
    },
    PipResult {
        tab: TabId,
        ok: bool,
    },
    HoverUrlChanged {
        tab: TabId,
        url: Option<String>,
    },
    NewWindowRequested {
        source_tab: TabId,
        url: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("webview: {0}")]
    Wry(#[from] wry::Error),
    #[error("ipc encode: {0}")]
    IpcEncode(#[from] IpcError),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("menu: {0}")]
    Menu(#[from] muda::Error),
    #[error("not on main thread")]
    NotMainThread,
}

pub struct DetachedTab {
    view: WebView,
    delegate: Retained<navigation::LetheNavigationDelegate>,
    permissions: Option<permissions::TabDelegates>,
}

pub struct Views {
    sidebar: WebView,
    /// Second chrome region above the content card; exists once the address bar was put on top.
    toolbar: Option<WebView>,
    address_top: bool,
    window_id: WindowId,
    tabs: HashMap<TabId, WebView>,
    delegates: HashMap<TabId, Retained<navigation::LetheNavigationDelegate>>,
    permission_delegates: HashMap<TabId, permissions::TabDelegates>,
    allowed_insecure_hosts: Rc<RefCell<HashSet<String>>>,
    link_out_tabs: Rc<RefCell<HashSet<TabId>>>,
    blocker: blocker::BlockerHandle,
    active: Option<TabId>,
    secondary: Option<TabId>,
    split_active: bool,
    split_ratio_pct: u16,
    sidebar_collapsed: bool,
    overlay_open: bool,
    page_overlay: bool,
    /// The update banner is showing (it takes room above the page when the sidebar is hidden).
    update_strip: bool,
    focused_pane: std::cell::Cell<Option<TabId>>,
    /// Draggable handle between the split panes; created the first time a split is shown.
    divider: std::cell::OnceCell<Retained<split::Divider>>,
    toasts: std::cell::RefCell<toast::Toasts>,
    #[cfg(target_os = "macos")]
    hover_address: std::cell::OnceCell<Option<hover::HoverAddress>>,
    t0: Instant,
    tx: EventLoopProxy<Ev>,
}

/// Bench-only stderr marker; same format as app `mark`.
fn bench_mark(t0: Instant, ev: &str) {
    if std::env::var_os("LETHE_BENCH").is_some_and(|v| v == "1") {
        eprintln!(
            "LETHE_BENCH event={ev} ms={:.1}",
            t0.elapsed().as_secs_f64() * 1e3
        );
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

/// Height of the strip under the toolbar that carries the update banner when the sidebar is hidden.
const BANNER_H: f64 = 40.0;

/// Height of the interface above the page while the sidebar is hidden.
fn collapsed_bar_h(strip: bool) -> f64 {
    CARD_INSET + TOPBAR_H + if strip { BANNER_H } else { 0.0 }
}

fn chrome_rect(window: &Window, collapsed: bool, overlay: bool, strip: bool) -> Rect {
    let s = window.inner_size().to_logical::<f64>(window.scale_factor());
    if overlay {
        rect(0.0, 0.0, s.width, s.height)
    } else if collapsed {
        rect(0.0, 0.0, s.width, collapsed_bar_h(strip))
    } else {
        rect(0.0, 0.0, sidebar_width(), s.height)
    }
}

fn toolbar_rect(window: &Window) -> Rect {
    let s = window.inner_size().to_logical::<f64>(window.scale_factor());
    rect(
        sidebar_width() + CARD_INSET,
        CARD_INSET,
        (s.width - sidebar_width() - CARD_INSET * 2.0).max(0.0),
        TOPBAR_H,
    )
}

/// `top` means the page-top toolbar is showing (never together with a collapsed sidebar).
fn content_rect_for(window: &Window, collapsed: bool, top: bool, strip: bool) -> Rect {
    let s = window.inner_size().to_logical::<f64>(window.scale_factor());
    if collapsed {
        let x = CARD_INSET;
        let y = collapsed_bar_h(strip);
        let w = (s.width - CARD_INSET * 2.0).max(0.0);
        let h = (s.height - y - CARD_INSET).max(0.0);
        rect(x, y, w, h)
    } else {
        let x = sidebar_width() + CARD_INSET;
        let y = if top {
            CARD_INSET + TOPBAR_H
        } else {
            CARD_INSET
        };
        let w = (s.width - sidebar_width() - CARD_INSET * 2.0).max(0.0);
        let h = (s.height - y - CARD_INSET).max(0.0);
        rect(x, y, w, h)
    }
}

fn content_rects_for_split(
    window: &Window,
    collapsed: bool,
    top: bool,
    split_active: bool,
    ratio_pct: u16,
    strip: bool,
) -> (Rect, Option<Rect>) {
    let base = content_rect_for(window, collapsed, top, strip);
    if !split_active {
        return (base, None);
    }
    let s = window.inner_size().to_logical::<f64>(window.scale_factor());
    let origin_x = if collapsed {
        CARD_INSET
    } else {
        sidebar_width() + CARD_INSET
    };
    let origin_y = if collapsed {
        collapsed_bar_h(strip)
    } else if top {
        CARD_INSET + TOPBAR_H
    } else {
        CARD_INSET
    };
    let total_w = (s.width - origin_x - CARD_INSET).max(0.0);
    let total_h = (s.height - origin_y - CARD_INSET).max(0.0);
    let gap = CARD_INSET;
    if total_w < split::MIN_PANE_W * 2.0 + gap {
        return (base, None);
    }
    let w1 = split::left_width(total_w - gap, ratio_pct);
    let w2 = (total_w - gap - w1).max(0.0);
    (
        rect(origin_x, origin_y, w1, total_h),
        Some(rect(origin_x + w1 + gap, origin_y, w2, total_h)),
    )
}

fn is_chrome_origin(uri: &Uri) -> bool {
    uri.scheme_str() == Some("lethe") && uri.host() == Some("ui")
}

fn is_newtab_origin(uri: &Uri) -> bool {
    uri.scheme_str() == Some("lethe") && uri.host() == Some("newtab")
}

fn is_allowed_content_url(url: &str) -> bool {
    url == "about:blank"
        || url.starts_with("lethe://newtab/")
        || url.starts_with("https://")
        || url.starts_with("http://")
        || local_page_path(url).is_some_and(|path| {
            LOCAL_FOLDERS
                .lock()
                .is_ok_and(|folders| folders.iter().any(|f| path.starts_with(f)))
        })
}

/// Folders of the local pages the app was asked to show, such as an HTML file opened from Finder.
/// Pages cannot add to this: only an address the app itself loads does (`allow_local_page`).
static LOCAL_FOLDERS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// The file behind a `file:` address, for the only kind of local file Lethe shows: a web page.
fn local_page_path(url: &str) -> Option<std::path::PathBuf> {
    let url = url::Url::parse(url).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    let path = url.to_file_path().ok()?;
    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
    let page = matches!(kind.as_str(), "html" | "htm" | "xhtml");
    let climbs = path
        .components()
        .any(|part| part == std::path::Component::ParentDir);
    (page && !climbs).then_some(path)
}

pub fn is_local_page(url: &str) -> bool {
    local_page_path(url).is_some()
}

fn allow_local_page(url: &str) -> Option<std::path::PathBuf> {
    let folder = local_page_path(url)?.parent()?.to_path_buf();
    let mut folders = LOCAL_FOLDERS.lock().ok()?;
    if !folders.contains(&folder) {
        folders.push(folder.clone());
    }
    Some(folder)
}

fn favicon_asset(path: &str) -> (u16, &'static str, &'static [u8]) {
    let svg: &[u8] = match path {
        "/lethe-favicon-16.svg" => include_bytes!("../../../assets/brand/lethe-favicon-16.svg"),
        "/lethe-favicon.svg" => include_bytes!("../../../assets/brand/lethe-favicon.svg"),
        _ => return (404, "text/plain; charset=utf-8", b"not found"),
    };
    (200, "image/svg+xml", svg)
}

/// The search address of the chosen engine, for the New Tab page (FR-ADV-04).
static NEWTAB_SEARCH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn set_newtab_search(template: &str) {
    if let Ok(mut current) = NEWTAB_SEARCH.lock() {
        template.clone_into(&mut current);
    }
}

fn newtab_engine_script() -> Vec<u8> {
    let template = NEWTAB_SEARCH.lock().map(|t| t.clone()).unwrap_or_default();
    let template = if template.is_empty() {
        lethe_core::DEFAULT_SEARCH_TEMPLATE
    } else {
        &template
    };
    // A JSON string is a valid script literal, whatever the template contains.
    let literal = serde_json::to_string(template).unwrap_or_else(|_| "\"\"".into());
    format!("window.LETHE_SEARCH = {literal};\n").into_bytes()
}

fn newtab_asset(path: &str) -> (u16, &'static str, &'static [u8]) {
    match path {
        "/index.html" | "/" => (200, "text/html; charset=utf-8", NEWTAB_HTML.as_bytes()),
        "/tokens.css" => (200, "text/css; charset=utf-8", CHROME_TOKENS_CSS.as_bytes()),
        "/newtab.css" => (200, "text/css; charset=utf-8", NEWTAB_CSS.as_bytes()),
        "/newtab.js" => (200, "text/javascript; charset=utf-8", NEWTAB_JS.as_bytes()),
        _ => favicon_asset(path),
    }
}

fn chrome_asset(path: &str) -> (u16, &'static str, &'static [u8]) {
    match path {
        "/index.html" => (200, "text/html; charset=utf-8", CHROME_HTML.as_bytes()),
        "/toast.html" => (200, "text/html; charset=utf-8", TOAST_HTML.as_bytes()),
        "/toast.js" => (200, "text/javascript; charset=utf-8", TOAST_JS.as_bytes()),
        "/tokens.css" => (200, "text/css; charset=utf-8", CHROME_TOKENS_CSS.as_bytes()),
        "/style.css" => (200, "text/css; charset=utf-8", CHROME_CSS.as_bytes()),
        "/app.js" => (200, "text/javascript; charset=utf-8", CHROME_JS.as_bytes()),
        "/tree.js" => (
            200,
            "text/javascript; charset=utf-8",
            CHROME_TREE_JS.as_bytes(),
        ),
        "/panels.js" => (
            200,
            "text/javascript; charset=utf-8",
            CHROME_PANELS_JS.as_bytes(),
        ),
        "/lethe-app-icon.svg" => (
            200,
            "image/svg+xml",
            include_bytes!("../../../assets/brand/lethe-app-icon.svg"),
        ),
        "/lethe-icon-transparent.svg" => (
            200,
            "image/svg+xml",
            include_bytes!("../../../assets/brand/lethe-icon-transparent.svg"),
        ),
        "/LetheHand-Regular.woff2" => (
            200,
            "font/woff2",
            include_bytes!("../../../assets/brand/LetheHand-Regular.woff2"),
        ),
        "/lethe-wordmark.svg" => (
            200,
            "image/svg+xml",
            include_bytes!("../../../assets/brand/lethe-wordmark.svg"),
        ),
        _ => favicon_asset(path),
    }
}

/// Which part of the interface a view shows; all are served from `lethe://ui`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChromeView {
    Sidebar,
    Toolbar,
    Toasts,
}

fn sidebar_builder(
    window_id: WindowId,
    t0: Instant,
    tx: EventLoopProxy<Ev>,
    kind: ChromeView,
) -> WebViewBuilder<'static> {
    let ipc_tx = tx.clone();
    let load_tx = tx;
    let builder = WebViewBuilder::new();
    // A custom property on the root, so the full-screen rule in `tokens.css` still wins.
    let builder = if appearance::is_tahoe() {
        builder.with_initialization_script(format!(
            "document.documentElement.style.setProperty('--card-radius', '{TAHOE_CARD_RADIUS}px')"
        ))
    } else {
        builder
    };
    builder
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_custom_protocol("lethe".into(), move |_id, req| {
            tracing::info!(uri = %req.uri(), "lethe protocol request");
            bench_mark(t0, "sidebar_protocol_entry");
            let (status, mime, body) = if is_chrome_origin(req.uri()) {
                chrome_asset(req.uri().path())
            } else {
                (404, "text/plain; charset=utf-8", b"not found".as_slice())
            };
            let resp = Response::builder()
                .status(status)
                .header(CONTENT_TYPE, mime)
                .header("Content-Security-Policy", CHROME_CSP)
                .body(Cow::Borrowed(body))
                .unwrap_or_default();
            bench_mark(t0, "sidebar_protocol_response_built");
            resp
        })
        .with_navigation_handler(|url| url.starts_with("lethe://ui/"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if !is_chrome_origin(req.uri()) {
                tracing::warn!(uri = %req.uri(), "rejected ipc from non-chrome origin");
                return;
            }
            bench_mark(t0, "sidebar_ipc_received");
            let parsed = ipc::parse_request(req.body());
            let _ = ipc_tx.send_event(Ev::ChromeRequest {
                window: window_id,
                result: parsed,
            });
        })
        .with_on_page_load_handler(move |ev, url| {
            let ms = t0.elapsed().as_millis() as u64;
            match ev {
                PageLoadEvent::Started => {
                    bench_mark(t0, "sidebar_load_start");
                    tracing::info!(pane = "sidebar", ms, %url, "page load Started");
                }
                PageLoadEvent::Finished => {
                    tracing::info!(pane = "sidebar", ms, %url, "page load Finished");
                    // The notice view asks for its notices itself (`toast_layout`).
                    let done = match kind {
                        ChromeView::Sidebar => Some(Ev::SidebarFinished(window_id)),
                        ChromeView::Toolbar => Some(Ev::ToolbarFinished(window_id)),
                        ChromeView::Toasts => None,
                    };
                    if let Some(done) = done {
                        let _ = load_tx.send_event(done);
                    }
                }
            }
        })
}

fn content_builder(
    tab: TabId,
    incognito: bool,
    t0: Instant,
    tx: EventLoopProxy<Ev>,
) -> WebViewBuilder<'static> {
    let title_tx = tx.clone();
    let new_win_tx = tx.clone();
    download::with_downloads(
        profile::with_profile_store(WebViewBuilder::new(), incognito)
            .with_incognito(incognito)
            .with_user_agent(user_agent::safari())
            .with_background_color((14, 14, 16, 255))
            .with_back_forward_navigation_gestures(true)
            .with_devtools(developer::developer_mode())
            .with_custom_protocol("lethe".into(), move |_id, req| {
                let (status, mime, body) = if !is_newtab_origin(req.uri()) {
                    (
                        404,
                        "text/plain; charset=utf-8",
                        Cow::Borrowed(b"not found".as_slice()),
                    )
                } else if req.uri().path() == "/engine.js" {
                    (
                        200,
                        "text/javascript; charset=utf-8",
                        Cow::Owned(newtab_engine_script()),
                    )
                } else {
                    let (status, mime, body) = newtab_asset(req.uri().path());
                    (status, mime, Cow::Borrowed(body))
                };
                Response::builder()
                    .status(status)
                    .header(CONTENT_TYPE, mime)
                    .header("Content-Security-Policy", NEWTAB_CSP)
                    .body(body)
                    .unwrap_or_default()
            })
            .with_navigation_handler(|url| is_allowed_content_url(&url))
            .with_new_window_req_handler(move |url, _features| {
                // A page may not open a local file in a new tab.
                if is_allowed_content_url(&url) && !url.starts_with("file:") {
                    let _ = new_win_tx.send_event(Ev::NewWindowRequested {
                        source_tab: tab,
                        url,
                    });
                }
                NewWindowResponse::Deny
            })
            .with_document_title_changed_handler(move |title| {
                let _ = title_tx.send_event(Ev::TitleChanged { tab, title });
            })
            .with_on_page_load_handler(move |ev, url| {
                let ms = t0.elapsed().as_millis() as u64;
                let started = matches!(ev, PageLoadEvent::Started);
                tracing::info!(tab = tab.0, ms, started, %url, "content page load");
                let _ = tx.send_event(Ev::PageLoad { tab, started, url });
            }),
    )
}

impl Views {
    pub fn new(window: &Window, t0: Instant, tx: EventLoopProxy<Ev>) -> Result<Self, Error> {
        appearance::apply_window_appearance(window)?;
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        let sidebar = sidebar_builder(window.id(), t0, tx.clone(), ChromeView::Sidebar)
            .with_bounds(rect(0.0, 0.0, sidebar_width(), s.height))
            .with_url("lethe://ui/index.html")
            .build_as_child(window)?;
        bench_mark(t0, "sidebar_webview_built");
        let blocker = blocker::BlockerHandle::default();
        blocker.ensure_compiled();
        split::watch_mouse_down(tx.clone());
        Ok(Self {
            sidebar,
            toolbar: None,
            toasts: std::cell::RefCell::default(),
            address_top: false,
            window_id: window.id(),
            tabs: HashMap::new(),
            delegates: HashMap::new(),
            permission_delegates: HashMap::new(),
            allowed_insecure_hosts: Rc::new(RefCell::new(HashSet::new())),
            link_out_tabs: Rc::default(),
            blocker,
            active: None,
            secondary: None,
            split_active: false,
            split_ratio_pct: 50,
            sidebar_collapsed: false,
            overlay_open: false,
            page_overlay: false,
            update_strip: false,
            focused_pane: std::cell::Cell::new(None),
            divider: std::cell::OnceCell::new(),
            #[cfg(target_os = "macos")]
            hover_address: std::cell::OnceCell::new(),
            t0,
            tx,
        })
    }

    pub fn set_chrome_layout(
        &mut self,
        window: &Window,
        collapsed: bool,
        overlay: bool,
    ) -> Result<(), Error> {
        self.hide_hover_url();
        let top_before = self.top_active();
        let collapsed_changed = self.sidebar_collapsed != collapsed;
        self.sidebar_collapsed = collapsed;
        self.overlay_open = overlay;
        self.sidebar
            .set_bounds(chrome_rect(window, collapsed, overlay, self.update_strip))?;
        self.layout_toolbar(window)?;
        if overlay {
            navigation::bring_webview_to_front(&self.sidebar, window)?;
            // History, Tab overview and the like fill only the page area: the toolbar stays usable.
            if self.page_overlay
                && self.top_active()
                && let Some(tb) = &self.toolbar
            {
                navigation::bring_webview_to_front(tb, window)?;
            }
        }
        if collapsed_changed || top_before != self.top_active() {
            self.apply_content_bounds(window)?;
            self.restyle_content_cards()?;
        } else {
            self.layout_divider(window)?;
        }
        self.raise_toasts(window)?;
        Ok(())
    }

    /// Whether the open chrome overlay leaves the toolbar row showing; set before the layout.
    pub fn set_page_overlay(&mut self, on: bool) {
        self.page_overlay = on;
        self.hide_hover_url();
    }

    /// Show the address of the link under the pointer on `tab`'s page, or take it away (U-08).
    #[cfg(target_os = "macos")]
    pub fn show_hover_url(&self, window: &Window, tab: TabId, url: Option<&str>) {
        use objc2::{msg_send, runtime::AnyObject};
        use tao::platform::macos::WindowExtMacOS;
        use wry::WebViewExtMacOS;
        let covered = self.overlay_open || self.page_overlay;
        let on_screen = self.active == Some(tab) || self.secondary == Some(tab);
        let (Some(url), Some(view), false, true) = (url, self.tabs.get(&tab), covered, on_screen)
        else {
            self.hide_hover_url();
            return;
        };
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let Some(label) = self
            .hover_address
            .get_or_init(|| hover::HoverAddress::new(mtm))
        else {
            return;
        };
        let page = view.webview();
        // SAFETY: tao's window and content view are live; `frame` and
        // `mouseLocationOutsideOfEventStream` are plain getters on the main thread.
        unsafe {
            let Some(content) = window.ns_view().cast::<objc2_app_kit::NSView>().as_ref() else {
                return;
            };
            let Some(ns_window) = window.ns_window().cast::<AnyObject>().as_ref() else {
                return;
            };
            let pane: objc2_foundation::NSRect = msg_send![&*page, frame];
            let pointer: objc2_foundation::NSPoint =
                msg_send![ns_window, mouseLocationOutsideOfEventStream];
            label.show(content, pane, url, pointer);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn show_hover_url(&self, _window: &Window, _tab: TabId, _url: Option<&str>) {}

    /// `[x, y from the bottom, width, height]` of the link address while it shows; for harnesses.
    #[cfg(all(debug_assertions, target_os = "macos"))]
    pub fn hover_url_frame(&self) -> Option<[f64; 4]> {
        let at = self.hover_address.get()?.as_ref()?.shown_at()?;
        Some([at.origin.x, at.origin.y, at.size.width, at.size.height])
    }

    fn hide_hover_url(&self) {
        #[cfg(target_os = "macos")]
        if let Some(Some(label)) = self.hover_address.get() {
            label.hide();
        }
    }

    /// Make room for the update banner. It only moves the page while the sidebar is hidden.
    pub fn set_update_strip(&mut self, window: &Window, on: bool) -> Result<(), Error> {
        if self.update_strip == on {
            return Ok(());
        }
        self.update_strip = on;
        if self.sidebar_collapsed {
            self.resize(window)?;
        }
        Ok(())
    }

    /// Outline the focused pane of a split view; `None` when there is no split.
    pub fn mark_focused_pane(&self, tab: Option<TabId>) {
        if self.focused_pane.replace(tab) != tab
            && let Err(e) = self.restyle_content_cards()
        {
            tracing::warn!(%e, "restyle after pane focus failed");
        }
    }

    /// The page-top toolbar replaces the sidebar address bar only while the sidebar is expanded.
    fn top_active(&self) -> bool {
        self.address_top && !self.sidebar_collapsed
    }

    /// Put the address bar on top of the page (FR-NAV-09, FR-SET-14) or back in the sidebar.
    pub fn set_address_top(&mut self, window: &Window, top: bool) -> Result<(), Error> {
        let top_before = self.top_active();
        self.address_top = top;
        self.layout_toolbar(window)?;
        if top_before != self.top_active() {
            self.apply_content_bounds(window)?;
            self.restyle_content_cards()?;
        }
        Ok(())
    }

    /// Create the toolbar chrome view on first use, then show, hide and size it.
    fn layout_toolbar(&mut self, window: &Window) -> Result<(), Error> {
        let show = self.top_active();
        if show && self.toolbar.is_none() {
            let tb = sidebar_builder(
                self.window_id,
                self.t0,
                self.tx.clone(),
                ChromeView::Toolbar,
            )
            .with_bounds(toolbar_rect(window))
            .with_url("lethe://ui/index.html?region=toolbar")
            .build_as_child(window)?;
            appearance::apply_card_style(&tb, appearance::TOP_CORNERS)?;
            appearance::follow_window(&tb, false)?;
            self.toolbar = Some(tb);
            navigation::bring_webview_to_front(&self.sidebar, window)?;
        }
        if let Some(tb) = &self.toolbar {
            tb.set_visible(show)?;
            if show {
                tb.set_bounds(toolbar_rect(window))?;
            }
        }
        Ok(())
    }

    fn card_corners(&self) -> u64 {
        // The bar sits on the card both beside the sidebar and when the sidebar is hidden.
        if self.top_active() || self.sidebar_collapsed {
            appearance::BOTTOM_CORNERS
        } else {
            appearance::ALL_CORNERS
        }
    }

    fn restyle_content_cards(&self) -> Result<(), Error> {
        if let Some(bar) = &self.toolbar {
            appearance::apply_card_style(bar, appearance::TOP_CORNERS)?;
        }
        let corners = self.card_corners();
        let focused = self.focused_pane.get();
        for (id, view) in &self.tabs {
            appearance::apply_card_style(view, corners)?;
            if focused == Some(*id) {
                appearance::apply_focus_outline(view)?;
            }
        }
        Ok(())
    }

    /// Give keyboard focus to the view that holds the address bar.
    pub fn focus_address_view(&self) -> Result<(), Error> {
        match (&self.toolbar, self.top_active()) {
            (Some(tb), true) => tb.focus()?,
            _ => self.sidebar.focus()?,
        }
        Ok(())
    }

    fn apply_content_bounds(&self, window: &Window) -> Result<(), Error> {
        let (r1, r2) = content_rects_for_split(
            window,
            self.sidebar_collapsed,
            self.top_active(),
            self.split_active && self.secondary.is_some(),
            self.split_ratio_pct,
            self.update_strip,
        );
        if let Some(view) = self.active.and_then(|id| self.tabs.get(&id)) {
            view.set_bounds(r1)?;
        }
        if let Some(sec_id) = self.secondary
            && let Some(view2) = self.tabs.get(&sec_id)
        {
            match r2 {
                Some(bounds2) => {
                    view2.set_bounds(bounds2)?;
                    view2.set_visible(true)?;
                }
                // Too narrow for two panes: only the first one is shown.
                None if self.active != Some(sec_id) => view2.set_visible(false)?,
                None => {}
            }
        }
        self.layout_divider(window)
    }

    /// Whether the page area is wide enough for two panes.
    pub fn split_fits(&self, window: &Window) -> bool {
        let (_, second) = content_rects_for_split(
            window,
            self.sidebar_collapsed,
            self.top_active(),
            true,
            self.split_ratio_pct,
            self.update_strip,
        );
        second.is_some()
    }

    /// The two pane rectangles, when two panes are on screen.
    fn pane_rects(&self, window: &Window) -> Option<(Rect, Rect)> {
        if !(self.split_active && self.secondary.is_some()) {
            return None;
        }
        let (r1, r2) = content_rects_for_split(
            window,
            self.sidebar_collapsed,
            self.top_active(),
            true,
            self.split_ratio_pct,
            self.update_strip,
        );
        r2.map(|r2| (r1, r2))
    }

    /// Put the divider in the gap between the panes; hidden without a split or under an overlay.
    #[cfg(target_os = "macos")]
    fn layout_divider(&self, window: &Window) -> Result<(), Error> {
        let rects = self
            .pane_rects(window)
            .filter(|_| !self.overlay_open && !self.page_overlay);
        let Some((r1, _)) = rects else {
            if let Some(divider) = self.divider.get() {
                divider.setHidden(true);
            }
            return Ok(());
        };
        let mtm = objc2::MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let divider = self.divider.get_or_init(|| {
            use tao::platform::macos::WindowExtMacOS;
            let divider = split::Divider::new(mtm, self.window_id, self.tx.clone());
            // SAFETY: tao's content view is a live `NSView`; it retains the new subview.
            unsafe {
                if let Some(content) = window.ns_view().cast::<objc2_app_kit::NSView>().as_ref() {
                    content.addSubview(&divider);
                }
            }
            divider
        });
        let scale = window.scale_factor();
        let (at, size) = (
            r1.position.to_logical::<f64>(scale),
            r1.size.to_logical::<f64>(scale),
        );
        let height = window.inner_size().to_logical::<f64>(scale).height;
        divider.setFrame(objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(at.x + size.width, height - at.y - size.height),
            objc2_foundation::NSSize::new(CARD_INSET, size.height),
        ));
        divider.setHidden(false);
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    fn layout_divider(&self, _window: &Window) -> Result<(), Error> {
        Ok(())
    }

    /// The ratio for the divider dragged to `x` (window coordinates).
    pub fn divider_ratio(&self, window: &Window, x: f64) -> Option<u16> {
        let (r1, r2) = self.pane_rects(window)?;
        let scale = window.scale_factor();
        let left = r1.position.to_logical::<f64>(scale).x;
        let room = r1.size.to_logical::<f64>(scale).width + r2.size.to_logical::<f64>(scale).width;
        Some(split::ratio_for(room, x - left - CARD_INSET / 2.0))
    }

    /// The split pane at a point of this window (window coordinates, from the bottom left).
    /// `None` outside the panes, without a split, or while the interface covers the page.
    pub fn pane_at(&self, window: &Window, x: f64, y_from_bottom: f64) -> Option<TabId> {
        if self.overlay_open || self.page_overlay {
            return None;
        }
        let (r1, r2) = self.pane_rects(window)?;
        let scale = window.scale_factor();
        let y = window.inner_size().to_logical::<f64>(scale).height - y_from_bottom;
        let holds = |r: &Rect| {
            let (at, size) = (
                r.position.to_logical::<f64>(scale),
                r.size.to_logical::<f64>(scale),
            );
            x >= at.x && x < at.x + size.width && y >= at.y && y < at.y + size.height
        };
        if holds(&r1) {
            self.active
        } else if holds(&r2) {
            self.secondary
        } else {
            None
        }
    }

    pub fn open_tab(&mut self, window: &Window, tab: TabId, url: &str) -> Result<(), Error> {
        self.open_tab_with_options(window, tab, url, false, true, None)
    }

    pub fn open_tab_with_options(
        &mut self,
        window: &Window,
        tab: TabId,
        url: &str,
        incognito: bool,
        block_trackers: bool,
        restored_state: Option<&[u8]>,
    ) -> Result<(), Error> {
        if let Some(prev) = self.active.and_then(|id| self.tabs.get(&id))
            && !self.split_active
        {
            prev.set_visible(false)?;
        }
        let (r1, _) = content_rects_for_split(
            window,
            self.sidebar_collapsed,
            self.top_active(),
            self.split_active && self.secondary.is_some(),
            self.split_ratio_pct,
            self.update_strip,
        );
        let mut builder = content_builder(tab, incognito, self.t0, self.tx.clone()).with_bounds(r1);
        // Allowed before the view exists, so a restored local page may load too.
        let local = allow_local_page(url);
        if restored_state.is_none() && local.is_none() {
            builder = builder.with_url(url);
        }
        let view = builder.build_as_child(window)?;
        if let Some(folder) = local.filter(|_| restored_state.is_none()) {
            navigation::load_local_page(&view, url, &folder);
        }
        appearance::apply_card_style(&view, self.card_corners())?;
        appearance::follow_window(&view, true)?;
        navigation::bring_webview_to_front(&self.sidebar, window)?;
        self.raise_toasts(window)?;
        let delegate = navigation::attach_delegate(
            &view,
            tab,
            self.tx.clone(),
            self.allowed_insecure_hosts.clone(),
            self.link_out_tabs.clone(),
        )?;
        let _ = self.blocker.sync_webview(&view.webview(), block_trackers);
        // Without this view's delegate wry would grant camera and microphone to any page, so a
        // failure here must not leave the tab open.
        let page_permissions = permissions::attach(&view, tab, self.tx.clone())?;
        self.permission_delegates.insert(tab, page_permissions);
        if let Err(e) = youtube_ads::attach(&view) {
            tracing::warn!(%e, "youtube ad script failed");
        }
        if let Err(e) = autofill::attach(&view, tab, self.tx.clone()) {
            tracing::warn!(%e, "password watcher not attached");
        }
        if let Some(bytes) = restored_state {
            let _ = web_ops::restore_interaction_state(&view, bytes);
        }
        self.delegates.insert(tab, delegate);
        self.tabs.insert(tab, view);
        self.active = Some(tab);
        self.apply_content_bounds(window)?;
        bench_mark(self.t0, "content_webview_built");
        Ok(())
    }

    pub fn has_tab_view(&self, tab: TabId) -> bool {
        self.tabs.contains_key(&tab)
    }

    /// The server certificate of the page in `tab` (FR-SEC-01). `None` for pages that were not
    /// loaded over TLS, error pages and sleeping tabs.
    #[cfg(target_os = "macos")]
    pub fn page_certificate(&self, tab: TabId) -> Option<PageCertificate> {
        use wry::WebViewExtMacOS;
        let webview = self.tabs.get(&tab)?.webview();
        // SAFETY: `-[WKWebView serverTrust]` returns the trust of the loaded page or NULL; the web
        // view keeps it alive while this borrow is used.
        let trust: *const objc2_security::SecTrust =
            unsafe { objc2::msg_send![&*webview, serverTrust] };
        // SAFETY: checked for NULL by `as_ref`.
        cert_trust::leaf_certificate(unsafe { trust.as_ref() }?)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn page_certificate(&self, _tab: TabId) -> Option<PageCertificate> {
        None
    }

    /// Stop a running download and keep what was received (FR-DL-02).
    pub fn pause_download(&self, id: u64) -> bool {
        download_native::pause(id)
    }

    /// Stop a download for good and delete its partial file.
    pub fn cancel_download(&self, id: Option<u64>, path: Option<std::path::PathBuf>) {
        download_native::cancel(id, path);
    }

    /// Continue (or restart, without `resume`) a download in a view of this window, so it uses
    /// the window's cookies. False when the window has no page view to run it in.
    pub fn resume_download(
        &self,
        id: u64,
        url: &str,
        path: Option<std::path::PathBuf>,
        resume: Option<&[u8]>,
    ) -> bool {
        use wry::WebViewExtMacOS;
        let view = self
            .active
            .and_then(|tab| self.tabs.get(&tab))
            .or_else(|| self.tabs.values().next());
        view.is_some_and(|view| {
            download_native::resume(&view.webview(), id, url, path, resume, self.tx.clone())
        })
    }

    /// Memory and CPU time of the process showing `tab` (FR-TAB-15); `None` for a sleeping tab.
    pub fn tab_process_sample(&self, tab: TabId) -> Option<process_stats::ProcessSample> {
        self.tabs
            .get(&tab)
            .and_then(process_stats::web_content_sample)
    }

    /// Run the network checks off the main thread; the answer arrives as `Ev::Diagnosis`.
    pub fn start_diagnosis(&self, tab: TabId, host: String) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let report = diagnose::run(&host);
            let _ = tx.send_event(Ev::Diagnosis { tab, report });
        });
    }

    /// Fill the login form of `tab` (FR-SEC-07); the page must still be on `origin`.
    pub fn fill_login(
        &self,
        tab: TabId,
        origin: &str,
        username: &str,
        password: &lethe_core::passwords::Secret,
    ) -> Result<(), Error> {
        match self.tabs.get(&tab) {
            Some(view) => autofill::fill(view, origin, username, password),
            None => Ok(()),
        }
    }

    /// Turn spell checking on or off for the page in `tab`. Only the mark Lethe added is removed,
    /// so a page's own `spellcheck` attribute is left alone.
    pub fn set_page_spellcheck(&self, tab: TabId, on: bool) -> Result<(), Error> {
        let script = if on {
            "(()=>{const r=document.documentElement;if(r&&r.dataset.letheSpell){r.removeAttribute('spellcheck');delete r.dataset.letheSpell;}})()"
        } else {
            "(()=>{const r=document.documentElement;if(r&&!r.hasAttribute('spellcheck')){r.setAttribute('spellcheck','false');r.dataset.letheSpell='1';}})()"
        };
        if let Some(view) = self.tabs.get(&tab) {
            view.evaluate_script(script)?;
        }
        Ok(())
    }

    /// Tabs whose links to other sites open in a new tab (pinned tabs, FR-SET-05).
    pub fn set_link_out_tabs(&self, tabs: impl IntoIterator<Item = TabId>) {
        let mut set = self.link_out_tabs.borrow_mut();
        set.clear();
        set.extend(tabs);
    }

    /// The tab currently on screen.
    pub fn active_view(&self) -> Option<TabId> {
        self.active
    }

    pub fn activate_tab(&mut self, window: &Window, tab: TabId) -> Result<(), Error> {
        self.hide_hover_url();
        if self.active == Some(tab) {
            return Ok(());
        }
        if let Some(prev) = self.active.and_then(|id| self.tabs.get(&id))
            && self.secondary != self.active
        {
            prev.set_visible(false)?;
        }
        if let Some(next) = self.tabs.get(&tab) {
            self.active = Some(tab);
            self.apply_content_bounds(window)?;
            next.set_visible(true)?;
        }
        Ok(())
    }

    pub fn set_split_state(
        &mut self,
        window: &Window,
        active: bool,
        secondary: Option<TabId>,
        ratio_pct: u16,
    ) -> Result<(), Error> {
        self.hide_hover_url();
        if let Some(old_sec) = self.secondary
            && (!active || secondary != Some(old_sec))
            && self.active != Some(old_sec)
            && let Some(v) = self.tabs.get(&old_sec)
        {
            let _ = v.set_visible(false);
        }
        self.split_active = active && secondary.is_some();
        self.secondary = if self.split_active { secondary } else { None };
        self.split_ratio_pct = ratio_pct.clamp(1, 99);
        self.apply_content_bounds(window)
    }

    pub fn discard_tab(&mut self, tab: TabId) -> Result<(), Error> {
        if self.active == Some(tab) || self.secondary == Some(tab) {
            return Ok(());
        }
        permissions::forget_tab(tab);
        self.permission_delegates.remove(&tab);
        self.delegates.remove(&tab);
        if let Some(view) = self.tabs.remove(&tab) {
            let _ = view.set_visible(false);
        }
        Ok(())
    }

    pub fn capture_tab_state(&self, tab: TabId) -> Option<Vec<u8>> {
        self.tabs
            .get(&tab)
            .and_then(web_ops::capture_interaction_state)
    }

    pub fn set_tab_zoom(&self, tab: TabId, zoom: f64) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            web_ops::set_page_zoom(view, zoom)?;
        }
        Ok(())
    }

    pub fn sync_tab_blocker(&self, tab: TabId, enable: bool) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            self.blocker.sync_webview(&view.webview(), enable)?;
        }
        Ok(())
    }

    pub fn fetch_cookie_count(&self, tab: TabId, host: String) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            web_ops::fetch_cookie_count(view, host, tab, self.tx.clone())?;
        }
        Ok(())
    }

    pub fn clear_website_data(
        &self,
        since_unix_secs: f64,
        cache: bool,
        cookies: bool,
    ) -> Result<(), Error> {
        web_ops::clear_website_data(since_unix_secs, cache, cookies, self.tx.clone())
    }

    /// Sizes and sites for the browsing data page; the answer is `Ev::DataOverview`.
    pub fn query_data_overview(&self) -> Result<(), Error> {
        web_data::query(self.window_id, self.tx.clone())
    }

    /// Remove one site's data, or every site's; ends with `Ev::WebsiteDataCleared`.
    pub fn remove_site_data(&self, site: Option<String>) -> Result<(), Error> {
        web_data::remove(site, self.tx.clone())
    }

    pub fn print_tab(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab)
            && !print::print(view)
        {
            tracing::warn!("print operation could not start");
        }
        Ok(())
    }

    /// Test hook: print `tab` to a PDF without the panel. Not part of release builds.
    #[cfg(debug_assertions)]
    pub fn print_tab_to_file(&self, tab: TabId, path: &std::path::Path) -> bool {
        self.tabs
            .get(&tab)
            .is_some_and(|view| print::run(view, Some(path)))
    }

    /// Read the latest release from `url` (manual update check); answers `Ev::LatestRelease`.
    pub fn fetch_latest_release(&self, url: &str) -> bool {
        update::fetch(url, self.tx.clone())
    }

    /// Switching tabs with Settings > Picture in Picture when switching tabs on (U-16): a video
    /// playing in `from` floats in Picture in Picture, and a video Lethe floated in `to` comes back.
    /// `evaluateJavaScript` counts as a user gesture, which `requestPictureInPicture` needs.
    pub fn auto_pip_switch(&self, from: Option<TabId>, to: TabId) {
        if !auto_pip() {
            return;
        }
        if let Some(view) = from.filter(|f| *f != to).and_then(|f| self.tabs.get(&f)) {
            let _ = view.evaluate_script(
                "(()=>{if(document.pictureInPictureElement)return;const v=[...document.querySelectorAll('video')].find(v=>!v.paused&&!v.ended&&v.readyState>2&&!v.disablePictureInPicture);if(v&&v.requestPictureInPicture){v.dataset.lethePip='1';v.requestPictureInPicture().catch(()=>{delete v.dataset.lethePip;});}})()",
            );
        }
        if let Some(view) = self.tabs.get(&to) {
            let _ = view.evaluate_script(
                "(()=>{const v=document.pictureInPictureElement;if(v&&v.dataset.lethePip){delete v.dataset.lethePip;document.exitPictureInPicture().catch(()=>{});}})()",
            );
        }
    }

    pub fn request_pip(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        let js = r#"(() => { const v = document.querySelector('video'); if (!v || !v.requestPictureInPicture) return 'false'; if (document.pictureInPictureElement) { document.exitPictureInPicture().catch(()=>{}); return 'true'; } v.requestPictureInPicture().catch(()=>{}); return 'true'; })()"#;
        view.evaluate_script_with_callback(js, move |res| {
            let ok = res.contains("true");
            let _ = tx.send_event(Ev::PipResult { tab, ok });
        })?;
        Ok(())
    }

    pub fn capture_tab_html(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        let js = r#"JSON.stringify({title: document.title || 'page', html: document.documentElement ? document.documentElement.outerHTML : ''})"#;
        view.evaluate_script_with_callback(js, move |raw| {
            let parsed = serde_json::from_str::<String>(&raw)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .or_else(|| serde_json::from_str::<serde_json::Value>(&raw).ok());
            if let Some(val) = parsed {
                let title = val["title"].as_str().unwrap_or("page").to_owned();
                let html = val["html"].as_str().unwrap_or("").to_owned();
                let _ = tx.send_event(Ev::PageHtmlCaptured { tab, title, html });
            }
        })?;
        Ok(())
    }

    pub fn capture_tab_source(&self, tab: TabId, url: String) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        let js = r#"document.documentElement ? document.documentElement.outerHTML : ''"#;
        view.evaluate_script_with_callback(js, move |raw| {
            let decoded = serde_json::from_str::<String>(&raw).unwrap_or(raw);
            let _ = tx.send_event(Ev::PageSourceCaptured {
                tab,
                url: url.clone(),
                source: decoded,
            });
        })?;
        Ok(())
    }

    pub fn poll_hover_url(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        let js = r#"(() => { const a = document.querySelector('a:hover'); return a && a.href ? a.href : ''; })()"#;
        view.evaluate_script_with_callback(js, move |raw| {
            let decoded = serde_json::from_str::<String>(&raw).unwrap_or(raw);
            let cleaned = decoded.trim();
            let url = if cleaned.is_empty() {
                None
            } else {
                Some(cleaned.chars().take(512).collect())
            };
            let _ = tx.send_event(Ev::HoverUrlChanged { tab, url });
        })?;
        Ok(())
    }

    pub fn close_tab(&mut self, tab: TabId) -> Result<(), Error> {
        self.hide_hover_url();
        permissions::forget_tab(tab);
        self.permission_delegates.remove(&tab);
        self.delegates.remove(&tab);
        if let Some(view) = self.tabs.remove(&tab) {
            let _ = view.set_visible(false);
        }
        if self.active == Some(tab) {
            self.active = None;
        }
        if self.secondary == Some(tab) {
            self.secondary = None;
            self.split_active = false;
        }
        Ok(())
    }

    pub fn detach_tab_for_window(&mut self, tab: TabId) -> Option<DetachedTab> {
        let delegate = self.delegates.remove(&tab)?;
        let view = self.tabs.remove(&tab)?;
        if self.active == Some(tab) {
            self.active = None;
        }
        if self.secondary == Some(tab) {
            self.secondary = None;
            self.split_active = false;
            if let Some(divider) = self.divider.get() {
                divider.setHidden(true);
            }
        }
        let permissions = self.permission_delegates.remove(&tab);
        Some(DetachedTab {
            view,
            delegate,
            permissions,
        })
    }

    pub fn adopt_detached_tab(
        &mut self,
        window: &Window,
        tab: TabId,
        detached: DetachedTab,
    ) -> Result<(), Error> {
        let DetachedTab {
            view,
            delegate,
            permissions,
        } = detached;
        if let Some(prev) = self.active.and_then(|id| self.tabs.get(&id)) {
            prev.set_visible(false)?;
        }
        navigation::reparent_webview(&view, window)?;
        appearance::apply_card_style(&view, self.card_corners())?;
        appearance::follow_window(&view, true)?;
        navigation::bring_webview_to_front(&self.sidebar, window)?;
        self.raise_toasts(window)?;
        view.set_bounds(content_rect_for(
            window,
            self.sidebar_collapsed,
            self.top_active(),
            self.update_strip,
        ))?;
        view.set_visible(true)?;
        self.delegates.insert(tab, delegate);
        if let Some(permissions) = permissions {
            self.permission_delegates.insert(tab, permissions);
        }
        self.tabs.insert(tab, view);
        self.active = Some(tab);
        Ok(())
    }

    /// Allow or refuse a waiting `Ev::PermissionRequest`. False when the page is gone.
    pub fn answer_permission(&self, request_id: u64, allow: bool) -> bool {
        permissions::answer(&self.tx, request_id, allow)
    }

    pub fn set_tab_muted(&self, tab: TabId, muted: bool) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        if !web_ops::set_page_muted(view, muted) {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| tracing::warn!("this WebKit cannot mute a page; using scripts"));
            view.evaluate_script(&web_ops::mute_script(muted))?;
        }
        Ok(())
    }

    /// Whether the tab is making sound. `None` when this WebKit cannot say; then
    /// `poll_audio_state` asks the page.
    pub fn tab_playing_audio(&self, tab: TabId) -> Option<bool> {
        self.tabs.get(&tab).and_then(web_ops::playing_audio)
    }

    /// Ask a tab that is due to sleep whether that is safe (FR-TAB-13): a live camera or microphone
    /// capture (a call) is read natively; edited fields and playing audio come from `SLEEP_CHECK_JS`.
    /// The answer arrives as `Ev::SleepCheck`; a page that never answers is simply not slept.
    pub fn check_sleep(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        if web_ops::media_capture_active(view) {
            let _ = tx.send_event(Ev::SleepCheck {
                tab,
                verdict: SleepVerdict::InCall,
            });
            return Ok(());
        }
        view.evaluate_script_with_callback(SLEEP_CHECK_JS, move |raw| {
            let verdict = SleepVerdict::from_page_reply(&raw);
            let _ = tx.send_event(Ev::SleepCheck { tab, verdict });
        })?;
        Ok(())
    }

    pub fn poll_audio_state(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        let tx = self.tx.clone();
        let js = r#"String(Array.from(document.querySelectorAll('audio,video')).some(e => !e.paused && !e.ended && e.readyState > 0 && e.volume > 0))"#;
        view.evaluate_script_with_callback(js, move |raw| {
            let playing = raw.contains("true");
            let _ = tx.send_event(Ev::AudioState { tab, playing });
        })?;
        Ok(())
    }

    pub fn navigate_tab(&self, tab: TabId, url: &str) -> Result<(), Error> {
        if let Some(delegate) = self.delegates.get(&tab) {
            delegate.set_showing_error(false);
        }
        if let Some(view) = self.tabs.get(&tab) {
            match allow_local_page(url) {
                Some(folder) => navigation::load_local_page(view, url, &folder),
                None => view.load_url(url)?,
            }
        }
        Ok(())
    }

    pub fn show_error_page(&self, tab: TabId, html: &str) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            navigation::load_error_html(
                view,
                self.delegates.get(&tab).map(Retained::as_ref),
                html,
            )?;
        }
        Ok(())
    }

    pub fn allow_insecure_host(&self, host: &str) {
        if !host.is_empty() {
            self.allowed_insecure_hosts
                .borrow_mut()
                .insert(host.to_owned());
        }
    }

    pub fn is_insecure_url(&self, raw_url: &str) -> bool {
        let host = cert_error::extract_host(raw_url);
        self.allowed_insecure_hosts.borrow().contains(&host)
    }

    pub fn has_error_back_target(&self, tab: TabId) -> bool {
        self.tabs.get(&tab).is_some_and(navigation::has_back_target)
    }

    pub fn go_back(&self, tab: TabId) -> Result<(), Error> {
        let delegate = self.delegates.get(&tab).map(Retained::as_ref);
        let showing_err =
            delegate.is_some_and(navigation::LetheNavigationDelegate::is_showing_error);
        if let Some(view) = self.tabs.get(&tab) {
            if showing_err {
                navigation::go_back_skipping_errors(view, delegate)?;
            } else {
                if let Some(d) = delegate {
                    d.set_showing_error(false);
                }
                view.go_back()?;
            }
        }
        Ok(())
    }

    pub fn go_forward(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            view.go_forward()?;
        }
        Ok(())
    }

    pub fn reload_tab(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            view.reload()?;
        }
        Ok(())
    }

    /// Turn YouTube ad blocking on or off in every page view of this window (U-18).
    pub fn set_youtube_ads_blocked(&self, on: bool) {
        for view in self.tabs.values() {
            let _ = youtube_ads::update(view, on);
        }
    }

    /// Apply developer mode to every page view of this window, split panes included (U-17).
    pub fn set_developer_mode(&self, on: bool) {
        for view in self.tabs.values() {
            developer::set_inspectable(view, on);
        }
    }

    /// Open the Web Inspector for `tab` (U-17); only in developer mode.
    pub fn open_web_inspector(&self, tab: TabId) {
        if developer::developer_mode()
            && let Some(view) = self.tabs.get(&tab)
        {
            view.open_devtools();
        }
    }

    pub fn reload_tab_from_origin(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            find::reload_from_origin(view)?;
        }
        Ok(())
    }

    pub fn stop_tab(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            find::stop_loading(view)?;
        }
        Ok(())
    }

    /// Get the loaded page's icon (favicon.rs); the answer arrives as `Ev::FaviconChanged`.
    pub fn fetch_favicon(&self, tab: TabId) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        favicon::fetch(view, tab, self.tx.clone())
    }

    pub fn nav_capabilities(&self, tab: TabId) -> (bool, bool) {
        self.tabs.get(&tab).map_or((false, false), |view| {
            (
                view.can_go_back().unwrap_or(false),
                view.can_go_forward().unwrap_or(false),
            )
        })
    }

    pub fn push_chrome_event(&self, event: &Event) -> Result<(), Error> {
        let js = ipc::encode_event_js(event)?;
        self.sidebar.evaluate_script(&js)?;
        if let Some(tb) = &self.toolbar {
            tb.evaluate_script(&js)?;
        }
        Ok(())
    }

    pub fn focus_sidebar(&self) -> Result<(), Error> {
        self.sidebar.focus()?;
        Ok(())
    }

    pub fn focus_active_tab(&self) -> Result<(), Error> {
        if let Some(view) = self.active.and_then(|id| self.tabs.get(&id)) {
            view.focus()?;
        }
        Ok(())
    }

    pub fn focus_tab(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            view.focus()?;
        }
        Ok(())
    }

    pub fn find_in_tab(
        &self,
        tab: TabId,
        query: &str,
        case_sensitive: bool,
        backwards: bool,
    ) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            find::find_in_webview(view, tab, query, case_sensitive, backwards, self.tx.clone())?;
        }
        Ok(())
    }

    pub fn count_find_matches(
        &self,
        tab: TabId,
        query: &str,
        case_sensitive: bool,
    ) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            find::count_matches(view, tab, query, case_sensitive, self.tx.clone())?;
        }
        Ok(())
    }

    pub fn clear_find(&self, tab: TabId) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            find::clear_find(view)?;
        }
        Ok(())
    }

    pub fn inspect_sidebar(&self, script: &str) -> Result<(), Error> {
        self.sidebar.evaluate_script(script)?;
        Ok(())
    }

    pub fn inspect_sidebar_cb(
        &self,
        script: &str,
        cb: impl Fn(String) + Send + 'static,
    ) -> Result<(), Error> {
        self.sidebar.evaluate_script_with_callback(script, cb)?;
        Ok(())
    }

    /// Test hook: WebKit's built-in fake camera and microphone, so a check never reaches real
    /// devices or the macOS permission dialog, and no pausing while the test window is covered
    /// or the screen is locked. Not part of release builds.
    #[cfg(debug_assertions)]
    pub fn use_mock_capture_devices(&self, tab: TabId) -> bool {
        use wry::WebViewExtMacOS;
        let Some(view) = self.tabs.get(&tab) else {
            return false;
        };
        // SAFETY: plain getters, then a WebKit test setting taking a `BOOL`, only if it exists.
        unsafe {
            let webview = view.webview();
            let occlusion = objc2::sel!(_setWindowOcclusionDetectionEnabled:);
            if objc2::runtime::NSObjectProtocol::respondsToSelector(&*webview, occlusion) {
                let _: () = objc2::msg_send![&webview, _setWindowOcclusionDetectionEnabled: false];
            }
            let preferences = webview.configuration().preferences();
            let setter = objc2::sel!(_setMockCaptureDevicesEnabled:);
            if !objc2::runtime::NSObjectProtocol::respondsToSelector(&*preferences, setter) {
                return false;
            }
            let _: () = objc2::msg_send![&preferences, _setMockCaptureDevicesEnabled: true];
            let focus = objc2::sel!(_setGetUserMediaRequiresFocus:);
            if objc2::runtime::NSObjectProtocol::respondsToSelector(&*preferences, focus) {
                let _: () = objc2::msg_send![&preferences, _setGetUserMediaRequiresFocus: false];
            }
        }
        true
    }

    pub fn inspect_tab(
        &self,
        tab: TabId,
        script: &str,
        cb: impl Fn(String) + Send + 'static,
    ) -> Result<(), Error> {
        if let Some(view) = self.tabs.get(&tab) {
            view.evaluate_script_with_callback(script, cb)?;
        }
        Ok(())
    }

    pub fn probe_tab(&self, tab: TabId) -> Result<(), Error> {
        self.inspect_tab(
            tab,
            r#"JSON.stringify({title:document.title,href:location.href,ipc:typeof window.ipc})"#,
            move |res| tracing::info!(tab = tab.0, result = %res, "content probe"),
        )
    }

    pub fn resize(&self, window: &Window) -> Result<(), Error> {
        self.hide_hover_url();
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        tracing::info!(
            win_w = s.width,
            win_h = s.height,
            collapsed = self.sidebar_collapsed,
            "resize: new bounds"
        );
        self.sidebar.set_bounds(chrome_rect(
            window,
            self.sidebar_collapsed,
            self.overlay_open,
            self.update_strip,
        ))?;
        if self.top_active()
            && let Some(tb) = &self.toolbar
        {
            tb.set_bounds(toolbar_rect(window))?;
        }
        self.apply_content_bounds(window)?;
        // Entering and leaving full screen changes the card radius (U-21).
        self.restyle_content_cards()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn chrome_origin_matches_only_lethe_ui() {
        assert!(is_chrome_origin(&Uri::from_static("lethe://ui/index.html")));
        assert!(is_chrome_origin(&Uri::from_static("lethe://ui/")));
        assert!(!is_chrome_origin(&Uri::from_static("other://ui/")));
        assert!(!is_chrome_origin(&Uri::from_static("lethe://newtab/")));
        assert!(!is_chrome_origin(&Uri::from_static(
            "lethe://chrome/index.html"
        )));
        assert!(!is_chrome_origin(&Uri::from_static("https://example.com/")));
        assert!(!is_chrome_origin(&Uri::from_static("http://ui/")));
    }

    #[test]
    fn content_navigation_allows_web_newtab_and_blank_only() {
        assert!(is_allowed_content_url("https://example.com/"));
        assert!(is_allowed_content_url("http://127.0.0.1:8080/"));
        assert!(is_allowed_content_url("lethe://newtab/index.html"));
        assert!(is_allowed_content_url("about:blank"));
        assert!(!is_allowed_content_url("other://newtab/index.html"));
        assert!(!is_allowed_content_url("lethe://ui/index.html"));
        assert!(!is_allowed_content_url("lethe://cert-error/back"));
        assert!(!is_allowed_content_url("file:///etc/passwd"));
        assert!(!is_allowed_content_url("javascript:alert(1)"));
        assert!(!is_allowed_content_url("data:text/html,hi"));
        // A local page is allowed only after the app itself opened one from that folder.
        assert!(!is_allowed_content_url("file:///opened/page.html"));
        assert!(allow_local_page("file:///opened/page.html").is_some());
        assert!(is_allowed_content_url("file:///opened/next.html#part"));
        assert!(!is_allowed_content_url("file:///opened/secret.txt"));
        assert!(!is_allowed_content_url("file:///elsewhere/page.html"));
        assert!(!is_allowed_content_url(
            "file:///opened/..%2Felsewhere/page.html"
        ));
        assert!(!is_local_page("https://example.com/page.html"));
    }

    #[test]
    fn chrome_assets_serve_expected_mime_and_404() {
        let (code, mime, body) = chrome_asset("/index.html");
        assert_eq!(code, 200);
        assert!(mime.contains("text/html"));
        assert!(!body.is_empty());

        let (code, mime, body) = chrome_asset("/tokens.css");
        assert_eq!(code, 200);
        assert!(mime.contains("text/css"));
        assert!(!body.is_empty());

        let (code, mime, body) = newtab_asset("/index.html");
        assert_eq!(code, 200);
        assert!(mime.contains("text/html"));
        assert!(!body.is_empty());

        let (code, _, _) = chrome_asset("/missing.txt");
        assert_eq!(code, 404);
    }

    fn contains_hex_color(src: &str) -> bool {
        let bytes = src.as_bytes();
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'#' {
                let mut len = 0usize;
                while i + 1 + len < bytes.len() && bytes[i + 1 + len].is_ascii_hexdigit() {
                    len += 1;
                }
                let boundary =
                    i + 1 + len >= bytes.len() || !bytes[i + 1 + len].is_ascii_alphanumeric();
                if boundary && matches!(len, 3 | 4 | 6 | 8) {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn ds_tokens_and_css_conform() {
        assert_eq!(SIDEBAR_W, 260.0);
        assert_eq!(sidebar_width(), SIDEBAR_W);
        assert_eq!(CARD_INSET, 8.0);
        assert_eq!(CARD_RADIUS, 12.0);
        for hex in [
            "#0E0E10", "#141416", "#1A1A1D", "#222226", "#242428", "#34343A", "#6C6C70", "#F4F4F5",
            "#A1A1AA", "#96969F", "#FF6B6B", "#5BD98A", "#F2B84B",
        ] {
            assert!(
                CHROME_TOKENS_CSS.contains(hex),
                "tokens.css missing Figma token hex {hex}"
            );
        }
        assert!(!contains_hex_color(CHROME_CSS), "hex color in style.css");
        assert!(!CHROME_CSS.contains("rgb("), "rgb() literal in style.css");
        assert!(!CHROME_CSS.contains("rgba("), "rgba() literal in style.css");
        assert!(!CHROME_CSS.contains("hsl("), "hsl() literal in style.css");
        assert!(!contains_hex_color(CHROME_HTML), "hex color in index.html");
        assert!(!contains_hex_color(NEWTAB_CSS), "hex color in newtab.css");
        assert!(!NEWTAB_CSS.contains("rgb("), "rgb() literal in newtab.css");
        assert!(
            !NEWTAB_CSS.contains("rgba("),
            "rgba() literal in newtab.css"
        );
        assert!(!contains_hex_color(NEWTAB_HTML), "hex color in newtab.html");
        assert!(
            CHROME_TOKENS_CSS.contains("--shadow-popover"),
            "tokens.css missing --shadow-popover"
        );
        assert!(
            CHROME_TOKENS_CSS.contains("prefers-contrast: more"),
            "tokens.css missing prefers-contrast: more"
        );
        assert!(
            CHROME_CSS.contains("prefers-reduced-motion: reduce"),
            "style.css missing prefers-reduced-motion"
        );
        assert!(CHROME_HTML.contains("lethe://ui/tokens.css"));
        // The open sidebar follows Figma 17:12297 and no longer shows the logo or wordmark,
        // but the assets stay served for other chrome surfaces.
        assert_eq!(chrome_asset("/lethe-icon-transparent.svg").0, 200);
        assert_eq!(chrome_asset("/lethe-wordmark.svg").0, 200);
        assert!(NEWTAB_HTML.contains("lethe://newtab/lethe-favicon.svg"));
        for path in ["/lethe-favicon-16.svg", "/lethe-favicon.svg"] {
            for (status, mime, body) in [chrome_asset(path), newtab_asset(path)] {
                assert_eq!(status, 200);
                assert_eq!(mime, "image/svg+xml");
                assert!(body.starts_with(b"<svg "));
            }
        }
        assert_eq!(newtab_asset("/lethe-icon-transparent.svg").0, 404);
        assert_eq!(newtab_asset("/lethe-wordmark.svg").0, 404);
    }
}
