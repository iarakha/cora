//! What a page is told about the browser. A bare WKWebView sends a user agent that ends after
//! "(KHTML, like Gecko)", and sites such as Google answer an unknown browser with an old, simple
//! page. Lethe renders with the system WebKit, so it says what Safari on this Mac says: no more
//! and no less to tell visitors apart.
#![forbid(unsafe_code)]

use objc2_foundation::{NSBundle, NSString};
use std::sync::OnceLock;

/// Used when Safari's version cannot be read.
const FALLBACK_VERSION: &str = "26.0";

/// The user agent of every web page tab.
pub(crate) fn safari() -> &'static str {
    static USER_AGENT: OnceLock<String> = OnceLock::new();
    USER_AGENT.get_or_init(|| format_user_agent(installed_safari_version().as_deref()))
}

fn installed_safari_version() -> Option<String> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str("/Applications/Safari.app"))?;
    let key = NSString::from_str("CFBundleShortVersionString");
    let value = bundle.objectForInfoDictionaryKey(&key)?;
    Some(value.downcast::<NSString>().ok()?.to_string())
}

/// Safari reports `major.minor` and keeps the macOS part frozen at 10_15_7.
fn format_user_agent(version: Option<&str>) -> String {
    let version = version
        .map(str::trim)
        .filter(|v| {
            v.split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
        .unwrap_or(FALLBACK_VERSION);
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or(FALLBACK_VERSION);
    let minor = parts.next().unwrap_or("0");
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
         (KHTML, like Gecko) Version/{major}.{minor} Safari/605.1.15"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version_of(user_agent: &str) -> &str {
        user_agent
            .split_once("Version/")
            .and_then(|(_, rest)| rest.split_once(" Safari/605.1.15"))
            .map_or("", |(version, _)| version)
    }

    #[test]
    fn reports_major_and_minor_like_safari() {
        assert_eq!(version_of(&format_user_agent(Some("26.6.2"))), "26.6");
        assert_eq!(version_of(&format_user_agent(Some("18"))), "18.0");
    }

    #[test]
    fn falls_back_when_the_version_is_unusable() {
        for bad in [None, Some(""), Some("beta"), Some("26.\r\nX-Other: 1")] {
            assert_eq!(version_of(&format_user_agent(bad)), FALLBACK_VERSION);
        }
    }
}
