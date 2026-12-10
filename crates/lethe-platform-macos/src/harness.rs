//! Test harnesses run while the user works: no Dock icon, no focus taken, window not shown.
//! `LETHE_SHOW_HARNESS=1` shows it for debugging.

use crate::{Error, Views};
use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_foundation::NSPoint;
use tao::{
    event_loop::EventLoop,
    platform::macos::{ActivationPolicy, EventLoopExtMacOS, WindowExtMacOS},
    window::{Window, WindowBuilder},
};
use wry::{WebView, WebViewExtMacOS};

/// Call right after building the event loop; build the window from the returned builder.
pub fn background_window<T: 'static>(event_loop: &mut EventLoop<T>) -> WindowBuilder {
    let show = std::env::var_os("LETHE_SHOW_HARNESS").is_some_and(|v| v == "1");
    if !show {
        event_loop.set_activation_policy(ActivationPolicy::Prohibited);
        event_loop.set_activate_ignoring_other_apps(false);
    }
    WindowBuilder::new().with_visible(show).with_focused(show)
}

impl Views {
    /// Which view a click at `(x, y)` (logical, from the top left) would reach, as AppKit sees it.
    pub fn view_hit_at(&self, window: &Window, x: f64, y: f64) -> Result<&'static str, Error> {
        let height = window
            .inner_size()
            .to_logical::<f64>(window.scale_factor())
            .height;
        let point = NSPoint::new(x, height - y);
        let content = window.ns_view().cast::<AnyObject>();
        // SAFETY: tao's content view is a live `NSView` while `window` is borrowed; `hitTest:`
        // takes a point in its superview's coordinates and returns a view or nil.
        let hit: Option<Retained<AnyObject>> =
            unsafe { msg_send![content.as_ref().ok_or(Error::NotMainThread)?, hitTest: point] };
        let Some(hit) = hit else {
            return Ok("none");
        };
        let inside = |view: &WebView| -> bool {
            let wk = view.webview();
            // SAFETY: both receivers are live views; `isDescendantOf:` only reads the hierarchy.
            unsafe { msg_send![&*hit, isDescendantOf: &*wk] }
        };
        Ok(if inside(&self.sidebar) {
            "sidebar"
        } else if self.toolbar.as_ref().is_some_and(inside) {
            "toolbar"
        } else if self.tabs.values().any(inside) {
            "page"
        } else {
            "none"
        })
    }
}
