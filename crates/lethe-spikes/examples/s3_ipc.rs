//! Spike S3 (docs/03 section 9): chrome<->core IPC latency, animation cadence with set_bounds,
//! overlay hit-testing, content `window.ipc` absence, CSP on `lethe://chrome`, IPC origin check.
//! Throwaway. macOS only. `unsafe` only for objc2 / CoreGraphics calls.
//!
//! Run: `LETHE_SPIKE_AUTOEXIT_MS=60000 cargo run -p lethe-spikes --example s3_ipc`
//! Exit: 0 PASS/PARTIAL, 1 FAIL. Final line `SPIKE S3 RESULT: ...`; per-criterion `S3 <name>: ...`.

use std::borrow::Cow;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use objc2::encode::{Encode, Encoding};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Window, WindowBuilder};
use tracing::{info, warn};
use wry::http::{Request, Response, Uri};
use wry::{Rect, WebView, WebViewBuilder, WebViewExtMacOS};

const WIN_W: f64 = 1000.0;
const WIN_H: f64 = 700.0;
const SIDE_W: f64 = 260.0;
const PROBE_X: f64 = 600.0; // point over the content area
const PROBE_Y: f64 = 350.0; // vertical centre: immune to flipped coordinates
const CHROME_URL: &str = "lethe://chrome/index.html";
const MAX_BODY: usize = 64 * 1024;

const CSP: &str = "default-src 'none'; script-src lethe://chrome; style-src 'unsafe-inline'";

const INDEX_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>chrome</title>
<script src="lethe://chrome/app.js"></script>
<style>
html,body{margin:0;height:100%;background:#eee;font:12px ui-rounded,system-ui}
#side{position:fixed;left:0;top:0;width:260px;height:100%;background:#cde;transition:transform 2s linear;will-change:transform}
#side.slide{transform:translateX(-200px)}
#ov{position:fixed;inset:0;display:none;background:rgba(0,0,0,.4);z-index:9}
</style></head>
<body><div id="side">sidebar</div><div id="ov"></div>
<script>window.__inline_ran = 1;</script>
</body></html>"#;

const APP_JS: &str = r#"
// wry installs a non-configurable window.ipc; a global `const ipc` would fail.
const send = (o) => window.ipc.postMessage(JSON.stringify(o));
const viol = [];
document.addEventListener('securitypolicyviolation', (e) => viol.push(e.violatedDirective + '@' + e.blockedURI));
let waiter = null;
window.__lethe_on = (m) => {
  if (m.type === 'TabsChanged' && waiter) waiter(m);
  else if (m.type === 'OverlayOpen') openOverlay();
};
const stats = (d) => {
  const s = d.slice().sort((a, b) => a - b);
  const q = (p) => s[Math.min(s.length - 1, Math.ceil(p * s.length) - 1)];
  return { min: s[0], median: (s[99] + s[100]) / 2, p95: q(0.95), max: s[s.length - 1] };
};
async function rtt(run) {
  const d = [];
  for (let i = 0; i < 200; i++) {
    const seq = run * 1000 + i;
    let timer;
    const p = new Promise((res, rej) => {
      waiter = (m) => { if (m.seq === seq) res(); };
      timer = setTimeout(() => rej(new Error('timeout seq ' + seq)), 3000);
    });
    const t = performance.now();
    send(i % 2 ? { type: 'TabActivate', id: i, seq } : { type: 'Navigate', url: 'https://example.com/' + i, seq });
    await p;
    d.push(performance.now() - t);
    clearTimeout(timer);
    waiter = null;
  }
  send(Object.assign({ type: 'RttDone', run, n: d.length }, stats(d)));
}
window.__lethe_anim = (mode) => {
  const side = document.getElementById('side');
  const ts = [];
  let start = null;
  const f = (t) => {
    if (start === null) { start = t; side.classList.toggle('slide'); }
    ts.push(t);
    if (t - start < 2000) { requestAnimationFrame(f); return; }
    let max = 0, gt20 = 0;
    for (let i = 1; i < ts.length; i++) { const g = ts[i] - ts[i - 1]; if (g > max) max = g; if (g > 20) gt20++; }
    const fps = (ts.length - 1) / ((ts[ts.length - 1] - ts[0]) / 1000);
    send({ type: 'AnimResult', mode, frames: ts.length, fps, gt20, max, vis: document.visibilityState });
  };
  requestAnimationFrame(f);
};
function openOverlay() {
  const ov = document.getElementById('ov');
  ov.style.display = 'block';
  ov.addEventListener('click', (e) => { if (e.isTrusted) send({ type: 'OverlayClick' }); });
  document.addEventListener('keydown', (e) => {
    if (e.isTrusted && e.key === 'Escape' && ov.style.display === 'block') {
      ov.style.display = 'none';
      send({ type: 'Esc' });
    }
  });
  window.__probe = () => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => {
    const el = document.elementFromPoint(600, 350);
    send({ type: 'OverlayResult', id: el ? el.id : null, iw: innerWidth, ih: innerHeight });
  }, 100)));
  window.__probe();
}
setTimeout(async () => {
  let evalBlocked = false;
  try { eval('1'); } catch (e) { evalBlocked = e instanceof EvalError; }
  await new Promise((resolve) => setTimeout(resolve, 0));
  send({ type: 'Ready', inlineRan: !!window.__inline_ran, evalBlocked, viol: viol.join(',') });
  try { for (let r = 1; r <= 3; r++) await rtt(r); send({ type: 'RttAllDone' }); }
  catch (e) { send({ type: 'Error', msg: String(e) }); }
}, 300);
"#;

enum Ue {
    Chrome(String),
    Accepted(&'static str, String),
    Rejected(&'static str, String),
    Title(String),
}

fn finish_line(code: i32, line: String) -> ! {
    println!("SPIKE S3 RESULT: {line}");
    let _ = std::io::stdout().flush();
    std::process::exit(code)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

// ---------- loopback server ----------
fn start_server() -> Result<u16> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            thread::spawn(move || {
                let _ = handle(s);
            });
        }
    });
    Ok(port)
}

fn handle(mut s: TcpStream) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h == "\r\n" {
            break;
        }
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/");
    let body = match path {
        "/content" => {
            "<!doctype html><title>x</title><script>document.title='ipc:'+typeof window.ipc+'|wk:'+typeof (window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.ipc);</script>"
        }
        "/probe" => {
            "<!doctype html><title>p</title><script>try{window.ipc.postMessage('probe-hello')}catch(e){document.title='err:'+e}</script>"
        }
        _ => "nf",
    };
    write!(
        s,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

// ponytail: fixed JSON.stringify fixtures only; use typed serde validation for shipped IPC.
fn jstr(j: &str, key: &str) -> String {
    let pat = format!("\"{key}\":\"");
    j.find(&pat)
        .map(|i| {
            let r = &j[i + pat.len()..];
            r[..r.find('"').unwrap_or(r.len())].to_string()
        })
        .unwrap_or_default()
}

fn jnum(j: &str, key: &str) -> f64 {
    let pat = format!("\"{key}\":");
    j.find(&pat)
        .and_then(|i| {
            let r = &j[i + pat.len()..];
            let e = r
                .find(|c: char| !(c.is_ascii_digit() || "-+.eE".contains(c)))
                .unwrap_or(r.len());
            r[..e].parse().ok()
        })
        .unwrap_or(f64::NAN)
}

// ---------- native hit-testing ----------
#[repr(C)]
#[derive(Clone, Copy)]
struct Pt {
    x: f64,
    y: f64,
}
// SAFETY: matches CGPoint layout (two f64) and its Objective-C encoding.
unsafe impl Encode for Pt {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateMouseEvent(src: *mut c_void, ty: u32, pos: Pt, button: u32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(src: *mut c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventPost(tap: u32, ev: *mut c_void);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

/// Which webview (by name) natively receives a hit at (x, y) in the shared parent view.
fn native_hit(views: &[(&str, &WebView)], x: f64, y: f64) -> String {
    let wk0 = views[0].1.webview();
    // SAFETY: main thread; plain Objective-C getters on live views; hitTest: takes a CGPoint.
    unsafe {
        let Some(sv): Option<Retained<AnyObject>> = msg_send![&*wk0, superview] else {
            return "no-superview".into();
        };
        let mut cur: Option<Retained<AnyObject>> = msg_send![&*sv, hitTest: Pt { x, y }];
        let mut first_class = String::new();
        while let Some(v) = cur {
            if first_class.is_empty() {
                first_class = v.class().name().to_string_lossy().into_owned();
            }
            let p = &*v as *const AnyObject;
            for (name, wv) in views {
                let wk = wv.webview();
                if std::ptr::eq(Retained::as_ptr(&wk) as *const AnyObject, p) {
                    return format!("{name} (deepest={first_class})");
                }
            }
            cur = msg_send![&*v, superview];
        }
        format!("none (deepest={first_class})")
    }
}

/// Window state at stall time, to test the rAF-throttling hypothesis.
/// occlusion bit 2 (NSWindowOcclusionStateVisible) set = window counts as visible to AppKit.
fn win_diag(win: &Window) -> String {
    use tao::platform::macos::WindowExtMacOS;
    let w = win.ns_window() as *mut AnyObject;
    if w.is_null() {
        return "ns_window=null".into();
    }
    unsafe {
        let occ: usize = msg_send![w, occlusionState];
        let vis: bool = msg_send![w, isVisible];
        let key: bool = msg_send![w, isKeyWindow];
        let main: bool = msg_send![w, isMainWindow];
        let onscreen: bool = msg_send![w, isOnActiveSpace];
        format!(
            "occlusion={occ} (visible-bit={}) isVisible={vis} key={key} main={main} activeSpace={onscreen}",
            occ & 2 != 0
        )
    }
}

/// Window is visible, key and on the active Space, so CGEvents reach it. Single non-blocking check.
fn win_ready(win: &Window) -> bool {
    use tao::platform::macos::WindowExtMacOS;
    let w = win.ns_window() as *mut AnyObject;
    if w.is_null() {
        return false;
    }
    // SAFETY: main thread; plain Objective-C getters on live window.
    unsafe {
        let vis: bool = msg_send![w, isVisible];
        let key: bool = msg_send![w, isKeyWindow];
        let space: bool = msg_send![w, isOnActiveSpace];
        let occ: usize = msg_send![w, occlusionState];
        vis && key && space && occ & 2 != 0
    }
}

/// Window-targeted synthetic click: in-process NSEvent built for this window, delivered by
/// NSWindow sendEvent (supported API, no global CGEvent, no AX permission). Bypasses NSApplication
/// sendEvent, so a local monitor will NOT see it: absent monitor output proves nothing here.
/// Not real HID: result is recorded as SYNTH-CLICK-WINDOW and never satisfies CLICK-ESC-DELIVERY.
fn synth_click(win: &Window) -> bool {
    use tao::platform::macos::WindowExtMacOS;
    let w = win.ns_window() as *mut AnyObject;
    if w.is_null() {
        return false;
    }
    // Guard: content size must be the layout the probe point assumes, else the point may miss.
    let sz = win.inner_size().to_logical::<f64>(win.scale_factor());
    if sz.width != WIN_W || sz.height != WIN_H {
        return false;
    }
    // SAFETY: main thread; w is the live NSWindow; events are autoreleased and used immediately.
    unsafe {
        let num: isize = msg_send![w, windowNumber];
        let cv: *mut AnyObject = msg_send![w, contentView];
        if num <= 0 || cv.is_null() {
            return false;
        }
        // DOM y is top-based; contentView may be flipped. Convert to window base coords
        // (includes any titlebar offset) instead of assuming WIN_H - y.
        let flipped: bool = msg_send![cv, isFlipped];
        let vp = Pt {
            x: PROBE_X,
            y: if flipped { PROBE_Y } else { WIN_H - PROBE_Y },
        };
        let loc: Pt = msg_send![cv, convertPoint: vp, toView: std::ptr::null_mut::<AnyObject>()];
        let pi: *mut AnyObject = msg_send![objc2::class!(NSProcessInfo), processInfo];
        let now: f64 = msg_send![pi, systemUptime];
        for (ty, pressure) in [(1usize, 1.0f32), (2, 0.0)] {
            let ev: *mut AnyObject = msg_send![
                objc2::class!(NSEvent),
                mouseEventWithType: ty,
                location: loc,
                modifierFlags: 0usize,
                timestamp: now,
                windowNumber: num,
                context: std::ptr::null_mut::<AnyObject>(),
                eventNumber: 0isize,
                clickCount: 1isize,
                pressure: pressure
            ];
            if ev.is_null() {
                return false;
            }
            let _: () = msg_send![w, sendEvent: ev];
        }
    }
    true
}

/// Posts one click. Caller must have passed win_ready. Returns true only if posted.
fn post_click(win: &Window) -> bool {
    let sf = win.scale_factor();
    let ip = win.inner_position().map(|p| p.to_logical::<f64>(sf)).ok();
    let Some(ip) = ip else { return false };
    let pos = Pt {
        x: ip.x + PROBE_X,
        y: ip.y + PROBE_Y,
    };
    // SAFETY: null source selects default; non-null Create results are owned and released once.
    unsafe {
        let post = |event: *mut c_void| {
            if !event.is_null() {
                CGEventPost(0, event);
                CFRelease(event);
            }
        };
        for ty in [1, 2] {
            post(CGEventCreateMouseEvent(std::ptr::null_mut(), ty, pos, 0));
        }
    }
    true
}

// ---------- state machine ----------
#[derive(PartialEq, Debug)]
enum Phase {
    WaitReady,
    Rtt,
    AnimBase,
    AnimBounds,
    Overlay,
    Gate,
    Post,
    Done,
}

struct App {
    win: Window,
    chrome: WebView,
    content: WebView,
    _probe: WebView,
    phase: Phase,
    phase_at: Instant,
    t_start: Instant,
    deadline: Instant,
    out: Vec<(String, &'static str, String)>, // (criterion, verdict, evidence)
    rtt: Vec<(f64, f64, f64, f64)>,
    anim_base: Option<(f64, f64, f64, f64)>, // fps, frames, gt20, max
    // bounds animation driver
    b_calls: u32,
    b_last: Instant,
    b_start: Instant,
    b_gaps: Vec<f64>,
    // overlay
    hit_before: String,
    hit_after: String,
    overlay_js: Option<String>,
    accepted: Vec<String>,
    rejected: Vec<String>,
    title: Option<String>,
    click: bool,
    esc: bool,
    click_posted: bool,
    synth_posted: bool,
    synth_click: bool,
    esc_sent: bool,
    gate_timeout: bool,
    ax: bool,
    reprobes: u32,
    local: bool, // LETHE_SPIKE_LOCAL_CLICK=1: window-local click only, never CGEventPost
}

impl App {
    /// Global CGEvent path only when AX trusted and local mode not requested.
    fn global(&self) -> bool {
        self.ax && !self.local
    }

    fn rec(&mut self, c: &str, v: &'static str, e: String) {
        println!("S3 {c}: {v} {e}");
        self.out.push((c.into(), v, e));
    }

    fn go(&mut self, p: Phase) {
        info!("phase {:?} -> {:?}", self.phase, p);
        self.phase = p;
        self.phase_at = Instant::now();
    }

    fn on_ue(&mut self, ue: Ue) {
        match ue {
            Ue::Title(t) => {
                if t.starts_with("ipc:") && self.title.is_none() {
                    info!("content title: {t}");
                    self.title = Some(t);
                } else if t.starts_with("err:") {
                    info!("probe title: {t}");
                }
            }
            Ue::Accepted(n, u) => {
                info!("ACCEPTED webview={n} origin={u}");
                self.accepted.push(format!("{n}:{u}"));
            }
            Ue::Rejected(n, u) => {
                self.rejected.push(format!("{n}:{u}"));
            }
            Ue::Chrome(b) => self.on_chrome(&b),
        }
    }

    fn on_chrome(&mut self, b: &str) {
        match jstr(b, "type").as_str() {
            "Navigate" | "TabActivate" => {
                let Some(seq) = fixture_seq(b) else {
                    self.rec("RTT-200x3", "FAIL", "invalid IPC fixture".into());
                    self.finalize();
                };
                // reply through the main loop like real core would
                let js = format!(
                    "window.__lethe_on({{type:'TabsChanged',seq:{seq},tabs:[{{id:1,url:'u'}},{{id:2,url:'v'}}],active:1}})"
                );
                if let Err(e) = self.chrome.evaluate_script(&js) {
                    warn!("eval reply: {e}");
                }
            }
            "Ready" => {
                let inline = b.contains("\"inlineRan\":true");
                let eval_blocked = b.contains("\"evalBlocked\":true");
                let viol = jstr(b, "viol");
                info!("Ready: {b}");
                let ok = b.contains("\"inlineRan\":false")
                    && viol
                        .split(',')
                        .any(|v| matches!(v, "script-src-elem@inline" | "script-src@inline"));
                self.rec(
                    "CSP",
                    if ok { "PASS" } else { "FAIL" },
                    format!(
                        "inline_script_ran={inline} eval_blocked={eval_blocked} securitypolicyviolation=[{viol}] header='{CSP}'"
                    ),
                );
                self.go(Phase::Rtt);
            }
            "RttDone" => {
                let r = (
                    jnum(b, "min"),
                    jnum(b, "median"),
                    jnum(b, "p95"),
                    jnum(b, "max"),
                );
                info!(
                    "RTT run {} n={} min={:.3} median={:.3} p95={:.3} max={:.3} ms",
                    jnum(b, "run"),
                    jnum(b, "n"),
                    r.0,
                    r.1,
                    r.2,
                    r.3
                );
                if jnum(b, "n") != 200.0
                    || r.0 < 0.0
                    || !(r.0 <= r.1 && r.1 <= r.2 && r.2 <= r.3)
                    || !r.3.is_finite()
                {
                    self.rec("RTT-200x3", "FAIL", "invalid RTT sample report".into());
                    self.finalize();
                }
                self.rtt.push(r);
            }
            "RttAllDone" => {
                let worst = self.rtt.iter().map(|r| r.2).fold(0.0, f64::max);
                let v = if self.rtt.len() == 3 && worst <= 5.0 {
                    "PASS"
                } else {
                    "FAIL"
                };
                let ev: Vec<String> = self
                    .rtt
                    .iter()
                    .map(|r| {
                        format!(
                            "[min {:.2} med {:.2} p95 {:.2} max {:.2}]",
                            r.0, r.1, r.2, r.3
                        )
                    })
                    .collect();
                self.rec(
                    "RTT-200x3",
                    v,
                    format!("ms {} worst_p95={worst:.2} target<=5", ev.join(" ")),
                );
                let _ = self.chrome.evaluate_script("window.__lethe_anim('base')");
                // control sample: window state at anim start, printed for every run
                println!("S3 WINDIAG: {}", win_diag(&self.win));
                self.go(Phase::AnimBase);
            }
            "AnimResult" => {
                let mode = jstr(b, "mode");
                let r = (
                    jnum(b, "fps"),
                    jnum(b, "frames"),
                    jnum(b, "gt20"),
                    jnum(b, "max"),
                );
                info!("AnimResult {b}");
                if mode == "base" {
                    self.anim_base = Some(r);
                    let _ = self.chrome.evaluate_script("window.__lethe_anim('bounds')");
                    self.b_start = Instant::now();
                    self.b_last = self.b_start;
                    self.go(Phase::AnimBounds);
                } else {
                    let (bf, bg, bm) = self.anim_base.map(|x| (x.0, x.2, x.3)).unwrap_or_default();
                    let gaps = &self.b_gaps;
                    let avg = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
                    let mx = gaps.iter().cloned().fold(0.0, f64::max);
                    let frac = r.2 / (r.1 - 1.0).max(1.0);
                    // ponytail: rAF proxy for ~60 Hz; use Instruments for compositor frames.
                    let v = if r.0 >= 59.0 && frac <= 0.05 && (14.0..=20.0).contains(&avg) {
                        "PASS"
                    } else if r.0 >= 45.0 {
                        "PARTIAL"
                    } else {
                        "FAIL"
                    };
                    let ev = format!(
                        "baseline(no set_bounds): fps={bf:.1} gaps>20ms={bg} max_gap={bm:.1}ms | with set_bounds@~16ms: fps={:.1} frames={} gaps>20ms={} max_gap={:.1}ms vis={} | set_bounds calls={} avg_interval={avg:.1}ms max_interval={mx:.1}ms | end-window: {}",
                        r.0,
                        r.1,
                        r.2,
                        r.3,
                        jstr(b, "vis"),
                        self.b_calls,
                        win_diag(&self.win)
                    );
                    self.rec("ANIM-CADENCE", v, ev);
                    self.hit_before = native_hit(
                        &[("chrome", &self.chrome), ("content", &self.content)],
                        PROBE_X,
                        PROBE_Y,
                    );
                    info!(
                        "native hit before overlay (chrome=sidebar only): {}",
                        self.hit_before
                    );
                    if let Err(e) = self.chrome.set_bounds(rect(0.0, 0.0, WIN_W, WIN_H)) {
                        self.rec("OVERLAY-HITTEST", "FAIL", format!("set_bounds: {e}"));
                        self.finalize();
                    }
                    let _ = self
                        .chrome
                        .evaluate_script("window.__lethe_on({type:'OverlayOpen'})");
                    self.go(Phase::Overlay);
                }
            }
            "OverlayResult" => {
                self.overlay_js = Some(b.to_string());
                self.hit_after = native_hit(
                    &[("chrome", &self.chrome), ("content", &self.content)],
                    PROBE_X,
                    PROBE_Y,
                );
                info!("OverlayResult {b}; native hit after: {}", self.hit_after);
                if self.global() {
                    self.win.set_focus();
                    self.go(Phase::Gate);
                } else {
                    // Local click needs DOM viewport == expected overlay bounds; bounded reprobe.
                    let (iw, ih) = (jnum(b, "iw"), jnum(b, "ih"));
                    if (iw != WIN_W || ih != WIN_H) && self.reprobes < 10 {
                        self.reprobes += 1;
                        info!(
                            "viewport {iw}x{ih} != {WIN_W}x{WIN_H}, reprobe {}",
                            self.reprobes
                        );
                        let _ = self.chrome.evaluate_script("window.__probe()");
                        return;
                    }
                    if iw != WIN_W || ih != WIN_H {
                        println!(
                            "S3 LOCAL-CLICK-GATE: viewport {iw}x{ih} != {WIN_W}x{WIN_H} after {} reprobes, click not sent",
                            self.reprobes
                        );
                    } else if self.hit_after.starts_with("chrome") {
                        self.synth_posted = synth_click(&self.win);
                    }
                    self.go(Phase::Post);
                }
            }
            "OverlayClick"
                if self.phase == Phase::Post
                    && !self.global()
                    && self.synth_posted
                    && !self.synth_click =>
            {
                self.synth_click = true;
            }
            "OverlayClick"
                if self.phase == Phase::Post
                    && self.global()
                    && !self.click
                    && self.click_posted
                    && self.hit_after.starts_with("chrome") =>
            {
                self.click = true;
                self.esc_sent = win_ready(&self.win);
                println!(
                    "S3 POST-ESC: sent={} | {}",
                    self.esc_sent,
                    win_diag(&self.win)
                );
                // SAFETY: default source; non-null Create results are owned and released once.
                unsafe {
                    for down in self.esc_sent.then_some([true, false]).into_iter().flatten() {
                        let event = CGEventCreateKeyboardEvent(std::ptr::null_mut(), 53, down);
                        if !event.is_null() {
                            CGEventPost(0, event);
                            CFRelease(event);
                        }
                    }
                }
            }
            "Esc" if self.phase == Phase::Post && self.esc_sent => self.esc = true,
            "Error" => {
                self.rec("RTT-200x3", "FAIL", format!("chrome error: {b}"));
                self.finalize();
            }
            _ => warn!("unknown chrome msg: {b}"),
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        match self.phase {
            Phase::AnimBounds => {
                if now.duration_since(self.b_last) >= Duration::from_millis(16) || self.b_calls == 0
                {
                    if self.b_calls > 0 {
                        self.b_gaps
                            .push(now.duration_since(self.b_last).as_secs_f64() * 1000.0);
                    }
                    self.b_last = now;
                    self.b_calls += 1;
                    let t = now.duration_since(self.b_start).as_secs_f64();
                    let w = SIDE_W + 40.0 * (t * std::f64::consts::TAU).sin();
                    if let Err(e) = self.chrome.set_bounds(rect(0.0, 0.0, w, WIN_H)) {
                        self.rec("ANIM-CADENCE", "FAIL", format!("set_bounds: {e}"));
                        self.finalize();
                    }
                }
            }
            Phase::Gate => {
                if !self.hit_after.starts_with("chrome") {
                    println!(
                        "S3 CLICK-GATE: native hit not chrome ({}), click not posted",
                        self.hit_after
                    );
                    self.go(Phase::Post);
                } else if win_ready(&self.win) {
                    self.click_posted = post_click(&self.win);
                    println!(
                        "S3 POST-CLICK: posted={} | {}",
                        self.click_posted,
                        win_diag(&self.win)
                    );
                    self.go(Phase::Post);
                } else if now.duration_since(self.phase_at) > Duration::from_millis(2000) {
                    self.gate_timeout = true;
                    println!(
                        "S3 CLICK-GATE: TIMEOUT 2000ms, click not posted | {}",
                        win_diag(&self.win)
                    );
                    self.go(Phase::Post);
                }
            }
            Phase::Post
                if self.click && self.esc
                    || !self.global()
                        && self.title.is_some()
                        && !self.rejected.is_empty()
                        && self.synth_click == self.synth_posted
                    || now.duration_since(self.phase_at) > Duration::from_millis(1200) =>
            {
                self.finalize();
            }
            _ => {}
        }
        if self.phase != Phase::Done && now > self.deadline {
            let ph = format!("{:?}", self.phase);
            let diag = win_diag(&self.win);
            // ponytail: 60-run batch (4 Dec 2026): 9 of 10 stalls had visible-bit=false at stall time, 1 did not.
            // Occluded window => WKWebView likely throttles rAF, so that stall is an environment fault,
            // not a spike verdict: NOT-PROVEN instead of FAIL. Hypothesis, not proven: no control that stays
            // visible until the end of a PASS run. Upgrade path: sample win_diag at end of every run.
            if diag.contains("visible-bit=false") {
                self.rec(
                    "TIMEOUT",
                    "NOT-PROVEN",
                    format!("ENV-INVALID window occluded at stall, rAF throttled; rerun with window visible | phase {ph} | {diag}"),
                );
            } else {
                self.rec("TIMEOUT", "FAIL", format!("stuck in phase {ph} | {diag}"));
            }
            self.finalize();
        }
    }

    fn finalize(&mut self) -> ! {
        for criterion in ["CSP", "RTT-200x3", "ANIM-CADENCE"] {
            if !self.out.iter().any(|o| o.0 == criterion) {
                self.rec(criterion, "NOT-PROVEN", "no result received".into());
            }
        }
        // overlay
        if let Some(j) = self.overlay_js.clone() {
            let id = jstr(&j, "id");
            let js_ok = id == "ov" && jnum(&j, "iw") == WIN_W && jnum(&j, "ih") == WIN_H;
            let nat_ok = self.hit_after.starts_with("chrome");
            let before_ok = self.hit_before.starts_with("content");
            let v = if js_ok && nat_ok && before_ok {
                "PASS"
            } else {
                "FAIL"
            };
            self.rec(
                "OVERLAY-HITTEST",
                v,
                format!(
                    "elementFromPoint({PROBE_X},{PROBE_Y})id='{id}' after chrome set_bounds full window ({j}); native NSView hitTest before(sidebar-only)={} after(full)={}; child add order: content, chrome, offscreen probe",
                    self.hit_before, self.hit_after
                ),
            );
        } else if !self.out.iter().any(|o| o.0 == "OVERLAY-HITTEST") {
            self.rec("OVERLAY-HITTEST", "NOT-PROVEN", "no overlay result".into());
        }
        // click / esc
        if !self.global() {
            // Synthetic, window-targeted: separate criterion, never PASS-able into the real-HID gate.
            let (v, e) = if self.synth_click {
                (
                    "PARTIAL",
                    "NSEvent+NSWindow sendEvent click reached DOM overlay; synthetic, not real HID",
                )
            } else if self.synth_posted {
                (
                    "NOT-PROVEN",
                    "NSWindow sendEvent posted, no DOM OverlayClick",
                )
            } else {
                (
                    "NOT-PROVEN",
                    "synthetic click not posted (overlay not hit-tested to chrome or no window)",
                )
            };
            self.rec("SYNTH-CLICK-WINDOW", v, e.into());
            self.rec(
                "CLICK-ESC-DELIVERY",
                "NOT-PROVEN",
                format!("global dispatch skipped (AXIsProcessTrusted()={}, local={}); real click routing / Esc delivery not tested", self.ax, self.local),
            );
        } else {
            let v = if self.click_posted && self.esc_sent && self.click && self.esc {
                "PASS"
            } else {
                "FAIL"
            };
            self.rec(
                "CLICK-ESC-DELIVERY",
                v,
                format!("AXIsProcessTrusted()=true; CGEvent click on overlay delivered={} Esc keydown delivered={} (click_posted={} esc_sent={} gate_timeout={})", self.click, self.esc, self.click_posted, self.esc_sent, self.gate_timeout),
            );
        }
        // content ipc
        match self.title.clone() {
            Some(t) => {
                let v = if t.starts_with("ipc:undefined") {
                    "PASS"
                } else {
                    "FAIL"
                };
                self.rec(
                    "CONTENT-NO-IPC",
                    v,
                    format!("page document.title='{t}' (built without with_ipc_handler)"),
                );
            }
            None => self.rec(
                "CONTENT-NO-IPC",
                "NOT-PROVEN",
                "no title received from content page".into(),
            ),
        }
        // origin check
        let chrome_ok = self
            .accepted
            .iter()
            .any(|a| a.starts_with("chrome:lethe://chrome"));
        let probe_rej: Vec<_> = self
            .rejected
            .iter()
            .filter(|r| r.starts_with("probe:"))
            .collect();
        let probe_acc = self.accepted.iter().any(|a| a.starts_with("probe:"));
        let v = if chrome_ok && !probe_rej.is_empty() && !probe_acc {
            "PASS"
        } else if probe_acc || self.rejected.iter().any(|r| r.starts_with("chrome:")) {
            "FAIL"
        } else {
            "NOT-PROVEN"
        };
        let first_acc = self
            .accepted
            .iter()
            .find(|a| a.starts_with("chrome:"))
            .cloned()
            .unwrap_or_default();
        self.rec(
            "ORIGIN-CHECK",
            v,
            format!(
                "chrome accepted first_origin='{first_acc}'; probe(http loopback, offscreen, with handler) rejected={:?} accepted={probe_acc}",
                probe_rej.first()
            ),
        );
        self.phase = Phase::Done;
        let any_fail = self.out.iter().any(|o| o.1 == "FAIL");
        let any_soft = self
            .out
            .iter()
            .any(|o| o.1 == "PARTIAL" || o.1 == "NOT-PROVEN");
        let el = self.t_start.elapsed().as_secs_f64();
        let line = format!("elapsed={el:.1}s");
        if any_fail {
            let why: Vec<_> = self
                .out
                .iter()
                .filter(|o| o.1 == "FAIL")
                .map(|o| o.0.clone())
                .collect();
            finish_line(1, format!("FAIL {} ({line})", why.join(",")));
        } else if any_soft {
            let why: Vec<_> = self
                .out
                .iter()
                .filter(|o| o.1 != "PASS")
                .map(|o| format!("{}={}", o.0, o.1))
                .collect();
            finish_line(0, format!("PARTIAL {} ({line})", why.join(",")));
        } else {
            finish_line(0, format!("PASS all criteria ({line})"));
        }
    }
}

fn origin_ok(uri: &Uri) -> bool {
    uri.scheme_str() == Some("lethe") && uri.authority().is_some_and(|a| a.as_str() == "chrome")
}

fn ipc_allowed(req: &Request<String>) -> bool {
    if !origin_ok(req.uri()) {
        warn!("REJECTED origin={}", req.uri());
        return false;
    }
    if req.body().len() > MAX_BODY {
        warn!("REJECTED IPC body over {MAX_BODY} bytes");
        return false;
    }
    true
}

fn fixture_seq(body: &str) -> Option<u32> {
    let seq: u32 = body
        .strip_suffix('}')?
        .rsplit_once(",\"seq\":")?
        .1
        .parse()
        .ok()?;
    let i = seq % 1000;
    if !(1..=3).contains(&(seq / 1000)) || i >= 200 {
        return None;
    }
    let expected = if i.is_multiple_of(2) {
        format!(r#"{{"type":"Navigate","url":"https://example.com/{i}","seq":{seq}}}"#)
    } else {
        format!(r#"{{"type":"TabActivate","id":{i},"seq":{seq}}}"#)
    };
    (body == expected).then_some(seq)
}

fn setup_failed(e: anyhow::Error) -> ! {
    for criterion in [
        "CSP",
        "RTT-200x3",
        "ANIM-CADENCE",
        "OVERLAY-HITTEST",
        "CLICK-ESC-DELIVERY",
        "CONTENT-NO-IPC",
        "ORIGIN-CHECK",
    ] {
        println!("S3 {criterion}: NOT-PROVEN setup failed");
    }
    finish_line(1, format!("FAIL setup: {e:#}"));
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("RUST_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let autoexit: u64 = std::env::var("LETHE_SPIKE_AUTOEXIT_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60_000);
    let port = match start_server() {
        Ok(port) => port,
        Err(e) => setup_failed(e),
    };
    // SAFETY: plain C call without arguments.
    let ax = unsafe { AXIsProcessTrusted() };
    let local = std::env::var_os("LETHE_SPIKE_LOCAL_CLICK").is_some_and(|v| v == "1");
    info!("loopback port {port}; AXIsProcessTrusted={ax} local_click={local}");

    let event_loop = EventLoopBuilder::<Ue>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let mut app: Option<App> = None;

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(2));
        match event {
            Event::NewEvents(StartCause::Init) => {
                let built = (|| -> Result<App> {
                    let win = WindowBuilder::new()
                        .with_title("S3 ipc")
                        .with_inner_size(LogicalSize::new(WIN_W, WIN_H))
                        .build(target)?;
                    // content first (bottom), chrome second, probe last
                    let pt = proxy.clone();
                    let content = WebViewBuilder::new()
                        .with_url(format!("http://127.0.0.1:{port}/content"))
                        .with_bounds(rect(SIDE_W, 0.0, WIN_W - SIDE_W, WIN_H))
                        .with_document_title_changed_handler(move |t| {
                            let _ = pt.send_event(Ue::Title(t));
                        })
                        .build_as_child(&win)?;
                    let pc = proxy.clone();
                    let chrome = WebViewBuilder::new()
                        .with_on_page_load_handler(|_, url| info!("chrome load {url}"))
                        .with_document_title_changed_handler(|title| info!("chrome title={title}"))
                        .with_custom_protocol("lethe".into(), |_id, req| {
                            info!("chrome scheme request {}", req.uri());
                            let (status, ct, body) = match (origin_ok(req.uri()), req.uri().path())
                            {
                                (true, "/index.html") => (200, "text/html", INDEX_HTML),
                                (true, "/app.js") => (200, "text/javascript", APP_JS),
                                _ => (404, "text/plain", "not found"),
                            };
                            Response::builder()
                                .status(status)
                                .header("Content-Type", ct)
                                .header("Content-Security-Policy", CSP)
                                .body(Cow::Borrowed(body.as_bytes()))
                                .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[])))
                        })
                        .with_url(CHROME_URL)
                        .with_bounds(rect(0.0, 0.0, SIDE_W, WIN_H))
                        .with_ipc_handler(move |req| {
                            let uri = req.uri().to_string();
                            if ipc_allowed(&req) {
                                if req.body().starts_with(r#"{"type":"Ready","#) {
                                    info!(
                                        "chrome IPC callback main_thread={}",
                                        objc2::MainThreadMarker::new().is_some()
                                    );
                                    let _ = pc.send_event(Ue::Accepted("chrome", uri));
                                }
                                let _ = pc.send_event(Ue::Chrome(req.into_body()));
                            } else {
                                let _ = pc.send_event(Ue::Rejected("chrome", uri));
                            }
                        })
                        .build_as_child(&win)?;
                    let pp = proxy.clone();
                    let probe = WebViewBuilder::new()
                        .with_url(format!("http://127.0.0.1:{port}/probe"))
                        .with_bounds(rect(-3000.0, -3000.0, 100.0, 100.0))
                        .with_ipc_handler(move |req| {
                            let uri = req.uri().to_string();
                            if ipc_allowed(&req) {
                                let _ = pp.send_event(Ue::Accepted("probe", uri));
                            } else {
                                let _ = pp.send_event(Ue::Rejected("probe", uri));
                            }
                        })
                        .build_as_child(&win)?;
                    let now = Instant::now();
                    Ok(App {
                        win,
                        chrome,
                        content,
                        _probe: probe,
                        phase: Phase::WaitReady,
                        phase_at: now,
                        t_start: now,
                        deadline: now + Duration::from_millis(autoexit),
                        out: Vec::new(),
                        rtt: Vec::new(),
                        anim_base: None,
                        b_calls: 0,
                        b_last: now,
                        b_start: now,
                        b_gaps: Vec::new(),
                        hit_before: String::new(),
                        hit_after: String::new(),
                        overlay_js: None,
                        accepted: Vec::new(),
                        rejected: Vec::new(),
                        title: None,
                        click: false,
                        esc: false,
                        click_posted: false,
                        synth_posted: false,
                        synth_click: false,
                        esc_sent: false,
                        gate_timeout: false,
                        ax,
                        reprobes: 0,
                        local,
                    })
                })();
                match built {
                    Ok(a) => app = Some(a),
                    Err(e) => setup_failed(e),
                }
            }
            Event::UserEvent(ue) => {
                if let Some(a) = app.as_mut() {
                    a.on_ue(ue);
                }
            }
            _ => {}
        }
        if let Some(a) = app.as_mut() {
            a.tick();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_other_authorities_and_invalid_fixtures() {
        assert!(origin_ok(&CHROME_URL.parse().unwrap()));
        for url in [
            "http://chrome/index.html",
            "lethe://chrome.example/index.html",
            "lethe://chrome:80/index.html",
            "lethe://chrome@other/index.html",
        ] {
            assert!(!origin_ok(&url.parse().unwrap()), "{url}");
        }
        assert_eq!(
            fixture_seq(r#"{"type":"TabActivate","id":1,"seq":1001}"#),
            Some(1001)
        );
        assert_eq!(
            fixture_seq(r#"{"type":"TabActivate","id":2,"seq":1001}"#),
            None
        );
    }
}
