//! T-201 memory baseline: 40 live tabs on fixed local fixtures, before tab sleep exists (NFR-PERF-04).
//!
//! Run (release, as TC-NFR-PERF-04-01 asks; debug assertions only bring in the unseen-window helpers):
//! `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo run --release -p lethe-platform-macos --example perf_baseline`
//!
//! Optional: `PERF_TABS=<n>` changes the tab count (default 40).
//! `PERF_SLEEP=1` puts every tab except the last to sleep after loading (T-205), the same way the app does.
//! `PERF_URLS="<url> <url> ..."` loads these pages, one tab each, instead of the fixtures; a page that has not
//! finished within the load timeout is measured as it is. The window is never shown.
//! `PERF_BLOCK=0` opens the tabs without Lethe's content blocker (on by default, as in the app).
//! The CPU time used by all those processes between the first and the last sample is printed too.
//!
//! What it measures: physical footprint (`footprint`, bytes) of this process plus every WebKit helper
//! process that appeared after the window was built (a before/after process list, because no public API maps a
//! `WKWebView` to its process). Other apps that start WebKit helpers during the run add noise, so the helper
//! count is printed next to the totals. The fixture pages are synthetic and light: real sites use more memory.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lethe_core::tabs::TabManager;
use lethe_platform_macos::{Ev, Views, background_window, draw_unseen};
use std::{
    collections::HashSet,
    io::{Read, Write},
    net::{TcpListener, ToSocketAddrs},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event as TaoEvent, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};

const SAMPLES: usize = 3;
const SAMPLE_GAP: Duration = Duration::from_secs(10);
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
const SETTLE: Duration = Duration::from_secs(8);

/// Deterministic fixture page: about 30 KB of text, a list and an inline SVG, no external requests.
fn fixture_page(n: usize) -> String {
    let mut html = String::with_capacity(40_000);
    html.push_str("<!doctype html><html><head><meta charset=\"utf-8\">");
    html.push_str(&format!("<title>Fixture {n}</title>"));
    html.push_str("<style>body{font:16px/1.5 system-ui;margin:2rem auto;max-width:44rem}li{margin:.2rem 0}</style></head><body>");
    html.push_str(&format!("<h1>Fixture page {n}</h1>"));
    for p in 0..60 {
        html.push_str(&format!(
            "<p>Paragraph {p} of fixture {n}. The quick brown fox jumps over the lazy dog while the browser keeps a plain page in memory. \
             Lethe uses this text only to give every tab a similar light document.</p>"
        ));
    }
    html.push_str("<ul>");
    for i in 0..40 {
        html.push_str(&format!("<li>Item {i} of fixture {n}</li>"));
    }
    html.push_str("</ul>");
    html.push_str(&format!(
        "<svg width=\"200\" height=\"60\" xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"200\" height=\"60\" fill=\"#{:06x}\"/></svg>",
        (n * 2_654_435) & 0xFF_FFFF
    ));
    html.push_str("</body></html>");
    html
}

/// Serves `/p/<n>` for any host name on a loopback port; one thread per connection.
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
                let idx = path
                    .strip_prefix("/p/")
                    .and_then(|s| s.parse::<usize>().ok());
                let (status, body) = match idx {
                    Some(i) => ("200 OK", fixture_page(i)),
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

/// WebKit helper processes (pid, executable path) currently running, any app.
fn webkit_helpers() -> Vec<(u32, String)> {
    let Ok(out) = Command::new("ps").args(["-axo", "pid=,comm="]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, comm) = l.split_once(char::is_whitespace)?;
            let comm = comm.trim();
            if !comm.contains("com.apple.WebKit") {
                return None;
            }
            Some((pid.parse().ok()?, comm.to_string()))
        })
        .collect()
}

fn helper_kind(path: &str) -> &'static str {
    if path.contains("WebContent") {
        "webcontent"
    } else if path.contains("GPU") {
        "gpu"
    } else if path.contains("Networking") {
        "networking"
    } else {
        "other"
    }
}

/// CPU seconds used so far by this process and the helpers that are not in `before`.
fn cpu_seconds(before: &HashSet<u32>) -> f64 {
    let mut pids: Vec<String> = vec![std::process::id().to_string()];
    pids.extend(
        webkit_helpers()
            .into_iter()
            .filter(|(p, _)| !before.contains(p))
            .map(|(p, _)| p.to_string()),
    );
    let Ok(out) = Command::new("ps")
        .args(["-o", "time=", "-p", &pids.join(",")])
        .output()
    else {
        return 0.0;
    };
    // `[hours:]minutes:seconds.hundredths`
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| {
            l.trim()
                .split(':')
                .fold(0.0, |t, part| t * 60.0 + part.parse::<f64>().unwrap_or(0.0))
        })
        .sum()
}

/// Physical footprint in bytes via `footprint`, killed after 5 s.
fn footprint(pid: u32) -> Option<u64> {
    let mut c = Command::new("footprint")
        .args(["-f", "bytes", "--noCategories", "-p", &pid.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let t = Instant::now();
    loop {
        if let Some(status) = c.try_wait().ok()? {
            if !status.success() {
                return None;
            }
            break;
        }
        if t.elapsed() > Duration::from_secs(5) {
            let _ = c.kill();
            let _ = c.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let mut out = String::new();
    c.stdout.take()?.read_to_string(&mut out).ok()?;
    out.split("Footprint:")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[derive(Default)]
struct Sample {
    main: u64,
    webcontent: u64,
    gpu: u64,
    networking: u64,
    other: u64,
    helpers: usize,
    webcontent_count: usize,
    missing: usize,
}

impl Sample {
    fn total(&self) -> u64 {
        self.main + self.webcontent + self.gpu + self.networking + self.other
    }
}

fn measure(before: &HashSet<u32>) -> Sample {
    let mut s = Sample::default();
    match footprint(std::process::id()) {
        Some(b) => s.main = b,
        None => s.missing += 1,
    }
    for (pid, path) in webkit_helpers() {
        if before.contains(&pid) {
            continue;
        }
        s.helpers += 1;
        let kind = helper_kind(&path);
        if kind == "webcontent" {
            s.webcontent_count += 1;
        }
        let Some(b) = footprint(pid) else {
            s.missing += 1;
            continue;
        };
        match kind {
            "webcontent" => s.webcontent += b,
            "gpu" => s.gpu += b,
            "networking" => s.networking += b,
            _ => s.other += b,
        }
    }
    s
}

fn median(mut v: Vec<u64>) -> u64 {
    v.sort_unstable();
    v[v.len() / 2]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let urls: Vec<String> = std::env::var("PERF_URLS")
        .map(|v| v.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    let tab_count: usize = if urls.is_empty() {
        std::env::var("PERF_TABS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(40)
    } else {
        urls.len()
    };
    let sleep_mode = std::env::var("PERF_SLEEP").is_ok_and(|v| v == "1");
    let block = std::env::var("PERF_BLOCK").map_or(true, |v| v != "0");
    let port = start_server();
    let hosts_resolve = "t1.localhost:80".to_socket_addrs().is_ok();
    println!(
        "PERF_BASELINE setup tabs={tab_count} port={port} per_tab_hosts={hosts_resolve} sleep={sleep_mode}"
    );

    let before: HashSet<u32> = webkit_helpers().into_iter().map(|(p, _)| p).collect();
    let t0 = Instant::now();
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let window = background_window(&mut event_loop)
        .with_title("Lethe perf baseline")
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&event_loop)?;
    draw_unseen(&window);
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let mut tabs = TabManager::new();
    let mut tab_ids = Vec::new();
    let mut started = false;
    let mut loaded: HashSet<_> = HashSet::new();
    let mut load_deadline = Instant::now() + LOAD_TIMEOUT;
    let mut settled_at: Option<Instant> = None;
    let mut samples: Vec<Sample> = Vec::new();
    let mut next_sample_at: Option<Instant> = None;
    let mut cpu_start = (0.0, Instant::now());

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100));
        match event {
            TaoEvent::NewEvents(StartCause::Init) if !started => {
                started = true;
                for n in 0..tab_count {
                    let url = if let Some(url) = urls.get(n) {
                        url.clone()
                    } else if hosts_resolve {
                        format!("http://t{n}.localhost:{port}/p/{n}")
                    } else {
                        format!("http://127.0.0.1:{port}/p/{n}")
                    };
                    let id = tabs.open_tab(url.clone());
                    tab_ids.push(id);
                    views
                        .open_tab_with_options(&window, id, &url, false, block, None)
                        .expect("open tab");
                }
                load_deadline = Instant::now() + LOAD_TIMEOUT;
            }
            TaoEvent::UserEvent(Ev::PageLoad {
                tab,
                started: false,
                ..
            }) if tab_ids.contains(&tab) => {
                loaded.insert(tab);
            }
            _ => {}
        }
        if !started {
            return;
        }
        let now = Instant::now();
        if settled_at.is_none() {
            // Real pages may never report an end; measure them as they are then.
            if loaded.len() >= tab_count || (!urls.is_empty() && now > load_deadline) {
                if sleep_mode {
                    // Same steps as the app's tab sleep: keep the page state, drop the view.
                    let keep = tab_ids.last().copied();
                    let mut asleep = 0usize;
                    for id in &tab_ids {
                        if Some(*id) == keep {
                            continue;
                        }
                        let _ = views.capture_tab_state(*id);
                        let _ = views.discard_tab(*id);
                        asleep += 1;
                    }
                    println!("PERF_BASELINE slept={asleep} kept_awake=1");
                }
                settled_at = Some(now + SETTLE);
                next_sample_at = settled_at;
            } else if now > load_deadline {
                println!(
                    "PERF_BASELINE FAIL loaded={}/{tab_count} before the timeout",
                    loaded.len()
                );
                std::process::exit(1);
            }
            return;
        }
        if let Some(at) = next_sample_at
            && now >= at
        {
            let s = measure(&before);
            if samples.is_empty() {
                cpu_start = (cpu_seconds(&before), Instant::now());
            }
            println!(
                "PERF_BASELINE sample={} loaded={} live_views={} main={} webcontent={} webcontent_procs={} gpu={} networking={} other={} helpers={} missing={} total={}",
                samples.len() + 1,
                loaded.len(),
                tab_ids.iter().filter(|t| views.has_tab_view(**t)).count(),
                s.main,
                s.webcontent,
                s.webcontent_count,
                s.gpu,
                s.networking,
                s.other,
                s.helpers,
                s.missing,
                s.total()
            );
            samples.push(s);
            if samples.len() >= SAMPLES {
                let totals: Vec<u64> = samples.iter().map(Sample::total).collect();
                println!(
                    "PERF_BASELINE SUMMARY tabs={tab_count} samples={} median_total_bytes={} min={} max={} missing_any={}",
                    samples.len(),
                    median(totals.clone()),
                    totals.iter().min().unwrap(),
                    totals.iter().max().unwrap(),
                    samples.iter().any(|s| s.missing > 0)
                );
                println!(
                    "PERF_BASELINE CPU seconds={:.2} over={:.0}s",
                    cpu_seconds(&before) - cpu_start.0,
                    cpu_start.1.elapsed().as_secs_f64()
                );
                std::process::exit(0);
            }
            next_sample_at = Some(Instant::now() + SAMPLE_GAP);
        }
    });
}
