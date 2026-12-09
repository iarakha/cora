//! Spike S6 (docs/03 section 9): find-in-page via WKFindConfiguration, private-window residue,
//! certificate error observation. Throwaway; `unsafe` only for objc2 calls, each with SAFETY notes.
//!
//! One process per mode (tao's event loop cannot be restarted):
//!   find                                   Part A: findString on a 60-paragraph page, 20 "lethe"
//!   private <tag>                          Part B: with_incognito(true) window, browse, close
//!   control <tag>                          Part B control: normal window (residue expected)
//!   check <tagP> <portP> <tagC> <portC>    Part B: scan ~/Library/{WebKit,Caches,HTTPStorages,Cookies}
//!   cert [url marker]                      Part C: default https://expired.badssl.com/ observation;
//!                                          with https url+marker (local TLS fixture): FAIL if content
//!                                          reachable, else PARTIAL (marker absence is not a whole-spike
//!                                          PASS: error UI / proceed-once not built)
//! Exit codes: 0 PASS, 2 PARTIAL, 1 FAIL. Final stdout line: `SPIKE S6 RESULT: ...`
//! (run modes `private`/`control` print `S6B ...` info lines only; `check` decides Part B.)

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use objc2::MainThreadMarker;
use objc2_foundation::NSString;
use objc2_web_kit::{WKFindConfiguration, WKFindResult};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Window, WindowBuilder};
use wry::{PageLoadEvent, WebView, WebViewBuilder, WebViewExtMacOS};

type Queue<T> = Arc<Mutex<VecDeque<T>>>;

fn queue<T>() -> Queue<T> {
    Arc::new(Mutex::new(VecDeque::new()))
}

fn push<T>(q: &Queue<T>, v: T) {
    if let Ok(mut g) = q.lock() {
        g.push_back(v);
    }
}

fn pop<T>(q: &Queue<T>) -> Option<T> {
    q.lock().ok()?.pop_front()
}

fn finish(code: i32, line: String) -> ! {
    println!("SPIKE S6 RESULT: {line}");
    let _ = std::io::stdout().flush();
    std::process::exit(code)
}

fn make_window(el: &EventLoop<()>, title: &str) -> anyhow::Result<Window> {
    Ok(WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(1000.0, 800.0))
        .build(el)?)
}

// ---------- loopback server (std only) ----------

const COOKIE_PAGE: &str = "<!doctype html><html><head><meta charset=utf-8><title>s6 cookie</title></head>\
<body>cookie page<script src=\"/asset.js\"></script><img src=\"/pixel.png\"></body></html>";

/// 60 paragraphs. "lethe" (lowercase) in 20 of them (i%3==0), "Lethe" in 6 (i%3==1, i<18),
/// "LETHE" in 4 (i%3==2, i<12). Filler contains no "lethe" substring.
fn find_page() -> String {
    let filler = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua ";
    let mut s = String::from(
        "<!doctype html><html><head><meta charset=utf-8><title>s6 find</title></head><body>",
    );
    for i in 0..60usize {
        let marker = match (i % 3, i) {
            (0, _) => "lethe",
            (1, x) if x < 18 => "Lethe",
            (2, x) if x < 12 => "LETHE",
            _ => "",
        };
        s.push_str(&format!(
            "<p>{i} {} {marker} {}</p>",
            filler.repeat(6),
            filler.repeat(3)
        ));
    }
    s.push_str("</body></html>");
    s
}

fn start_server(cookie: String) -> anyhow::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let cookie = cookie.clone();
            thread::spawn(move || {
                let _ = handle(stream, &cookie);
            });
        }
    });
    Ok(port)
}

fn handle(mut stream: TcpStream, cookie: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" {
            break;
        }
    }
    let raw = request_line.split_whitespace().nth(1).unwrap_or("/");
    let path = raw.split('?').next().unwrap_or("/");
    let (ctype, extra, body): (&str, String, Vec<u8>) = match path {
        "/find" => (
            "text/html; charset=utf-8",
            String::new(),
            find_page().into_bytes(),
        ),
        "/cookie" => (
            "text/html; charset=utf-8",
            format!("Set-Cookie: {cookie}\r\n"),
            COOKIE_PAGE.as_bytes().to_vec(),
        ),
        "/asset.js" => (
            "application/javascript",
            "Cache-Control: max-age=3600\r\n".to_string(),
            b"window.s6asset=1;".to_vec(),
        ),
        "/pixel.png" => (
            "image/png",
            "Cache-Control: max-age=3600\r\n".to_string(),
            vec![0x89, b'P', b'N', b'G'],
        ),
        _ => ("text/plain", String::new(), b"not found".to_vec()),
    };
    let status = if ctype == "text/plain" {
        "404 Not Found"
    } else {
        "200 OK"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

// ---------- Part A: find in page ----------

const SAMPLE_JS: &str = r#"JSON.stringify((() => {
  const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  let text = '', n; const starts = [];
  while ((n = w.nextNode())) { starts.push([text.length, n]); text += n.textContent; }
  const sel = window.getSelection();
  let s = -1, st = '';
  if (sel && sel.rangeCount) {
    const r = sel.getRangeAt(0);
    for (const [off, node] of starts) { if (node === r.startContainer) { s = off + r.startOffset; break; } }
    st = sel.toString();
  }
  const all = (re) => { const o = []; let m; while ((m = re.exec(text))) o.push(m.index); return o; };
  return { sel: s, st: st, ci: all(/lethe/gi), cs: all(/lethe/g) };
})())"#;

const FIND_WORD: &str = "lethe";

#[derive(Clone, Copy, Debug)]
enum Act {
    Clear,
    Find { cs: bool, back: bool },
    Sample { cs: bool, back: bool },
}

enum Ev {
    Find(bool),
    Js(String),
}

#[derive(Debug, Clone)]
struct Obs {
    cs: bool,
    back: bool,
    found: bool,
    sel: i64,
    st: String,
    ci: Vec<i64>,
    csl: Vec<i64>,
}

struct FindRun {
    _win: Window,
    wv: WebView,
    acts: VecDeque<Act>,
    waiting: bool,
    started: bool,
    deadline: Instant,
    found: bool,
    pending: (bool, bool),
    obs: Vec<Obs>,
    evq: Queue<Ev>,
    loaded: Queue<String>,
}

fn build_acts() -> VecDeque<Act> {
    let mut a = VecDeque::new();
    for cs in [false, true] {
        a.push_back(Act::Clear);
        for _ in 0..35 {
            a.push_back(Act::Find { cs, back: false });
            a.push_back(Act::Sample { cs, back: false });
        }
        for _ in 0..3 {
            a.push_back(Act::Find { cs, back: true });
            a.push_back(Act::Sample { cs, back: true });
        }
    }
    a
}

fn find_once(wv: &WebView, q: Queue<Ev>, cs: bool, back: bool) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("not on main thread")?;
    let ns = NSString::from_str(FIND_WORD);
    // SAFETY: main thread (checked above); configuration object is freshly created and owned here.
    let cfg = unsafe { WKFindConfiguration::new(mtm) };
    // SAFETY: setters on a valid WKFindConfiguration we own.
    unsafe {
        cfg.setCaseSensitive(cs);
        cfg.setBackwards(back);
        cfg.setWraps(true);
    }
    let blk = block2::RcBlock::new(move |r: NonNull<WKFindResult>| {
        // SAFETY: WebKit passes a valid WKFindResult pointer that lives for the duration of this callback.
        let found = unsafe { r.as_ref().matchFound() };
        push(&q, Ev::Find(found));
    });
    let wk = wv.webview();
    // SAFETY: called on main thread; ns, cfg and blk are alive for the call; WebKit copies the block.
    unsafe { wk.findString_withConfiguration_completionHandler(&ns, Some(&cfg), &blk) };
    Ok(())
}

fn norm(raw: &str) -> String {
    raw.trim().trim_matches('"').replace("\\\"", "\"")
}

fn num(j: &str, key: &str) -> i64 {
    let pat = format!("\"{key}\":");
    j.find(&pat)
        .and_then(|i| {
            let rest = &j[i + pat.len()..];
            let end = rest
                .find(|c: char| !(c == '-' || c.is_ascii_digit()))
                .unwrap_or(rest.len());
            rest[..end].parse().ok()
        })
        .unwrap_or(-2)
}

fn nums(j: &str, key: &str) -> Vec<i64> {
    let pat = format!("\"{key}\":[");
    j.find(&pat)
        .map(|i| {
            let rest = &j[i + pat.len()..];
            let end = rest.find(']').unwrap_or(rest.len());
            rest[..end]
                .split(',')
                .filter_map(|x| x.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn text(j: &str, key: &str) -> String {
    let pat = format!("\"{key}\":\"");
    j.find(&pat)
        .map(|i| {
            let rest = &j[i + pat.len()..];
            rest[..rest.find('"').unwrap_or(rest.len())].to_string()
        })
        .unwrap_or_default()
}

fn parse_obs(raw: &str, cs: bool, back: bool, found: bool) -> Obs {
    let j = norm(raw);
    Obs {
        cs,
        back,
        found,
        sel: num(&j, "sel"),
        st: text(&j, "st"),
        ci: nums(&j, "ci"),
        csl: nums(&j, "cs"),
    }
}

/// Returns Ok(true) when all actions are done.
fn step(r: &mut FindRun) -> Result<bool, String> {
    if !r.started {
        match pop(&r.loaded) {
            Some(u) if u.ends_with("/find") => r.started = true,
            _ => {
                if Instant::now() > r.deadline {
                    return Err("page load timeout".into());
                }
                return Ok(false);
            }
        }
    }
    if r.waiting {
        let Some(ev) = pop(&r.evq) else {
            return if Instant::now() > r.deadline {
                Err("timeout waiting for WebKit callback".into())
            } else {
                Ok(false)
            };
        };
        r.waiting = false;
        match ev {
            Ev::Find(f) => r.found = f,
            Ev::Js(s) => {
                let (cs, back) = r.pending;
                r.obs.push(parse_obs(&s, cs, back, r.found));
            }
        }
    }
    let Some(act) = r.acts.pop_front() else {
        return Ok(true);
    };
    r.deadline = Instant::now() + Duration::from_secs(6);
    match act {
        Act::Clear => {
            r.wv.evaluate_script("window.getSelection().removeAllRanges()")
                .map_err(|e| e.to_string())?;
        }
        Act::Find { cs, back } => {
            r.waiting = true;
            find_once(&r.wv, r.evq.clone(), cs, back)?;
        }
        Act::Sample { cs, back } => {
            r.waiting = true;
            r.pending = (cs, back);
            let q = r.evq.clone();
            r.wv.evaluate_script_with_callback(SAMPLE_JS, move |s| push(&q, Ev::Js(s)))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(false)
}

fn analyze(obs: &[Obs]) -> (bool, Vec<String>) {
    let mut ok = true;
    let mut lines = Vec::new();
    for (cs, expect_m) in [(false, 30usize), (true, 20usize)] {
        let fwd: Vec<&Obs> = obs.iter().filter(|o| o.cs == cs && !o.back).collect();
        let back: Vec<&Obs> = obs.iter().filter(|o| o.cs == cs && o.back).collect();
        let Some(first) = fwd.first() else {
            lines.push(format!("cs={cs}: no samples"));
            ok = false;
            continue;
        };
        let list: Vec<i64> = if cs {
            first.csl.clone()
        } else {
            first.ci.clone()
        };
        let m = list.len();
        let n_of = |sel: i64| {
            list.iter()
                .position(|&x| x == sel)
                .map(|p| p as i64 + 1)
                .unwrap_or(0)
        };
        let mut distinct: Vec<i64> = fwd.iter().map(|o| o.sel).collect();
        distinct.sort();
        distinct.dedup();
        let wk = distinct.iter().filter(|&&s| s >= 0).count();
        let count_ok = m == expect_m && wk == m;
        let n_ok = m > 0
            && fwd
                .iter()
                .enumerate()
                .all(|(i, o)| n_of(o.sel) == ((i % m) + 1) as i64);
        let found_ok = fwd.iter().all(|o| o.found);
        let st_ok = fwd.iter().all(|o| o.st.to_lowercase() == FIND_WORD)
            && (!cs || fwd.iter().all(|o| o.st == FIND_WORD));
        let prev_ok = match fwd
            .last()
            .and_then(|l| list.iter().position(|&x| x == l.sel))
        {
            Some(k) if back.len() == 3 => {
                (0..3).all(|j| back[j].found && back[j].sel == list[(k + m - (j + 1)) % m])
            }
            _ => false,
        };
        let all = count_ok && n_ok && found_ok && st_ok && prev_ok;
        ok &= all;
        lines.push(format!(
            "cs={cs}: JS-count m={m} (expect {expect_m}) WebKit-distinct wk={wk} | n-of-m seq ok={n_ok} | matchFound all={found_ok} | selected text ok={st_ok} | prev x3 ok={prev_ok} => {}",
            if all { "OK" } else { "FAIL" }
        ));
    }
    (ok, lines)
}

fn run_find() -> anyhow::Result<()> {
    let port = start_server("s6=unused; Path=/".to_string())?;
    let url = format!("http://127.0.0.1:{port}/find");
    let el = EventLoop::new();
    let win = make_window(&el, "S6 find")?;
    let loaded: Queue<String> = queue();
    let lq = loaded.clone();
    let wv = WebViewBuilder::new()
        .with_url(&url)
        .with_on_page_load_handler(move |ev, u| {
            if matches!(ev, PageLoadEvent::Finished) {
                push(&lq, u);
            }
        })
        .build(&win)?;
    println!("S6A url={url}");
    let mut run = FindRun {
        _win: win,
        wv,
        acts: build_acts(),
        waiting: false,
        started: false,
        deadline: Instant::now() + Duration::from_secs(15),
        found: false,
        pending: (false, false),
        obs: Vec::new(),
        evq: queue(),
        loaded,
    };
    el.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(20));
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            finish(1, "FAIL window closed during run".into());
        }
        match step(&mut run) {
            Ok(false) => {}
            Ok(true) => {
                let (ok, lines) = analyze(&run.obs);
                for l in &lines {
                    println!("S6A {l}");
                }
                println!(
                    "S6A samples={} (JS sel offsets in textContent)",
                    run.obs.len()
                );
                let summary = lines.join(" ; ");
                if ok {
                    finish(
                        0,
                        format!("PASS find count/cycle/prev match JS count; {summary}"),
                    );
                } else {
                    finish(1, format!("FAIL find check; {summary}"));
                }
            }
            Err(e) => finish(1, format!("FAIL {e}")),
        }
    })
}

// ---------- Part B: private window residue ----------

struct Browse {
    _win: Option<Window>,
    wv: Option<WebView>,
    loaded: Queue<String>,
    loaded_at: Option<Instant>,
    closed_at: Option<Instant>,
}

fn run_browse(incognito: bool, tag: String) -> anyhow::Result<()> {
    let port = start_server(format!("s6=s6-{tag}; Max-Age=31536000; Path=/"))?;
    let url = format!("http://127.0.0.1:{port}/cookie");
    let el = EventLoop::new();
    let win = make_window(&el, "S6 browse")?;
    let loaded: Queue<String> = queue();
    let lq = loaded.clone();
    let wv = WebViewBuilder::new()
        .with_url(&url)
        .with_incognito(incognito)
        .with_on_page_load_handler(move |ev, u| {
            if matches!(ev, PageLoadEvent::Finished) {
                push(&lq, u);
            }
        })
        .build(&win)?;
    println!(
        "S6B mode={} tag={tag} port={port} url={url}",
        if incognito { "private" } else { "control" }
    );
    let mut b = Browse {
        _win: Some(win),
        wv: Some(wv),
        loaded,
        loaded_at: None,
        closed_at: None,
    };
    el.run(move |_event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        let now = Instant::now();
        if b.loaded_at.is_none() {
            let Some(u) = pop(&b.loaded) else { return };
            println!("S6B finished load {u}");
            b.loaded_at = Some(now);
            return;
        }
        if b.closed_at.is_none() {
            let t = b.loaded_at.unwrap_or(now);
            if now.duration_since(t) < Duration::from_secs(3) {
                return;
            }
            b.wv.take();
            b._win.take();
            println!("S6B window closed");
            b.closed_at = Some(now);
            return;
        }
        let t = b.closed_at.unwrap_or(now);
        if now.duration_since(t) >= Duration::from_secs(5) {
            println!("S6B done; run check");
            std::process::exit(0);
        }
    })
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 12 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(&p, out, depth + 1);
        } else if ft.is_file() {
            out.push(p);
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn run_check(a: &[String]) -> anyhow::Result<()> {
    if a.len() != 4
        || a[0].parse::<u64>().is_err()
        || a[2].parse::<u64>().is_err()
        || a[1].parse::<u16>().is_err()
        || a[3].parse::<u16>().is_err()
    {
        finish(
            1,
            "FAIL usage: check <tagP:epoch> <portP> <tagC:epoch> <portC>".into(),
        );
    }
    let home = std::env::var("HOME")?;
    let roots = [
        "Library/WebKit",
        "Library/Caches",
        "Library/HTTPStorages",
        "Library/Cookies",
    ];
    let mut files = Vec::new();
    for r in roots {
        walk(&Path::new(&home).join(r), &mut files, 0);
    }
    println!(
        "S6C scanned {} files under ~/Library/{{WebKit,Caches,HTTPStorages,Cookies}}",
        files.len()
    );
    // Only files touched since the earliest run can hold residue from this run.
    let min_epoch: u64 = [&a[0], &a[2]]
        .iter()
        .filter_map(|t| t.parse().ok())
        .min()
        .unwrap_or(0);
    let min_since = UNIX_EPOCH + Duration::from_secs(min_epoch);
    let mut contents: Vec<(PathBuf, Vec<u8>, SystemTime)> = Vec::new();
    for p in files {
        let Ok(md) = std::fs::metadata(&p) else {
            continue;
        };
        let mtime = md.modified().unwrap_or(UNIX_EPOCH);
        if mtime < min_since || md.len() > 64 * 1024 * 1024 {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&p) {
            contents.push((p, bytes, md.modified().unwrap_or(UNIX_EPOCH)));
        }
    }
    let mut hits_by_label = Vec::new();
    for (label, tag, port) in [("private", &a[0], &a[1]), ("control", &a[2], &a[3])] {
        let epoch: u64 = tag.parse().unwrap_or(0);
        let since = UNIX_EPOCH + Duration::from_secs(epoch);
        let needles = [format!("s6-{tag}"), format!("127.0.0.1:{port}")];
        let mut counts = [0usize; 2];
        let mut examples: Vec<String> = Vec::new();
        let mut touched = 0usize;
        for (p, bytes, mtime) in &contents {
            if *mtime >= since {
                touched += 1;
            }
            for (i, n) in needles.iter().enumerate() {
                if contains(bytes, n.as_bytes()) {
                    counts[i] += 1;
                    if examples.len() < 6 {
                        examples.push(format!("{} [needle{}]", p.display(), i));
                    }
                }
            }
        }
        println!(
            "S6C {label}: cookie-value hits={} host:port hits={} files-modified-since-run={touched}",
            counts[0], counts[1]
        );
        for e in &examples {
            println!("S6C   {e}");
        }
        hits_by_label.push((label, counts));
    }
    let private = hits_by_label[0].1;
    let control = hits_by_label[1].1;
    let line = if private[0] + private[1] > 0 {
        format!(
            "FAIL private run left residue (cookie={} host:port={})",
            private[0], private[1]
        )
    } else if control[0] == 0 {
        format!(
            "PARTIAL private clean but control shows no cookie residue (cookie={} host:port={}), check not meaningful",
            control[0], control[1]
        )
    } else {
        format!(
            "PASS private: 0 cookie/host:port residue after close; control: cookie residue={} host:port={} (check meaningful)",
            control[0], control[1]
        )
    };
    let code = if line.starts_with("PASS") {
        0
    } else if line.starts_with("PARTIAL") {
        2
    } else {
        1
    };
    finish(code, line)
}

// ---------- Part C: certificate error observation ----------

struct CertRun {
    _win: Window,
    wv: WebView,
    events: Queue<String>,
    t0: Instant,
    queried: bool,
    expired_finished: bool,
    asked: bool,
}

fn run_cert(arg: Option<(String, String)>) -> anyhow::Result<()> {
    let fixture = arg.is_some();
    let (url, marker) =
        arg.unwrap_or_else(|| ("https://expired.badssl.com/".into(), String::new()));
    let url = url.as_str();
    let host = url.split('/').nth(2).unwrap_or(url).to_string();
    let body: Queue<String> = queue();
    let el = EventLoop::new();
    let win = make_window(&el, "S6 cert")?;
    let events: Queue<String> = queue();
    let (e1, e2) = (events.clone(), events.clone());
    let wv = WebViewBuilder::new()
        .with_url(url)
        .with_navigation_handler(move |u| {
            push(&e1, format!("navigation-request {u}"));
            true
        })
        .with_on_page_load_handler(move |ev, u| {
            let k = if matches!(ev, PageLoadEvent::Started) {
                "Started"
            } else {
                "Finished"
            };
            push(&e2, format!("page-load {k} {u}"));
        })
        .build(&win)?;
    println!("S6C cert url={url}");
    let mut run = CertRun {
        _win: win,
        wv,
        events,
        t0: Instant::now(),
        queried: false,
        expired_finished: false,
        asked: false,
    };
    el.run(move |_event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        while let Some(e) = pop(&run.events) {
            if e.starts_with("page-load Finished") && e.contains(&host) {
                run.expired_finished = true;
            }
            println!("S6C event: {e}");
        }
        if run.queried || run.t0.elapsed() < Duration::from_secs(8) {
            return;
        }
        if fixture && !run.asked {
            run.asked = true;
            let b = body.clone();
            let _ = run.wv.evaluate_script_with_callback(
                "document.body ? document.body.innerText : ''",
                move |r| push(&b, r),
            );
            return;
        }
        let text = if fixture {
            match pop(&body) {
                Some(t) => t,
                None if run.t0.elapsed() < Duration::from_secs(12) => return,
                None => {
                    finish(2, "PARTIAL fixture body callback missing; content rejection unverified".to_string());
                }
            }
        } else {
            String::new()
        };
        run.queried = true;
        let wk = run.wv.webview();
        // SAFETY: main thread; these are plain read-only WKWebView properties.
        let (u, title, loading) = unsafe {
            (
                wk.URL().and_then(|x| x.absoluteString()).map(|s| s.to_string()),
                wk.title().map(|s| s.to_string()),
                wk.isLoading(),
            )
        };
        println!("S6C after 8s: URL={u:?} title={title:?} isLoading={loading}");
        let leaked = fixture && text.contains(&marker);
        if fixture {
            println!("S6C body-text={text} marker-present={leaked}");
        }
        let line = if fixture {
            if run.expired_finished || leaked {
                format!("FAIL fixture content reachable (finished={}, marker-present={leaked})", run.expired_finished)
            } else {
                format!("PARTIAL fixture fail-closed observed (no page-load Finished, body text lacks marker, URL={u:?}); not a whole-spike PASS: error UI / proceed-once NOT implemented")
            }
        } else if run.expired_finished {
            "FAIL page finished on expired.badssl.com; cert error not enforced".to_string()
        } else {
            format!(
                "PARTIAL no page load on expired cert (URL={u:?}, title={title:?}); no error page; wry 0.58.2 has no challenge hook, custom WKNavigationDelegate needed for Advanced flow (not built)"
            )
        };
        let code = if line.starts_with("FAIL") { 1 } else if line.starts_with("PASS") { 0 } else { 2 };
        finish(code, line);
    })
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tag = |i: usize| -> anyhow::Result<String> {
        args.get(i)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing argument {i}"))
    };
    match args.first().map(String::as_str) {
        Some("find") => run_find(),
        Some("private") => run_browse(true, tag(1)?),
        Some("control") => run_browse(false, tag(1)?),
        Some("check") => run_check(&args[1..]),
        Some("cert") => run_cert(match &args[1..] {
            [] => None,
            [u, m] if u.starts_with("https://") && u.len() > 8 && !m.is_empty() => {
                Some((u.clone(), m.clone()))
            }
            _ => finish(
                1,
                "FAIL usage: cert | cert <https-url> <non-empty-marker>".into(),
            ),
        }),
        _ => {
            eprintln!(
                "usage: s6_find_private find | private <tag> | control <tag> | check <tagP> <portP> <tagC> <portC> | cert"
            );
            std::process::exit(64)
        }
    }
}
