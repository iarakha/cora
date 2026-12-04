//! Pure logic: no display, no WebView, no unsafe (docs/03 ADR, NFR-SEC-01).
#![forbid(unsafe_code)]

/// What the address bar should do with the typed text (FR-NAV-01).
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Search(String),
}

/// Classify address-bar input. `None` for blank input.
// ponytail: no IDN/IPv6/port/javascript:/file: policy yet (docs/04 TC-FR-NAV-01-*); add with M1.
pub fn resolve_input(input: &str) -> Option<Target> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with("https://") || s.starts_with("http://") {
        return Some(Target::Url(s.to_owned()));
    }
    let host = s.split(['/', '?', '#']).next().unwrap_or(s);
    let looks_like_host =
        !s.contains(char::is_whitespace) && (host.contains('.') || host.starts_with("localhost"));
    Some(if looks_like_host {
        Target::Url(format!("https://{s}"))
    } else {
        Target::Search(s.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_input() {
        assert_eq!(resolve_input("  "), None);
        assert_eq!(
            resolve_input("http://a.test/x"),
            Some(Target::Url("http://a.test/x".into()))
        );
        assert_eq!(
            resolve_input("cora.app/start"),
            Some(Target::Url("https://cora.app/start".into()))
        );
        assert_eq!(
            resolve_input("localhost:3000"),
            Some(Target::Url("https://localhost:3000".into()))
        );
        assert_eq!(
            resolve_input("rust lang.org"),
            Some(Target::Search("rust lang.org".into()))
        );
        assert_eq!(resolve_input("rust"), Some(Target::Search("rust".into())));
    }
}
