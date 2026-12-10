//! Live WKWebView check of HTTPS first (FR-NAV-07): plain HTTP to a public name is stopped before
//! anything is sent, a clicked link says so, local addresses load, and only the warning page's
//! button lets it through. Public names end in `.invalid`, so nothing leaves the machine.

use lethe_core::ipc::TabId;
use lethe_platform_macos::{
    ErrorAction, ErrorKind, Ev, Views, allow_http, cert_error, set_https_first,
};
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

fn fixture() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let body = "<!doctype html><title>Local</title><a id=l href='http://linked.invalid/x'>go</a>";
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    Ok(port)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let local = format!("http://127.0.0.1:{}/", fixture()?);
    set_https_first(true);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe HTTPS Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let tab = TabId(1);
    views.open_tab(&window, tab, &local)?;

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut stopped: Vec<(String, bool)> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut action = None;
    let mut step = 0;
    let mut since = Instant::now();

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        match event {
            TaoEvent::UserEvent(Ev::PlainHttp { url, clicked, .. }) => stopped.push((url, clicked)),
            TaoEvent::UserEvent(Ev::NavigationFailed { url, .. }) => failed.push(url),
            TaoEvent::UserEvent(Ev::ErrorAction { action: got, .. }) => action = Some(got),
            _ => {}
        }
        let run = |views: &Views, script: &str| {
            let slot = reply.clone();
            if let Ok(mut s) = slot.lock() {
                *s = None;
            }
            let _ = views.inspect_tab(tab, script, move |raw| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(raw);
                }
            });
        };
        let waited = since.elapsed() > Duration::from_millis(1500);
        let mut next = false;
        match step {
            0 if waited => {
                results.push(("FR-NAV-07-LOCAL-LOADS", stopped.is_empty(), format!("{stopped:?}")));
                run(&views, "document.getElementById('l').click(); 0");
                next = true;
            }
            1 if waited => {
                let ok = stopped == [("http://linked.invalid/x".to_owned(), true)];
                results.push(("FR-NAV-07-CLICKED-LINK-STOPPED", ok, format!("{stopped:?}")));
                stopped.clear();
                run(&views, "location.href");
                next = true;
            }
            2 if waited => {
                let here = reply.lock().ok().and_then(|s| s.clone()).unwrap_or_default();
                results.push(("FR-NAV-07-PAGE-UNCHANGED", here.contains("127.0.0.1"), here));
                let _ = views.navigate_tab(tab, "http://typed.invalid/");
                next = true;
            }
            3 if waited => {
                let ok = stopped == [("http://typed.invalid/".to_owned(), false)] && failed.is_empty();
                results.push(("FR-NAV-07-TYPED-STOPPED-UNSENT", ok, format!("{stopped:?} {failed:?}")));
                stopped.clear();
                let html = cert_error::render_error_page(
                    ErrorKind::Insecure,
                    "http://typed.invalid/",
                    None,
                    None,
                    true,
                    false,
                );
                let _ = views.show_error_page(tab, &html);
                next = true;
            }
            4 if waited => {
                run(
                    &views,
                    "(() => { const a = document.querySelector('a[href=\"lethe://err/continue\"]'); \
                     const t = a ? a.textContent.trim() : 'missing'; if (a) a.click(); return t; })()",
                );
                next = true;
            }
            5 if waited => {
                let label = reply.lock().ok().and_then(|s| s.clone()).unwrap_or_default();
                let ok = label == "\"Continue to site\"" && action == Some(ErrorAction::ContinueInsecure);
                results.push(("FR-NAV-07-CONTINUE-BUTTON", ok, format!("{label} {action:?}")));
                allow_http("http://typed.invalid/", false);
                failed.clear();
                let _ = views.navigate_tab(tab, "http://typed.invalid/");
                next = true;
            }
            6 if !failed.is_empty() || since.elapsed() > Duration::from_secs(8) => {
                let ok = stopped.is_empty() && !failed.is_empty();
                results.push(("FR-NAV-07-ALLOWED-HOST-IS-TRIED", ok, format!("{stopped:?} {failed:?}")));
                set_https_first(false);
                let _ = views.navigate_tab(tab, "http://off.invalid/");
                next = true;
            }
            7 if waited => {
                results.push(("FR-NAV-07-SETTING-OFF", stopped.is_empty(), format!("{stopped:?}")));
                next = true;
            }
            8 => {
                for (name, ok, detail) in &results {
                    println!("HTTPS_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!("HTTPS_VERIFY_SUMMARY total={} pass={passed}", results.len());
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
                println!("HTTPS_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("HTTPS_VERIFY TIMEOUT at step={step}");
            std::process::exit(1);
        }
    });
}
