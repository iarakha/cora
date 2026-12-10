//! Split view (FR-ADV-01): the draggable divider in the gap between the two page cards, and the
//! watcher that tells the app where the mouse went down, so clicking inside a pane focuses it.
//! Pages have no channel to the app, so both are native.

use crate::Ev;
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::{cell::Cell, ptr::NonNull, sync::Once};
use tao::{event_loop::EventLoopProxy, window::WindowId};

/// Neither pane gets narrower than this.
pub(crate) const MIN_PANE_W: f64 = 320.0;

/// Width of the left pane for a ratio, out of the `room` the two panes share.
pub(crate) fn left_width(room: f64, ratio_pct: u16) -> f64 {
    (room * f64::from(ratio_pct) / 100.0)
        .round()
        .clamp(MIN_PANE_W, (room - MIN_PANE_W).max(MIN_PANE_W))
}

/// The ratio that gives the left pane `width` points.
pub(crate) fn ratio_for(room: f64, width: f64) -> u16 {
    if room <= MIN_PANE_W * 2.0 {
        return 50;
    }
    let width = width.clamp(MIN_PANE_W, room - MIN_PANE_W);
    // Between 1 and 99 because both panes keep a minimum width.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ratio = (width / room * 100.0).round() as u16;
    ratio
}

pub(crate) struct DividerIvars {
    window: WindowId,
    tx: EventLoopProxy<Ev>,
    hover: Cell<bool>,
    dragging: Cell<bool>,
}

define_class!(
    // SAFETY: an `NSView` subclass without `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheSplitDivider"]
    #[ivars = DividerIvars]
    pub(crate) struct Divider;

    impl Divider {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: &AnyObject) -> Bool {
            Bool::YES
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn can_move_window(&self) -> Bool {
            Bool::NO
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            let Some(cursor_class) = AnyClass::get(c"NSCursor") else {
                return;
            };
            // SAFETY: standard AppKit calls on the main thread; the cursor is a shared instance.
            unsafe {
                let cursor: Option<Retained<AnyObject>> =
                    msg_send![cursor_class, resizeLeftRightCursor];
                if let Some(cursor) = cursor {
                    let bounds: NSRect = msg_send![self, bounds];
                    let _: () = msg_send![self, addCursorRect: bounds, cursor: &*cursor];
                }
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &AnyObject) {
            self.ivars().hover.set(true);
            self.redraw();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &AnyObject) {
            self.ivars().hover.set(false);
            self.redraw();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &AnyObject) {
            // SAFETY: `clickCount` is valid for a mouse-down event.
            let clicks: isize = unsafe { msg_send![event, clickCount] };
            if clicks >= 2 {
                self.send(None);
            } else {
                self.ivars().dragging.set(true);
                self.redraw();
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &AnyObject) {
            if self.ivars().dragging.get() {
                // SAFETY: `locationInWindow` is valid for a mouse event.
                let at: NSPoint = unsafe { msg_send![event, locationInWindow] };
                self.send(Some(at.x));
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &AnyObject) {
            self.ivars().dragging.set(false);
            self.redraw();
        }

        /// A 1 pt line in the accent colour while the pointer is on the divider or dragging it.
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if !self.ivars().hover.get() && !self.ivars().dragging.get() {
                return;
            }
            let (Some(color), Some(path)) = (
                crate::appearance::accent_color(),
                AnyClass::get(c"NSBezierPath"),
            ) else {
                return;
            };
            // SAFETY: drawing calls inside `drawRect:`, where a graphics context is current.
            unsafe {
                let bounds: NSRect = msg_send![self, bounds];
                let line = NSRect::new(
                    NSPoint::new((bounds.size.width / 2.0).floor(), 0.0),
                    NSSize::new(1.0, bounds.size.height),
                );
                let _: () = msg_send![&*color, setFill];
                let _: () = msg_send![path, fillRect: line];
            }
        }
    }
);

impl Divider {
    pub(crate) fn new(
        mtm: MainThreadMarker,
        window: WindowId,
        tx: EventLoopProxy<Ev>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DividerIvars {
            window,
            tx,
            hover: Cell::new(false),
            dragging: Cell::new(false),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        // SAFETY: the designated initializer of `NSView`.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.watch_hover();
        this
    }

    fn watch_hover(&self) {
        let Some(class) = AnyClass::get(c"NSTrackingArea") else {
            return;
        };
        // MouseEnteredAndExited | ActiveInKeyWindow | InVisibleRect (the rect is then ignored).
        let options: usize = 0x01 | 0x20 | 0x200;
        let none: Option<&AnyObject> = None;
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        // SAFETY: `alloc` followed by the designated initializer; the owner is this view, which
        // also holds the area, so it cannot outlive its owner.
        unsafe {
            let area: *mut AnyObject = msg_send![class, alloc];
            let area: *mut AnyObject = msg_send![
                area,
                initWithRect: rect,
                options: options,
                owner: self,
                userInfo: none
            ];
            if let Some(area) = Retained::from_raw(area) {
                let _: () = msg_send![self, addTrackingArea: &*area];
            }
        }
    }

    fn redraw(&self) {
        // SAFETY: plain AppKit setter on the main thread.
        let _: () = unsafe { msg_send![self, setNeedsDisplay: true] };
    }

    fn send(&self, x: Option<f64>) {
        let ivars = self.ivars();
        let _ = ivars.tx.send_event(Ev::SplitDivider {
            window: ivars.window,
            x,
        });
    }
}

/// Report every mouse-down of this process as `Ev::PointerDown`; the event itself is untouched.
/// Installed once and kept for the life of the process.
pub(crate) fn watch_mouse_down(tx: EventLoopProxy<Ev>) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let Some(class) = AnyClass::get(c"NSEvent") else {
            return;
        };
        let handler = RcBlock::new(move |event: NonNull<AnyObject>| -> *mut AnyObject {
            // SAFETY: AppKit hands the monitor a live event.
            let (window, at) = unsafe {
                let event = event.as_ref();
                let window: *mut AnyObject = msg_send![event, window];
                let at: NSPoint = msg_send![event, locationInWindow];
                (window, at)
            };
            if !window.is_null() {
                let _ = tx.send_event(Ev::PointerDown {
                    ns_window: window as usize,
                    x: at.x,
                    y: at.y,
                });
            }
            event.as_ptr()
        });
        // LeftMouseDown | RightMouseDown.
        let mask: u64 = (1 << 1) | (1 << 3);
        // SAFETY: the block has the signature `NSEvent *(^)(NSEvent *)`; AppKit copies it.
        let _monitor: Option<Retained<AnyObject>> = unsafe {
            msg_send![class, addLocalMonitorForEventsMatchingMask: mask, handler: &*handler]
        };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_keep_a_minimum_width() {
        assert_eq!(left_width(1000.0, 50), 500.0);
        assert_eq!(left_width(1000.0, 10), MIN_PANE_W);
        assert_eq!(left_width(1000.0, 90), 1000.0 - MIN_PANE_W);
        // Exactly two minimum panes: no room to move.
        assert_eq!(left_width(640.0, 80), MIN_PANE_W);
        assert_eq!(ratio_for(1000.0, 400.0), 40);
        assert_eq!(ratio_for(1000.0, 0.0), 32);
        assert_eq!(ratio_for(1000.0, 5000.0), 68);
        assert_eq!(ratio_for(600.0, 100.0), 50);
    }
}
