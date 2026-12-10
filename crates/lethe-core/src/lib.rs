//! Pure logic: no display, no WebView, no unsafe (docs/03 ADR, NFR-SEC-01).
#![forbid(unsafe_code)]

pub mod archive;
pub mod backup;
pub mod crash_report;
pub mod https;
pub mod ipc;
pub mod palette;
pub mod passwords;
pub mod permissions;
pub mod profiles;
pub mod qr;
pub mod settings;
pub mod sleep;
pub mod tabs;
pub mod task_stats;
pub mod ui_prefs;
pub mod update;
pub mod x509;

use url::Url;

pub const DEFAULT_HOME_URL: &str = "lethe://newtab/index.html";
pub const MAX_INPUT_LEN: usize = 2048;
pub const DEFAULT_SEARCH_TEMPLATE: &str = "https://www.google.com/search?q={query}";

/// What the address bar should do with the typed text (FR-NAV-01).
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Search(String),
}

/// Classify address-bar input per docs/03 §5.3. Returns `None` if blank, too long, or blocked.
pub fn resolve_input(input: &str) -> Option<Target> {
    let s = input.trim();
    if s.is_empty() || s.len() > MAX_INPUT_LEN {
        return None;
    }
    if let Ok(parsed) = Url::parse(s) {
        return match parsed.scheme() {
            "http" | "https" => Some(Target::Url(parsed.into())),
            // Host:port like "localhost:3000" parses as scheme "localhost" with digits after ':'.
            _ if !s.contains("://")
                && s.split_once(':').is_some_and(|(_, rest)| {
                    rest.split('/')
                        .next()
                        .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                }) =>
            {
                classify_host_or_search(s)
            }
            _ => None,
        };
    }
    classify_host_or_search(s)
}

fn classify_host_or_search(s: &str) -> Option<Target> {
    let host = s.split(['/', '?', '#']).next().unwrap_or(s);
    let host_no_port = host.split(':').next().unwrap_or(host);
    let looks_like_host = !s.contains(char::is_whitespace)
        && (host_no_port.contains('.') || host_no_port.eq_ignore_ascii_case("localhost"));
    if looks_like_host {
        let candidate = format!("https://{s}");
        if let Ok(parsed) = Url::parse(&candidate) {
            return Some(Target::Url(parsed.into()));
        }
    }
    Some(Target::Search(s.to_owned()))
}

/// Whether `input` can be kept as the home page: the Lethe start page or a web address, not words
/// that would be searched for.
pub fn is_home_page(input: &str) -> bool {
    input.trim() == DEFAULT_HOME_URL || matches!(resolve_input(input), Some(Target::Url(_)))
}

/// Resolve user input directly into a navigable HTTP(S) URL using the given search template.
pub fn resolve_to_url(input: &str, search_template: &str) -> Option<String> {
    match resolve_input(input)? {
        Target::Url(url) => Some(url),
        Target::Search(query) => {
            let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
            Some(
                search_template
                    .replace("{query}", &encoded)
                    .replace("{searchTerms}", &encoded),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_page_needs_an_address() {
        for ok in [DEFAULT_HOME_URL, "example.test", "http://localhost:3000/ok"] {
            assert!(is_home_page(ok), "{ok}");
        }
        for bad in ["", "ht!tp:/bad", "two words", "file:///etc/hosts"] {
            assert!(!is_home_page(bad), "{bad}");
        }
    }

    #[test]
    fn classifies_input() {
        assert_eq!(resolve_input("  "), None);
        assert_eq!(
            resolve_input("http://a.test/x"),
            Some(Target::Url("http://a.test/x".into()))
        );
        assert_eq!(
            resolve_input("example.test/start"),
            Some(Target::Url("https://example.test/start".into()))
        );
        assert_eq!(
            resolve_input("localhost:3000"),
            Some(Target::Url("https://localhost:3000/".into()))
        );
        assert_eq!(
            resolve_input("rust lang.org"),
            Some(Target::Search("rust lang.org".into()))
        );
        assert_eq!(resolve_input("rust"), Some(Target::Search("rust".into())));
    }

    #[test]
    fn blocks_unsafe_schemes_and_oversized_input() {
        assert_eq!(resolve_input("javascript:alert(1)"), None);
        assert_eq!(resolve_input("JavaScript:alert(1)"), None);
        assert_eq!(resolve_input("data:text/html,hi"), None);
        assert_eq!(resolve_input("DATA:text/html,hi"), None);
        assert_eq!(resolve_input("file:///etc/passwd"), None);
        assert_eq!(resolve_input("lethe://chrome/index.html"), None);
        assert_eq!(resolve_input(&"a".repeat(MAX_INPUT_LEN + 1)), None);
    }

    #[test]
    fn encodes_search_query_into_url() {
        assert_eq!(
            resolve_to_url("rust & macos", DEFAULT_SEARCH_TEMPLATE).as_deref(),
            Some("https://www.google.com/search?q=rust+%26+macos")
        );
    }

    #[test]
    fn url_input_handles_idn_malformed_ipv6_and_max_length() {
        assert_eq!(
            resolve_input("example.com"),
            Some(Target::Url("https://example.com/".into()))
        );
        assert_eq!(
            resolve_input("lethe browser"),
            Some(Target::Search("lethe browser".into()))
        );
        assert_eq!(resolve_input(""), None);
        assert_eq!(
            resolve_input("http://[::1"),
            Some(Target::Search("http://[::1".into()))
        );
        assert_eq!(
            resolve_input("bücher.de"),
            Some(Target::Url("https://xn--bcher-kva.de/".into()))
        );
        assert_eq!(resolve_input(&"x".repeat(4096)), None);
    }
}
