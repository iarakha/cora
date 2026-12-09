//! S2: 10 child WKWebViews used as tabs (docs/03 section 9).
//!
//! Procedure: 10 `build_as_child` webviews, 3 "real-ish" pages (tabs 0..=2) with state
//! (scroll + input value) set via evaluate_script, 7 blank tabs. Round-robin 100 switches over
//! tabs 0..=2 (set_visible + set_bounds + evaluate_script rAF; the ack comes back over IPC from
//! requestAnimationFrame). RSS before/after 10 creates and after closing 8. Then reparent tab 2
//! into a second tao window (wry has no macOS reparent API; raw NSView calls via objc2).
//!
//! Optional: `LETHE_S2_WARM=1` loads+drops one throwaway view first and logs a non-gated RSS delta
//! vs that warm sample; the cold-baseline gate is unchanged.
//!
//! Optional: `LETHE_S2_FOOTPRINT=1` also logs main-process physical footprint (`footprint`, 5 s cap)
//! at the warm (needs LETHE_S2_WARM=1) and final checkpoints. Diagnostic only, not gated.
//!
//! Run: `LETHE_SPIKE_AUTOEXIT_MS=90000 cargo run -p lethe-spikes --example s2_tabs`
//! Exit: 0 on PASS or PARTIAL, 1 on FAIL.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Result;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget};
use tao::platform::macos::WindowExtMacOS;
use tao::window::{Window, WindowBuilder};
use tracing::{error, info};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{Rect, WebView, WebViewBuilder, WebViewExtMacOS};

const N_TABS: usize = 10;
const SWITCHES: usize = 100;
const RING: [usize; 3] = [0, 1, 2];
const WIN_W: f64 = 1000.0;
const WIN_H: f64 = 700.0;
const WIN2_W: f64 = 800.0;
const WIN2_H: f64 = 600.0;
const SWITCH_BUDGET_MS: f64 = 100.0;
const LEAK_TOLERANCE: f64 = 0.10;
/// Switches and reparent round trips per extra cycle (LETHE_S2_CYCLES > 0). Diagnostic only.
const SOAK_SWITCHES: usize = 20;

#[derive(Debug)]
enum UserEvent {
    Ipc {
        tab: usize,
        body: String,
        at: Instant,
    },
}

#[derive(Debug, Clone, Copy)]
enum Phase {
    /// Opt-in LETHE_S2_WARM=1: throwaway view ready, then dropped and settled before sampling.
    WarmWait,
    WarmTeardown {
        until: Instant,
    },
    WaitReady,
    Settle {
        until: Instant,
    },
    Setup {
        tab: usize,
        stage: u8,
        until: Instant,
    },
    Switch,
    Verify {
        until: Instant,
    },
    CloseWait {
        until: Instant,
    },
    Reparent {
        stage: u8,
        until: Instant,
    },
    Teardown {
        until: Instant,
    },
    /// Extra cycle: wait for pages, then switch SOAK_SWITCHES times.
    CycleWait,
    CycleSwitch,
    /// Extra cycle: tab 2 -> win2 (stage 0), wait ack, -> win1 (stage 1), wait ack, close.
    CycleReparent {
        stage: u8,
        until: Instant,
    },
    Done,
}

#[derive(Debug, Clone, Copy, Default)]
struct Snap {
    pid_kb: u64,
    webkit_kb: u64,
    webkit_procs: usize,
}

fn page(tab: usize) -> String {
    // Tabs 0..=2 are "real-ish" (3000 paragraphs); the rest are small.
    let rows = if tab < 3 { 3000 } else { 20 };
    let mut body = String::new();
    for r in 0..rows {
        body.push_str(&format!(
            "<p>Tab {tab} row {r}: lorem ipsum dolor sit amet, consectetur adipiscing elit.</p>"
        ));
    }
    format!(
        r#"<!doctype html><meta charset="utf-8"><title>tab {tab}</title>
<style>body{{margin:0;font:16px -apple-system,sans-serif;padding:8px}}input{{width:300px;font-size:18px}}</style>
<input id="q" autocomplete="off"><div id="content">{body}</div>
<script>
const TAB={tab};
window.__raf=(seq)=>requestAnimationFrame(()=>window.ipc.postMessage('raf|'+TAB+'|'+seq));
window.__state=()=>window.ipc.postMessage('state|'+TAB+'|'+Math.round(window.scrollY)+'|'+document.getElementById('q').value);
window.__set=(y,v)=>{{window.scrollTo(0,y);document.getElementById('q').value=v;}};
window.ipc.postMessage('ready|'+TAB);
window.__probe=()=>window.ipc.postMessage('vis|'+TAB+'|'+document.visibilityState+'|'+document.hasFocus());
let __n=0;const __loop=()=>{{__n++;if(__n<=5)window.ipc.postMessage('chain|'+TAB+'|'+__n+'|'+Math.round(performance.now()));if(__n<=5)requestAnimationFrame(__loop);}};requestAnimationFrame(__loop);
</script>"#
    )
}

/// AppKit window state, copied from s3_ipc win_diag. occlusion bit 2 = visible to AppKit.
fn win_diag(win: &Window) -> String {
    let w = win.ns_window() as *mut AnyObject;
    if w.is_null() {
        return "ns_window=null".into();
    }
    // SAFETY: non-null NSWindow, main thread, plain getter messages.
    unsafe {
        let occ: usize = msg_send![w, occlusionState];
        let vis: bool = msg_send![w, isVisible];
        let key: bool = msg_send![w, isKeyWindow];
        let main: bool = msg_send![w, isMainWindow];
        let space: bool = msg_send![w, isOnActiveSpace];
        format!(
            "occlusion={occ} (visible-bit={}) isVisible={vis} key={key} main={main} activeSpace={space}",
            occ & 2 != 0
        )
    }
}

fn rect(w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

fn rss_kb(pid: u32) -> u64 {
    Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// System-wide WebKit helper RSS (WebContent + Networking). Noisy: other apps share these.
fn webkit_snap() -> (u64, usize) {
    let out = Command::new("ps")
        .args(["-axo", "rss=,command="])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    let (mut kb, mut n) = (0u64, 0usize);
    for line in out.lines() {
        if (line.contains("com.apple.WebKit.WebContent")
            || line.contains("com.apple.WebKit.Networking"))
            && let Some(first) = line
                .split_whitespace()
                .next()
                .and_then(|t| t.parse::<u64>().ok())
        {
            kb += first;
            n += 1;
        }
    }
    (kb, n)
}

/// Opt-in main-process physical footprint in bytes (from s4_cross_process); None if off/failed.
fn footprint_opt() -> Option<u64> {
    if !std::env::var("LETHE_S2_FOOTPRINT").is_ok_and(|v| v == "1") {
        return None;
    }
    let mut c = Command::new("footprint")
        .args([
            "-f",
            "bytes",
            "--noCategories",
            "-p",
            &std::process::id().to_string(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let t = Instant::now();
    loop {
        if let Some(st) = c.try_wait().ok()? {
            if !st.success() {
                return None;
            }
            break;
        }
        if t.elapsed() > Duration::from_secs(5) {
            let _ = c.kill();
            let _ = c.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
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

fn snap() -> Snap {
    let (webkit_kb, webkit_procs) = webkit_snap();
    Snap {
        pid_kb: rss_kb(std::process::id()),
        webkit_kb,
        webkit_procs,
    }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let idx = ((p / 100.0) * s.len() as f64).ceil() as usize;
    s[idx.clamp(1, s.len()) - 1]
}

fn make_views(
    win: &Window,
    proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
) -> Result<Vec<Option<WebView>>> {
    let mut views = Vec::with_capacity(N_TABS);
    for tab in 0..N_TABS {
        let p = proxy.clone();
        let wv = WebViewBuilder::new()
            .with_html(page(tab))
            .with_bounds(rect(WIN_W, WIN_H))
            .with_visible(tab == 0)
            .with_ipc_handler(move |req| {
                let _ = p.send_event(UserEvent::Ipc {
                    tab,
                    body: req.body().clone(),
                    at: Instant::now(),
                });
            })
            .build_as_child(win)?;
        views.push(Some(wv));
    }
    Ok(views)
}

struct App {
    warm_view: Option<WebView>,
    warm_enabled: bool,
    warm_ready: bool,
    warm_base: Option<Snap>,
    warm_fp: Option<u64>,
    final_fp: Option<u64>,
    views: Vec<Option<WebView>>,
    _win1: Window,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    retries_for_pending: u32,
    retries_total: u32,
    cycles_left: usize,
    cycle_snaps: Vec<Snap>,
    win2: Option<Window>,
    readies: [bool; N_TABS],
    acks: Vec<(usize, u64, Instant)>,
    states: Vec<(usize, i64, String)>,
    phase: Phase,
    cur: usize,
    n: usize,
    seq: u64,
    // (seq, tab, t0, is_switch)
    pending: Option<(u64, usize, Instant, bool)>,
    lat_ms: Vec<f64>,
    reparent_ms: Option<f64>,
    // Extra-cycle soak samples, kept apart from the gated lat_ms/reparent_ms.
    soaking: bool,
    soak_n: usize,
    soak_lat_ms: Vec<f64>,
    soak_reparent_ms: Vec<f64>,
    soak_fails: u32,
    base: Snap,
    after10: Snap,
    after_close: Snap,
    final_snap: Snap,
    checks: Vec<(String, bool)>,
    reason: Vec<String>,
    deadline: Instant,
    done: Option<i32>,
}

impl App {
    fn eval(&self, tab: usize, js: &str) {
        if let Some(Some(v)) = self.views.get(tab)
            && let Err(e) = v.evaluate_script(js)
        {
            error!("evaluate_script tab {tab}: {e}");
        }
    }

    fn show_only(&self, tab: usize) {
        for (j, slot) in self.views.iter().enumerate() {
            if let Some(v) = slot
                && let Err(e) = v.set_visible(j == tab)
            {
                error!("set_visible {j}: {e}");
            }
        }
    }

    fn check(&mut self, name: &str, ok: bool) {
        info!("check {name}: {}", if ok { "ok" } else { "FAIL" });
        self.checks.push((name.to_string(), ok));
    }

    fn last_state(&self, tab: usize) -> Option<(i64, String)> {
        self.states
            .iter()
            .rev()
            .find(|(t, _, _)| *t == tab)
            .map(|(_, s, v)| (*s, v.clone()))
    }

    fn on_ipc(&mut self, tab: usize, body: &str, at: Instant) {
        let p: Vec<&str> = body.split('|').collect();
        match p.first().copied() {
            Some("ready") if tab == N_TABS => self.warm_ready = true,
            Some("ready") => {
                if let Some(r) = self.readies.get_mut(tab) {
                    *r = true;
                }
            }
            Some("raf") => {
                tracing::debug!("raf ack tab {tab} {body}");
                if let Some(seq) = p.get(2).and_then(|s| s.parse().ok()) {
                    self.acks.push((tab, seq, at));
                }
            }
            Some("vis") | Some("rafprobe") | Some("chain") => info!("probe tab {tab}: {body}"),
            Some("state") => {
                let scroll = p.get(2).and_then(|s| s.parse().ok()).unwrap_or(-1);
                let value = p.get(3).unwrap_or(&"").to_string();
                self.states.push((tab, scroll, value));
            }
            _ => error!("unknown ipc from tab {tab}: {body}"),
        }
    }

    fn start_switch(&mut self, now: Instant) {
        let next = RING[self.n % 3];
        self.show_only(next);
        if let Some(Some(v)) = self.views.get(next)
            && let Err(e) = v.set_bounds(rect(WIN_W, WIN_H))
        {
            error!("set_bounds: {e}");
        }
        self.seq += 1;
        tracing::debug!("switch -> tab {next} seq {}", self.seq);
        self.eval(next, &format!("__raf({})", self.seq));
        self.pending = Some((self.seq, next, now, true));
        self.retries_for_pending = 0;
        self.cur = next;
    }

    fn consume_acks(&mut self) {
        for (tab, seq, at) in std::mem::take(&mut self.acks) {
            if let Some((p_seq, p_tab, t0, is_switch)) = self.pending
                && p_seq == seq
                && p_tab == tab
            {
                let ms = at.saturating_duration_since(t0).as_secs_f64() * 1e3;
                if is_switch {
                    if self.soaking {
                        self.soak_lat_ms.push(ms);
                        self.soak_n += 1;
                    } else {
                        self.lat_ms.push(ms);
                    }
                    self.n += 1;
                } else if self.soaking {
                    self.soak_reparent_ms.push(ms);
                } else {
                    self.reparent_ms = Some(ms);
                }
                self.pending = None;
            }
        }
    }

    fn step(&mut self, target: &EventLoopWindowTarget<UserEvent>, now: Instant) {
        self.consume_acks();
        if now > self.deadline {
            self.reason.push("global deadline hit".into());
            self.finish(1);
            return;
        }
        if let Some((seq, tab, t0, is_switch)) = self.pending {
            let waited = now.duration_since(t0);
            if waited > Duration::from_secs(5) {
                let diag = win_diag(self.win2.as_ref().unwrap_or(&self._win1));
                error!("rAF timeout tab {tab} seq {seq}: {diag}");
                self.reason
                    .push(format!("no ack from tab {tab} in 5s | {diag}"));
                self.finish(1);
                return;
            }
            // Re-request the rAF ack once per second; count it. Latency still starts at first request.
            let due = Duration::from_millis(1000 * (self.retries_for_pending as u64 + 1));
            if waited > due {
                self.retries_for_pending += 1;
                self.retries_total += 1;
                info!(
                    "win_diag at retry {}: {}",
                    self.retries_total,
                    win_diag(self.win2.as_ref().unwrap_or(&self._win1))
                );
                info!(
                    "no rAF ack tab {tab} seq {seq} after {:?}; re-requesting (is_switch={is_switch})",
                    waited
                );
                self.eval(tab, &format!("__raf({seq})"));
            }
        }
        match self.phase {
            Phase::WarmWait => {
                if self.warm_ready {
                    info!("warm throwaway view ready; dropping");
                    self.warm_view = None;
                    self.phase = Phase::WarmTeardown {
                        until: now + Duration::from_millis(3000),
                    };
                }
            }
            Phase::WarmTeardown { until } => {
                if now >= until {
                    let w = snap();
                    info!(
                        "RSS after warm init (diagnostic): pid={} KB, webkit={} KB ({} procs)",
                        w.pid_kb, w.webkit_kb, w.webkit_procs
                    );
                    self.warm_base = (w.pid_kb != 0).then_some(w);
                    self.warm_fp = footprint_opt();
                    match make_views(&self._win1, &self.proxy) {
                        Ok(v) => self.views = v,
                        Err(e) => {
                            self.reason.push(format!("warm recreate: {e}"));
                            self.finish(1);
                            return;
                        }
                    }
                    self.phase = Phase::WaitReady;
                }
            }
            Phase::WaitReady => {
                if self.readies.iter().all(|r| *r) {
                    info!("all {N_TABS} pages ready");
                    self.phase = Phase::Settle {
                        until: now + Duration::from_millis(1000),
                    };
                }
            }
            Phase::Settle { until } => {
                if now >= until {
                    self.after10 = snap();
                    info!(
                        "RSS after 10 webviews: pid={} KB, webkit={} KB ({} procs)",
                        self.after10.pid_kb, self.after10.webkit_kb, self.after10.webkit_procs
                    );
                    self.phase = Phase::Setup {
                        tab: 0,
                        stage: 0,
                        until: now,
                    };
                }
            }
            Phase::Setup { tab, stage, until } => {
                if now < until {
                    return;
                }
                match stage {
                    0 => {
                        self.show_only(tab);
                        self.eval(
                            tab,
                            &format!("__set({},'typed-tab-{}')", 1000 + tab * 111, tab),
                        );
                        self.phase = Phase::Setup {
                            tab,
                            stage: 1,
                            until: now + Duration::from_millis(200),
                        };
                    }
                    1 => {
                        self.eval(tab, "__probe()");
                        self.eval(tab, "__state()");
                        self.phase = Phase::Setup {
                            tab,
                            stage: 2,
                            until: now + Duration::from_millis(200),
                        };
                    }
                    _ => {
                        self.phase = if tab + 1 < RING.len() {
                            Phase::Setup {
                                tab: tab + 1,
                                stage: 0,
                                until: now,
                            }
                        } else {
                            self.cur = 2;
                            Phase::Switch
                        };
                    }
                }
            }
            Phase::Switch => {
                if self.pending.is_none() {
                    if self.n >= SWITCHES {
                        for t in RING {
                            self.eval(t, "__state()");
                        }
                        self.phase = Phase::Verify {
                            until: now + Duration::from_millis(300),
                        };
                    } else {
                        self.start_switch(now);
                    }
                }
            }
            Phase::Verify { until } => {
                if now < until {
                    return;
                }
                info!("{} switches done", self.n);
                let expect = [(0usize, 1000i64), (1, 1111), (2, 1222)];
                for (t, y) in expect {
                    let got = self.last_state(t);
                    let ok =
                        matches!(&got, Some((s, v)) if *s == y && *v == format!("typed-tab-{t}"));
                    info!("state tab {t}: {got:?} expect scroll={y}");
                    self.check(&format!("state tab {t} after {SWITCHES} switches"), ok);
                }
                // Leak test: close 8 of 10 (1 real page + 7 blank). Tabs 0 and 2 stay live.
                for i in [1usize, 3, 4, 5, 6, 7, 8, 9] {
                    self.views[i] = None;
                }
                self.phase = Phase::CloseWait {
                    until: now + Duration::from_millis(2000),
                };
            }
            Phase::CloseWait { until } => {
                if now >= until {
                    self.after_close = snap();
                    info!(
                        "RSS after closing 8: pid={} KB, webkit={} KB ({} procs)",
                        self.after_close.pid_kb,
                        self.after_close.webkit_kb,
                        self.after_close.webkit_procs
                    );
                    self.phase = Phase::Reparent {
                        stage: 0,
                        until: now,
                    };
                }
            }
            Phase::Reparent { stage, until } => match stage {
                0 => self.reparent(target, now),
                1 => {
                    if self.pending.is_none() {
                        let ok = self.reparent_ms.is_some();
                        self.check("reparent: rAF ack in new window", ok);
                        self.eval(2, "__state()");
                        self.phase = Phase::Reparent {
                            stage: 2,
                            until: now + Duration::from_millis(300),
                        };
                    } else if now >= until {
                        self.check("reparent: raf ack in new window", false);
                        self.finish(0);
                    }
                }
                _ => {
                    if now < until {
                        return;
                    }
                    let ok = matches!(self.last_state(2),
                        Some((s, v)) if s == 1222 && v == "typed-tab-2");
                    self.check("reparent: tab 2 scroll+input preserved", ok);
                    // Leak check: drop ALL webviews + both windows, then compare with base.
                    for slot in self.views.iter_mut() {
                        *slot = None;
                    }
                    self.win2 = None;
                    self.phase = Phase::Teardown {
                        until: now + Duration::from_millis(3000),
                    };
                }
            },
            Phase::Teardown { until } => {
                if now >= until {
                    let s = snap();
                    info!(
                        "RSS after closing ALL: pid={} KB, webkit={} KB ({} procs)",
                        s.pid_kb, s.webkit_kb, s.webkit_procs
                    );
                    self.cycle_snaps.push(s);
                    if self.cycles_left == 0 {
                        // Gate only on the actual final teardown; an aborted later cycle must not reuse an earlier sample.
                        self.final_snap = s;
                        self.final_fp = footprint_opt();
                    }
                    if self.cycles_left > 0 {
                        self.cycles_left -= 1;
                        match make_views(&self._win1, &self.proxy) {
                            Ok(v) => self.views = v,
                            Err(e) => {
                                self.reason.push(format!("cycle recreate: {e}"));
                                self.finish(1);
                                return;
                            }
                        }
                        self.readies = [false; N_TABS];
                        self.soaking = true;
                        self.soak_n = 0;
                        self.phase = Phase::CycleWait;
                    } else {
                        self.phase = Phase::Done;
                        self.finish(0);
                    }
                }
            }
            Phase::CycleWait => {
                if self.readies.iter().all(|r| *r) {
                    self.phase = Phase::CycleSwitch;
                }
            }
            Phase::CycleSwitch => {
                if self.pending.is_none() {
                    if self.soak_n >= SOAK_SWITCHES {
                        self.phase = Phase::CycleReparent {
                            stage: 0,
                            until: now,
                        };
                    } else {
                        self.start_switch(now);
                    }
                }
            }
            Phase::CycleReparent { stage, until } => match stage {
                0 | 2 => {
                    let to_win2 = stage == 0;
                    if to_win2 {
                        match WindowBuilder::new()
                            .with_title("S2 soak window 2")
                            .with_inner_size(LogicalSize::new(WIN2_W, WIN2_H))
                            .build(target)
                        {
                            Ok(w) => self.win2 = Some(w),
                            Err(e) => {
                                self.reason.push(format!("soak window2 build: {e}"));
                                self.finish(1);
                                return;
                            }
                        }
                    }
                    let (dst, w, h) = if to_win2 {
                        (self.win2.as_ref().map(|w| w.ns_view()), WIN2_W, WIN2_H)
                    } else {
                        (Some(self._win1.ns_view()), WIN_W, WIN_H)
                    };
                    if let (Some(Some(v)), Some(dst)) = (self.views.get(2), dst) {
                        let wv: Retained<wry::WryWebView> = v.webview();
                        // SAFETY: same contract as `reparent`: live WKWebView, live destination
                        // content view (win2 / _win1 outlive this call), main thread.
                        unsafe {
                            let _: () = msg_send![&*wv, removeFromSuperview];
                            let d: &AnyObject = &*(dst as *const AnyObject);
                            let _: () = msg_send![d, addSubview: &*wv];
                        }
                        if let Err(e) = v.set_bounds(rect(w, h)) {
                            error!("soak set_bounds: {e}");
                        }
                        let _ = v.set_visible(true);
                    }
                    self.seq += 1;
                    self.eval(2, &format!("__raf({})", self.seq));
                    self.pending = Some((self.seq, 2, now, false));
                    self.retries_for_pending = 0;
                    self.phase = Phase::CycleReparent {
                        stage: stage + 1,
                        until: now + Duration::from_secs(3),
                    };
                }
                _ => {
                    if self.pending.is_some() && now < until {
                        return;
                    }
                    if self.pending.take().is_some() {
                        self.soak_fails += 1;
                    }
                    if stage == 1 {
                        self.phase = Phase::CycleReparent {
                            stage: 2,
                            until: now,
                        };
                    } else {
                        self.win2 = None;
                        for slot in self.views.iter_mut() {
                            *slot = None;
                        }
                        self.phase = Phase::Teardown {
                            until: now + Duration::from_millis(3000),
                        };
                    }
                }
            },
            Phase::Done => {}
        }
    }

    /// Move WKWebView of tab 2 from window 1 to a new window 2 (raw NSView calls; wry has no API).
    fn reparent(&mut self, target: &EventLoopWindowTarget<UserEvent>, now: Instant) {
        let w2 = match WindowBuilder::new()
            .with_title("S2 window 2")
            .with_inner_size(LogicalSize::new(WIN2_W, WIN2_H))
            .build(target)
        {
            Ok(w) => w,
            Err(e) => {
                self.reason.push(format!("window2 build: {e}"));
                self.finish(1);
                return;
            }
        };
        let Some(Some(view)) = self.views.get(2) else {
            self.finish(1);
            return;
        };
        let wv: Retained<wry::WryWebView> = view.webview();
        let dst_ptr = w2.ns_view() as *const AnyObject;
        // SAFETY: `wv` is a live WKWebView owned by wry's WebView (kept in self.views[2]).
        // `dst_ptr` is the NSView content view of `w2`, which lives in self.win2 for the rest of
        // the run. Both calls are plain NSView messages on the main thread (event loop callback).
        let (before_win, after_win) = unsafe {
            let before: Option<Retained<AnyObject>> = msg_send![&*wv, window];
            let before_ptr = before
                .as_ref()
                .map(|w| Retained::as_ptr(w) as usize)
                .unwrap_or(0);
            let _: () = msg_send![&*wv, removeFromSuperview];
            let dst: &AnyObject = &*dst_ptr;
            let _: () = msg_send![dst, addSubview: &*wv];
            let after: Option<Retained<AnyObject>> = msg_send![&*wv, window];
            let after_ptr = after
                .as_ref()
                .map(|w| Retained::as_ptr(w) as usize)
                .unwrap_or(0);
            (before_ptr, after_ptr)
        };
        let win2_ptr = w2.ns_window() as usize;
        info!("reparent: window before={before_win:#x} after={after_win:#x} win2={win2_ptr:#x}");
        self.check(
            "reparent: WKWebView.window is win2",
            after_win == win2_ptr && after_win != before_win,
        );
        if let Some(Some(v)) = self.views.get(2) {
            if let Err(e) = v.set_bounds(rect(WIN2_W, WIN2_H)) {
                error!("set_bounds after reparent: {e}");
            }
            match v.bounds() {
                Ok(b) => info!("reparent: bounds after move = {b:?}"),
                Err(e) => error!("bounds after move: {e}"),
            }
            let _ = v.set_visible(true);
        }
        self.win2 = Some(w2);
        self.seq += 1;
        self.eval(2, &format!("__raf({})", self.seq));
        self.pending = Some((self.seq, 2, now, false));
        self.retries_for_pending = 0;
        self.phase = Phase::Reparent {
            stage: 1,
            until: now + Duration::from_secs(3),
        };
    }

    fn finish(&mut self, code: i32) {
        if self.done.is_some() {
            return;
        }
        let lat = &self.lat_ms;
        let mut verdict = "PASS";
        let mut reasons: Vec<String> = self.reason.clone();
        if lat.len() != SWITCHES {
            verdict = "FAIL";
            reasons.push(format!("only {} of {SWITCHES} switches", lat.len()));
        }
        if !lat.is_empty() {
            let p95 = pct(lat, 95.0);
            info!(
                "switch latency ms (n={}): min={:.3} median={:.3} p95={:.3} max={:.3}",
                lat.len(),
                pct(lat, 0.0001),
                pct(lat, 50.0),
                p95,
                pct(lat, 100.0)
            );
            if p95 > SWITCH_BUDGET_MS {
                verdict = "FAIL";
                reasons.push(format!("switch p95 {p95:.2} ms > {SWITCH_BUDGET_MS}"));
            }
        }
        if self.after_close.pid_kb == 0 {
            reasons.push("8-closed RSS phase not reached".into());
            verdict = "FAIL";
        }
        if self.final_snap.pid_kb == 0 {
            reasons.push("teardown RSS phase not reached".into());
            verdict = "FAIL";
        }
        let base = self.base.pid_kb.max(1) as f64;
        let delta = (self.final_snap.pid_kb as f64 - base) / base;
        if self.final_snap.pid_kb == 0 {
            info!("RSS delta unavailable: no teardown sample");
        } else {
            info!(
                "RSS pid KB: base={} after10={} after8closed={} afterAllClosed={} delta_vs_base={:+.1}%",
                self.base.pid_kb,
                self.after10.pid_kb,
                self.after_close.pid_kb,
                self.final_snap.pid_kb,
                delta * 100.0
            );
        }
        info!(
            "RSS webkit KB (system-wide, noisy): base={} ({}) after10={} ({}) after8closed={} ({}) afterAllClosed={} ({})",
            self.base.webkit_kb,
            self.base.webkit_procs,
            self.after10.webkit_kb,
            self.after10.webkit_procs,
            self.after_close.webkit_kb,
            self.after_close.webkit_procs,
            self.final_snap.webkit_kb,
            self.final_snap.webkit_procs
        );
        for (name, ok) in &self.checks {
            if !ok {
                if name.starts_with("reparent") {
                    if verdict == "PASS" {
                        verdict = "PARTIAL";
                    }
                    reasons.push(format!("{name} failed"));
                } else {
                    verdict = "FAIL";
                    reasons.push(format!("{name} failed"));
                }
            }
        }
        if self.final_snap.pid_kb != 0 && delta.abs() > LEAK_TOLERANCE {
            verdict = "FAIL";
            reasons.push(format!(
                "RSS after all closed {:+.1}% vs base (>10%)",
                delta * 100.0
            ));
        }
        for (k, sn) in self.cycle_snaps.iter().enumerate() {
            info!(
                "cycle {} all-closed: pid={} KB webkit={} KB ({} procs)",
                k + 1,
                sn.pid_kb,
                sn.webkit_kb,
                sn.webkit_procs
            );
        }
        // Diagnostic only: index 0 is the initial switching/reparent scenario, so skip it.
        let extra = self.cycle_snaps.get(1..).unwrap_or(&[]);
        if let (Some(f), Some(l), true) = (extra.first(), extra.last(), extra.len() >= 2) {
            let (lo, hi) = extra.iter().fold((u64::MAX, 0), |(lo, hi), s| {
                (lo.min(s.pid_kb), hi.max(s.pid_kb))
            });
            info!(
                "extra-cycle pid RSS: samples={} first={} KB final={} KB delta={:+} KB range={}..{} KB",
                extra.len(),
                f.pid_kb,
                l.pid_kb,
                l.pid_kb as i64 - f.pid_kb as i64,
                lo,
                hi
            );
        } else {
            info!(
                "extra-cycle pid RSS: unavailable ({} comparable samples, need 2)",
                extra.len()
            );
        }
        if !self.soak_lat_ms.is_empty() {
            info!(
                "soak (diagnostic, not gated): switches={} p95={:.3} ms, reparent round trips={} max ack={:.3} ms, missed reparent acks={}",
                self.soak_lat_ms.len(),
                pct(&self.soak_lat_ms, 95.0),
                self.soak_reparent_ms.len() / 2,
                self.soak_reparent_ms.iter().copied().fold(0.0, f64::max),
                self.soak_fails
            );
        }
        if self.warm_enabled {
            match (self.warm_base, self.final_snap.pid_kb) {
                (Some(w), f) if f != 0 => info!(
                    "warm-init diagnostic (not gated): base={} KB warm={} KB final={} KB delta_vs_warm={:+.1}%",
                    self.base.pid_kb,
                    w.pid_kb,
                    f,
                    (f as f64 - w.pid_kb as f64) / w.pid_kb as f64 * 100.0
                ),
                _ => info!("warm-init diagnostic: unavailable (missing warm or teardown sample)"),
            }
        }
        if std::env::var("LETHE_S2_FOOTPRINT").is_ok_and(|v| v == "1") {
            match (self.warm_fp, self.final_fp) {
                (w, Some(f)) => info!(
                    "footprint diagnostic (not gated): warm={} final={} bytes{}",
                    w.map_or("n/a".into(), |w| w.to_string()),
                    f,
                    w.map_or(String::new(), |w| format!(
                        " delta={:+}",
                        f as i64 - w as i64
                    ))
                ),
                _ => info!("footprint diagnostic: unavailable (missing final sample)"),
            }
        }
        info!("raf re-requests total: {}", self.retries_total);
        if self.reparent_ms.is_some() && verdict == "PASS" {
            reasons.push("reparent via raw NSView (no wry API)".into());
        }
        let reason = if reasons.is_empty() {
            format!(
                "p95 {:.2} ms, state kept, RSS {:+.1}% vs base, reparent ack {:.2} ms",
                pct(lat, 95.0),
                delta * 100.0,
                self.reparent_ms.unwrap_or(-1.0)
            )
        } else {
            reasons.join("; ")
        };
        let exit = if verdict == "FAIL" { 1 } else { code.min(0) };
        println!("SPIKE s2 RESULT: {verdict} {reason}");
        self.done = Some(exit);
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("RUST_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let autoexit_ms: u64 = std::env::var("LETHE_SPIKE_AUTOEXIT_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(90_000);
    let deadline = Instant::now() + Duration::from_millis(autoexit_ms);

    let base = snap();
    info!(
        "RSS before creating: pid={} KB, webkit={} KB ({} procs)",
        base.pid_kb, base.webkit_kb, base.webkit_procs
    );

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let mut app: Option<App> = None;

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(5));
        match event {
            Event::NewEvents(StartCause::Init) => {
                let built = (|| -> Result<App> {
                    let win1 = WindowBuilder::new()
                        .with_title("S2 tabs")
                        .with_inner_size(LogicalSize::new(WIN_W, WIN_H))
                        .build(target)?;
                    let warm_enabled = std::env::var("LETHE_S2_WARM").is_ok_and(|v| v == "1");
                    let (views, warm_view) = if warm_enabled {
                        let p = proxy.clone();
                        let wv = WebViewBuilder::new()
                            .with_html(format!(
                                "<!doctype html><script>window.ipc.postMessage('ready|{N_TABS}')</script>"
                            ))
                            .with_bounds(rect(WIN_W, WIN_H))
                            .with_visible(false)
                            .with_ipc_handler(move |req| {
                                let _ = p.send_event(UserEvent::Ipc {
                                    tab: N_TABS,
                                    body: req.body().clone(),
                                    at: Instant::now(),
                                });
                            })
                            .build_as_child(&win1)?;
                        (Vec::new(), Some(wv))
                    } else {
                        (make_views(&win1, &proxy)?, None)
                    };
                    Ok(App {
                        warm_view,
                        warm_enabled,
                        warm_ready: false,
                        warm_base: None,
                        warm_fp: None,
                        final_fp: None,
                        views,
                        _win1: win1,
                        proxy: proxy.clone(),
                        retries_for_pending: 0,
                        retries_total: 0,
                        cycles_left: std::env::var("LETHE_S2_CYCLES")
                            .ok()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                        cycle_snaps: Vec::new(),
                        win2: None,
                        readies: [false; N_TABS],
                        acks: Vec::new(),
                        states: Vec::new(),
                        phase: if warm_enabled {
                            Phase::WarmWait
                        } else {
                            Phase::WaitReady
                        },
                        cur: 0,
                        n: 0,
                        seq: 0,
                        pending: None,
                        lat_ms: Vec::with_capacity(SWITCHES),
                        reparent_ms: None,
                        soaking: false,
                        soak_n: 0,
                        soak_lat_ms: Vec::new(),
                        soak_reparent_ms: Vec::new(),
                        soak_fails: 0,
                        base,
                        after10: Snap::default(),
                        after_close: Snap::default(),
                        final_snap: Snap::default(),
                        checks: Vec::new(),
                        reason: Vec::new(),
                        deadline,
                        done: None,
                    })
                })();
                match built {
                    Ok(a) => app = Some(a),
                    Err(e) => {
                        error!("setup failed: {e:#}");
                        println!("SPIKE s2 RESULT: FAIL setup: {e:#}");
                        std::process::exit(1);
                    }
                }
            }
            Event::UserEvent(UserEvent::Ipc { tab, body, at }) => {
                if let Some(a) = app.as_mut() {
                    a.on_ipc(tab, &body, at);
                }
            }
            _ => {}
        }
        if let Some(a) = app.as_mut() {
            if a.done.is_none() {
                a.step(target, Instant::now());
            }
            if let Some(code) = a.done {
                std::process::exit(code);
            }
        }
    });
}
