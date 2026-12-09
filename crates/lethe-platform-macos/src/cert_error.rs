//! Local error & certificate-error interstitials (FR-ERR-01, FR-ERR-02, FR-SEC-05).
//! This module generates static/escaped local HTML and classifies OS error codes;
//! it never overrides TLS trust itself.
#![forbid(unsafe_code)]

pub const CERT_ERROR_BACK_URL: &str = "lethe://cert-error/back";
pub const CERT_ERROR_ADVANCED_URL: &str = "lethe://cert-error/advanced";
pub const CERT_ERROR_PROCEED_URL: &str = "lethe://cert-error/proceed";
pub const ERR_RETRY_URL: &str = "lethe://err/retry";
pub const ERR_BACK_URL: &str = "lethe://err/back";

/// Static local interstitial; never interpolate a failed URL or load its resources.
pub const CERT_ERROR_HTML: &str = r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Connection not private</title>
<main>
<h1>Connection not private</h1>
<p>This site’s certificate could not be verified. Lethe blocked the connection.</p>
<a href="lethe://cert-error/back">Go back</a>
</main>
</html>"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NoInternet,
    PageNotFound,
    UnreachableHost,
    Certificate,
    Crashed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorAction {
    Retry,
    Back,
    CertAdvanced,
    CertProceed,
}

/// Match only Foundation's explicit server-certificate navigation errors.
pub fn is_server_certificate_error(domain: &str, code: isize) -> bool {
    // NSURLError.h: NotYetValid, HasUnknownRoot, Untrusted, HasBadDate.
    domain == "NSURLErrorDomain" && matches!(code, -1204..=-1201)
}

/// Classify a WebKit / NSURLError navigation failure into a Lethe error page kind.
/// Returns `None` for intentional cancellations and WebKit policy-interrupt errors.
pub fn classify_url_error(domain: &str, code: isize) -> Option<ErrorKind> {
    if is_server_certificate_error(domain, code) {
        return Some(ErrorKind::Certificate);
    }
    if domain == "NSURLErrorDomain" {
        return match code {
            -999 => None, // NSURLErrorCancelled
            -1009 | -1005 => Some(ErrorKind::NoInternet),
            _ => Some(ErrorKind::UnreachableHost),
        };
    }
    if domain == "WebKitErrorDomain" && code == 102 {
        // FrameLoadInterruptedByPolicyChange (e.g. cancelled 404 or download).
        return None;
    }
    None
}

/// Parse an error-page action link when the active tab is currently showing a local error page.
pub fn parse_error_action(url: &str) -> Option<ErrorAction> {
    match url {
        ERR_RETRY_URL => Some(ErrorAction::Retry),
        ERR_BACK_URL | CERT_ERROR_BACK_URL => Some(ErrorAction::Back),
        CERT_ERROR_ADVANCED_URL => Some(ErrorAction::CertAdvanced),
        CERT_ERROR_PROCEED_URL => Some(ErrorAction::CertProceed),
        _ => None,
    }
}

pub fn extract_host(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| raw_url.to_owned())
}

pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

const TOKENS_CSS: &str = include_str!("../../../chrome/tokens.css");

fn error_icon_svg(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::NoInternet => {
            r#"<svg class="err-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 20h.01"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/><path d="M5 12.859a10 10 0 0 1 5.17-2.69"/><path d="M10.71 5.05A16 16 0 0 1 22.58 9"/><path d="M1.42 9a15.91 15.91 0 0 1 4.7-2.88"/><path d="M19 12.859a10 10 0 0 0-2.007-1.523"/><path d="m2 2 20 20"/></svg>"#
        }
        ErrorKind::PageNotFound | ErrorKind::UnreachableHost => {
            r#"<svg class="err-icon" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="M2 12h20"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z"/></svg>"#
        }
        ErrorKind::Certificate => {
            r#"<svg class="err-icon warning" viewBox="0 0 24 24" aria-hidden="true"><path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/><path d="M12 9v4"/><path d="M12 17h.01"/></svg>"#
        }
        ErrorKind::Crashed => {
            r#"<svg class="err-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/></svg>"#
        }
    }
}

/// Render a local dark-theme error page with strict CSP (`default-src 'none'`, no scripts).
pub fn render_error_html(
    kind: ErrorKind,
    failed_url: &str,
    can_go_back: bool,
    advanced: bool,
) -> String {
    let host = escape_html(&extract_host(failed_url));
    let icon_svg = error_icon_svg(kind);
    let (badge_class, badge_label, title, body, actions, adv_block) = match kind {
        ErrorKind::NoInternet => (
            "neutral",
            "Offline",
            "No internet connection",
            "Check your Wi-Fi or network cable and try again.",
            format!(r#"<a class="btn primary" href="{ERR_RETRY_URL}">Retry</a>"#),
            String::new(),
        ),
        ErrorKind::PageNotFound => {
            let back_btn = if can_go_back {
                format!(r#"<a class="btn ghost" href="{ERR_BACK_URL}">Go back</a>"#)
            } else {
                r#"<span class="btn ghost disabled" aria-disabled="true">Go back</span>"#.into()
            };
            (
                "neutral",
                "404",
                "Page not found",
                "The requested page could not be found on this server.",
                format!(r#"<a class="btn primary" href="{ERR_RETRY_URL}">Retry</a>{back_btn}"#),
                String::new(),
            )
        }
        ErrorKind::UnreachableHost => {
            let back_btn = if can_go_back {
                format!(r#"<a class="btn ghost" href="{ERR_BACK_URL}">Go back</a>"#)
            } else {
                r#"<span class="btn ghost disabled" aria-disabled="true">Go back</span>"#.into()
            };
            (
                "neutral",
                "Unreachable",
                "This site can’t be reached",
                "The server could not be found or took too long to respond.",
                format!(r#"<a class="btn primary" href="{ERR_RETRY_URL}">Retry</a>{back_btn}"#),
                String::new(),
            )
        }
        ErrorKind::Certificate => {
            let adv = if advanced {
                format!(
                    r#"<div class="advanced-box"><p>The certificate presented by <span class="host-inline">{host}</span> is not trusted by macOS. Attackers might be able to read or alter data sent to this site.</p><a class="btn danger" href="{CERT_ERROR_PROCEED_URL}">Proceed to {host} (unsafe)</a></div>"#
                )
            } else {
                String::new()
            };
            (
                "warning",
                "Certificate error",
                "Connection not private",
                "This site’s certificate could not be verified. Lethe blocked the connection.",
                format!(
                    r#"<a class="btn primary" href="{CERT_ERROR_BACK_URL}">Go back</a><a class="btn ghost" href="{CERT_ERROR_ADVANCED_URL}">Advanced</a>"#
                ),
                adv,
            )
        }
        ErrorKind::Crashed => (
            "neutral",
            "Tab crashed",
            "Aw, this tab stopped responding",
            "The web content process ended unexpectedly. Reload to restore the page.",
            format!(r#"<a class="btn primary" href="{ERR_RETRY_URL}">Reload</a>"#),
            String::new(),
        ),
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
{TOKENS_CSS}
  * {{ box-sizing: border-box; }}
  html, body {{
    margin: 0;
    height: 100%;
    color-scheme: dark;
    background: var(--color-bg-base);
    color: var(--color-text-primary);
    font-family: var(--font-sans);
    font-size: var(--text-body-size);
    line-height: var(--text-body-line);
    font-weight: var(--text-body-weight);
    -webkit-font-smoothing: antialiased;
  }}
  body {{ display: flex; align-items: center; justify-content: center; padding: var(--space-xl); }}
  .card {{
    width: 100%;
    max-width: 480px;
    padding: var(--space-xl);
    border: 1px solid var(--color-border-subtle);
    border-radius: var(--radius-lg);
    background: var(--color-bg-sidebar);
  }}
  .err-head {{ display: flex; align-items: center; gap: var(--space-sm); margin-bottom: var(--space-md); }}
  .err-icon {{
    width: 20px;
    height: 20px;
    flex-shrink: 0;
    fill: none;
    stroke: var(--color-text-secondary);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }}
  .err-icon.warning {{ stroke: var(--color-state-warning); }}
  .badge {{
    display: inline-block;
    padding: var(--space-2xs) var(--space-sm);
    border-radius: var(--radius-full);
    font-size: var(--text-caption-size);
    line-height: var(--text-caption-line);
    font-weight: var(--text-caption-weight);
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }}
  .badge.neutral {{ background: var(--color-bg-elevated); color: var(--color-text-secondary); }}
  .badge.warning {{ background: var(--color-warning-tint); color: var(--color-state-warning); }}
  h1 {{
    margin: 0 0 var(--space-sm);
    font-size: var(--text-heading-size);
    line-height: var(--text-heading-line);
    font-weight: var(--text-heading-weight);
    color: var(--color-text-primary);
  }}
  .host {{
    margin: 0 0 var(--space-md);
    font-size: var(--text-body-size);
    line-height: var(--text-body-line);
    color: var(--color-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }}
  p {{ margin: 0 0 var(--space-lg); color: var(--color-text-secondary); }}
  .actions {{ display: flex; flex-wrap: wrap; gap: var(--space-sm); }}
  .btn {{
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 32px;
    padding: 0 var(--space-lg);
    border-radius: var(--radius-md);
    font-size: var(--text-body-size);
    line-height: var(--text-body-line);
    font-weight: var(--text-body-medium-weight);
    text-decoration: none;
    cursor: pointer;
  }}
  .btn:focus-visible {{
    outline: 2px solid var(--color-focus-ring);
    outline-offset: 2px;
  }}
  .btn.primary {{ background: var(--color-accent-default); color: var(--color-text-on-accent); }}
  .btn.ghost {{ border: 1px solid var(--color-border-control); color: var(--color-text-primary); background: transparent; }}
  .btn.ghost.disabled {{ opacity: 0.4; pointer-events: none; }}
  .btn.danger {{ border: 1px solid var(--color-state-danger); color: var(--color-state-danger); background: var(--color-danger-tint); }}
  .advanced-box {{
    margin-top: var(--space-lg);
    padding: var(--space-md);
    border-radius: var(--radius-md);
    border: 1px solid var(--color-border-control);
    background: var(--color-bg-base);
  }}
  .advanced-box p {{ margin-bottom: var(--space-md); font-size: var(--text-body-size); line-height: var(--text-body-line); }}
  .host-inline {{ word-break: break-all; color: var(--color-text-primary); }}
</style>
<main class="card">
  <div class="err-head">{icon_svg}<span class="badge {badge_class}">{badge_label}</span></div>
  <h1>{title}</h1>
  <div class="host" title="{host}">{host}</div>
  <p>{body}</p>
  <div class="actions">{actions}</div>
  {adv_block}
</main>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_offers_only_a_local_back_action() {
        let page = CERT_ERROR_HTML;
        assert!(page.contains("<h1>Connection not private</h1>"));
        assert!(page.contains("default-src 'none'; base-uri 'none'; form-action 'none'"));
        assert!(page.contains(&format!(r#"<a href="{CERT_ERROR_BACK_URL}">Go back</a>"#)));
        assert_eq!(page.matches("href=").count(), 1);
        assert!(!page.contains("<script"));
    }

    #[test]
    fn only_explicit_server_certificate_errors_get_the_interstitial() {
        let domain = "NSURLErrorDomain";
        for code in [-1201, -1202, -1203, -1204] {
            assert!(is_server_certificate_error(domain, code), "{code}");
        }
        for code in [-999, -1001, -1003, -1004, -1009, -1200, -1205, -1206] {
            assert!(!is_server_certificate_error(domain, code), "{code}");
        }
        assert!(!is_server_certificate_error("WKErrorDomain", -1202));
    }

    #[test]
    fn classifies_offline_unreachable_and_cert_errors() {
        assert_eq!(
            classify_url_error("NSURLErrorDomain", -1009),
            Some(ErrorKind::NoInternet)
        );
        assert_eq!(
            classify_url_error("NSURLErrorDomain", -1003),
            Some(ErrorKind::UnreachableHost)
        );
        assert_eq!(
            classify_url_error("NSURLErrorDomain", -1202),
            Some(ErrorKind::Certificate)
        );
        assert_eq!(classify_url_error("NSURLErrorDomain", -999), None);
        assert_eq!(classify_url_error("WebKitErrorDomain", 102), None);
    }

    #[test]
    fn rendered_error_pages_escape_host_and_have_no_scripts() {
        let html = render_error_html(
            ErrorKind::Certificate,
            "https://<script>alert(1)</script>.example/",
            true,
            true,
        );
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains(CERT_ERROR_BACK_URL));
        assert!(html.contains(CERT_ERROR_ADVANCED_URL));
        assert!(html.contains(CERT_ERROR_PROCEED_URL));

        let offline =
            render_error_html(ErrorKind::NoInternet, "https://example.com/", false, false);
        assert!(offline.contains(ERR_RETRY_URL));

        let not_found = render_error_html(
            ErrorKind::PageNotFound,
            "https://example.com/missing",
            true,
            false,
        );
        assert!(not_found.contains(ERR_RETRY_URL));
        assert!(not_found.contains(ERR_BACK_URL));
        assert!(not_found.contains("--color-border-control"));
        assert!(not_found.contains("--color-focus-ring"));
        assert!(not_found.contains(r#"class="err-icon""#));
    }
}
