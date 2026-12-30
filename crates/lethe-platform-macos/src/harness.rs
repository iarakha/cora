//! Test harnesses run while the user works: no Dock icon, no focus taken, window not shown.
//! `LETHE_SHOW_HARNESS=1` shows it for debugging.

use crate::{Error, Views};
use block2::RcBlock;
use lethe_core::ipc::TabId;
use objc2::{
    MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, NSObjectProtocol},
    sel,
};
use objc2_foundation::{NSError, NSPoint, NSString};
use objc2_web_kit::WKContentWorld;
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

/// Put the window on screen without anyone seeing or touching it: fully transparent, clicks go
/// through it, and it takes no focus. WebKit draws frames only for a window that is on screen.
pub fn draw_unseen(window: &Window) {
    let ns_window = window.ns_window().cast::<AnyObject>();
    // SAFETY: tao's window is a live `NSWindow` while borrowed; plain `NSWindow` setters.
    unsafe {
        let Some(ns_window) = ns_window.as_ref() else {
            return;
        };
        let _: () = msg_send![ns_window, setAlphaValue: 0.0_f64];
        let _: () = msg_send![ns_window, setIgnoresMouseEvents: true];
        // NSFloatingWindowLevel, so another window cannot cover it and pause the pages.
        let _: () = msg_send![ns_window, setLevel: 3_isize];
        let _: () = msg_send![ns_window, orderFrontRegardless];
    }
}

fn pixel_near_right_edge(image: &AnyObject) -> Option<[f64; 4]> {
    let reps = AnyClass::get(c"NSBitmapImageRep")?;
    let spaces = AnyClass::get(c"NSColorSpace")?;
    // SAFETY: documented AppKit calls on a live image; each result is checked for nil, and the
    // colour is converted to sRGB before its components are read.
    unsafe {
        let data: Option<Retained<AnyObject>> = msg_send![image, TIFFRepresentation];
        let rep: Option<Retained<AnyObject>> = msg_send![reps, imageRepWithData: &*data?];
        let rep = rep?;
        let wide: isize = msg_send![&*rep, pixelsWide];
        let high: isize = msg_send![&*rep, pixelsHigh];
        let colour: Option<Retained<AnyObject>> = msg_send![&*rep, colorAtX: wide - 8, y: high / 2];
        let srgb: Option<Retained<AnyObject>> = msg_send![spaces, sRGBColorSpace];
        let colour: Option<Retained<AnyObject>> =
            msg_send![&*colour?, colorUsingColorSpace: &*srgb?];
        let colour = colour?;
        Some([
            msg_send![&*colour, redComponent],
            msg_send![&*colour, greenComponent],
            msg_send![&*colour, blueComponent],
            msg_send![&*colour, alphaComponent],
        ])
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

    /// Run `done` once the view of `tab` (the interface for `None`) has produced two more frames,
    /// that is after a change to it has been laid out and drawn. Pages are told not to pause
    /// while their window is not on screen. The result is false when the script failed.
    pub fn after_next_frame(
        &self,
        tab: Option<TabId>,
        done: impl Fn(bool) + 'static,
    ) -> Result<(), Error> {
        let view = match tab {
            Some(tab) => self.tabs.get(&tab),
            None => Some(&self.sidebar),
        };
        let Some(view) = view else {
            return Ok(());
        };
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let webview = view.webview();
        let body = NSString::from_str(
            "await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));",
        );
        let handler = RcBlock::new(move |_value: *mut AnyObject, error: *mut NSError| {
            done(error.is_null());
        });
        // SAFETY: a WebKit setting taking a `BOOL`, used only if it exists, then a public WebKit
        // call on the main thread whose completion block has the documented signature.
        unsafe {
            let occlusion = sel!(_setWindowOcclusionDetectionEnabled:);
            if NSObjectProtocol::respondsToSelector(&*webview, occlusion) {
                let _: () = msg_send![&webview, _setWindowOcclusionDetectionEnabled: false];
            }
            webview.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &body,
                None,
                None,
                &WKContentWorld::pageWorld(mtm),
                Some(&handler),
            );
        }
        Ok(())
    }

    /// The colour (red, green, blue, alpha from 0 to 1) a page's view draws near its right edge,
    /// halfway down. An alpha below 1 means whatever is behind the view shows through there.
    pub fn page_pixel(
        &self,
        tab: TabId,
        done: impl Fn(Option<[f64; 4]>) + 'static,
    ) -> Result<(), Error> {
        let Some(view) = self.tabs.get(&tab) else {
            return Ok(());
        };
        MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let webview = view.webview();
        let handler = RcBlock::new(move |image: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit hands over a live `NSImage` or null for the length of this call.
            done(unsafe { image.as_ref() }.and_then(pixel_near_right_edge));
        });
        let class = AnyClass::get(c"WKSnapshotConfiguration").ok_or(Error::NotMainThread)?;
        // SAFETY: documented WebKit calls on the main thread. The snapshot does not wait for the
        // screen to update, which never happens for a window that cannot be seen.
        unsafe {
            let config: Retained<AnyObject> = msg_send![class, new];
            let _: () = msg_send![&*config, setAfterScreenUpdates: false];
            // Pages are told not to pause while their window cannot be seen.
            let occlusion = sel!(_setWindowOcclusionDetectionEnabled:);
            if NSObjectProtocol::respondsToSelector(&*webview, occlusion) {
                let _: () = msg_send![&webview, _setWindowOcclusionDetectionEnabled: false];
            }
            let _: () = msg_send![
                &*webview,
                takeSnapshotWithConfiguration: &*config,
                completionHandler: &*handler
            ];
        }
        Ok(())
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
        // Start at the window's frame view, so a title bar that would take the click shows up.
        let hit: Option<Retained<AnyObject>> = unsafe {
            let content = content.as_ref().ok_or(Error::NotMainThread)?;
            let frame: Option<Retained<AnyObject>> = msg_send![content, superview];
            msg_send![&*frame.ok_or(Error::NotMainThread)?, hitTest: point]
        };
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
        } else if self.toasts.borrow().view().is_some_and(inside) {
            "toast"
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
