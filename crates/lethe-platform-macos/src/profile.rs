//! Per-profile website data (FR-SET-10). WebKit keeps cookies, local storage and caches in a
//! data store; a profile other than the default gets its own persistent store, named by a
//! 16-byte id. That needs macOS 14 or later: on older systems wry silently falls back to the
//! shared default store, so the app refuses to create profiles there instead of pretending.
#![forbid(unsafe_code)]

use std::sync::Mutex;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtDarwin, WebViewExtDarwin};

/// Data store used by every normal content view. `None` means WebKit's default store.
static PROFILE_STORE: Mutex<Option<[u8; 16]>> = Mutex::new(None);

pub fn set_profile_data_store(id: Option<[u8; 16]>) {
    if let Ok(mut guard) = PROFILE_STORE.lock() {
        *guard = id;
    }
}

pub(crate) fn current_profile_data_store() -> Option<[u8; 16]> {
    PROFILE_STORE.lock().ok().and_then(|g| *g)
}

/// Apply the active profile's data store to a content view that is not private.
pub(crate) fn with_profile_store(
    builder: WebViewBuilder<'_>,
    incognito: bool,
) -> WebViewBuilder<'_> {
    match current_profile_data_store() {
        Some(id) if !incognito => builder.with_data_store_identifier(id),
        _ => builder,
    }
}

/// Major macOS version from `sw_vers`, or `None` when it cannot be read.
pub fn macos_major_version() -> Option<u32> {
    let out = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    parse_major(&String::from_utf8_lossy(&out.stdout))
}

fn parse_major(text: &str) -> Option<u32> {
    text.trim().split('.').next()?.parse().ok()
}

/// Whether this macOS can keep a separate website data store per profile.
pub fn profiles_supported() -> bool {
    macos_major_version().is_some_and(|v| v >= 14)
}

/// Delete a profile's website data. The store must not be in use (the profile is not active).
/// Runs on the main thread; the result is logged because WebKit answers asynchronously.
pub fn remove_profile_data_store(id: [u8; 16]) {
    WebView::remove_data_store(&id, |result| match result {
        Ok(()) => tracing::info!("profile data store removed"),
        Err(e) => tracing::warn!(%e, "profile data store not removed"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_major_versions() {
        assert_eq!(parse_major("14.5\n"), Some(14));
        assert_eq!(parse_major("26.0.1"), Some(26));
        assert_eq!(parse_major("garbage"), None);
        assert_eq!(parse_major(""), None);
    }

    #[test]
    fn store_choice_round_trips() {
        set_profile_data_store(Some([7; 16]));
        assert_eq!(current_profile_data_store(), Some([7; 16]));
        set_profile_data_store(None);
        assert_eq!(current_profile_data_store(), None);
    }
}
