//! Stopping plain HTTP before it is sent (FR-NAV-07). The navigation delegate asks here; the app
//! then upgrades the address or shows the warning page.

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

static ENABLED: AtomicBool = AtomicBool::new(true);

thread_local! {
    /// Hosts the user chose to continue to, until quit: (normal windows, private windows).
    static ALLOWED: RefCell<(HashSet<String>, HashSet<String>)> = RefCell::default();
}

/// The "HTTPS first" setting.
pub fn set_https_first(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
}

/// Remember that the user continued to this address.
pub fn allow_http(url: &str, private: bool) {
    if let Some(host) = host_of(url) {
        ALLOWED.with(|allowed| {
            let mut allowed = allowed.borrow_mut();
            if private {
                allowed.1.insert(host);
            } else {
                allowed.0.insert(host);
            }
        });
    }
}

/// Private choices end with the last private window.
pub fn forget_private_http() {
    ALLOWED.with(|allowed| allowed.borrow_mut().1.clear());
}

/// Whether this main-frame address must not be loaded as it is.
pub(crate) fn must_stop(url: &str, private: bool) -> bool {
    ENABLED.load(Ordering::Relaxed)
        && url.starts_with("http://")
        && !lethe_core::https::plain_http_expected(url)
        && host_of(url).is_some_and(|host| {
            ALLOWED.with(|allowed| {
                let allowed = allowed.borrow();
                !if private { &allowed.1 } else { &allowed.0 }.contains(&host)
            })
        })
}
