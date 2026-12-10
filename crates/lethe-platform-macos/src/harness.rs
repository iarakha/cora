//! Test harnesses run while the user works: no Dock icon, no focus taken, window not shown.
//! `LETHE_SHOW_HARNESS=1` shows it for debugging.

use crate::{Error, Views};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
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

/// Which mouse event `post_mouse` sends.
#[derive(Debug, Clone, Copy)]
pub enum Mouse {
    Down,
    Up,
    Dragged,
}

fn mouse_event(
    window: &Window,
    kind: Mouse,
    x: f64,
    y: f64,
    clicks: isize,
) -> Option<Retained<AnyObject>> {
    let height = window
        .inner_size()
        .to_logical::<f64>(window.scale_factor())
        .height;
    let class = AnyClass::get(c"NSEvent")?;
    // NSEventTypeLeftMouseDown, LeftMouseUp, LeftMouseDragged.
    let kind: usize = match kind {
        Mouse::Down => 1,
        Mouse::Up => 2,
        Mouse::Dragged => 6,
    };
    // SAFETY: the documented `NSEvent` mouse constructor; the window is live while borrowed.
    unsafe {
        let ns_window = window.ns_window().cast::<AnyObject>();
        let number: isize = msg_send![ns_window.as_ref()?, windowNumber];
        let none: Option<&AnyObject> = None;
        msg_send![
            class,
            mouseEventWithType: kind,
            location: NSPoint::new(x, height - y),
            modifierFlags: 0_usize,
            timestamp: 0.0_f64,
            windowNumber: number,
            context: none,
            eventNumber: 0_isize,
            clickCount: clicks,
            pressure: 1.0_f32
        ]
    }
}

/// Put a mouse event for `window` into the application's queue, where event monitors see it.
/// `(x, y)` is logical, from the top left.
pub fn post_mouse(window: &Window, kind: Mouse, x: f64, y: f64, clicks: isize) {
    let (Some(event), Some(class)) = (
        mouse_event(window, kind, x, y, clicks),
        AnyClass::get(c"NSApplication"),
    ) else {
        return;
    };
    // SAFETY: `-[NSApplication postEvent:atStart:]` with a live event on the main thread.
    unsafe {
        let app: Option<Retained<AnyObject>> = msg_send![class, sharedApplication];
        if let Some(app) = app {
            let _: () = msg_send![&*app, postEvent: &*event, atStart: false];
        }
    }
}

impl Views {
    /// Hand a mouse event to the split divider, as AppKit does with a view that was hit. A window
    /// that is not on screen gets no mouse events of its own.
    pub fn mouse_on_divider(&self, window: &Window, kind: Mouse, x: f64, y: f64, clicks: isize) {
        let (Some(divider), Some(event)) =
            (self.divider.get(), mouse_event(window, kind, x, y, clicks))
        else {
            return;
        };
        // SAFETY: `NSResponder` mouse methods with a matching event.
        unsafe {
            let _: () = match kind {
                Mouse::Down => msg_send![&**divider, mouseDown: &*event],
                Mouse::Up => msg_send![&**divider, mouseUp: &*event],
                Mouse::Dragged => msg_send![&**divider, mouseDragged: &*event],
            };
        }
    }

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
        } else if self.divider.get().is_some_and(|divider| {
            // SAFETY: both receivers are live views.
            unsafe { msg_send![&*hit, isDescendantOf: &**divider] }
        }) {
            "divider"
        } else {
            "none"
        })
    }
}
