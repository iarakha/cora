//! Network diagnosis from the No internet page (FR-ERR-04). Runs only when the user asks, reads
//! system state with Apple's own tools and looks up the failed host name. Nothing else is sent.

use std::{net::ToSocketAddrs, process::Command};

/// What could be determined; `None` means the check could not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diagnosis {
    /// A default network route exists.
    pub connected: Option<bool>,
    /// A web proxy is configured.
    pub proxy: Option<bool>,
    /// The failed host name resolved; `None` when the address is already a number.
    pub dns: Option<bool>,
}

/// Blocking: call it off the main thread, a lookup without a network can take seconds.
pub fn run(host: &str) -> Diagnosis {
    let connected = Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
        .ok()
        .map(|out| out.status.success() && has_interface(&String::from_utf8_lossy(&out.stdout)));
    let proxy = Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| has_proxy(&String::from_utf8_lossy(&out.stdout)));
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let dns = (!name.is_empty() && name.parse::<std::net::IpAddr>().is_err()).then(|| {
        (name, 443)
            .to_socket_addrs()
            .is_ok_and(|mut a| a.next().is_some())
    });
    Diagnosis {
        connected,
        proxy,
        dns,
    }
}

fn has_interface(route: &str) -> bool {
    route
        .lines()
        .any(|l| l.trim_start().starts_with("interface:"))
}

fn has_proxy(settings: &str) -> bool {
    settings.lines().any(|line| {
        let mut parts = line.split(':').map(str::trim);
        let key = parts.next().unwrap_or_default();
        matches!(
            key,
            "HTTPEnable" | "HTTPSEnable" | "SOCKSEnable" | "ProxyAutoConfigEnable"
        ) && parts.next() == Some("1")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_route_and_proxy_output() {
        assert!(has_interface("   route to: default\n  interface: en0\n"));
        assert!(!has_interface(
            "route: writing to routing socket: not in table\n"
        ));
        assert!(has_proxy("<dictionary> {\n  HTTPSEnable : 1\n}"));
        assert!(!has_proxy(
            "<dictionary> {\n  HTTPSEnable : 0\n  FTPPassive : 1\n}"
        ));
    }

    #[test]
    fn an_address_that_is_a_number_needs_no_lookup() {
        assert_eq!(run("127.0.0.1").dns, None);
        assert_eq!(run("[::1]").dns, None);
    }
}
