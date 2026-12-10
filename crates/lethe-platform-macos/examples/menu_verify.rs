//! Live WKWebView check of printing (FR-MENU-01), the New Tab search engine (FR-ADV-04) and the
//! release request of the update check (FR-SET-07). Printing goes to a PDF file, so no panel
//! opens. Local server and a temporary folder only.

use lethe_core::{DEFAULT_HOME_URL, ipc::TabId};
use lethe_platform_macos::{Ev, Views, set_newtab_search};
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
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let body = if request.starts_with("GET /latest") {
                    r#"{"tag_name":"v9.9.9"}"#.to_owned()
                } else {
                    "<!doctype html><title>Page</title><h1>Print me</h1><p>Some text to print.</p>"
                        .to_owned()
                };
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
    let origin = format!("http://127.0.0.1:{}", fixture()?);
    let pdf = std::env::temp_dir()
        .canonicalize()?
        .join(format!("lethe-print-verify-{}.pdf", std::process::id()));
    set_newtab_search(&format!("{origin}/find?q={{searchTerms}}"));

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Menu Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let (page, newtab) = (TabId(1), TabId(2));
    views.open_tab(&window, page, &format!("{origin}/"))?;

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut release = None;
    let mut step = 0;
    let mut since = Instant::now();
    let mut polled = Instant::now();

    let answer = |reply: &Mutex<Option<String>>| {
        reply
            .lock()
            .ok()
            .and_then(|s| s.clone())
            .unwrap_or_default()
    };

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        if let TaoEvent::UserEvent(Ev::LatestRelease { status, body }) = event {
            release = Some((status, body));
        }
        let waited = since.elapsed() > Duration::from_millis(1500);
        let mut next = false;
        let ask = |views: &Views, script: &str| {
            let slot = reply.clone();
            let _ = views.inspect_tab(newtab, script, move |raw| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(raw);
                }
            });
        };
        match step {
            0 if waited => {
                results.push((
                    "FR-MENU-01-PRINT-STARTS",
                    views.print_tab_to_file(page, &pdf),
                    String::new(),
                ));
                next = true;
            }
            1 if since.elapsed() > Duration::from_secs(5) => {
                let bytes = std::fs::read(&pdf).unwrap_or_default();
                let ok = bytes.starts_with(b"%PDF") && bytes.len() > 1000;
                results.push((
                    "FR-MENU-01-PRINT-OUTPUT",
                    ok,
                    format!("{} bytes", bytes.len()),
                ));
                let _ = std::fs::remove_file(&pdf);
                let _ = views.open_tab(&window, newtab, DEFAULT_HOME_URL);
                next = true;
            }
            // The New Tab page takes a while to load on a busy machine, so both steps ask again
            // until the page answers, with a limit, instead of waiting a fixed time.
            2 if polled.elapsed() > Duration::from_millis(250) => {
                polled = Instant::now();
                if answer(&reply).contains("sent") || since.elapsed() > Duration::from_secs(10) {
                    next = true;
                } else {
                    ask(
                        &views,
                        "(() => { const i = document.getElementById('nt-search-input'); \
                         if (!i || document.readyState !== 'complete') return 'wait'; \
                         i.value = 'two words'; \
                         document.getElementById('nt-search-form').requestSubmit(); \
                         return 'sent'; })()",
                    );
                }
            }
            3 if polled.elapsed() > Duration::from_millis(250) => {
                polled = Instant::now();
                let got = answer(&reply);
                let ok = got.contains("/find?q=two%20words");
                if ok || since.elapsed() > Duration::from_secs(10) {
                    results.push(("FR-ADV-04-NEWTAB-USES-ENGINE", ok, got));
                    views.fetch_latest_release(&format!("{origin}/latest"));
                    step = 4;
                    next = true;
                } else {
                    ask(&views, "location.href");
                }
            }
            5 if release.is_some() || since.elapsed() > Duration::from_secs(8) => {
                let got = release.take().unwrap_or_default();
                let ok = got.0 == 200 && got.1.contains("v9.9.9");
                results.push((
                    "FR-SET-07-RELEASE-REQUEST",
                    ok,
                    format!("{} {}", got.0, got.1),
                ));
                next = true;
            }
            6 => {
                for (name, ok, detail) in &results {
                    println!("MENU_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!("MENU_VERIFY_SUMMARY total={} pass={passed}", results.len());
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
        if t0.elapsed() > Duration::from_secs(40) {
            for (name, ok, detail) in &results {
                println!("MENU_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("MENU_VERIFY TIMEOUT at step={step}");
            std::process::exit(1);
        }
    });
}
