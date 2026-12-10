//! Printing a page (FR-MENU-01). `window.print()` does nothing in WKWebView, so this runs
//! AppKit's print operation for the view, as a sheet on its window.

use objc2_app_kit::{NSPrintInfo, NSView};
use objc2_foundation::NSCopying;
use wry::{WebView, WebViewExtMacOS};

pub(crate) fn print(view: &WebView) -> bool {
    run(view, None)
}

/// `to_file` skips the panel and writes a PDF there (used by the automated check).
pub(crate) fn run(view: &WebView, to_file: Option<&std::path::Path>) -> bool {
    use objc2_app_kit::{NSPrintJobSavingURL, NSPrintSaveJob};
    use objc2_foundation::{NSString, NSURL};

    let webview = view.webview();
    let Some(window) = webview.window() else {
        return false;
    };
    let info = NSPrintInfo::sharedPrintInfo().copy();
    if let Some(path) = to_file.and_then(std::path::Path::to_str) {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        // SAFETY: the documented save-to-file settings, with the value type each key expects.
        unsafe {
            info.setJobDisposition(NSPrintSaveJob);
            info.dictionary().insert(NSPrintJobSavingURL, url.as_ref());
        }
    }
    // SAFETY: main thread; the operation retains what it needs.
    let operation = unsafe { webview.printOperationWithPrintInfo(&info) };
    // Without a frame the print view is empty and the job produces blank pages.
    if let Some(print_view) = operation.view() {
        let view: &NSView = &webview;
        let bounds = view.bounds();
        print_view.setFrame(bounds);
    }
    operation.setShowsPrintPanel(to_file.is_none());
    operation.setShowsProgressPanel(to_file.is_none());
    // SAFETY: no delegate or context; the sheet runs on the view's own window.
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
    true
}
