//! Site icons for the tab sidebar. When a page has loaded, its icon is downloaded once without
//! cookies, made into a 32 px `data:` URL and handed to the app. Showing it again, also after a
//! restart, needs no request, and the sidebar itself never contacts a site.
//!
//! The icon is not fetched from inside the page: after a page's own web view has downloaded it on
//! our behalf, a later Back or Forward can stay unfinished (seen in `m1_verify`).

use crate::{Error, Ev, user_agent};
use block2::RcBlock;
use lethe_core::ipc::TabId;
use objc2::{
    msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSPoint, NSRect, NSSize, NSString,
    NSURL, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use tao::event_loop::EventLoopProxy;
use wry::WebView;

/// Largest icon file read from a site.
const MAX_FILE: usize = 1 << 20;
/// Pixels on each side of the picture that is kept (a 16 pt icon on a Retina screen).
const SIDE: isize = 32;

/// The address of the page's icon: the one it names, else `/favicon.ico` of a web page.
const ADDRESS_SCRIPT: &str = r#"(() => {
  const icon = document.querySelector('link[rel~="icon"], link[rel="shortcut icon"]');
  if (icon && icon.href) return icon.href;
  return (location.protocol === 'http:' || location.protocol === 'https:')
    ? location.origin + '/favicon.ico'
    : '';
})()"#;

/// The answer arrives as `Ev::FaviconChanged`, with `None` when there is no readable icon.
pub(crate) fn fetch(view: &WebView, tab: TabId, tx: EventLoopProxy<Ev>) -> Result<(), Error> {
    view.evaluate_script_with_callback(ADDRESS_SCRIPT, move |raw| {
        let address = serde_json::from_str::<String>(&raw).unwrap_or_default();
        if is_web_address(&address) {
            download(&address, tab, tx.clone());
        } else {
            let favicon = small_data_url(&address);
            let _ = tx.send_event(Ev::FaviconChanged { tab, favicon });
        }
    })?;
    Ok(())
}

fn is_web_address(address: &str) -> bool {
    (address.starts_with("https://") || address.starts_with("http://")) && address.len() <= 2048
}

/// An icon the page carries itself, if it is a picture small enough to keep.
fn small_data_url(address: &str) -> Option<String> {
    (address.starts_with("data:image/") && address.len() <= lethe_core::tabs::MAX_SAVED_ICON)
        .then(|| address.to_owned())
}

/// A request of its own: no cookies, nothing written to disk, and the same name as the page load.
fn download(address: &str, tab: TabId, tx: EventLoopProxy<Ev>) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
        return;
    };
    let done = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
            // SAFETY: Foundation passes nil or objects valid for the duration of the handler.
            let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
            let ok = response
                .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                .is_some_and(|r| r.statusCode() == 200);
            let favicon = data
                .filter(|d| ok && d.len() <= MAX_FILE)
                .and_then(small_png);
            let _ = tx.send_event(Ev::FaviconChanged { tab, favicon });
        },
    );
    let request = NSMutableURLRequest::requestWithURL(&url);
    request.setValue_forHTTPHeaderField(
        Some(&NSString::from_str(user_agent::safari())),
        &NSString::from_str("User-Agent"),
    );
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setTimeoutIntervalForRequest(15.0);
    let session = NSURLSession::sessionWithConfiguration(&configuration);
    // SAFETY: the handler only captures a `Send` proxy, so it may run on the session's queue.
    let task = unsafe { session.dataTaskWithRequest_completionHandler(&request, &done) };
    task.resume();
    session.finishTasksAndInvalidate();
}

/// Draw whatever picture format the file holds (ICO, PNG, SVG, ...) into a small PNG.
fn small_png(file: &NSData) -> Option<String> {
    let images = AnyClass::get(c"NSImage")?;
    let reps = AnyClass::get(c"NSBitmapImageRep")?;
    let contexts = AnyClass::get(c"NSGraphicsContext")?;
    let dictionaries = AnyClass::get(c"NSDictionary")?;
    let colour_space = NSString::from_str("NSDeviceRGBColorSpace");
    let square = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(SIDE as f64, SIDE as f64),
    );
    // SAFETY: documented AppKit calls on objects made here, so no other thread sees them; each
    // result that may be nil is checked. The drawing context is this thread's own and is restored.
    unsafe {
        let image: Allocated<AnyObject> = msg_send![images, alloc];
        let image: Option<Retained<AnyObject>> = msg_send![image, initWithData: file];
        let image = image?;
        let rep: Allocated<AnyObject> = msg_send![reps, alloc];
        let rep: Option<Retained<AnyObject>> = msg_send![
            rep,
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
            pixelsWide: SIDE,
            pixelsHigh: SIDE,
            bitsPerSample: 8_isize,
            samplesPerPixel: 4_isize,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: &*colour_space,
            bytesPerRow: 0_isize,
            bitsPerPixel: 0_isize
        ];
        let rep = rep?;
        let context: Option<Retained<AnyObject>> =
            msg_send![contexts, graphicsContextWithBitmapImageRep: &*rep];
        let context = context?;
        let _: () = msg_send![contexts, saveGraphicsState];
        let _: () = msg_send![contexts, setCurrentContext: &*context];
        let _: () = msg_send![&*image, drawInRect: square];
        let _: () = msg_send![&*context, flushGraphics];
        let _: () = msg_send![contexts, restoreGraphicsState];
        let none: Option<Retained<AnyObject>> = msg_send![dictionaries, dictionary];
        // 4 is `NSBitmapImageFileTypePNG`.
        let png: Option<Retained<NSData>> =
            msg_send![&*rep, representationUsingType: 4_usize, properties: &*none?];
        let text: Retained<NSString> = msg_send![&*png?, base64EncodedStringWithOptions: 0_usize];
        small_data_url(&format!("data:image/png;base64,{text}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 x 1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn pictures_of_several_kinds_become_small_png() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="red"/></svg>"#;
        for file in [PNG, svg.as_slice()] {
            let url = small_png(&NSData::with_bytes(file)).unwrap_or_default();
            assert!(url.starts_with("data:image/png;base64,"), "{url}");
        }
        assert_eq!(small_png(&NSData::with_bytes(b"<html>not a picture")), None);
    }

    #[test]
    fn only_web_addresses_are_downloaded_and_only_small_pictures_kept() {
        assert!(is_web_address("https://example.com/favicon.ico"));
        assert!(!is_web_address("javascript:alert(1)"));
        assert!(!is_web_address("file:///etc/hosts"));
        assert!(small_data_url("data:image/png;base64,AAA").is_some());
        assert_eq!(small_data_url("data:text/html,<script>"), None);
        let huge = format!("data:image/png;base64,{}", "A".repeat(20_000));
        assert_eq!(small_data_url(&huge), None);
    }
}
