//! Certificate-specific UI inputs. This module does not evaluate or override trust.
#![forbid(unsafe_code)]

/// Match only Foundation's explicit server-certificate navigation errors.
pub fn is_server_certificate_error(domain: &str, code: isize) -> bool {
    // NSURLError.h: NotYetValid, HasUnknownRoot, Untrusted, HasBadDate.
    domain == "NSURLErrorDomain" && matches!(code, -1204..=-1201)
}

/// Intercept and cancel this navigation only in the dedicated local error view.
pub const CERT_ERROR_BACK_URL: &str = "cora://cert-error/back";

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
}
