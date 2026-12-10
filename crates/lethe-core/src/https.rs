//! HTTPS first (FR-NAV-07): which addresses may be plain HTTP without a warning.

use url::{Host, Url};

/// Local development and the home network: names and addresses that normally have no
/// certificate, and that traffic to does not cross the internet.
pub fn plain_http_expected(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    match parsed.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.')
                || [".localhost", ".test", ".local", ".internal"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        Some(Host::Ipv4(ip)) => local_v4(ip),
        Some(Host::Ipv6(ip)) => {
            let first = ip.segments()[0];
            ip.is_loopback()
                // Unique local (fc00::/7) and link local (fe80::/10).
                || first & 0xfe00 == 0xfc00
                || first & 0xffc0 == 0xfe80
                || ip.to_ipv4_mapped().is_some_and(local_v4)
        }
        None => false,
    }
}

fn local_v4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        // Carrier-grade NAT (100.64.0.0/10), also used by private overlay networks.
        || (a == 100 && (64..128).contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses_need_no_warning() {
        for url in [
            "http://localhost:3000/",
            "http://app.localhost/",
            "http://shop.test/",
            "http://printer.local/",
            "http://ci.internal/",
            "http://devbox/",
            "http://127.0.0.1/",
            "http://192.168.1.1/",
            "http://10.0.0.5:8080/",
            "http://172.20.0.1/",
            "http://169.254.1.1/",
            "http://100.100.1.2/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
        ] {
            assert!(plain_http_expected(url), "{url}");
        }
    }

    #[test]
    fn public_addresses_are_warned_about() {
        for url in [
            "http://example.com/",
            "http://example.com./",
            "http://test.example.org/",
            "http://localhost.example.com/",
            "http://8.8.8.8/",
            "http://100.128.0.1/",
            "http://172.32.0.1/",
            "http://[2001:db8::1]/",
        ] {
            assert!(!plain_http_expected(url), "{url}");
        }
    }
}
