//! End-to-end M1 runtime verification against real WKWebView, local HTTP, and self-signed TLS.
//! Run: `cargo run -p lethe-platform-macos --example m1_verify`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::{DEFAULT_SEARCH_TEMPLATE, ipc::TabId, tabs::TabManager};
use lethe_platform_macos::{ErrorKind, Ev, Views, cert_error};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tao::{
    dpi::LogicalSize,
    event::{Event as TaoEvent, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};

struct TempTls {
    dir: PathBuf,
    child: Child,
    port: u16,
}

impl Drop for TempTls {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn start_tls_fixture() -> Result<TempTls, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("lethe-m1-tls-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let ok = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            key.to_str().ok_or("bad key path")?,
            "-out",
            cert.to_str().ok_or("bad cert path")?,
            "-days",
            "1",
            "-subj",
            "/CN=127.0.0.1",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("openssl failed: {e}"))?;
    if !ok.success() {
        return Err("openssl req failed".into());
    }

    let probe = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = probe.local_addr().map_err(|e| e.to_string())?.port();
    drop(probe);

    let py = format!(
        r#"import http.server, os, ssl, sys, threading
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        b = b"<!doctype html><title>Self Signed OK</title><p>tls ok</p>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)
    def log_message(self, *a): pass
s = http.server.HTTPServer(("127.0.0.1", {port}), H)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain({:?}, {:?})
s.socket = ctx.wrap_socket(s.socket, server_side=True)
# The harness leaves through `process::exit`, which skips `Drop`: stop when its pipe closes.
threading.Thread(target=lambda: (sys.stdin.read(), os._exit(0)), daemon=True).start()
s.serve_forever()"#,
        cert.to_string_lossy(),
        key.to_string_lossy()
    );
    let child = Command::new("python3")
        .args(["-c", &py])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("python3 tls spawn failed: {e}"))?;

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Ok(TempTls { dir, child, port });
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("tls fixture did not start in time".into())
}

/// A 1 x 1 PNG.
const ICON: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn start_http_fixture() -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind http");
    let port = listener.local_addr().expect("addr").port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    listener.set_nonblocking(true).expect("nonblocking");
    thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0u8; 1024];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        if path == "/icon.png" {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                ICON.len()
                            );
                            let _ = stream.write_all(ICON);
                            return;
                        }
                        let (status, body) = match path {
                            "/ok" => (
                                "200 OK",
                                "<!doctype html><title>OK Page</title><link rel=\"icon\" href=\"/icon.png\"><p>lethe one lethe two lethe three</p>",
                            ),
                            "/ok2" => (
                                "200 OK",
                                "<!doctype html><title>Page Two</title><p>second</p>",
                            ),
                            "/missing" => (
                                "404 Not Found",
                                "<!doctype html><title>Server 404</title><p>gone from this server</p>",
                            ),
                            "/slow" => {
                                thread::sleep(Duration::from_secs(3));
                                ("200 OK", "<!doctype html><title>Slow</title>")
                            }
                            _ => ("200 OK", "ok"),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break,
            }
        }
    });
    (port, stop)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    WaitChromeAndInitialOk,
    WaitOk2,
    WaitBackToOk,
    WaitForwardToOk2,
    WaitSlowStop,
    WaitTab2,
    WaitReopened,
    WaitBackForFind,
    WaitFind1,
    WaitFind2,
    WaitFind3,
    WaitFindWrap,
    WaitFindBackWrap,
    WaitFindZero,
    Wait404ServerPage,
    WaitUnreachableError,
    WaitCertError,
    WaitCertProceedLoaded,
    Done,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let (http_port, stop_http) = start_http_fixture();
    let tls = start_tls_fixture().map_err(std::io::Error::other)?;
    let tls_port = tls.port;

    let ok_url = format!("http://127.0.0.1:{http_port}/ok");
    let ok2_url = format!("http://127.0.0.1:{http_port}/ok2");
    let slow_url = format!("http://127.0.0.1:{http_port}/slow");
    let missing_url = format!("http://127.0.0.1:{http_port}/missing");
    let tls_url = format!("https://127.0.0.1:{tls_port}/tls");

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let (_menu, menu_handle) = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe M1 Verify")
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&event_loop)?;

    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let t1 = tabs.open_tab(ok_url.clone());
    views.open_tab(&window, t1, &ok_url)?;

    let mut t2: Option<TabId> = None;
    let mut t2_reopen: Option<TabId> = None;
    let mut stage = Stage::WaitChromeAndInitialOk;
    let mut saw_chrome = false;
    let mut saw_t1_finish = false;
    let mut saw_t1_favicon = false;
    let saw_t1_ipc_none = Arc::new(AtomicBool::new(false));
    // Title and text of the server's own 404 page, read from the tab (01 OD-15).
    let server_404: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut slow_started_at: Option<Instant> = None;
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let deadline = t0 + Duration::from_secs(35);

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(
            (t0 + Duration::from_millis(50)).max(Instant::now() + Duration::from_millis(25)),
        );
        if Instant::now() > deadline && stage != Stage::Done {
            eprintln!(
                "TIMEOUT at stage={stage:?} saw_chrome={saw_chrome} saw_t1_finish={saw_t1_finish} saw_t1_favicon={saw_t1_favicon} saw_t1_ipc_none={}",
                saw_t1_ipc_none.load(Ordering::SeqCst)
            );
            for (k, ok, msg) in &results {
                eprintln!("  [{ok}] {k}: {msg}");
            }
            stop_http.store(true, Ordering::Relaxed);
            std::process::exit(1);
        }

        match event {
            TaoEvent::UserEvent(Ev::ChromeRequest {
                result: Ok(req), ..
            }) => {
                if matches!(
                    req.cmd,
                    lethe_core::ipc::Command::ChromeReady { fcp_ms: None }
                ) {
                    saw_chrome = true;
                }
            }
            TaoEvent::UserEvent(Ev::FaviconChanged { tab, favicon }) => {
                if stage == Stage::WaitChromeAndInitialOk && tab == t1 {
                    // A small picture of the page's icon, which the session can keep.
                    if favicon
                        .as_deref()
                        .is_some_and(|f| f.starts_with("data:image/png;base64,"))
                    {
                        saw_t1_favicon = true;
                    }
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad { tab, started, url }) => {
                if !started {
                    let _ = views.fetch_favicon(tab);
                    let (can_b, can_f) = views.nav_capabilities(tab);
                    menu_handle.sync(can_b, can_f, tabs.has_closed_tabs(), false);
                }
                match stage {
                    Stage::WaitChromeAndInitialOk if tab == t1 && !started && url == ok_url => {
                        saw_t1_finish = true;
                        let flag = saw_t1_ipc_none.clone();
                        let _ = views.inspect_tab(
                            t1,
                            "typeof window.ipc + '|' + document.title",
                            move |res| {
                                if res.contains("undefined|OK Page") {
                                    flag.store(true, Ordering::SeqCst);
                                }
                            },
                        );
                    }
                    Stage::Wait404ServerPage if tab == t1 && !started && url == missing_url => {
                        let slot = server_404.clone();
                        let _ = views.inspect_tab(
                            t1,
                            "document.title + '|' + document.body.innerText",
                            move |res| {
                                *slot.lock().unwrap() = Some(res.to_string());
                            },
                        );
                    }
                    Stage::WaitOk2 if tab == t1 && !started && url == ok2_url => {
                        let (can_b, can_f) = views.nav_capabilities(t1);
                        let pass = can_b && !can_f;
                        results.push((
                            "FR-NAV-02-hist",
                            pass,
                            format!("can_back={can_b} can_forward={can_f}"),
                        ));
                        stage = Stage::WaitBackToOk;
                        let _ = views.go_back(t1);
                    }
                    Stage::WaitBackToOk if tab == t1 && !started && url == ok_url => {
                        let (can_b, can_f) = views.nav_capabilities(t1);
                        let pass = !can_b && can_f;
                        results.push((
                            "FR-NAV-02-back",
                            pass,
                            format!("can_back={can_b} can_forward={can_f}"),
                        ));
                        stage = Stage::WaitForwardToOk2;
                        let _ = views.go_forward(t1);
                    }
                    Stage::WaitForwardToOk2 if tab == t1 && !started && url == ok2_url => {
                        let (can_b, can_f) = views.nav_capabilities(t1);
                        let pass = can_b && !can_f;
                        results.push((
                            "FR-NAV-02-fwd",
                            pass,
                            format!("can_back={can_b} can_forward={can_f}"),
                        ));
                        stage = Stage::WaitSlowStop;
                        slow_started_at = Some(Instant::now());
                        let _ = views.navigate_tab(t1, &slow_url);
                    }
                    Stage::WaitTab2 if Some(tab) == t2 && !started && url == ok2_url => {
                        let _ = views.activate_tab(&window, t1);
                        let _ = tabs.activate(t1);
                        let closed_next = tabs.close_tab(t2.unwrap());
                        let _ = views.close_tab(t2.unwrap());
                        let closed = tabs.pop_closed_tab();
                        let ok_close = closed_next == Some(t1)
                            && closed.as_ref().is_some_and(|c| c.url == ok2_url);
                        if let Some(c) = closed {
                            let rid = tabs.open_tab_at(c.index, c.url.clone());
                            t2_reopen = Some(rid);
                            let _ = views.open_tab(&window, rid, &c.url);
                            results.push((
                                "FR-TAB-01/02",
                                ok_close,
                                format!("reopened tab {:?} at idx {}", rid, c.index),
                            ));
                            stage = Stage::WaitReopened;
                        }
                    }
                    Stage::WaitReopened if Some(tab) == t2_reopen && !started && url == ok2_url => {
                        let _ = views.activate_tab(&window, t1);
                        let _ = tabs.activate(t1);
                        stage = Stage::WaitBackForFind;
                        let _ = views.go_back(t1);
                    }
                    Stage::WaitBackForFind if tab == t1 && !started && url == ok_url => {
                        stage = Stage::WaitFind1;
                        let _ = views.find_in_tab(t1, "lethe", false, false);
                    }
                    Stage::WaitCertProceedLoaded if tab == t1 && !started && url == tls_url => {
                        let insecure = views.is_insecure_url(&tls_url);
                        let sec_https =
                            lethe_core::tabs::security_for_url("https://example.com/", false);
                        let sec_http = lethe_core::tabs::security_for_url(&ok_url, false);
                        let sec_proceed = lethe_core::tabs::security_for_url(&tls_url, insecure);
                        let sec_ok = sec_https == lethe_core::ipc::SecurityState::Secure
                            && sec_http == lethe_core::ipc::SecurityState::Warning
                            && sec_proceed == lethe_core::ipc::SecurityState::Warning;
                        results.push((
                            "FR-NAV-03-security",
                            sec_ok,
                            format!(
                                "https={sec_https:?} http={sec_http:?} proceed={sec_proceed:?}"
                            ),
                        ));
                        results.push((
                            "FR-SEC-05-proceed",
                            insecure,
                            format!("loaded {url} insecure_flag={insecure}"),
                        ));
                        // The facts Site info lists for the certificate on this page.
                        let certificate = views.page_certificate(t1);
                        results.push((
                            "FR-SEC-01-certificate",
                            certificate.as_ref().is_some_and(|c| {
                                c.details.not_before < c.details.not_after
                                    && c.details.subject.is_some()
                                    && c.fingerprint.len() == 95
                            }),
                            format!("{certificate:?}"),
                        ));
                        stage = Stage::Done;
                    }
                    _ => {}
                }
            }
            TaoEvent::UserEvent(Ev::FindStepDone {
                tab,
                query,
                case_sensitive,
                found,
            }) => {
                if found {
                    let _ = views.count_find_matches(tab, &query, case_sensitive);
                } else if stage == Stage::WaitFindZero {
                    results.push(("FR-FIND-01-zero", true, "0 matches reported cleanly".into()));
                    stage = Stage::Wait404ServerPage;
                    let _ = views.navigate_tab(t1, &missing_url);
                }
            }
            TaoEvent::UserEvent(Ev::FindMatch {
                tab,
                query: _,
                active_match,
                total_matches,
            }) => match stage {
                Stage::WaitFind1 if tab == t1 => {
                    results.push((
                        "FR-FIND-01-first",
                        active_match == 1 && total_matches == 3,
                        format!("{active_match} of {total_matches}"),
                    ));
                    stage = Stage::WaitFind2;
                    let _ = views.find_in_tab(t1, "lethe", false, false);
                }
                Stage::WaitFind2 if tab == t1 => {
                    results.push((
                        "FR-FIND-01-next",
                        active_match == 2 && total_matches == 3,
                        format!("{active_match} of {total_matches}"),
                    ));
                    stage = Stage::WaitFind3;
                    let _ = views.find_in_tab(t1, "lethe", false, false);
                }
                Stage::WaitFind3 if tab == t1 => {
                    results.push((
                        "FR-FIND-01-third",
                        active_match == 3 && total_matches == 3,
                        format!("{active_match} of {total_matches}"),
                    ));
                    stage = Stage::WaitFindWrap;
                    let _ = views.find_in_tab(t1, "lethe", false, false);
                }
                Stage::WaitFindWrap if tab == t1 => {
                    results.push((
                        "FR-FIND-01-wrap-fwd",
                        active_match == 1 && total_matches == 3,
                        format!("{active_match} of {total_matches}"),
                    ));
                    stage = Stage::WaitFindBackWrap;
                    let _ = views.find_in_tab(t1, "lethe", false, true);
                }
                Stage::WaitFindBackWrap if tab == t1 => {
                    results.push((
                        "FR-FIND-01-wrap-back",
                        active_match == 3 && total_matches == 3,
                        format!("{active_match} of {total_matches}"),
                    ));
                    stage = Stage::WaitFindZero;
                    let _ = views.find_in_tab(t1, "zzzz_nomatch", false, false);
                }
                _ => {}
            },
            TaoEvent::UserEvent(Ev::NavigationFailed {
                tab,
                kind,
                url,
                code,
                cert,
            }) => {
                let html = cert_error::render_error_page(
                    kind,
                    &url,
                    code.as_deref(),
                    cert.as_ref(),
                    true,
                    kind == ErrorKind::Certificate,
                );
                let _ = views.show_error_page(tab, &html);
                match (stage, kind) {
                    (Stage::Wait404ServerPage, _) => {
                        // The server's 404 page must not be replaced by a Lethe error page.
                        results.push((
                            "FR-ERR-02-404-server-page",
                            false,
                            format!("Lethe error page {kind:?} for {url}"),
                        ));
                        stage = Stage::WaitUnreachableError;
                        let _ = views.navigate_tab(t1, "https://nonexistent.invalid/");
                    }
                    (Stage::WaitUnreachableError, ErrorKind::UnreachableHost) => {
                        results.push((
                            "FR-ERR-02-unreachable",
                            html.contains("can’t be reached"),
                            url,
                        ));
                        stage = Stage::WaitCertError;
                        let _ = views.navigate_tab(t1, &tls_url);
                    }
                    (Stage::WaitCertError, ErrorKind::Certificate) => {
                        // The fixture is self-signed for IP 127.0.0.1: only the issuer fails.
                        let rows_ok = cert.as_ref().is_some_and(|c| {
                            c.issuer_trusted == Some(false)
                                && !c.name_mismatch
                                && c.date.is_none()
                                && c.name.as_deref() == Some("127.0.0.1")
                        }) && html.contains("Certificate issuer")
                            && html.contains("Not trusted");
                        results.push(("FR-SEC-05-rows", rows_ok, format!("{cert:?}")));
                        results.push((
                            "FR-SEC-05-block",
                            html.contains("Your connection isn’t private")
                                && html.contains(cert_error::CERT_ERROR_PROCEED_URL),
                            url,
                        ));
                        views.allow_insecure_host("127.0.0.1");
                        stage = Stage::WaitCertProceedLoaded;
                        let _ = views.navigate_tab(t1, &tls_url);
                    }
                    _ => {}
                }
            }
            TaoEvent::NewEvents(StartCause::ResumeTimeReached { .. })
            | TaoEvent::MainEventsCleared => {
                let page_404 = if stage == Stage::Wait404ServerPage {
                    server_404.lock().unwrap().take()
                } else {
                    None
                };
                if let Some(res) = page_404 {
                    results.push((
                        "FR-ERR-02-404-server-page",
                        res.contains("Server 404") && res.contains("gone from this server"),
                        res,
                    ));
                    stage = Stage::WaitUnreachableError;
                    let _ = views.navigate_tab(t1, "https://nonexistent.invalid/");
                } else if stage == Stage::WaitChromeAndInitialOk
                    && saw_chrome
                    && saw_t1_finish
                    && saw_t1_favicon
                    && saw_t1_ipc_none.load(Ordering::SeqCst)
                {
                    let resolved = lethe_core::resolve_to_url(&ok2_url, DEFAULT_SEARCH_TEMPLATE);
                    results.push((
                        "FR-NAV-01/06",
                        resolved.as_deref() == Some(ok2_url.as_str()),
                        "initial ok + favicon + no ipc".into(),
                    ));
                    stage = Stage::WaitOk2;
                    let _ = views.navigate_tab(t1, &ok2_url);
                } else if stage == Stage::WaitSlowStop
                    && let Some(st) = slow_started_at
                    && st.elapsed() >= Duration::from_millis(250)
                {
                    slow_started_at = None;
                    let stop_res = views.stop_tab(t1);
                    results.push((
                        "FR-NAV-02-stop",
                        stop_res.is_ok(),
                        "stopped slow load".into(),
                    ));
                    let new_id = tabs.open_tab(ok2_url.clone());
                    t2 = Some(new_id);
                    let _ = views.open_tab(&window, new_id, &ok2_url);
                    stage = Stage::WaitTab2;
                } else if stage == Stage::Done {
                    let all_ok = results.iter().all(|(_, ok, _)| *ok);
                    for (name, ok, detail) in &results {
                        println!("M1_VERIFY check={name} pass={ok} detail={detail}");
                    }
                    println!(
                        "M1_VERIFY_SUMMARY total={} pass={} ms={}",
                        results.len(),
                        results.iter().filter(|r| r.1).count(),
                        t0.elapsed().as_millis()
                    );
                    stop_http.store(true, Ordering::Relaxed);
                    if all_ok {
                        *flow = ControlFlow::Exit;
                    } else {
                        std::process::exit(1);
                    }
                }
            }
            _ => {}
        }
    });
}
