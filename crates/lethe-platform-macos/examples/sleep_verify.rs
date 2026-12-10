//! Live verification of tab sleep (FR-TAB-13/14, T-202/T-203): the page-side guard that protects
//! form input and media, and the sleep -> wake round trip that restores history and scroll.
//!
//! Run: `cargo run -q -p lethe-platform-macos --example sleep_verify`
//!
//! The app-level glue (idle clock, settings, exemptions) is covered by the unit tests in
//! `lethe_core::sleep`; this example covers what only a real WKWebView can answer.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::{ipc::TabId, sleep::SleepVerdict, tabs::TabManager};
use lethe_platform_macos::{Ev, Views};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event as TaoEvent, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};

const OVERALL_TIMEOUT: Duration = Duration::from_secs(60);

fn page(path: &str) -> Option<String> {
    let head = "<!doctype html><html><head><meta charset=\"utf-8\">";
    if let Some(n) = path.strip_prefix("/long/") {
        return Some(format!(
            "{head}<title>Long {n}</title></head><body style=\"margin:0\"><div style=\"height:6000px\">Long page {n}</div></body></html>"
        ));
    }
    match path {
        "/clean" => Some(format!(
            "{head}<title>Clean</title></head><body>clean</body></html>"
        )),
        "/form" => Some(format!(
            "{head}<title>Form</title></head><body>\
             <input id=\"a\" type=\"text\"><textarea id=\"t\"></textarea>\
             <input id=\"c\" type=\"checkbox\"></body></html>"
        )),
        "/prefilled" => Some(format!(
            "{head}<title>Prefilled</title></head><body>\
             <input id=\"a\" type=\"text\" value=\"server default\"></body></html>"
        )),
        "/media" => Some(format!(
            "{head}<title>Media</title></head><body><audio id=\"au\" loop></audio><script>\
             const n=8000,b=new Uint8Array(44+n),d=new DataView(b.buffer);\
             const w=(o,s)=>{{for(let i=0;i<s.length;i++)b[o+i]=s.charCodeAt(i)}};\
             w(0,'RIFF');d.setUint32(4,36+n,true);w(8,'WAVEfmt ');d.setUint32(16,16,true);\
             d.setUint16(20,1,true);d.setUint16(22,1,true);d.setUint32(24,8000,true);\
             d.setUint32(28,8000,true);d.setUint16(32,1,true);d.setUint16(34,8,true);\
             w(36,'data');d.setUint32(40,n,true);\
             for(let i=0;i<n;i++)b[44+i]=128+Math.round(100*Math.sin(i/6));\
             const au=document.getElementById('au');au.volume=1;\
             au.src=URL.createObjectURL(new Blob([b],{{type:'audio/wav'}}));\
             window.startAudio=()=>au.play().then(()=>'playing',e=>'blocked:'+e.name);\
             </script></body></html>"
        )),
        _ => None,
    }
}

fn start_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture server");
    let port = listener.local_addr().expect("addr").port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/");
                let (status, body) = match page(path) {
                    Some(b) => ("200 OK", b),
                    None => ("404 Not Found", String::from("not found")),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            });
        }
    });
    port
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    SecondPage,
    Prepare,
    Settle,
    Verdicts,
    WakeLoad,
    WakeCheck,
    MediaStart,
    MediaLoad,
    MediaCheck,
    Done,
}

type Slot = Arc<Mutex<HashMap<&'static str, String>>>;

fn run_js(views: &Views, tab: TabId, slot: &Slot, key: &'static str, js: &str) {
    let slot = slot.clone();
    views
        .inspect_tab(tab, js, move |raw| {
            slot.lock().unwrap().insert(key, raw);
        })
        .expect("inspect_tab");
}

fn take(slot: &Slot, key: &'static str) -> Option<String> {
    slot.lock().unwrap().remove(key)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = start_server();
    let base = format!("http://127.0.0.1:{port}");
    let t0 = Instant::now();
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let window = hidden
        .with_title("Lethe sleep verify")
        .with_inner_size(LogicalSize::new(1000.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();

    let url_a = format!("{base}/clean");
    let url_b1 = format!("{base}/long/1");
    let url_b2 = format!("{base}/long/2");
    let url_c = format!("{base}/form");
    let url_d = format!("{base}/prefilled");
    let url_m = format!("{base}/media");

    let mut started = false;
    let (mut a, mut b, mut c, mut d, mut m) = (TabId(0), TabId(0), TabId(0), TabId(0), TabId(0));
    let mut phase = Phase::Loading;
    let mut loads: HashMap<TabId, u32> = HashMap::new();
    let slot: Slot = Arc::new(Mutex::new(HashMap::new()));
    let verdicts: Arc<Mutex<HashMap<TabId, SleepVerdict>>> = Arc::new(Mutex::new(HashMap::new()));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut wake_started = Instant::now();
    let mut prepare_started = Instant::now();
    let mut got_scroll = false;
    let mut got_type = false;
    let mut settle_until = Instant::now();
    let mut saved_state_len = 0usize;
    let deadline = Instant::now() + OVERALL_TIMEOUT;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(80));
        if Instant::now() > deadline {
            for (name, ok, detail) in &results {
                println!("SLEEP_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("SLEEP_VERIFY TIMEOUT at phase={phase:?}");
            std::process::exit(1);
        }
        match event {
            TaoEvent::NewEvents(StartCause::Init) if !started => {
                started = true;
                for (slot_id, url) in [
                    (&mut a, &url_a),
                    (&mut b, &url_b1),
                    (&mut c, &url_c),
                    (&mut d, &url_d),
                ] {
                    let id = tabs.open_tab(url.clone());
                    *slot_id = id;
                    views.open_tab(&window, id, url).expect("open tab");
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad {
                tab,
                started: false,
                ..
            }) => {
                *loads.entry(tab).or_insert(0) += 1;
            }
            TaoEvent::UserEvent(Ev::SleepCheck { tab, verdict }) => {
                verdicts.lock().unwrap().insert(tab, verdict);
            }
            _ => {}
        }
        if !started {
            return;
        }
        let n = |t: TabId| loads.get(&t).copied().unwrap_or(0);

        match phase {
            Phase::Loading => {
                if [a, b, c, d].iter().all(|t| n(*t) >= 1) {
                    run_js(&views, b, &slot, "nav_b", "location.href = '/long/2'; 'ok'");
                    phase = Phase::SecondPage;
                }
            }
            Phase::SecondPage => {
                if n(b) >= 2 {
                    run_js(&views, b, &slot, "scroll_b", "window.scrollTo(0, 600); String(window.scrollY)");
                    run_js(
                        &views,
                        c,
                        &slot,
                        "type_c",
                        "document.getElementById('a').value='draft text'; \
                         document.getElementById('t').value='more'; 'ok'",
                    );
                    prepare_started = Instant::now();
                    phase = Phase::Prepare;
                }
            }
            Phase::Prepare => {
                // Each answer can arrive on its own tick; remember it instead of consuming it twice.
                if !got_scroll && take(&slot, "scroll_b").is_some() {
                    got_scroll = true;
                }
                if !got_type && take(&slot, "type_c").is_some() {
                    got_type = true;
                }
                if got_scroll && got_type {
                    settle_until = Instant::now() + Duration::from_millis(1200);
                    phase = Phase::Settle;
                } else if prepare_started.elapsed() > Duration::from_secs(3) {
                    // WebKit can hold script callbacks of a view that is not on screen; ask again.
                    if !got_scroll {
                        run_js(&views, b, &slot, "scroll_b", "window.scrollTo(0, 600); String(window.scrollY)");
                    }
                    if !got_type {
                        run_js(
                            &views,
                            c,
                            &slot,
                            "type_c",
                            "document.getElementById('a').value='draft text'; \
                             document.getElementById('t').value='more'; 'ok'",
                        );
                    }
                    prepare_started = Instant::now();
                }
            }
            Phase::Settle => {
                if Instant::now() >= settle_until {
                    // Only the clean tab `a` stays on screen; b, c, d are the sleep candidates.
                    views.activate_tab(&window, a).expect("activate a");
                    for t in [b, c, d] {
                        views.check_sleep(t).expect("check_sleep");
                    }
                    phase = Phase::Verdicts;
                }
            }
            Phase::Verdicts => {
                let v = verdicts.lock().unwrap().clone();
                if [b, c, d].iter().all(|t| v.contains_key(t)) {
                    results.push((
                        "clean_tab_is_safe",
                        v[&b] == SleepVerdict::Safe,
                        format!("{:?}", v[&b]),
                    ));
                    results.push((
                        "edited_form_blocks_sleep",
                        v[&c] == SleepVerdict::FormEdited,
                        format!("{:?}", v[&c]),
                    ));
                    results.push((
                        "server_prefilled_form_is_safe",
                        v[&d] == SleepVerdict::Safe,
                        format!("{:?}", v[&d]),
                    ));
                    // Sleep `b` the way the app does: keep its state, drop the view.
                    let state = views.capture_tab_state(b);
                    saved_state_len = state.as_ref().map_or(0, Vec::len);
                    results.push((
                        "state_captured",
                        saved_state_len > 0,
                        format!("{saved_state_len} bytes"),
                    ));
                    views.discard_tab(b).expect("discard");
                    results.push((
                        "sleeping_tab_has_no_view",
                        !views.has_tab_view(b),
                        String::new(),
                    ));
                    views
                        .open_tab_with_options(
                            &window,
                            b,
                            &url_b2,
                            false,
                            true,
                            state.as_deref().filter(|s| !s.is_empty()),
                        )
                        .expect("wake");
                    wake_started = Instant::now();
                    phase = Phase::WakeLoad;
                }
            }
            Phase::WakeLoad => {
                if n(b) >= 3 {
                    run_js(
                        &views,
                        b,
                        &slot,
                        "wake_b",
                        "JSON.stringify({href: location.href, y: Math.round(window.scrollY)})",
                    );
                    phase = Phase::WakeCheck;
                } else if wake_started.elapsed() > Duration::from_secs(10) {
                    results.push(("wake_loads", false, "no page load after wake".into()));
                    phase = Phase::MediaStart;
                }
            }
            Phase::WakeCheck => {
                if let Some(raw) = take(&slot, "wake_b") {
                    let v: serde_json::Value = serde_json::from_str::<String>(&raw)
                        .ok()
                        .and_then(|inner| serde_json::from_str(&inner).ok())
                        .unwrap_or(serde_json::Value::Null);
                    let ok_url = v["href"].as_str().is_some_and(|h| h.ends_with("/long/2"));
                    let y = v["y"].as_i64().unwrap_or(-1);
                    let (can_back, _) = views.nav_capabilities(b);
                    results.push((
                        "wake_restores_page",
                        ok_url,
                        format!("{raw} state_bytes={saved_state_len}"),
                    ));
                    results.push((
                        "wake_restores_scroll",
                        y >= 500,
                        format!("scrollY={y} (set to 600 before sleep)"),
                    ));
                    results.push((
                        "wake_restores_history",
                        can_back,
                        format!("can_go_back={can_back}"),
                    ));
                    phase = Phase::MediaStart;
                } else if wake_started.elapsed() > Duration::from_secs(14) {
                    results.push(("wake_restores_page", false, "no reply".into()));
                    phase = Phase::MediaStart;
                } else if wake_started.elapsed() > Duration::from_millis(1500)
                    && wake_started.elapsed().as_millis() % 400 < 90
                {
                    // Scroll restore can land after the load event; ask again.
                    run_js(
                        &views,
                        b,
                        &slot,
                        "wake_b",
                        "JSON.stringify({href: location.href, y: Math.round(window.scrollY)})",
                    );
                }
            }
            Phase::MediaStart => {
                m = tabs.open_tab(url_m.clone());
                views.open_tab(&window, m, &url_m).expect("open media tab");
                phase = Phase::MediaLoad;
            }
            Phase::MediaLoad => {
                if n(m) >= 1 {
                    run_js(&views, m, &slot, "play_m", "window.startAudio()");
                    wake_started = Instant::now();
                    phase = Phase::MediaCheck;
                }
            }
            Phase::MediaCheck => {
                if wake_started.elapsed() > Duration::from_millis(1500) {
                    if !verdicts.lock().unwrap().contains_key(&m) {
                        // Move the tab off screen like a real sleep candidate, then ask.
                        views.activate_tab(&window, a).expect("activate a");
                        views.check_sleep(m).expect("check_sleep");
                    }
                    let v = verdicts.lock().unwrap().get(&m).copied();
                    if let Some(v) = v {
                        let started = take(&slot, "play_m").unwrap_or_default();
                        if started.contains("blocked") {
                            println!(
                                "SLEEP_VERIFY check=playing_media_blocks_sleep pass=skip detail=autoplay refused by WebKit ({started}); verdict={v:?}"
                            );
                        } else {
                            results.push((
                                "playing_media_blocks_sleep",
                                v == SleepVerdict::MediaPlaying,
                                format!("{v:?} play={started}"),
                            ));
                        }
                        phase = Phase::Done;
                    }
                }
            }
            Phase::Done => {
                let mut all = true;
                for (name, ok, detail) in &results {
                    println!("SLEEP_VERIFY check={name} pass={ok} detail={detail}");
                    all &= *ok;
                }
                println!("SLEEP_VERIFY {}", if all { "ALL PASS" } else { "FAILED" });
                std::process::exit(i32::from(!all));
            }
        }
    });
}
