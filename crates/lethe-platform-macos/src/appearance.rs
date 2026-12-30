//! macOS window appearance & WKWebView content-card layer styling (DS-06, DS-10).

use crate::{CARD_RADIUS, Error, TAHOE_CARD_RADIUS};
use objc2::{
    MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSNumber, NSObjectNSKeyValueCoding, NSProcessInfo, ns_string};
use objc2_web_kit::WKWebView;
use std::ffi::c_void;
use tao::{platform::macos::WindowExtMacOS, window::Window};
use wry::{WebView, WebViewExtMacOS};

/// `bg/sidebar` (`#141416`) normalized sRGB channels for window backdrop framing the 8 px inset card.
const WINDOW_BG_RGBA: (f64, f64, f64, f64) = (20.0 / 255.0, 20.0 / 255.0, 22.0 / 255.0, 1.0);
/// `border/subtle` (`#242428`) normalized sRGB channels for the 1 px content-card outline.
const CARD_BORDER_RGBA: (f64, f64, f64, f64) = (36.0 / 255.0, 36.0 / 255.0, 40.0 / 255.0, 1.0);

/// `accent/default` (`#F4F4F5`): outline of the focused pane in a split view.
const FOCUS_BORDER_RGBA: (f64, f64, f64, f64) = (244.0 / 255.0, 244.0 / 255.0, 245.0 / 255.0, 1.0);

pub(crate) fn ns_color_srgb(rgba: (f64, f64, f64, f64)) -> Option<Retained<AnyObject>> {
    let cls = AnyClass::get(c"NSColor")?;
    // SAFETY: Calling standard `+colorWithSRGBRed:green:blue:alpha:` class constructor on `NSColor`.
    unsafe {
        msg_send![
            cls,
            colorWithSRGBRed: rgba.0,
            green: rgba.1,
            blue: rgba.2,
            alpha: rgba.3
        ]
    }
}

/// macOS 26 gives a window with a toolbar the larger corners of its own apps (U-21).
pub(crate) fn is_tahoe() -> bool {
    NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion
        >= 26
}

/// How much lower the window buttons have to be asked for, to stay where PRD 13.4 puts them,
/// once the shaping toolbar is there. Measured on macOS 26.7.
pub fn traffic_light_offset() -> f64 {
    if is_tahoe() { 24.0 } else { 0.0 }
}

/// An empty unified toolbar, only for the window shape; the content view stays above it.
fn add_shaping_toolbar(window: &AnyObject) {
    let Some(cls) = AnyClass::get(c"NSToolbar") else {
        return;
    };
    // SAFETY: `+new`, `setToolbar:` and `setToolbarStyle:` (3 is unified, macOS 11) on the main
    // thread, on a live `NSWindow`.
    unsafe {
        let toolbar: Retained<AnyObject> = msg_send![cls, new];
        let _: () = msg_send![window, setToolbar: &*toolbar];
        let _: () = msg_send![window, setToolbarStyle: 3_isize];
    }
}

/// Apply `#141416` background color to `NSWindow` so the 8 px card inset matches the sidebar.
pub(crate) fn apply_window_appearance(window: &Window) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let ns_win = window.ns_window();
    if ns_win.is_null() {
        return Ok(());
    }
    if let Some(bg) = ns_color_srgb(WINDOW_BG_RGBA) {
        // SAFETY: `ns_win` is a non-null `NSWindow *` obtained on the main thread from `tao`.
        unsafe {
            let win_obj = &*(ns_win as *const AnyObject);
            let _: () = msg_send![win_obj, setBackgroundColor: &*bg];
        }
    }
    if is_tahoe() {
        // SAFETY: as above, a non-null `NSWindow *` on the main thread.
        add_shaping_toolbar(unsafe { &*(ns_win as *const AnyObject) });
    }
    Ok(())
}

/// Let a page's view paint its own background again. Views start without one so that a new tab
/// does not flash white; left that way, a page with no background colour of its own is dark text on
/// the dark window, and the scrollbar track is a dark strip beside every page.
pub(crate) fn draw_page_background(web_view: &WKWebView) {
    let yes = NSNumber::numberWithBool(true);
    // SAFETY: `drawsBackground` is the key wry set to `false` on this view's configuration;
    // setting it back on the view takes a boolean number, on the main thread.
    unsafe { web_view.setValue_forKey(Some(&yes), ns_string!("drawsBackground")) };
}

/// Show or hide the native close, minimize and zoom buttons. With the sidebar hidden they leave the page-top toolbar
/// (the peek card brings them back), the same as native full screen does.
pub(crate) fn set_window_buttons_hidden(window: &Window, hidden: bool) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let ns_win = window.ns_window();
    if ns_win.is_null() {
        return Ok(());
    }
    // SAFETY: `ns_win` is a non-null `NSWindow *` obtained on the main thread from `tao`. `standardWindowButton:`
    // takes an `NSWindowButton` (0 close, 1 miniaturize, 2 zoom) and returns a nullable `NSButton *`.
    unsafe {
        let win_obj = &*(ns_win as *const AnyObject);
        for kind in 0_isize..3 {
            let button: Option<Retained<AnyObject>> =
                msg_send![win_obj, standardWindowButton: kind];
            if let Some(button) = button {
                let _: () = msg_send![&*button, setHidden: hidden];
            }
        }
    }
    Ok(())
}

/// Hide or show the title-bar container that holds the window buttons. In native full screen the system moves it into
/// its own reveal strip under the menu bar; hiding it removes that strip, because the sidebar draws the buttons itself.
pub(crate) fn set_titlebar_hidden(window: &Window, hidden: bool) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let ns_win = window.ns_window();
    if ns_win.is_null() {
        return Ok(());
    }
    // SAFETY: `ns_win` is a non-null `NSWindow *` obtained on the main thread from `tao`. The close button's
    // superview is the title-bar view and its superview is the `NSTitlebarContainerView` (the same chain tao walks
    // to inset the buttons); every step is nullable and checked.
    unsafe {
        let win_obj = &*(ns_win as *const AnyObject);
        let close: Option<Retained<AnyObject>> = msg_send![win_obj, standardWindowButton: 0_isize];
        let Some(close) = close else { return Ok(()) };
        let titlebar: Option<Retained<AnyObject>> = msg_send![&*close, superview];
        let Some(titlebar) = titlebar else {
            return Ok(());
        };
        // The shaping toolbar (U-21) would otherwise keep a strip of its own in full screen.
        let toolbar: Option<Retained<AnyObject>> = msg_send![win_obj, toolbar];
        if let Some(toolbar) = toolbar {
            let _: () = msg_send![&*toolbar, setVisible: !hidden];
        }
        let container: Option<Retained<AnyObject>> = msg_send![&*titlebar, superview];
        if let Some(container) = container {
            let _: () = msg_send![&*container, setHidden: hidden];
        }
    }
    Ok(())
}

/// `CACornerMask` values. A `WKWebView` is flipped, so "min Y" is the visual top edge.
pub(crate) const TOP_CORNERS: u64 = 1 | 2;
pub(crate) const BOTTOM_CORNERS: u64 = 4 | 8;
pub(crate) const ALL_CORNERS: u64 = 15;

/// `accent/default` as an `NSColor`.
pub(crate) fn accent_color() -> Option<Retained<AnyObject>> {
    ns_color_srgb(FOCUS_BORDER_RGBA)
}

/// Recolour a card's 1 px outline to show it is the focused split pane.
pub(crate) fn apply_focus_outline(wv: &WebView) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: the view is layer-backed by `apply_card_style`; setting the layer's border colour
    // is a standard QuartzCore call on the main thread.
    unsafe {
        let layer: Option<Retained<AnyObject>> = msg_send![&*wk, layer];
        if let Some(layer) = layer
            && let Some(border) = ns_color_srgb(FOCUS_BORDER_RGBA)
        {
            let cg_color: *const c_void = msg_send![&*border, CGColor];
            if !cg_color.is_null() {
                let _: () = msg_send![&*layer, setBorderColor: cg_color];
            }
        }
    }
    Ok(())
}

/// Keep a child view in place while the window resizes: either it grows with the window, or it
/// keeps its height at the top edge.
pub(crate) fn follow_window(wv: &WebView, fill: bool) -> Result<(), Error> {
    // NSViewWidthSizable, then NSViewHeightSizable or NSViewMinYMargin.
    set_autoresizing(wv, 2 | if fill { 16 } else { 8 })
}

/// Keep a view of fixed size at the bottom right (NSViewMinXMargin and NSViewMaxYMargin).
pub(crate) fn pin_bottom_right(wv: &WebView) -> Result<(), Error> {
    set_autoresizing(wv, 1 | 32)
}

fn set_autoresizing(wv: &WebView, mask: usize) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: `WKWebView` inherits from `NSView`; `setAutoresizingMask:` takes an NSUInteger.
    unsafe {
        let _: () = msg_send![&*wk, setAutoresizingMask: mask];
    }
    Ok(())
}

/// 18 pt in a macOS 26 window; 12 pt in full screen, where the window has square corners, and on
/// older systems.
fn card_radius(view: &AnyObject) -> f64 {
    const FULL_SCREEN: usize = 1 << 14; // NSWindowStyleMaskFullScreen
    // SAFETY: `window` and `styleMask` are plain getters on the main thread.
    let full_screen = unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        window.is_some_and(|w| {
            let mask: usize = msg_send![&*w, styleMask];
            mask & FULL_SCREEN != 0
        })
    };
    if is_tahoe() && !full_screen {
        TAHOE_CARD_RADIUS
    } else {
        CARD_RADIUS
    }
}

/// Apply rounded `CALayer` ( masksToBounds, 1 px `#242428` subtle border) to a card `WKWebView`.
/// `corners` picks which corners are rounded: the content card and the page-top toolbar (FR-NAV-09)
/// each round only their outer corners when stacked.
pub(crate) fn apply_card_style(wv: &WebView, corners: u64) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: `WKWebView` inherits from `NSView` on the main thread; enabling layer backing and
    // configuring its `CALayer` properties uses standard AppKit/QuartzCore selectors.
    unsafe {
        let _: () = msg_send![&*wk, setWantsLayer: true];
        let layer: Option<Retained<AnyObject>> = msg_send![&*wk, layer];
        if let Some(layer) = layer {
            let _: () = msg_send![&*layer, setCornerRadius: card_radius(&wk)];
            let _: () = msg_send![&*layer, setMasksToBounds: true];
            let _: () = msg_send![&*layer, setMaskedCorners: corners];
            let _: () = msg_send![&*layer, setBorderWidth: 1.0_f64];
            if let Some(border) = ns_color_srgb(CARD_BORDER_RGBA) {
                let cg_color: *const c_void = msg_send![&*border, CGColor];
                if !cg_color.is_null() {
                    let _: () = msg_send![&*layer, setBorderColor: cg_color];
                }
            }
        }
    }
    Ok(())
}
