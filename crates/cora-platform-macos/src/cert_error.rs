//! Local error & certificate-error interstitials (FR-ERR-01, FR-ERR-02, FR-SEC-05).
//! This module generates static/escaped local HTML and classifies OS error codes;
//! it never overrides TLS trust itself.
#![forbid(unsafe_code)]

pub const CERT_ERROR_BACK_URL: &str = "cora://cert-error/back";
pub const CERT_ERROR_ADVANCED_URL: &str = "cora://cert-error/advanced";
pub const CERT_ERROR_PROCEED_URL: &str = "cora://cert-error/proceed";
pub const ERR_RETRY_URL: &str = "cora://err/retry";
pub const ERR_BACK_URL: &str = "cora://err/back";

/// Static local interstitial; never interpolate a failed URL or load its resources.
pub const CERT_ERROR_HTML: &str = r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Connection not private</title>
<main>
<h1>Connection not private</h1>
<p>This site’s certificate could not be verified. Cora blocked the connection.</p>
<a href="cora://cert-error/back">Go back</a>
</main>
</html>"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NoInternet,
    PageNotFound,
    UnreachableHost,
    Certificate,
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

/// Classify a WebKit / NSURLError navigation failure into a Cora error page kind.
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

/// Render a local dark-theme error page with strict CSP (`default-src 'none'`, no scripts).
pub fn render_error_html(
    kind: ErrorKind,
    failed_url: &str,
    can_go_back: bool,
    advanced: bool,
) -> String {
    let host = escape_html(&extract_host(failed_url));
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
                "This site’s certificate could not be verified. Cora blocked the connection.",
                format!(
                    r#"<a class="btn primary" href="{CERT_ERROR_BACK_URL}">Go back</a><a class="btn ghost" href="{CERT_ERROR_ADVANCED_URL}">Advanced</a>"#
                ),
                adv,
            )
        }
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  :root {{
    color-scheme: dark;
    --bg-base: #0E0E10;
    --bg-sidebar: #141416;
    --bg-elevated: #222226;
    --border-subtle: #242428;
    --border-default: #34343A;
    --text-primary: #F4F4F5;
    --text-secondary: #A1A1AA;
    --text-on-accent: #0E0E10;
    --accent-default: #F4F4F5;
    --state-danger: #FF6B6B;
    --state-warning: #F2B84B;
  }}
  * {{ box-sizing: border-box; }}
  html, body {{ margin: 0; height: 100%; background: var(--bg-base); color: var(--text-primary); font: 13px/18px ui-rounded, -apple-system, BlinkMacSystemFont, "SF Pro Rounded", system-ui, sans-serif; }}
  body {{ display: flex; align-items: center; justify-content: center; padding: 24px; }}
  .card {{ width: 100%; max-width: 480px; padding: 24px; border: 1px solid var(--border-subtle); border-radius: 12px; background: var(--bg-sidebar); }}
  .badge {{ display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 11px; line-height: 14px; font-weight: 500; letter-spacing: 0.03em; text-transform: uppercase; margin-bottom: 12px; }}
  .badge.neutral {{ background: var(--bg-elevated); color: var(--text-secondary); }}
  .badge.warning {{ background: color-mix(in srgb, var(--state-warning) 16%, transparent); color: var(--state-warning); }}
  h1 {{ margin: 0 0 8px; font-size: 20px; line-height: 28px; font-weight: 600; color: var(--text-primary); }}
  .host {{ margin: 0 0 12px; font-size: 13px; line-height: 18px; color: var(--text-secondary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%; }}
  p {{ margin: 0 0 16px; color: var(--text-secondary); }}
  .actions {{ display: flex; flex-wrap: wrap; gap: 8px; }}
  .btn {{ display: inline-flex; align-items: center; justify-content: center; height: 34px; padding: 0 16px; border-radius: 8px; font-size: 13px; line-height: 18px; font-weight: 500; text-decoration: none; cursor: pointer; }}
  .btn.primary {{ background: var(--accent-default); color: var(--text-on-accent); }}
  .btn.ghost {{ border: 1px solid var(--border-default); color: var(--text-primary); background: transparent; }}
  .btn.ghost.disabled {{ opacity: 0.4; pointer-events: none; }}
  .btn.danger {{ border: 1px solid var(--state-danger); color: var(--state-danger); background: color-mix(in srgb, var(--state-danger) 14%, transparent); }}
  .advanced-box {{ margin-top: 16px; padding: 12px; border-radius: 8px; border: 1px solid var(--border-default); background: var(--bg-base); }}
  .advanced-box p {{ margin-bottom: 12px; font-size: 13px; line-height: 18px; }}
  .host-inline {{ word-break: break-all; color: var(--text-primary); }}
</style>
<main class="card">
  <span class="badge {badge_class}">{badge_label}</span>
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
    }
}
