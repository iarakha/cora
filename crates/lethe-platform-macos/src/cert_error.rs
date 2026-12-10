//! Local error & certificate-error interstitials (FR-ERR-01, FR-ERR-02, FR-SEC-05).
//! This module generates static/escaped local HTML and classifies OS error codes;
//! it never overrides TLS trust itself.
#![forbid(unsafe_code)]

pub const CERT_ERROR_BACK_URL: &str = "lethe://cert-error/back";
pub const CERT_ERROR_ADVANCED_URL: &str = "lethe://cert-error/advanced";
pub const CERT_ERROR_PROCEED_URL: &str = "lethe://cert-error/proceed";
use crate::diagnose::Diagnosis;

pub const ERR_RETRY_URL: &str = "lethe://err/retry";
pub const ERR_BACK_URL: &str = "lethe://err/back";
pub const ERR_SEARCH_URL: &str = "lethe://err/search";
pub const ERR_CLOSE_TAB_URL: &str = "lethe://err/close";
pub const ERR_DIAGNOSE_URL: &str = "lethe://err/diagnose";
pub const ERR_CONTINUE_URL: &str = "lethe://err/continue";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NoInternet,
    UnreachableHost,
    Certificate,
    Crashed,
    /// Plain HTTP: nothing was loaded yet.
    Insecure,
}

/// What the app could determine about a failed certificate. Unknown facts stay `None`/`false`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CertReport {
    /// Whether this Mac trusts the issuer.
    pub issuer_trusted: Option<bool>,
    /// Name of the issuing certificate, when the server's chain includes it.
    pub issuer: Option<String>,
    /// Name the certificate was issued to.
    pub name: Option<String>,
    pub name_mismatch: bool,
    pub date: Option<CertDateProblem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertDateProblem {
    Expired,
    NotValidYet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorAction {
    Retry,
    Back,
    CertAdvanced,
    CertProceed,
    SearchInstead,
    CloseTab,
    Diagnose,
    ContinueInsecure,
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
        // FrameLoadInterruptedByPolicyChange (e.g. a response turned into a download).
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
        ERR_SEARCH_URL => Some(ErrorAction::SearchInstead),
        ERR_CLOSE_TAB_URL => Some(ErrorAction::CloseTab),
        ERR_DIAGNOSE_URL => Some(ErrorAction::Diagnose),
        ERR_CONTINUE_URL => Some(ErrorAction::ContinueInsecure),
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

/// Format a Foundation error the way the error pages show it, for example
/// `NSURLErrorDomain −1003` (typographic minus, as in the design).
pub fn format_error_code(domain: &str, code: isize) -> String {
    let number = code.to_string().replace('-', "\u{2212}");
    format!("{domain} {number}")
}

/// The address to search for when the user picks "Search instead": the failed address without
/// its scheme and trailing slash.
pub fn search_query_for(failed_url: &str) -> String {
    let trimmed = failed_url.trim();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    without_scheme.trim_end_matches('/').to_owned()
}

/// Fill `template` (the default engine's `{query}` / `{searchTerms}` URL) with the failed address.
pub fn search_url_for(template: &str, failed_url: &str) -> String {
    let query = search_query_for(failed_url);
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    template
        .replace("{query}", &encoded)
        .replace("{searchTerms}", &encoded)
}

/// Title of the error page for `kind`; also used as the tab title.
pub fn error_title(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::NoInternet => "No internet connection",
        ErrorKind::UnreachableHost => "This site can’t be reached",
        ErrorKind::Certificate => "Your connection isn’t private",
        ErrorKind::Crashed => "This tab crashed",
        ErrorKind::Insecure => "This connection isn’t secure",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionStyle {
    Primary,
    Ghost,
    Danger,
}

struct PageAction {
    label: &'static str,
    href: &'static str,
    style: ActionStyle,
    enabled: bool,
}

impl PageAction {
    fn new(label: &'static str, href: &'static str, style: ActionStyle) -> Self {
        Self {
            label,
            href,
            style,
            enabled: true,
        }
    }

    fn enabled_if(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

struct DetailRow {
    label: &'static str,
    value: String,
    failed: bool,
}

impl DetailRow {
    fn new(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            failed: false,
        }
    }

    fn failed(mut self) -> Self {
        self.failed = true;
        self
    }
}

/// Certificate rows (PRD 13.3). At least one row always states the failure in words.
fn certificate_rows(report: Option<&CertReport>) -> Vec<DetailRow> {
    let mut rows = Vec::new();
    if let Some(report) = report {
        if report.issuer_trusted == Some(false) {
            rows.push(DetailRow::new("Certificate issuer", "Not trusted").failed());
        } else if let Some(issuer) = &report.issuer {
            rows.push(DetailRow::new("Certificate issuer", issuer.as_str()));
        }
        if report.name_mismatch {
            rows.push(DetailRow::new("Certificate name", "Doesn’t match this site").failed());
        } else if let Some(name) = &report.name {
            rows.push(DetailRow::new("Certificate name", name.as_str()));
        }
        match report.date {
            Some(CertDateProblem::Expired) => {
                rows.push(DetailRow::new("Certificate date", "Expired").failed());
            }
            Some(CertDateProblem::NotValidYet) => {
                rows.push(DetailRow::new("Certificate date", "Not valid yet").failed());
            }
            None => {}
        }
    }
    if !rows.iter().any(|row| row.failed) {
        rows.insert(
            0,
            DetailRow::new("Certificate", "Could not be verified").failed(),
        );
    }
    rows
}

/// Everything the shared template needs (PRD 13.3): title, message, ordered actions, detail rows.
struct PageContent {
    title: &'static str,
    message: &'static str,
    actions: Vec<PageAction>,
    rows: Vec<DetailRow>,
}

fn page_content(
    kind: ErrorKind,
    failed_url: &str,
    code: Option<&str>,
    cert: Option<&CertReport>,
    can_go_back: bool,
    advanced: bool,
) -> PageContent {
    let mut rows = Vec::new();
    let go_back = |style| PageAction::new("Go back", ERR_BACK_URL, style).enabled_if(can_go_back);
    let (message, actions) = match kind {
        ErrorKind::NoInternet => {
            // Hints only: the app does not read the network state, so these rows say what to
            // check and never claim a result.
            rows.push(DetailRow::new(
                "Network",
                "Check the cable, modem and router",
            ));
            rows.push(DetailRow::new("Wi-Fi", "Reconnect to your network"));
            rows.push(DetailRow::new("Proxy", "Check proxy and firewall settings"));
            (
                "Lethe can’t reach the network. Check your connection, then try again.",
                vec![
                    PageAction::new("Try again", ERR_RETRY_URL, ActionStyle::Primary),
                    PageAction::new("Diagnose", ERR_DIAGNOSE_URL, ActionStyle::Ghost),
                ],
            )
        }
        ErrorKind::UnreachableHost => {
            rows.push(DetailRow::new("Address", failed_url));
            (
                "The server address couldn’t be found. Check the address for typos, or check \
                 your DNS and connection.",
                vec![
                    PageAction::new("Retry", ERR_RETRY_URL, ActionStyle::Primary),
                    go_back(ActionStyle::Ghost),
                    PageAction::new("Search instead", ERR_SEARCH_URL, ActionStyle::Ghost),
                ],
            )
        }
        ErrorKind::Certificate => {
            rows.extend(certificate_rows(cert));
            let back = PageAction::new("Go back", CERT_ERROR_BACK_URL, ActionStyle::Primary);
            if advanced {
                (
                    "Only continue if you control this server, for example a local or staging \
                     environment with a self-signed certificate.",
                    vec![
                        back,
                        PageAction::new(
                            "Proceed anyway (unsafe)",
                            CERT_ERROR_PROCEED_URL,
                            ActionStyle::Danger,
                        ),
                    ],
                )
            } else {
                (
                    "Attackers might be trying to steal your information from this site, such \
                     as passwords or messages. The certificate could not be verified.",
                    vec![
                        back,
                        PageAction::new("Advanced", CERT_ERROR_ADVANCED_URL, ActionStyle::Ghost),
                    ],
                )
            }
        }
        ErrorKind::Insecure => {
            rows.push(DetailRow::new("Address", failed_url));
            rows.push(DetailRow::new("Connection", "Plain HTTP, not encrypted").failed());
            (
                "Others on the network can read or change what you see and send here. Nothing \
                 has been loaded yet.",
                vec![
                    go_back(ActionStyle::Primary),
                    PageAction::new("Continue to site", ERR_CONTINUE_URL, ActionStyle::Danger),
                ],
            )
        }
        ErrorKind::Crashed => {
            if !failed_url.is_empty() {
                rows.push(DetailRow::new("Address", failed_url));
            }
            rows.push(DetailRow::new("Reason", "Web content process terminated"));
            (
                "Something went wrong while showing this page. Other tabs are not affected.",
                vec![
                    PageAction::new("Reload", ERR_RETRY_URL, ActionStyle::Primary),
                    PageAction::new("Close tab", ERR_CLOSE_TAB_URL, ActionStyle::Ghost),
                ],
            )
        }
    };
    if let Some(code) = code {
        rows.push(DetailRow::new("Error", code));
    }
    PageContent {
        title: error_title(kind),
        message,
        actions,
        rows,
    }
}

fn render_action(action: &PageAction) -> String {
    let class = match action.style {
        ActionStyle::Primary => "btn primary",
        ActionStyle::Ghost => "btn ghost",
        ActionStyle::Danger => "btn danger",
    };
    if action.enabled {
        format!(
            r#"<a class="{class}" href="{}">{}</a>"#,
            action.href,
            escape_html(action.label)
        )
    } else {
        format!(
            r#"<span class="{class} disabled" aria-disabled="true">{}</span>"#,
            escape_html(action.label)
        )
    }
}

fn render_row(row: &DetailRow) -> String {
    let value_class = if row.failed { r#" class="failed""# } else { "" };
    format!(
        "<div class=\"row\"><dt>{}</dt><dd{value_class}>{}</dd></div>",
        escape_html(row.label),
        escape_html(&row.value)
    )
}

const TOKENS_CSS: &str = include_str!("../../../chrome/tokens.css");

/// Render a local dark-theme error page with strict CSP (`default-src 'none'`, no scripts).
///
/// One template serves every page (PRD 13.3): no icon, one 480 px left-aligned column, title,
/// message, actions, a divider and detail rows. `code` is the code WebKit reported
/// (for example `NSURLErrorDomain −1003`); without one the Error row is left out. `cert` fills the
/// certificate rows. The address, the code and certificate names are escaped before they go into
/// the page.
pub fn render_error_page(
    kind: ErrorKind,
    failed_url: &str,
    code: Option<&str>,
    cert: Option<&CertReport>,
    can_go_back: bool,
    advanced: bool,
) -> String {
    render_template(&page_content(
        kind,
        failed_url,
        code,
        cert,
        can_go_back,
        advanced,
    ))
}

/// The page shown after Diagnose (PRD 13.3, FR-ERR-04). Each row states only a check that ran.
pub fn render_diagnosis_page(report: &Diagnosis) -> String {
    let state = |ok: Option<bool>, good: &str, bad: &str, label| match ok {
        Some(true) => DetailRow::new(label, good),
        Some(false) => DetailRow::new(label, bad).failed(),
        None => DetailRow::new(label, "Not checked"),
    };
    let (message, next) = match (report.connected, report.dns) {
        (Some(false), _) => (
            "This Mac is not connected to a network.",
            "Connect to Wi-Fi or plug in a cable",
        ),
        (_, Some(false)) => (
            "The network is connected, but the address could not be looked up.",
            "Check DNS or proxy settings",
        ),
        _ => ("The checks that could run passed.", "Try the page again"),
    };
    let proxy = match report.proxy {
        Some(true) => "In use",
        Some(false) => "None",
        None => "Not checked",
    };
    render_template(&PageContent {
        title: "Diagnosis complete",
        message,
        actions: vec![
            PageAction::new("Try again", ERR_RETRY_URL, ActionStyle::Primary),
            PageAction::new("Run again", ERR_DIAGNOSE_URL, ActionStyle::Ghost),
        ],
        rows: vec![
            state(
                report.connected,
                "Working",
                "Not connected",
                "Network adapter",
            ),
            DetailRow::new("Proxy", proxy),
            state(report.dns, "Working", "Failed", "DNS lookup"),
            DetailRow::new("Next step", next),
        ],
    })
}

fn render_template(content: &PageContent) -> String {
    let title = escape_html(content.title);
    let message = escape_html(content.message);
    let actions: String = content.actions.iter().map(render_action).collect();
    let rows: String = content.rows.iter().map(render_row).collect();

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
  html {{ height: 100%; }}
  body {{
    margin: 0;
    min-height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--space-xl) var(--space-xl) calc(var(--space-xl) + 12vh);
    color-scheme: dark;
    background: var(--color-bg-base);
    color: var(--color-text-primary);
    font-family: var(--font-sans);
    font-size: var(--text-body-size);
    line-height: var(--text-body-line);
    font-weight: var(--text-body-weight);
    -webkit-font-smoothing: antialiased;
  }}
  main {{ width: 100%; max-width: 480px; }}
  h1 {{
    margin: 0;
    font-size: var(--text-display-size);
    line-height: var(--text-display-line);
    font-weight: var(--text-display-weight);
    color: var(--color-text-primary);
  }}
  .message {{
    margin: var(--space-md) 0 0;
    max-width: 420px;
    color: var(--color-text-secondary);
  }}
  .actions {{ display: flex; flex-wrap: wrap; gap: var(--space-sm); margin-top: var(--space-xl); }}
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
  .btn:focus-visible {{ outline: 2px solid var(--color-focus-ring); outline-offset: 2px; }}
  .btn.primary {{ background: var(--color-accent-default); color: var(--color-text-on-accent); }}
  .btn.ghost {{ border: 1px solid var(--color-border-control); color: var(--color-text-primary); background: transparent; }}
  .btn.danger {{ border: 1px solid var(--color-state-danger); color: var(--color-state-danger); background: var(--color-danger-tint); }}
  .btn.disabled {{ opacity: 0.4; pointer-events: none; cursor: default; }}
  .details {{
    display: grid;
    row-gap: var(--space-sm);
    margin: var(--space-2xl) 0 0;
    padding-top: var(--space-lg);
    border-top: 1px solid var(--color-border-subtle);
  }}
  .row {{ display: grid; grid-template-columns: 128px minmax(0, 1fr); column-gap: var(--space-lg); }}
  dt {{ margin: 0; color: var(--color-text-tertiary); }}
  dd {{ margin: 0; color: var(--color-text-secondary); overflow-wrap: anywhere; }}
  dd.failed {{ color: var(--color-state-danger); }}
</style>
<main>
  <h1>{title}</h1>
  <p class="message">{message}</p>
  <div class="actions">{actions}</div>
  <dl class="details">{rows}</dl>
</main>
</html>"#
    )
}

/// Same as [`render_error_page`] when the WebKit code is not known; the Error row is omitted.
pub fn render_error_html(
    kind: ErrorKind,
    failed_url: &str,
    can_go_back: bool,
    advanced: bool,
) -> String {
    render_error_page(kind, failed_url, None, None, can_go_back, advanced)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KINDS: [ErrorKind; 4] = [
        ErrorKind::NoInternet,
        ErrorKind::UnreachableHost,
        ErrorKind::Certificate,
        ErrorKind::Crashed,
    ];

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
    fn parses_every_error_page_link() {
        assert_eq!(parse_error_action(ERR_RETRY_URL), Some(ErrorAction::Retry));
        assert_eq!(parse_error_action(ERR_BACK_URL), Some(ErrorAction::Back));
        assert_eq!(
            parse_error_action(CERT_ERROR_BACK_URL),
            Some(ErrorAction::Back)
        );
        assert_eq!(
            parse_error_action(ERR_SEARCH_URL),
            Some(ErrorAction::SearchInstead)
        );
        assert_eq!(
            parse_error_action(ERR_CLOSE_TAB_URL),
            Some(ErrorAction::CloseTab)
        );
        assert_eq!(parse_error_action("https://example.com/"), None);
    }

    #[test]
    fn formats_codes_with_a_typographic_minus() {
        assert_eq!(
            format_error_code("NSURLErrorDomain", -1003),
            "NSURLErrorDomain \u{2212}1003"
        );
        assert_eq!(
            format_error_code("WebKitErrorDomain", 102),
            "WebKitErrorDomain 102"
        );
    }

    #[test]
    fn search_instead_uses_the_address_without_scheme() {
        assert_eq!(search_query_for("https://exmaple.com/"), "exmaple.com");
        assert_eq!(search_query_for("http://a.test/x y?z=1"), "a.test/x y?z=1");
        assert_eq!(
            search_url_for("https://engine.test/?q={query}", "https://a b.test/"),
            "https://engine.test/?q=a+b.test"
        );
    }

    #[test]
    fn every_page_uses_the_plain_text_layout() {
        for kind in ALL_KINDS {
            let html = render_error_page(
                kind,
                "https://example.com/",
                Some("NSURLErrorDomain \u{2212}1003"),
                None,
                true,
                false,
            );
            assert!(!html.contains("<svg"), "{kind:?}");
            assert!(!html.contains("<img"), "{kind:?}");
            assert!(!html.contains("<script"), "{kind:?}");
            assert!(!html.contains("ERR_"), "{kind:?}");
            assert!(html.contains("<dl class=\"details\">"), "{kind:?}");
            assert!(html.contains("--text-display-size"), "{kind:?}");
            assert!(
                html.contains(&format!("<h1>{}</h1>", error_title(kind))),
                "{kind:?}"
            );
            assert!(html.contains("default-src 'none'"), "{kind:?}");
        }
    }

    #[test]
    fn offline_page_lists_what_to_check_and_the_code() {
        let html = render_error_page(
            ErrorKind::NoInternet,
            "https://example.com/",
            Some("NSURLErrorDomain \u{2212}1009"),
            None,
            false,
            false,
        );
        for label in ["Network", "Wi-Fi", "Proxy", "Error"] {
            assert!(html.contains(&format!("<dt>{label}</dt>")), "{label}");
        }
        assert!(html.contains("NSURLErrorDomain \u{2212}1009"));
        assert!(html.contains(ERR_RETRY_URL));
        assert!(html.contains(">Try again<"));
        assert!(html.contains(ERR_DIAGNOSE_URL));
    }

    #[test]
    fn unreachable_page_offers_search_and_shows_the_full_address() {
        let html = render_error_page(
            ErrorKind::UnreachableHost,
            "https://nonexistent.invalid/a/very/long/path?x=<b>",
            Some("NSURLErrorDomain \u{2212}1003"),
            None,
            true,
            false,
        );
        assert!(html.contains(ERR_RETRY_URL));
        assert!(html.contains(ERR_BACK_URL));
        assert!(html.contains(ERR_SEARCH_URL));
        assert!(html.contains("https://nonexistent.invalid/a/very/long/path?x=&lt;b&gt;"));
        assert!(!html.contains("<b>"));
        assert!(html.contains("NSURLErrorDomain \u{2212}1003"));
    }

    #[test]
    fn go_back_is_disabled_without_a_previous_page() {
        let html = render_error_page(
            ErrorKind::UnreachableHost,
            "https://nonexistent.invalid/",
            Some("NSURLErrorDomain \u{2212}1003"),
            None,
            false,
            false,
        );
        assert!(!html.contains(ERR_BACK_URL));
        assert!(html.contains(r#"aria-disabled="true""#));
        assert!(html.contains("NSURLErrorDomain \u{2212}1003"));
        assert!(html.contains("can’t be reached"));
    }

    #[test]
    fn certificate_page_states_only_known_facts() {
        let first = render_error_page(
            ErrorKind::Certificate,
            "https://<script>alert(1)</script>.example/",
            Some("NSURLErrorDomain \u{2212}1202"),
            None,
            true,
            false,
        );
        assert!(first.contains(CERT_ERROR_BACK_URL));
        assert!(first.contains(CERT_ERROR_ADVANCED_URL));
        assert!(!first.contains(CERT_ERROR_PROCEED_URL));
        assert!(first.contains(r#"<dd class="failed">Could not be verified</dd>"#));
        assert!(!first.contains("<script>"));
        assert!(!first.contains("Certificate issuer"));

        let advanced = render_error_page(
            ErrorKind::Certificate,
            "https://self-signed.test/",
            Some("NSURLErrorDomain \u{2212}1202"),
            None,
            true,
            true,
        );
        assert!(advanced.contains(CERT_ERROR_PROCEED_URL));
        assert!(advanced.contains("Proceed anyway (unsafe)"));
        assert!(!advanced.contains(CERT_ERROR_ADVANCED_URL));
    }

    #[test]
    fn crashed_page_offers_reload_and_close_tab() {
        let html = render_error_page(
            ErrorKind::Crashed,
            "https://example.com/start",
            None,
            None,
            true,
            false,
        );
        assert!(html.contains(ERR_RETRY_URL));
        assert!(html.contains(ERR_CLOSE_TAB_URL));
        assert!(html.contains("<dt>Address</dt>"));
        assert!(html.contains("<dt>Reason</dt>"));
        assert!(!html.contains("<dt>Error</dt>"));
    }

    fn certificate_page(report: Option<&CertReport>) -> String {
        render_error_page(
            ErrorKind::Certificate,
            "https://self-signed.test/",
            Some("NSURLErrorDomain \u{2212}1202"),
            report,
            true,
            false,
        )
    }

    fn row(label: &str, value: &str, failed: bool) -> String {
        let class = if failed { r#" class="failed""# } else { "" };
        format!("<dt>{label}</dt><dd{class}>{value}</dd>")
    }

    #[test]
    fn certificate_rows_report_each_failure_in_words() {
        let html = certificate_page(Some(&CertReport {
            issuer_trusted: Some(false),
            issuer: Some("Some CA".into()),
            name: Some("other.test".into()),
            name_mismatch: true,
            date: Some(CertDateProblem::Expired),
        }));
        assert!(html.contains(&row("Certificate issuer", "Not trusted", true)));
        assert!(html.contains(&row("Certificate name", "Doesn’t match this site", true)));
        assert!(html.contains(&row("Certificate date", "Expired", true)));
        assert!(!html.contains("Could not be verified</dd>"));
    }

    #[test]
    fn certificate_rows_show_names_when_nothing_failed_and_escape_them() {
        let html = certificate_page(Some(&CertReport {
            issuer_trusted: Some(true),
            issuer: Some("<b>CA</b>".into()),
            name: Some("self-signed.test".into()),
            name_mismatch: false,
            date: None,
        }));
        assert!(html.contains(&row("Certificate issuer", "&lt;b&gt;CA&lt;/b&gt;", false)));
        assert!(html.contains(&row("Certificate name", "self-signed.test", false)));
        assert!(!html.contains("Certificate date"));
        // The page still says in words that verification failed.
        assert!(html.contains(&row("Certificate", "Could not be verified", true)));
    }

    #[test]
    fn certificate_page_without_a_report_keeps_the_single_row() {
        let html = certificate_page(None);
        assert!(html.contains(&row("Certificate", "Could not be verified", true)));
        assert!(!html.contains("Certificate issuer"));
    }

    #[test]
    fn offline_page_offers_diagnose_and_the_result_names_the_failed_check() {
        let offline = render_error_html(ErrorKind::NoInternet, "https://a.test/", false, false);
        assert!(offline.contains(ERR_DIAGNOSE_URL));
        let result = render_diagnosis_page(&Diagnosis {
            connected: Some(true),
            proxy: Some(false),
            dns: Some(false),
        });
        assert!(result.contains("Diagnosis complete"));
        assert!(result.contains("<dd class=\"failed\">Failed</dd>"));
        assert!(result.contains("Check DNS or proxy settings"));
        assert!(result.contains("Run again"));
    }
}
