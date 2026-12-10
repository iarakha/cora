//! The address of the link under the pointer, at the bottom right of its page (U-08). The page is
//! its own native view, so the interface cannot draw over it; this is a small native label that
//! never takes a click.

use crate::appearance::ns_color_srgb;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::ffi::c_void;

const GAP: f64 = 8.0;
const HEIGHT: f64 = 22.0;
const PAD: f64 = 8.0;
const MAX_WIDTH: f64 = 420.0;
const TEXT_HEIGHT: f64 = 14.0;

const fn rgb(r: u8, g: u8, b: u8) -> (f64, f64, f64, f64) {
    (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0)
}

/// `bg/elevated`, `border/subtle` (lightened as in popovers) and `text/secondary`.
const BACKGROUND: (f64, f64, f64, f64) = rgb(0x22, 0x22, 0x26);
const BORDER: (f64, f64, f64, f64) = rgb(0x34, 0x34, 0x3A);
const TEXT: (f64, f64, f64, f64) = rgb(0xA1, 0xA1, 0xAA);

/// Where the label goes inside `pane`: bottom right, or bottom left while the pointer is where it
/// would be. All coordinates are from the bottom left of the window.
pub(crate) fn place(pane: NSRect, text_width: f64, pointer: NSPoint) -> NSRect {
    let room = (pane.size.width - GAP * 2.0).max(0.0);
    let width = (text_width + PAD * 2.0).min(MAX_WIDTH).min(room).ceil();
    let y = pane.origin.y + GAP;
    let right = pane.origin.x + pane.size.width - GAP - width;
    let under_pointer = pointer.x >= right - GAP
        && pointer.x <= right + width + GAP
        && pointer.y >= y - GAP
        && pointer.y <= y + HEIGHT + GAP;
    let x = if under_pointer {
        pane.origin.x + GAP
    } else {
        right
    };
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, HEIGHT))
}

define_class!(
    // SAFETY: an `NSView` subclass without `Drop` or instance variables.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheHoverAddress"]
    pub(crate) struct Panel;

    impl Panel {
        /// Clicks and the pointer go to the page underneath.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *const NSView {
            std::ptr::null()
        }
    }
);

pub(crate) struct HoverAddress {
    panel: Retained<Panel>,
    text: Retained<AnyObject>,
}

impl HoverAddress {
    pub(crate) fn new(mtm: MainThreadMarker) -> Option<Self> {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(MAX_WIDTH, HEIGHT));
        // SAFETY: `initWithFrame:` is the designated initialiser of `NSView`.
        let panel: Retained<Panel> = unsafe { msg_send![Panel::alloc(mtm), initWithFrame: frame] };
        let field = AnyClass::get(c"NSTextField")?;
        let font_class = AnyClass::get(c"NSFont")?;
        let empty = NSString::from_str("");
        // SAFETY: documented AppKit calls on the main thread with the argument types they declare;
        // the colours outlive the calls and the views retain what they keep.
        unsafe {
            let text: Option<Retained<AnyObject>> = msg_send![field, labelWithString: &*empty];
            let text = text?;
            let font: Option<Retained<AnyObject>> =
                msg_send![font_class, systemFontOfSize: 11.0_f64];
            if let Some(font) = font {
                let _: () = msg_send![&*text, setFont: &*font];
            }
            if let Some(color) = ns_color_srgb(TEXT) {
                let _: () = msg_send![&*text, setTextColor: &*color];
            }
            // NSLineBreakByTruncatingMiddle keeps both the site and the end of the address.
            let _: () = msg_send![&*text, setLineBreakMode: 5_usize];
            let _: () = msg_send![&*panel, addSubview: &*text];
            let _: () = msg_send![&*panel, setWantsLayer: true];
            let layer: Option<Retained<AnyObject>> = msg_send![&*panel, layer];
            if let Some(layer) = layer {
                let _: () = msg_send![&*layer, setCornerRadius: 6.0_f64];
                let _: () = msg_send![&*layer, setBorderWidth: 1.0_f64];
                if let Some(color) = ns_color_srgb(BACKGROUND) {
                    let color: *const c_void = msg_send![&*color, CGColor];
                    let _: () = msg_send![&*layer, setBackgroundColor: color];
                }
                if let Some(color) = ns_color_srgb(BORDER) {
                    let color: *const c_void = msg_send![&*color, CGColor];
                    let _: () = msg_send![&*layer, setBorderColor: color];
                }
            }
            Some(Self { panel, text })
        }
    }

    /// Show `url` over `pane`, above every view of the window.
    pub(crate) fn show(&self, content: &NSView, pane: NSRect, url: &str, pointer: NSPoint) {
        let value = NSString::from_str(url);
        // SAFETY: documented AppKit calls on the main thread.
        let natural: NSSize = unsafe {
            let _: () = msg_send![&*self.text, setStringValue: &*value];
            msg_send![&*self.text, intrinsicContentSize]
        };
        let frame = place(pane, natural.width, pointer);
        let inner = NSRect::new(
            NSPoint::new(PAD, (HEIGHT - TEXT_HEIGHT) / 2.0),
            NSSize::new((frame.size.width - PAD * 2.0).max(0.0), TEXT_HEIGHT),
        );
        self.panel.setFrame(frame);
        // SAFETY: as above; adding a subview again moves it to the front.
        unsafe {
            let _: () = msg_send![&*self.text, setFrame: inner];
            let _: () = msg_send![content, addSubview: &*self.panel];
        }
        self.panel.setHidden(false);
    }

    pub(crate) fn hide(&self) {
        self.panel.setHidden(true);
    }

    /// Where the label is, while it shows.
    #[cfg(debug_assertions)]
    pub(crate) fn shown_at(&self) -> Option<NSRect> {
        (!self.panel.isHidden()).then(|| self.panel.frame())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane() -> NSRect {
        NSRect::new(NSPoint::new(268.0, 8.0), NSSize::new(924.0, 736.0))
    }

    #[test]
    fn sits_at_the_bottom_right_of_the_page() {
        let at = place(pane(), 200.0, NSPoint::new(500.0, 400.0));
        assert_eq!(
            (at.origin.x, at.origin.y, at.size.width),
            (268.0 + 924.0 - 8.0 - 216.0, 16.0, 216.0)
        );
    }

    #[test]
    fn moves_left_from_under_the_pointer() {
        let at = place(pane(), 200.0, NSPoint::new(1100.0, 25.0));
        assert_eq!(at.origin.x, 276.0);
    }

    #[test]
    fn long_addresses_stop_at_the_limit_and_the_page_edge() {
        let far = NSPoint::new(0.0, 700.0);
        assert_eq!(place(pane(), 4000.0, far).size.width, 420.0);
        let narrow = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(300.0, 300.0));
        assert_eq!(place(narrow, 4000.0, far).size.width, 284.0);
    }
}
