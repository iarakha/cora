//! Live WKWebView check of camera, microphone and location requests (FR-SEC-02, FR-SEC-03):
//! nothing is granted without an answer, embedded sites are named, and wry's other delegate
//! methods still work. Uses WebKit's fake devices and local pages only.

use lethe_core::ipc::{Command, Event, TabId};
use lethe_platform_macos::{Ev, Views, is_permission_waiting};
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

/// A bare executable needs the usage texts WebKit looks for in an app bundle.
const PLIST: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>app.lethebrowser.permission-verify</string>
<key>CFBundleName</key><string>Lethe Permission Verify</string>
<key>NSCameraUsageDescription</key><string>Test only.</string>
<key>NSMicrophoneUsageDescription</key><string>Test only.</string>
<key>NSLocationWhenInUseUsageDescription</key><string>Test only.</string>
</dict></plist>
"#;

const fn bytes<const N: usize>(source: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = source[i];
        i += 1;
    }
    out
}

#[used]
#[allow(unsafe_code)]
// SAFETY: a read-only data section that only names this executable and its usage texts.
#[unsafe(link_section = "__TEXT,__info_plist")]
static INFO_PLIST: [u8; PLIST.len()] = bytes(PLIST);

fn fixture() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        // One thread per connection: WebKit opens spare ones that never send a request.
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]);
                let body = if path.starts_with("GET /embed") {
                    "<!doctype html><script>navigator.mediaDevices.getUserMedia({video:true}).catch(()=>{});\
                     navigator.geolocation.getCurrentPosition(()=>{}, e=>parent.postMessage('geo:'+e.code,'*'));</script>"
                        .to_owned()
                } else {
                    "<!doctype html><title>Page</title><script>window.r='';\
                     addEventListener('message', e => window.r = e.data);</script><p>page</p>"
                        .to_owned()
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

#[derive(Clone, Default)]
struct Request {
    id: u64,
    requester: String,
    top: String,
    camera: bool,
    microphone: bool,
    location: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let port = fixture()?;
    let origin = format!("http://127.0.0.1:{port}");
    let other = format!("http://localhost:{port}");

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Permission Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let tab = TabId(1);
    views.open_tab(&window, tab, &format!("{origin}/"))?;
    let mock = views.use_mock_capture_devices(tab);

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> =
        vec![("MOCK-DEVICES", mock, String::new())];
    let mut requests: Vec<Request> = Vec::new();
    let mut new_window = None;
    let mut chrome_ready = false;
    let mut answers: Vec<String> = Vec::new();
    let mut step = 0;
    let mut since = Instant::now();

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        match event {
            TaoEvent::UserEvent(Ev::PermissionRequest {
                request_id,
                requester,
                top,
                camera,
                microphone,
                location,
                ..
            }) => requests.push(Request {
                id: request_id,
                requester,
                top,
                camera,
                microphone,
                location,
            }),
            TaoEvent::UserEvent(Ev::NewWindowRequested { url, .. }) => new_window = Some(url),
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(request),
                ..
            }) => match request.cmd {
                Command::ChromeReady { .. } => chrome_ready = true,
                Command::PermissionPromptRespond {
                    request_id,
                    decision,
                } => answers.push(format!("{request_id}:{decision}")),
                _ => {}
            },
            _ => {}
        }
        let run = |views: &Views, script: &str| {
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
        let answered = || reply.lock().ok().and_then(|s| s.clone());
        let waited = since.elapsed() > Duration::from_millis(1500);
        let mut next = false;
        match step {
            // Camera: asked, then refused.
            0 if waited => {
                run(&views, "navigator.mediaDevices.getUserMedia({video:true}).then(()=>r='granted').catch(e=>r=e.name); 0");
                next = true;
            }
            1 if !requests.is_empty() => {
                let q = requests.remove(0);
                let ok = q.camera && !q.microphone && !q.location && q.requester == origin && q.top == origin;
                results.push(("FR-SEC-03-CAMERA-ASKS", ok, format!("{} on {}", q.requester, q.top)));
                results.push(("FR-SEC-03-ANSWER-ACCEPTED", views.answer_permission(q.id, false), String::new()));
                next = true;
            }
            2 if waited => {
                run(&views, "r");
                next = true;
            }
            3 if answered().is_some() => {
                let r = answered().unwrap_or_default();
                results.push(("FR-SEC-03-DENIED-STAYS-DENIED", r == "\"NotAllowedError\"", r));
                // Microphone: asked, then allowed.
                run(&views, "r=''; navigator.mediaDevices.getUserMedia({audio:true}).then(s=>r='granted:'+s.getAudioTracks().length).catch(e=>r=e.name); 0");
                next = true;
            }
            4 if !requests.is_empty() => {
                let q = requests.remove(0);
                results.push(("FR-SEC-03-MICROPHONE-ASKS", q.microphone && !q.camera, String::new()));
                views.answer_permission(q.id, true);
                next = true;
            }
            5 if waited => {
                run(&views, "r");
                next = true;
            }
            6 if answered().is_some() => {
                let r = answered().unwrap_or_default();
                results.push(("FR-SEC-03-ALLOWED-GETS-STREAM", r == "\"granted:1\"", r));
                run(&views, "r=''; navigator.geolocation.getCurrentPosition(()=>r='position', e=>r='geo:'+e.code); 0");
                next = true;
            }
            7 if !requests.is_empty() => {
                let q = requests.remove(0);
                let ok = q.location && !q.camera && q.requester == origin;
                results.push(("FR-SEC-03-LOCATION-ASKS", ok, q.requester));
                views.answer_permission(q.id, false);
                next = true;
            }
            8 if waited => {
                run(&views, "r");
                next = true;
            }
            9 if answered().is_some() => {
                let r = answered().unwrap_or_default();
                results.push(("FR-SEC-03-LOCATION-DENIED", r == "\"geo:1\"", r));
                run(&views, &format!(
                    "r=''; const f=document.createElement('iframe'); f.allow='camera; geolocation'; f.src='{other}/embed'; document.body.append(f); 0"
                ));
                next = true;
            }
            // An embedded site asks in its own name; its location is refused without a prompt.
            10 if !requests.is_empty() && waited => {
                let q = requests.remove(0);
                let ok = q.camera && q.requester == other && q.top == origin;
                results.push(("FR-SEC-02-EMBED-NAMED", ok, format!("{} on {}", q.requester, q.top)));
                results.push(("FR-SEC-02-EMBED-NO-LOCATION", requests.is_empty(), requests.len().to_string()));
                results.push(("FR-SEC-03-WAITING", is_permission_waiting(q.id), String::new()));
                // Leaving the page drops the request.
                let _ = views.reload_tab(tab);
                requests = vec![q];
                next = true;
            }
            11 if waited => {
                let q = requests.remove(0);
                results.push(("FR-SEC-03-DROPPED-ON-NAVIGATION", !is_permission_waiting(q.id), String::new()));
                run(&views, "window.open('/popup'); 0");
                next = true;
            }
            12 if waited => {
                let got = new_window.take().unwrap_or_default();
                results.push(("WRY-DELEGATE-STILL-OPENS-WINDOWS", got.ends_with("/popup"), got));
                next = true;
            }
            // The dialog in the chrome: what it says, and what each way out sends.
            13 if chrome_ready => {
                let _ = views.push_chrome_event(&Event::PermissionPrompt {
                    request_id: 7,
                    origin: "https://video.example".into(),
                    embedded_in: Some("https://news.example".into()),
                    permissions: vec!["camera".into(), "microphone".into()],
                });
                if let Ok(mut s) = reply.lock() {
                    *s = None;
                }
                let slot = reply.clone();
                let _ = views.inspect_sidebar_cb(
                    "(() => { const m = document.getElementById('panel-modal'); \
                     const text = m.querySelector('.panel-row-title').textContent; \
                     const labels = [...m.querySelectorAll('.panel-actions button')].map(b => b.textContent); \
                     m.querySelectorAll('.panel-actions button')[1].click(); \
                     return text + ' | ' + labels.join(','); })()",
                    move |raw| {
                        if let Ok(mut s) = slot.lock() {
                            *s = Some(raw);
                        }
                    },
                );
                next = true;
            }
            14 if answered().is_some() && waited => {
                let text = answered().unwrap_or_default();
                let ok = text
                    == "\"video.example wants to use your camera and microphone on news.example | Dismiss,Block,Allow\"";
                results.push(("FR-SEC-03-DIALOG-TEXT", ok, text));
                results.push(("FR-SEC-03-BLOCK-SENDS-ONCE", answers == ["7:block"], answers.join(",")));
                answers.clear();
                let _ = views.push_chrome_event(&Event::PermissionPrompt {
                    request_id: 8,
                    origin: "https://a.example".into(),
                    embedded_in: None,
                    permissions: vec!["location".into()],
                });
                let _ = views.inspect_sidebar_cb(
                    "window.LethePanels.closePanel()",
                    |_| {},
                );
                next = true;
            }
            15 if waited => {
                results.push(("FR-SEC-03-CLOSING-DISMISSES", answers == ["8:ask"], answers.join(",")));
                next = true;
            }
            16 => {
                for (name, ok, detail) in &results {
                    println!("PERMISSION_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!("PERMISSION_VERIFY_SUMMARY total={} pass={passed}", results.len());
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
                println!("PERMISSION_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("PERMISSION_VERIFY TIMEOUT at step={step}");
            std::process::exit(1);
        }
    });
}
