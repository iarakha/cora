//! Notices (U-09) live in their own small view at the bottom right, above the page and the
//! interface. The view exists only while a notice shows, so it costs nothing the rest of the time.

use crate::{ChromeView, Error, Views, appearance, navigation, rect, sidebar_builder};
use lethe_core::ipc::{self, Event};
use objc2::{ClassType, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::NSView;
use tao::{platform::macos::WindowExtMacOS, window::Window};
use wry::{Rect, WebView, WebViewExtMacOS};

const WIDTH: f64 = 360.0;
const RIGHT: f64 = 16.0;
/// Above the link address (U-08), which sits 8 pt from the bottom of the page.
const BOTTOM: f64 = 44.0;

#[derive(Default)]
pub(crate) struct Toasts {
    view: Option<WebView>,
    /// The page has loaded and takes scripts.
    ready: bool,
    waiting: Vec<String>,
}

#[cfg(debug_assertions)]
impl Toasts {
    pub(crate) fn view(&self) -> Option<&WebView> {
        self.view.as_ref()
    }
}

fn bounds(window: &Window, height: f64) -> Rect {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let width = WIDTH.min(size.width - RIGHT * 2.0);
    let height = height.min(size.height - BOTTOM - RIGHT).max(1.0);
    rect(
        size.width - RIGHT - width,
        size.height - BOTTOM - height,
        width,
        height,
    )
}

fn has_focus(window: &Window, view: &WebView) -> bool {
    let ns_window = window.ns_window().cast::<AnyObject>();
    let inner = view.webview();
    // SAFETY: tao's window is live on the main thread; the first responder is only asked what it
    // is and where it sits.
    unsafe {
        let Some(ns_window) = ns_window.as_ref() else {
            return false;
        };
        let responder: Option<Retained<AnyObject>> = msg_send![ns_window, firstResponder];
        let Some(responder) = responder else {
            return false;
        };
        let is_view: bool = msg_send![&*responder, isKindOfClass: NSView::class()];
        is_view && msg_send![&*responder, isDescendantOf: &*inner]
    }
}

impl Views {
    /// Show a notice; the first one builds the view.
    pub fn show_toast(&self, window: &Window, event: &Event) -> Result<(), Error> {
        let script = ipc::encode_event_js(event)?;
        let mut toasts = self.toasts.borrow_mut();
        if let (Some(view), true) = (&toasts.view, toasts.ready) {
            view.evaluate_script(&script)?;
            return Ok(());
        }
        toasts.waiting.push(script);
        if toasts.view.is_none() {
            let view =
                sidebar_builder(self.window_id, self.t0, self.tx.clone(), ChromeView::Toasts)
                    .with_bounds(bounds(window, 1.0))
                    .with_focused(false)
                    .with_url("lethe://ui/toast.html")
                    .build_as_child(window)?;
            appearance::pin_bottom_right(&view)?;
            toasts.view = Some(view);
        }
        Ok(())
    }

    /// The notice page reports the height of its stack: first when it loads, then after every
    /// change. An empty stack removes the view.
    pub fn toast_layout(&self, window: &Window, height: u16) -> Result<(), Error> {
        let mut toasts = self.toasts.borrow_mut();
        let Toasts {
            view,
            ready,
            waiting,
        } = &mut *toasts;
        let Some(shown) = view else {
            return Ok(());
        };
        if !*ready {
            *ready = true;
            for script in waiting.drain(..) {
                shown.evaluate_script(&script)?;
            }
        } else if height == 0 {
            // A clicked notice holds the keyboard; give it back before the view goes.
            if has_focus(window, shown) {
                if self.overlay_open {
                    self.sidebar.focus()?;
                } else {
                    self.focus_active_tab()?;
                }
            }
            *view = None;
            *ready = false;
        } else {
            shown.set_bounds(bounds(window, f64::from(height)))?;
            navigation::bring_webview_to_front(shown, window)?;
        }
        Ok(())
    }

    /// Keep the notices above views that were just added or raised.
    pub(crate) fn raise_toasts(&self, window: &Window) -> Result<(), Error> {
        if let Some(view) = &self.toasts.borrow().view {
            navigation::bring_webview_to_front(view, window)?;
        }
        Ok(())
    }
}
