//! Live WKWebView check that Clear browsing data empties the active profile's store and leaves the
//! default one alone (FR-HIS-03, FR-SET-10), and that a page is told the browser is Safari's
//! WebKit (NFR-COMPAT-01). Also the browsing data page's list, sizes and per-site removal (U-15).
//! Local page and the harness's own data only.

use lethe_core::ipc::TabId;
use lethe_platform_macos::{Ev, Views, remove_profile_data_store, set_profile_data_store};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::Event as TaoEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
};

/// Store id used only by this harness.
const PROFILE: [u8; 16] = *b"lethe-verify-001";

fn fixture() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        // One thread per connection: WebKit opens spare ones that never send a request.
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let body = "<!doctype html><title>Page</title><p>page</p>";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    Ok(port)
}

const MARK: &str = "localStorage.setItem('mark', '1')";
const READ: &str = "String(localStorage.getItem('mark'))";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let url = format!("http://127.0.0.1:{}/", fixture()?);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Privacy Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let (default_tab, profile_tab) = (TabId(1), TabId(2));
    set_profile_data_store(None);
    views.open_tab(&window, default_tab, &url)?;
    set_profile_data_store(Some(PROFILE));
    views.open_tab(&window, profile_tab, &url)?;

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut step = 0;
    let mut since = Instant::now();
    let mut cleared = false;
    // The sites the browsing data page would list, and the bytes it would show for them.
    let mut overview: Option<(Vec<String>, u64)> = None;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        match event {
            TaoEvent::UserEvent(Ev::WebsiteDataCleared) => cleared = true,
            TaoEvent::UserEvent(Ev::DataOverview {
                site_bytes, sites, ..
            }) => {
                let named = sites
                    .into_iter()
                    .map(|s| format!("{} {:?}", s.site, s.types))
                    .collect();
                overview = Some((named, site_bytes));
            }
            _ => {}
        }
        let ask = |views: &Views, tab: TabId, script: &str| {
            if let Ok(mut s) = reply.lock() {
                *s = None;
            }
            let slot = reply.clone();
            let _ = views.inspect_tab(tab, script, move |raw| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(raw);
                }
            });
        };
        let answer = || reply.lock().ok().and_then(|mut s| s.take());
        let waited = since.elapsed() > Duration::from_millis(1200);
        let mut next = false;
        match step {
            0 if waited => {
                ask(&views, default_tab, "navigator.userAgent");
                next = true;
            }
            1 => {
                if let Some(raw) = answer() {
                    // The reply is JSON, which writes `/` as `\\/`.
                    let plain = raw.replace('\\', "");
                    let safari = plain.contains("Version/") && plain.contains("Safari/605.1.15");
                    results.push(("NFR-COMPAT-01-SAFARI-USER-AGENT", safari, raw));
                    ask(&views, default_tab, MARK);
                    next = true;
                }
            }
            2 if waited => {
                ask(&views, profile_tab, MARK);
                next = true;
            }
            3 if waited => {
                let _ = views.clear_website_data(0.0, true, true);
                next = true;
            }
            4 if cleared && waited => {
                ask(&views, profile_tab, READ);
                next = true;
            }
            5 => {
                if let Some(raw) = answer() {
                    results.push(("FR-HIS-03-ACTIVE-PROFILE-CLEARED", raw == "\"null\"", raw));
                    ask(&views, default_tab, READ);
                    next = true;
                }
            }
            6 => {
                if let Some(raw) = answer() {
                    results.push(("FR-HIS-03-DEFAULT-UNTOUCHED", raw == "\"1\"", raw));
                    ask(&views, default_tab, "localStorage.removeItem('mark')");
                    next = true;
                }
            }
            7 if waited => {
                ask(&views, profile_tab, MARK);
                next = true;
            }
            8 if waited => {
                let _ = views.query_data_overview();
                next = true;
            }
            9 => {
                if let Some((sites, bytes)) = overview.take() {
                    let listed = sites.iter().any(|s| s.starts_with("127.0.0.1 "));
                    results.push((
                        "U-15-SITES-AND-SIZE",
                        listed && bytes > 0,
                        format!("{sites:?} bytes={bytes}"),
                    ));
                    cleared = false;
                    let _ = views.remove_site_data(Some("127.0.0.1".into()));
                    next = true;
                }
            }
            10 if cleared && waited => {
                ask(&views, profile_tab, READ);
                next = true;
            }
            11 => {
                if let Some(raw) = answer() {
                    results.push(("U-15-ONE-SITE-REMOVED", raw == "\"null\"", raw));
                    next = true;
                }
            }
            12 if waited => {
                for (name, ok, detail) in &results {
                    println!("PRIVACY_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!(
                    "PRIVACY_VERIFY_SUMMARY total={} pass={passed}",
                    results.len()
                );
                remove_profile_data_store(PROFILE);
                next = true;
                if passed == results.len() {
                    *flow = ControlFlow::Exit;
                } else {
                    std::process::exit(1);
                }
            }
            _ => {}
        }
        if next {
            step += 1;
            since = Instant::now();
        }
        if t0.elapsed() > Duration::from_secs(45) {
            for (name, ok, detail) in &results {
                println!("PRIVACY_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("PRIVACY_VERIFY TIMEOUT at step={step} cleared={cleared}");
            std::process::exit(1);
        }
    });
}
