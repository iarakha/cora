//! The one network request Lethe makes on its own account, and only when the user presses
//! "Check for update" (FR-SET-07, NFR-SEC-02): read the latest release. No cookies, no identifiers.

use crate::Ev;
use block2::RcBlock;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSString, NSURL, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration,
};
use tao::event_loop::EventLoopProxy;

/// Largest answer read from the release endpoint.
const MAX_BODY: usize = 1 << 20;

/// Fetch `url`; the answer arrives as `Ev::LatestRelease` with the HTTP status (0 when the
/// server could not be reached).
pub(crate) fn fetch(url: &str, tx: EventLoopProxy<Ev>) -> bool {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return false;
    };
    let done = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
            // SAFETY: Foundation passes nil or objects valid for the duration of the handler.
            let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
            let status = response
                .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                .map_or(0, |r| u16::try_from(r.statusCode()).unwrap_or(0));
            let body = data
                .filter(|d| d.len() <= MAX_BODY)
                .map(|d| String::from_utf8_lossy(&d.to_vec()).into_owned())
                .unwrap_or_default();
            let _ = tx.send_event(Ev::LatestRelease { status, body });
        },
    );
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setTimeoutIntervalForRequest(15.0);
    let session = NSURLSession::sessionWithConfiguration(&configuration);
    // SAFETY: the handler only captures a `Send` proxy, so it may run on the session's queue.
    let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &done) };
    task.resume();
    session.finishTasksAndInvalidate();
    true
}
