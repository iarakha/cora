//! S4 (docs/03 section 9): real WKWebView interactionState capture -> cora-store -> restore into a fresh view.
//! Local loopback fixture: /p1 -> /p2 (tall page, input). Sets scroll+input, captures state, saves via
//! Store, drops view, loads, restores into a NEW webview, verifies url/history/scroll/input.
//! Run: `cargo run -p cora-spikes --example s4_interaction_state`. Exit 0 PASS, 1 FAIL.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cora_store::{SessionTab, Store};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::NSData;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebView, WebViewBuilder, WebViewExtMacOS};

type Log = Arc<Mutex<Vec<String>>>;

fn serve() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut b = [0u8; 2048];
            let n = s.read(&mut b).unwrap_or(0);
            let req = String::from_utf8_lossy(&b[..n]);
            let body = if req.starts_with("GET /p2") {
                "<!doctype html><title>p2</title><body style='margin:0'><input id=i><div style='height:5000px'>tall</div></body>"
            } else {
                "<!doctype html><title>p1</title><body>p1</body>"
            };
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

fn build(win: &tao::window::Window, url: Option<&str>, log: &Log) -> WebView {
    let l = log.clone();
    let mut b = WebViewBuilder::new().with_on_page_load_handler(move |ev, u| {
        if matches!(ev, PageLoadEvent::Finished) {
            if let Ok(mut g) = l.lock() {
                g.push(u);
            }
        }
    });
    if let Some(u) = url {
        b = b.with_url(u);
    }
    b.build(win).expect("webview")
}

fn fail(m: &str) -> ! {
    println!("SPIKE S4 RESULT: FAIL {m}");
    std::process::exit(1)
}

fn main() {
    let port = serve();
    let base = format!("http://127.0.0.1:{port}");
    let db = std::env::temp_dir().join(format!("s4_{}.db", std::process::id()));
    let el = EventLoop::new();
    let win = WindowBuilder::new()
        .with_title("S4")
        .build(&el)
        .expect("win");
    let log: Log = Arc::default();
    let mut wv = Some(build(&win, Some(&format!("{base}/p1")), &log));
    let res: Arc<Mutex<Vec<String>>> = Arc::default();
    let (mut stage, mut seen, mut t) = (0u8, 0usize, Instant::now());
    let deadline = Instant::now() + Duration::from_secs(40);
    el.run(move |ev, _, cf| {
        *cf = ControlFlow::Poll;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = ev {
            *cf = ControlFlow::Exit;
        }
        if Instant::now() > deadline {
            fail(&format!("timeout stage={stage}"));
        }
        let n = log.lock().map(|g| g.len()).unwrap_or(0);
        let fresh = n > seen;
        let Some(w) = wv.as_ref() else { return };
        match stage {
            0 if fresh => {
                seen = n;
                let _ = w.evaluate_script(&format!("location.href='{base}/p2'"));
                stage = 1;
            }
            1 if fresh => {
                seen = n;
                let _ = w.evaluate_script("document.getElementById('i').value='typed';window.scrollTo(0,700)");
                t = Instant::now();
                stage = 2;
            }
            2 if t.elapsed() > Duration::from_millis(800) => {
                let wk = w.webview();
                // SAFETY: main thread; read-only property.
                let st = unsafe { wk.interactionState() };
                let Some(st) = st else { fail("interactionState nil") };
                let Ok(data) = st.downcast::<NSData>() else { fail("state not NSData") };
                let bytes = data.to_vec();
                println!("S4 captured {} bytes", bytes.len());
                // SAFETY: read-only property.
                let url = unsafe { wk.URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default();
                let mut s = Store::open(&db).unwrap_or_else(|e| fail(&format!("open {e}")));
                let tab = SessionTab { id: 1, url, title: "p2".into(), pinned: false, position: 0, active: true, interaction_state: Some(bytes.clone()) };
                s.save_session(&[tab]).unwrap_or_else(|e| fail(&format!("save {e}")));
                if let Err(e) = s.integrity_check() { fail(&format!("integrity {e}")) }
                drop(s);
                // fresh Store handle proves persistence
                let loaded = Store::open(&db).and_then(|s| s.load_session()).unwrap_or_else(|e| fail(&format!("load {e}")));
                let got = loaded[0].interaction_state.clone().unwrap_or_default();
                if got != bytes { fail("blob mismatch after store roundtrip") }
                println!("S4 stored+loaded url={} blob_equal=true", loaded[0].url);
                wv = None; // drop old view
                let nv = build(&win, None, &log);
                let obj: Retained<NSData> = NSData::with_bytes(&got);
                let any: &AnyObject = &obj;
                // SAFETY: main thread; value is NSData produced by WebKit's interactionState.
                unsafe { nv.webview().setInteractionState(Some(any)) };
                seen = log.lock().map(|g| g.len()).unwrap_or(0);
                wv = Some(nv);
                t = Instant::now();
                stage = 3;
            }
            3 if t.elapsed() > Duration::from_millis(1500) => {
                let _ = w.evaluate_script_with_callback(
                    "JSON.stringify({u:location.href,y:Math.round(scrollY),v:document.getElementById('i')&&document.getElementById('i').value,h:history.length})",
                    {
                        let r = res.clone();
                        move |s| { if let Ok(mut g) = r.lock() { g.push(s) } }
                    },
                );
                stage = 4;
            }
            4 => {
                let Some(js) = res.lock().ok().and_then(|g| g.first().cloned()) else { return };
                // SAFETY: read-only property.
                let back = unsafe { w.webview().canGoBack() };
                println!("S4 restored js={js} canGoBack={back}");
                let ok_url = js.contains("/p2");
                let ok_back = back && js.contains("\\\"h\\\":2}");
                let ok_scroll = js.contains("\\\"y\\\":700");
                let ok_form = js.contains("typed");
                println!("S4 url={ok_url} history={ok_back} scroll={ok_scroll} form={ok_form}");
                let _ = std::fs::remove_file(&db);
                if ok_url && ok_back && ok_scroll {
                    println!("SPIKE S4 RESULT: PASS url+history restored; scroll={ok_scroll} form={ok_form}");
                    std::process::exit(0)
                }
                fail("url/history not restored");
            }
            _ => {}
        }
    });
}
