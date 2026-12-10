//! Live WKWebView checks for password forms (FR-SEC-07), with a local page and test values only.
//! Nothing is written to the Keychain and no identity prompt is shown.

use lethe_core::{ipc::TabId, passwords::Secret};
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

const LOGIN: &str = r#"<!doctype html><title>Login</title>
<form action="/done" method="get">
<input id="u" type="text" name="user"><input id="p" type="password" name="pass">
<button type="submit">Sign in</button></form>
<script>window.inputs = 0; document.addEventListener('input', () => window.inputs++);</script>"#;

fn fixture() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        // One thread per connection: WebKit opens spare ones that never send a request.
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let body = if request.starts_with("GET /login") {
                    LOGIN
                } else {
                    "<!doctype html><title>Done</title>done"
                };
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let port = fixture()?;
    let origin = format!("http://127.0.0.1:{port}");
    let login_url = format!("{origin}/login");

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Password Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let tab = TabId(1);
    views.open_tab(&window, tab, &login_url)?;

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut step = 0;
    let mut since = Instant::now();
    let mut loads = 0;
    let mut focused: Option<String> = None;
    let mut submitted: Option<(String, String, Secret)> = None;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        match event {
            TaoEvent::UserEvent(Ev::PageLoad { started: false, .. }) => {
                loads += 1;
            }
            TaoEvent::UserEvent(Ev::LoginFieldFocused { origin, .. }) => focused = Some(origin),
            TaoEvent::UserEvent(Ev::LoginSubmitted {
                origin,
                username,
                password,
                ..
            }) => submitted = Some((origin, username, password)),
            _ => {}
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
        let waited = since.elapsed() > Duration::from_millis(600);
        let mut next = false;
        match step {
            0 if loads >= 1 && waited => {
                ask(
                    &views,
                    "typeof (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.lethePasswords)",
                );
                next = true;
            }
            1 => {
                if let Some(raw) = answer() {
                    results.push(("FR-SEC-07-HIDDEN-FROM-PAGE", raw.contains("undefined"), raw));
                    ask(&views, "document.getElementById('u').focus()");
                    next = true;
                }
            }
            2 if waited => {
                results.push((
                    "FR-SEC-07-FOCUS-REPORTED",
                    focused.as_deref() == Some(origin.as_str()),
                    format!("{focused:?}"),
                ));
                ask(
                    &views,
                    "u.value = 'lethe-test'; p.value = 'test-value'; document.querySelector('button').click()",
                );
                next = true;
            }
            3 if waited => {
                let ok = submitted.as_ref().is_some_and(|(o, u, s)| {
                    *o == origin && u == "lethe-test" && s.expose() == "test-value"
                });
                results.push(("FR-SEC-07-SUBMIT-REPORTED", ok, format!("{submitted:?}")));
                let _ = views.navigate_tab(tab, &login_url);
                next = true;
            }
            4 if loads >= 3 && waited => {
                let _ = views.fill_login(
                    tab,
                    "https://elsewhere.example",
                    "other",
                    &Secret::new("other-test"),
                );
                next = true;
            }
            5 if waited => {
                ask(&views, "[u.value, p.value].join('|')");
                next = true;
            }
            6 => {
                if let Some(raw) = answer() {
                    results.push(("FR-SEC-07-NO-FILL-ON-OTHER-ORIGIN", raw == "\"|\"", raw));
                    let _ = views.fill_login(
                        tab,
                        &origin,
                        "filled-user",
                        &Secret::new("filled \"test\" '"),
                    );
                    next = true;
                }
            }
            7 if waited => {
                ask(&views, "[u.value, p.value, window.inputs].join('|')");
                next = true;
            }
            8 => {
                if let Some(raw) = answer() {
                    results.push((
                        "FR-SEC-07-FILL",
                        raw == r#""filled-user|filled \"test\" '|2""#,
                        raw,
                    ));
                    for (name, ok, detail) in &results {
                        println!("PASSWORD_VERIFY check={name} pass={ok} detail={detail}");
                    }
                    let passed = results.iter().filter(|r| r.1).count();
                    println!("PASSWORD_VERIFY_SUMMARY total={} pass={passed}", results.len());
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
                println!("PASSWORD_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("PASSWORD_VERIFY TIMEOUT at step={step} loads={loads}");
            std::process::exit(1);
        }
    });
}
