//! Live WKWebView checks for links from pinned tabs (FR-SET-05) and spell checking (FR-SET-02),
//! with local pages only.

use lethe_core::ipc::TabId;
use lethe_platform_macos::{Ev, Views};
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

fn click(url: &str) -> String {
    format!(
        "(() => {{ const a = document.createElement('a'); a.href = '{url}'; document.body.appendChild(a); a.click(); }})()"
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    // Two ports on loopback count as two sites.
    let here = format!("http://127.0.0.1:{}", fixture()?);
    let there = format!("http://127.0.0.1:{}", fixture()?);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Tab Preferences Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let tab = TabId(1);
    views.open_tab(&window, tab, &format!("{here}/start"))?;
    views.set_link_out_tabs([tab]);

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut step = 0;
    let mut since = Instant::now();
    let mut linked_out: Option<String> = None;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        if let TaoEvent::UserEvent(Ev::PinnedLink { url, .. }) = event {
            linked_out = Some(url);
        }
        let ask = |views: &Views, script: &str| {
            // Drop the unread result of an earlier script.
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
        let waited = since.elapsed() > Duration::from_millis(1000);
        let mut next = false;
        match step {
            0 if waited => {
                ask(&views, &click(&format!("{there}/other")));
                next = true;
            }
            1 if waited => {
                ask(&views, "location.href");
                next = true;
            }
            2 => {
                if let Some(raw) = answer() {
                    let sent = linked_out.as_deref() == Some(format!("{there}/other").as_str());
                    results.push((
                        "FR-SET-05-PINNED-LINK-OUT",
                        sent && raw.contains("/start"),
                        format!("{linked_out:?} {raw}"),
                    ));
                    linked_out = None;
                    ask(&views, &click(&format!("{here}/same")));
                    next = true;
                }
            }
            3 if waited => {
                ask(&views, "location.href");
                next = true;
            }
            4 => {
                if let Some(raw) = answer() {
                    results.push((
                        "FR-SET-05-PINNED-SAME-SITE",
                        linked_out.is_none() && raw.contains("/same"),
                        raw,
                    ));
                    views.set_link_out_tabs([]);
                    ask(&views, &click(&format!("{there}/other")));
                    next = true;
                }
            }
            5 if waited => {
                ask(&views, "location.href");
                next = true;
            }
            6 => {
                if let Some(raw) = answer() {
                    results.push((
                        "FR-SET-05-UNPINNED-NAVIGATES",
                        linked_out.is_none() && raw.contains("/other"),
                        raw,
                    ));
                    let _ = views.set_page_spellcheck(tab, false);
                    ask(&views, "String(document.body.spellcheck)");
                    next = true;
                }
            }
            7 => {
                if let Some(raw) = answer() {
                    results.push(("FR-SET-02-SPELLCHECK-OFF", raw == "\"false\"", raw));
                    let _ = views.set_page_spellcheck(tab, true);
                    ask(&views, "String(document.body.spellcheck)");
                    next = true;
                }
            }
            8 => {
                if let Some(raw) = answer() {
                    results.push(("FR-SET-02-SPELLCHECK-ON", raw == "\"true\"", raw));
                    for (name, ok, detail) in &results {
                        println!("TAB_PREFS_VERIFY check={name} pass={ok} detail={detail}");
                    }
                    let passed = results.iter().filter(|r| r.1).count();
                    println!(
                        "TAB_PREFS_VERIFY_SUMMARY total={} pass={passed}",
                        results.len()
                    );
                    if passed == results.len() {
                        *flow = ControlFlow::Exit;
                    } else {
                        std::process::exit(1);
                    }
                }
            }
            _ => {}
        }
        if next {
            step += 1;
            since = Instant::now();
        }
        if t0.elapsed() > Duration::from_secs(30) {
            for (name, ok, detail) in &results {
                println!("TAB_PREFS_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("TAB_PREFS_VERIFY TIMEOUT at step={step}");
            std::process::exit(1);
        }
    });
}
