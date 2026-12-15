//! Developer mode (U-17): page views can be inspected with the Web Inspector.
//! Off by default; turned on in Settings > General or for one run with `--developer`.

use objc2::{msg_send, runtime::Bool, sel};
use objc2_foundation::{NSNumber, NSObjectNSKeyValueCoding, NSObjectProtocol, ns_string};
use std::sync::atomic::{AtomicBool, Ordering};
use wry::{WebView, WebViewExtMacOS};

static DEVELOPER_MODE: AtomicBool = AtomicBool::new(false);

/// Whether new page views are built inspectable.
pub fn developer_mode() -> bool {
    DEVELOPER_MODE.load(Ordering::Relaxed)
}

/// Remember the mode for page views built from now on. Returns whether it changed.
pub fn set_developer_mode(on: bool) -> bool {
    DEVELOPER_MODE.swap(on, Ordering::Relaxed) != on
}

/// Make an existing page view inspectable or not, as wry's `with_devtools` does at build time:
/// `isInspectable` (macOS 13.3+) lets Safari's Develop menu attach, and the preference
/// `developerExtrasEnabled` adds "Inspect Element" to the page's menu and lets the Web Inspector open.
pub(crate) fn set_inspectable(wv: &WebView, on: bool) {
    let wk = wv.webview();
    if wk.respondsToSelector(sel!(setInspectable:)) {
        // SAFETY: `setInspectable:` exists (checked above) and takes a BOOL; main thread.
        let _: () = unsafe { msg_send![&*wk, setInspectable: Bool::new(on)] };
    }
    let value = NSNumber::numberWithBool(on);
    // SAFETY: `developerExtrasEnabled` is the WKPreferences key wry sets for `with_devtools`; it takes
    // a boolean number. Called on the main thread.
    unsafe {
        wk.configuration()
            .preferences()
            .setValue_forKey(Some(&value), ns_string!("developerExtrasEnabled"))
    };
}
