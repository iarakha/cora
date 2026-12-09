//! S4 cross-process: parent spawns `save` child (captures state, writes temp DB, SIGKILLed by parent), then `restore` child
//! (fresh OS process, new WebView, same loopback port) and checks url/history/scroll. Five tabs (2 pinned, tab 3 active): checks order, pin, active, urls, history, scroll after SIGKILL.
//! Run: `cargo run -p lethe-spikes --example s4_cross_process`. Exit 0 PASS, 1 FAIL. Bounded: 30 s per child; restore polls real state (<=5 s), reports restore_ms vs 1000 ms target.
//! Opt-in `S4X_LAZY=1`: restore validates stored metadata for all tabs but builds/restores/verifies only the active WKWebView.
//! That is NOT proof of inactive-tab state; compare active_ready_ms across separate eager/lazy runs. Memory is not compared (child RSS excludes WebKit helper processes).
//! Opt-in `S4X_DEFER=1` (implies lazy): after the active tab verifies, builds+restores each inactive tab (0,1,2,4; pinned and unpinned) sequentially on first activation, verifying url/history/scroll and reporting per-tab activation_ms+pinned;
//! then drops the deferred WebViews (release) and re-verifies the active tab. Spike-only: no UI or production claim.
//! Opt-in `S4X_MEASURE=1` (restore child only): at verified readiness runs `footprint` (bounded, 5 s) on the child, on WebContent pids reported by private
//! `WKWebView._webProcessIdentifier` (deduped), and on WebKit Networking/GPU helpers that did not exist before the first WebView build. Prints main-only
//! and helper footprints separately plus a proxy sum; new helper ownership is not verified. Default path untouched.
//! With `S4X_DEFER=1` also measures before opening deferred tabs, with all five live, and after dropping four; measurement time is outside
//! activation_ms (clocks restart after it) and extends the 25 s deadline; missing samples print `missing`, unrelated-to-view helpers print `unattributed`.
//! (derived from s4_interaction_state)
//!
//! Local loopback fixture: /p1 -> /p2 (tall page, input). Sets scroll+input, captures state, saves via
//! Store, drops view, loads, restores into a NEW webview, verifies url/history/scroll/input.
//! Run: `cargo run -p lethe-spikes --example s4_interaction_state`. Exit 0 PASS, 1 FAIL.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lethe_store::{SessionTab, Store};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::NSData;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebView, WebViewBuilder, WebViewExtMacOS};

type Log = Arc<Mutex<Vec<String>>>;

fn serve(port: u16) -> u16 {
    let l = TcpListener::bind(("127.0.0.1", port)).expect("bind");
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
        if matches!(ev, PageLoadEvent::Finished)
            && let Ok(mut g) = l.lock()
        {
            g.push(u);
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
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("save") => child(true, &a[2]),
        Some("restore") => child(false, &a[2]),
        _ => parent(),
    }
}

fn parent() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let db = std::env::temp_dir().join(format!("s4x_{}.db", std::process::id()));
    let exe = std::env::current_exe().expect("exe");
    let _ = std::fs::remove_file(&db);
    // save child: wait for SAVED line (bounded), then SIGKILL own child.
    let mut c = Command::new(&exe)
        .args(["save", db.to_str().unwrap_or("")])
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn save");
    let save_pid = c.id();
    let out = c.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            println!("[save] {l}");
            if l.starts_with("SAVED") {
                let _ = tx.send(());
            }
        }
    });
    if rx.recv_timeout(Duration::from_secs(30)).is_err() {
        let _ = c.kill();
        let _ = c.wait();
        fail("save child never reported SAVED")
    }
    use std::os::unix::process::ExitStatusExt;
    c.kill().expect("kill save child"); // SIGKILL, own child only
    if c.wait().expect("wait for save child").signal() != Some(9) {
        fail("save child did not exit via SIGKILL");
    }
    println!("PARENT save pid={save_pid} killed -9");
    // E2E clock start: wall-clock ns taken just before spawn; child reads it at verification (teardown excluded).
    let spawn_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut r = Command::new(&exe)
        .env("S4X_SPAWN_NS", spawn_ns.to_string())
        .args(["restore", db.to_str().unwrap_or("")])
        .stdout(Stdio::inherit())
        .spawn()
        .expect("spawn restore");
    println!("PARENT restore pid={}", r.id());
    let t = Instant::now();
    // Opt-in measurement adds bounded footprint time (<= 3 x ~17 s worst case); keep the normal 30 s otherwise.
    let limit = Duration::from_secs(if std::env::var("S4X_MEASURE").is_ok_and(|v| v == "1") {
        90
    } else {
        30
    });
    let code = loop {
        if let Some(s) = r.try_wait().expect("wait") {
            break s.code().unwrap_or(1);
        }
        if t.elapsed() > limit {
            let _ = r.kill();
            let _ = r.wait();
            break 1;
        }
        thread::sleep(Duration::from_millis(50));
    };
    for e in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{e}", db.display()));
    }
    std::process::exit(code)
}

const N: usize = 5;
const PINNED: [bool; N] = [true, true, false, false, false];
const ACTIVE: usize = 3;

/// pid -> comm of WebKit helper processes (best effort, via `ps`).
fn webkit_helpers() -> Vec<(u32, String)> {
    let o = std::process::Command::new("ps")
        .args(["-axo", "pid=,comm="])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    o.lines()
        .filter_map(|l| {
            let (p, c) = l.trim().split_once(' ')?;
            let n = c.rsplit('/').next()?.to_string();
            n.starts_with("com.apple.WebKit.").then_some(())?;
            Some((p.parse().ok()?, n))
        })
        .collect()
}

/// Physical footprint in bytes via `footprint` (polled, killed after 5 s).
fn footprint(pid: u32) -> Option<u64> {
    use std::process::{Command, Stdio};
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
    // e.g. "name [123]: 64-bit    Footprint: 12345 B (16384 bytes per page)"
    let r = out.split("Footprint:").nth(1)?.split_whitespace().next()?;
    r.parse().ok()
}

/// Wall budget for one `measure` call; footprints past it are reported missing (each footprint is also capped at 5 s).
const MEASURE_BUDGET: Duration = Duration::from_secs(12);

fn measure(mode: &str, before: &[(u32, String)], wvs: &[WebView]) {
    let t0 = Instant::now();
    let main = std::process::id();
    let mut wc: Vec<u32> = Vec::new();
    let mut spi_ok = true;
    for w in wvs {
        let wk = w.webview();
        let o: &AnyObject = &wk;
        // SAFETY: private WKWebView SPI, guarded by respondsToSelector; returns pid_t.
        let pid: i32 = if o.class().responds_to(objc2::sel!(_webProcessIdentifier)) {
            unsafe { objc2::msg_send![o, _webProcessIdentifier] }
        } else {
            0
        };
        if pid > 0 {
            if !wc.contains(&(pid as u32)) {
                wc.push(pid as u32);
            }
        } else {
            spi_ok = false;
        }
    }
    // Any WebKit helper (incl. WebContent not reported by a live view, e.g. lingering after a drop) absent before the first build: unattributed.
    let new: Vec<(u32, String)> = webkit_helpers()
        .into_iter()
        .filter(|(p, _)| !before.iter().any(|(b, _)| b == p) && !wc.contains(p))
        .collect();
    let fp = |p: u32| {
        if t0.elapsed() > MEASURE_BUDGET {
            None
        } else {
            footprint(p)
        }
    };
    let m = fp(main);
    let w: Vec<(u32, Option<u64>)> = wc.iter().map(|&p| (p, fp(p))).collect();
    let h: Vec<(u32, String, Option<u64>)> =
        new.iter().map(|(p, n)| (*p, n.clone(), fp(*p))).collect();
    let sum = |it: &mut dyn Iterator<Item = Option<u64>>| it.flatten().sum::<u64>();
    let ws = sum(&mut w.iter().map(|x| x.1));
    let hs = sum(&mut h.iter().map(|x| x.2));
    let missing = usize::from(m.is_none())
        + w.iter().filter(|x| x.1.is_none()).count()
        + h.iter().filter(|x| x.2.is_none()).count();
    let fmt = |v: Option<u64>| v.map_or("missing".to_string(), |b| b.to_string());
    println!(
        "S4X measure mode={mode} main_pid={main} main_bytes={} live_views={} webcontent_pids={} webcontent_bytes={ws} spi_complete={spi_ok} unattributed_helpers={} unattributed_bytes={hs}",
        fmt(m),
        wvs.len(),
        w.len(),
        h.len()
    );
    for (p, b) in &w {
        println!("S4X measure webcontent pid={p} bytes={}", fmt(*b));
    }
    for (p, n, b) in &h {
        println!(
            "S4X measure unattributed_helper pid={p} {n} bytes={}",
            fmt(*b)
        );
    }
    println!(
        "S4X measure proxy_sum_bytes={} missing_samples={missing} complete={} elapsed_ms={} (sum excludes missing samples; unattributed helper ownership unverified; no claim a dropped view ended its process)",
        m.unwrap_or(0) + ws + hs,
        spi_ok && missing == 0,
        t0.elapsed().as_millis()
    );
}

/// Wall-clock ms since the parent's pre-spawn timestamp (S4X_SPAWN_NS); None if unset.
fn e2e_since_spawn() -> Option<u128> {
    let n0 = std::env::var("S4X_SPAWN_NS").ok()?.parse::<u128>().ok()?;
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(d.as_nanos().saturating_sub(n0) / 1_000_000)
}

fn lazy_mode() -> bool {
    std::env::var("S4X_LAZY").is_ok_and(|v| v == "1")
}

fn child(save: bool, dbp: &str) {
    let defer = !save && std::env::var("S4X_DEFER").is_ok_and(|v| v == "1");
    let lazy = !save && (lazy_mode() || defer);
    let mut live: Vec<usize> = if lazy { vec![ACTIVE] } else { (0..N).collect() };
    let db = std::path::PathBuf::from(dbp);
    let (port, loaded) = if save {
        (serve(0), None)
    } else {
        let s = Store::open(&db).unwrap_or_else(|e| fail(&format!("open {e}")));
        if let Err(e) = s.integrity_check() {
            fail(&format!("integrity {e}"))
        }
        let l = s
            .load_session()
            .unwrap_or_else(|e| fail(&format!("load {e}")));
        let u = l.first().map(|t| t.url.clone()).unwrap_or_default();
        let port = u
            .split(':')
            .nth(2)
            .and_then(|p| p.split('/').next())
            .and_then(|p| p.parse().ok())
            .unwrap_or_else(|| fail("no port in stored url"));
        serve(port);
        (port, Some(l))
    };
    println!(
        "{} pid={} port={port}",
        if save { "SAVECHILD" } else { "RESTORECHILD" },
        std::process::id()
    );
    let base = format!("http://127.0.0.1:{port}");
    let el = EventLoop::new();
    let win = WindowBuilder::new()
        .with_title("S4x")
        .build(&el)
        .expect("win");
    let measure_on = !save && std::env::var("S4X_MEASURE").is_ok_and(|v| v == "1");
    let before = if measure_on {
        webkit_helpers()
    } else {
        Vec::new()
    };
    let logs: Vec<Log> = (0..N).map(|_| Log::default()).collect();
    let mut wvs: Vec<WebView> = Vec::new();
    let (mut stage, mut seen, mut t) = (if save { 0u8 } else { 3 }, [0usize; N], Instant::now());
    let mut expect: Vec<SessionTab> = Vec::new();
    if save {
        for (i, l) in logs.iter().enumerate() {
            wvs.push(build(&win, Some(&format!("{base}/p1?t={i}")), l));
        }
    } else {
        let tabs = loaded.unwrap_or_else(|| fail("no session"));
        // Exact order/pin/active/no-duplicate check on the stored rows, before any WebView work.
        let ids: Vec<i64> = tabs.iter().map(|x| x.id).collect();
        let pins: Vec<bool> = tabs.iter().map(|x| x.pinned).collect();
        let act: Vec<usize> = (0..tabs.len()).filter(|&i| tabs[i].active).collect();
        let mut urls: Vec<&str> = tabs.iter().map(|x| x.url.as_str()).collect();
        urls.sort();
        urls.dedup();
        if ids != [10, 11, 12, 13, 14] || pins != PINNED || act != [ACTIVE] || urls.len() != N {
            fail(&format!(
                "stored order/pin/active/dup mismatch ids={ids:?} pins={pins:?} active={act:?} unique_urls={}",
                urls.len()
            ))
        }
        if !tabs
            .iter()
            .enumerate()
            .all(|(i, x)| x.position == i as i64 && x.url.ends_with(&format!("/p2?t={i}")))
        {
            fail("position/url order mismatch")
        }
        println!(
            "S4X stored ids={ids:?} pinned={pins:?} active={act:?} unique_urls={}",
            urls.len()
        );
        t = Instant::now(); // restore start (all WebView builds + state sets); excludes spawn, SQLite open, window
        for (i, (x, l)) in tabs.iter().zip(&logs).enumerate() {
            if lazy && i != ACTIVE {
                continue;
            }
            let got = x
                .interaction_state
                .clone()
                .unwrap_or_else(|| fail("no blob"));
            let nv = build(&win, None, l);
            let obj: Retained<NSData> = NSData::with_bytes(&got);
            let any: &AnyObject = &obj;
            // SAFETY: main thread; NSData produced by WebKit interactionState in another process.
            unsafe { nv.webview().setInteractionState(Some(any)) };
            wvs.push(nv);
        }
        println!(
            "S4X mode={}",
            if lazy { "lazy-active-only" } else { "eager" }
        );
        expect = tabs;
    }
    let mut t0 = t;
    let mut cur: Option<usize> = None;
    let mut released = false;
    let mut acts: Vec<(usize, bool, u128)> = Vec::new();
    let mut pending: Vec<usize> = (0..N).rev().filter(|&i| i != ACTIVE).collect(); // pop order 0,1,2,4
    let res: Vec<Arc<Mutex<Vec<String>>>> = (0..N).map(|_| Arc::default()).collect();
    let mut deadline = Instant::now() + Duration::from_secs(25);
    let mut active_ms: Option<u128> = None; // diagnostic only
    let mut active_e2e: Option<u128> = None; // pre-spawn -> active tab verified (both modes)
    el.run(move |ev, _, cf| {
        *cf = ControlFlow::Poll;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = ev { *cf = ControlFlow::Exit; }
        if Instant::now() > deadline { fail(&format!("timeout stage={stage}")); }
        let ns: Vec<usize> = logs.iter().map(|l| l.lock().map(|g| g.len()).unwrap_or(0)).collect();
        let all_fresh = (0..N).all(|i| ns[i] > seen[i]);
        match stage {
            0 if all_fresh => {
                seen.copy_from_slice(&ns);
                for (i, w) in wvs.iter().enumerate() { let _ = w.evaluate_script(&format!("location.href='{base}/p2?t={i}'")); }
                stage = 1;
            }
            1 if all_fresh => {
                seen.copy_from_slice(&ns);
                for (i, w) in wvs.iter().enumerate() {
                    let _ = w.evaluate_script(&format!("document.getElementById('i').value='typed';window.scrollTo(0,{})", 100 + 100 * i));
                }
                t = Instant::now(); stage = 2;
            }
            2 if t.elapsed() > Duration::from_millis(800) => {
                let mut tabs = Vec::new();
                for (i, w) in wvs.iter().enumerate() {
                    let wk = w.webview();
                    // SAFETY: main thread; read-only property.
                    let Some(st) = (unsafe { wk.interactionState() }) else { fail("interactionState nil") };
                    let Ok(data) = st.downcast::<NSData>() else { fail("state not NSData") };
                    let bytes = data.to_vec();
                    // SAFETY: read-only property.
                    let url = unsafe { wk.URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default();
                    println!("SAVE tab={i} {} bytes url={url}", bytes.len());
                    tabs.push(SessionTab { id: 10 + i as i64, url, title: format!("p2-{i}"), pinned: PINNED[i], position: i as i64, active: i == ACTIVE, interaction_state: Some(bytes) });
                }
                let mut s = Store::open(&db).unwrap_or_else(|e| fail(&format!("open {e}")));
                s.save_session(&tabs).unwrap_or_else(|e| fail(&format!("save {e}")));
                println!("SAVED {} tabs", tabs.len());
                stage = 9; // wait for parent SIGKILL
            }
            3 if t.elapsed() > Duration::from_millis(25) => {
                // Poll actual state (bounded by 5 s and the 25 s deadline) instead of a fixed sleep.
                for (w, r) in wvs.iter().zip(&res) {
                    if let Ok(mut g) = r.lock() { g.clear() }
                    let r = r.clone();
                    let _ = w.evaluate_script_with_callback(
                        "JSON.stringify({u:location.href,y:Math.round(scrollY),v:document.getElementById('i')&&document.getElementById('i').value,h:history.length})",
                        move |s| { if let Ok(mut g) = r.lock() { g.push(s) } },
                    );
                }
                t = Instant::now();
                stage = 4;
            }
            4 => {
                let js: Vec<Option<String>> = res.iter().take(wvs.len()).map(|r| r.lock().ok().and_then(|g| g.first().cloned())).collect();
                let ms = t0.elapsed().as_millis();
                let mut bad = Vec::new();
                for (k, j) in js.iter().enumerate() {
                    let i = live[k];
                    let Some(j) = j else { continue };
                    // SAFETY: read-only property.
                    let back = unsafe { wvs[k].webview().canGoBack() };
                    // JSON arrives string-escaped: u is an escaped-quote string; match the path via contains.
                    let ok = j.contains(&format!("/p2?t={i}")) && j.contains(&expect[i].url[expect[i].url.find("/p2").unwrap_or(0)..]) && back && j.contains("\\\"h\\\":2}") && j.contains(&format!("\\\"y\\\":{}", 100 + 100 * i));
                    if !ok { bad.push(format!("tab{i} js={j} canGoBack={back}")); }
                    if i == ACTIVE && ok && active_ms.is_none() { active_ms = Some(ms); active_e2e = e2e_since_spawn(); }
                }
                if js.iter().any(Option::is_none) {
                    // Retry scripts dropped mid-load without delaying the active-tab timestamp.
                    if t0.elapsed() > Duration::from_secs(5) { fail(&format!("no state callback within 5 s live={live:?} missing={:?} done={} released={released}", js.iter().enumerate().filter(|x| x.1.is_none()).map(|x| live[x.0]).collect::<Vec<_>>(), acts.len())); }
                    if t.elapsed() > Duration::from_millis(200) { stage = 3; }
                    return;
                }
                if !bad.is_empty() {
                    if ms > 5000 { for b in &bad { println!("S4X last {b}"); } fail("url/history/scroll not restored within 5 s"); }
                    stage = 3; // retry
                    return;
                }
                if defer {
                    if released {
                        if measure_on { let m0 = Instant::now(); measure("defer-after-drop-4", &before, &wvs); deadline += m0.elapsed(); }
                        println!("S4X defer release: dropped {} deferred WebViews; live={} tab={ACTIVE}; active url/history/scroll re-verified in {ms} ms", acts.len(), wvs.len());
                        for (i, p, m) in &acts { println!("S4X defer activation tab={i} pinned={p} activation_ms={m} (first activation: WebView build+state set to verified)"); }
                        println!("SPIKE S4X RESULT: PASS deferred sequential activation of {} inactive tabs url+history+scroll, then release; active tab still verified", acts.len());
                        std::process::exit(0)
                    }
                    if let Some(c) = cur.take() { acts.push((c, PINNED[c], ms)); }
                    else {
                        println!("S4X active_e2e_ms={} (pre-spawn to active tab verified, defer; same endpoint as eager/lazy)", active_e2e.map_or("n/a".into(), |v| v.to_string()));
                        println!("S4X defer: active tab ready in {ms} ms; activating inactive tabs sequentially");
                        if measure_on { let m0 = Instant::now(); measure("defer-active-only", &before, &wvs); deadline += m0.elapsed(); }
                    }
                    if measure_on && pending.is_empty() && wvs.len() == N {
                        let m0 = Instant::now(); measure("defer-all-5-live", &before, &wvs); deadline += m0.elapsed();
                    }
                    if let Some(n) = pending.pop() {
                        let Some(got) = expect[n].interaction_state.clone() else { fail("no blob for deferred tab") };
                        t0 = Instant::now();
                        let nv = build(&win, None, &logs[n]);
                        let obj: Retained<NSData> = NSData::with_bytes(&got);
                        let any: &AnyObject = &obj;
                        // SAFETY: main thread; NSData produced by WebKit interactionState in another process.
                        unsafe { nv.webview().setInteractionState(Some(any)) };
                        wvs.push(nv);
                        live.push(n);
                        cur = Some(n);
                    } else {
                        // Release: drop all deferred WebViews; only the active one must remain and still verify.
                        t0 = Instant::now();
                        wvs.truncate(1);
                        live.truncate(1);
                        released = true;
                    }
                    t = Instant::now();
                    stage = 3;
                    return;
                }

                println!("S4X restored {} tabs", live.len());
                println!("S4X restore_ms={ms} (WebView build+state set to verified; excludes process spawn, SQLite open, window) target_ms=1000 within_target={}", ms <= 1000);
                println!("S4X diag active_tab={ACTIVE} active_ready_ms={} verified_{}_ready_ms={ms} (same restore clock; excludes process spawn, SQLite load and window creation; not a gate)", active_ms.expect("active tab verified"), live.len());
                if lazy { println!("S4X lazy: metadata checked for {N} tabs; only active WKWebView restored; inactive state unverified; memory not compared (no isolated WebKit-process measurement)"); }
                println!("S4X active_e2e_ms={} (pre-spawn to active tab verified; same endpoint in eager/lazy; includes process/SQLite/window startup and observation overhead; not a gate)", active_e2e.map_or("n/a".into(), |v| v.to_string()));
                // E2E: pre-spawn (parent) -> state verified; includes process start, SQLite open+integrity+load, window, WebViews.
                // Observation overhead included: <=25 ms initial poll delay, JS poll round-trips, 200 ms retry cadence.
                let e2e_ms = std::env::var("S4X_SPAWN_NS").ok().and_then(|v| v.parse::<u128>().ok()).and_then(|n0| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_nanos().saturating_sub(n0) / 1_000_000));
                println!("S4X e2e_ms={} (pre-spawn to verified; includes process/SQLite/window startup and observation overhead: 25 ms poll delay, JS polls, 200 ms retries; excludes teardown) target_ms=1000 within_target={}", e2e_ms.map_or("n/a".into(), |v| v.to_string()), e2e_ms.is_some_and(|v| v <= 1000));
                if measure_on { measure(if lazy { "lazy" } else { "eager" }, &before, &wvs); }
                let js = js.into_iter().flatten();
                // Known limitation: form input is not restored by interactionState; reported, not asserted.
                for (k, j) in js.enumerate() { let i = live[k]; println!("S4X tab={i} form={} js={j}", j.contains("typed")); }
                if lazy { println!("SPIKE S4X RESULT: PASS lazy metadata({N} tabs)+active-only restore url+history+scroll"); } else { println!("SPIKE S4X RESULT: PASS cross-process order+pin+active+url+history+scroll (5 tabs, 2 pinned)"); }
                std::process::exit(0)
            }
            _ => {}
        }
    });
}
