//! NFR-PERF-02: time from a tab switch, and from opening the command palette, until the view has
//! drawn again (two animation frames). Runs unseen with local fixture pages, so the screen's own
//! refresh is the only part not measured. The first opening of the palette is checked on its own,
//! and so are the frames of the sidebar's slide-in (peek), the one animation the sidebar has.
#![allow(clippy::unwrap_used)]

use lethe_core::ipc::{Event, TabId};
use lethe_platform_macos::{Ev, Views};
use std::{
    cell::Cell,
    io::{Read, Write},
    net::TcpListener,
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::Event as TaoEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
};

const TABS: u64 = 10;
const SWITCHES: usize = 100;
const PALETTES: usize = 50;
const LIMIT_MS: f64 = 100.0;
/// Start recording the interval between animation frames for 600 ms.
const RECORD: &str = "(() => { window.__frames = []; let last = 0; const t0 = performance.now(); \
    const step = (t) => { if (last) window.__frames.push(t - last); last = t; \
    if (t - t0 < 600) requestAnimationFrame(step); }; requestAnimationFrame(step); return 0; })()";

fn fixture() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let rows =
                    "<p>Lethe fixture paragraph with enough text to lay out.</p>".repeat(200);
                let body = format!("<!doctype html><title>Perf</title><h1>Fixture</h1>{rows}");
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            });
        }
    });
    port
}

#[derive(Clone, Copy)]
enum Step {
    Load,
    Switch(usize),
    /// WebKit pauses an interface that has had nothing to draw; wake it before timing the palette.
    Warm,
    Palette(usize),
    /// Show the peek card while recording frames, then read them.
    Peek,
    PeekRead,
    Done,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = fixture();
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let window = hidden
        .with_title("Lethe Perf Verify")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .build(&event_loop)?;
    lethe_platform_macos::draw_unseen(&window);
    let mut views = Views::new(&window, Instant::now(), event_loop.create_proxy())?;

    let mut step = Step::Load;
    let mut sidebar_ready = false;
    let mut loaded = 0u64;
    // When the measured view reported its frames, and whether the script worked.
    let answer: Rc<Cell<Option<(Instant, bool)>>> = Rc::default();
    let mut started: Option<Instant> = None;
    let mut switches = Vec::new();
    let mut palettes = Vec::new();
    let mut failures = 0usize;
    let mut first_palette = f64::NAN;
    let frames: Arc<Mutex<String>> = Arc::default();
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut settle = Instant::now();

    event_loop.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(2));
        match event {
            TaoEvent::UserEvent(Ev::SidebarFinished(_)) => {
                sidebar_ready = true;
                for id in 1..=TABS {
                    let url = format!("http://127.0.0.1:{port}/{id}");
                    views.open_tab(&window, TabId(id), &url).unwrap();
                }
            }
            TaoEvent::UserEvent(Ev::PageLoad { started: false, .. }) => {
                loaded += 1;
                settle = Instant::now() + Duration::from_millis(500);
            }
            _ => {}
        }
        if Instant::now() > deadline {
            *flow = ControlFlow::Exit;
            return;
        }
        let waiting = answer.get();
        if let (Some(t0), Some((at, ok))) = (started, waiting) {
            let ms = at.duration_since(t0).as_secs_f64() * 1e3;
            started = None;
            answer.set(None);
            failures += usize::from(!ok);
            match step {
                Step::Switch(n) => {
                    switches.push(ms);
                    step = if n + 1 < SWITCHES {
                        Step::Switch(n + 1)
                    } else {
                        Step::Warm
                    };
                }
                Step::Warm => {
                    println!("PERF_VERIFY info interface woke after {ms:.0}ms (not counted)");
                    step = Step::Palette(0);
                }
                Step::Palette(n) => {
                    if n == 0 {
                        first_palette = ms;
                    }
                    if ms > LIMIT_MS {
                        println!("PERF_VERIFY info slow palette sample {n}: {ms:.0}ms");
                    }
                    palettes.push(ms);
                    views.push_chrome_event(&Event::CloseOverlays).unwrap();
                    views.set_chrome_layout(&window, false, false).unwrap();
                    step = if n + 1 < PALETTES {
                        Step::Palette(n + 1)
                    } else {
                        Step::Peek
                    };
                }
                Step::Load | Step::Peek | Step::PeekRead | Step::Done => {}
            }
            settle = Instant::now() + Duration::from_millis(30);
        }
        if started.is_some() || Instant::now() < settle {
            return;
        }
        let done = {
            let answer = answer.clone();
            move |ok| answer.set(Some((Instant::now(), ok)))
        };
        match step {
            Step::Load if sidebar_ready && loaded >= TABS => step = Step::Switch(0),
            Step::Load => {}
            Step::Switch(n) => {
                let tab = TabId(n as u64 % TABS + 1);
                started = Some(Instant::now());
                views.activate_tab(&window, tab).unwrap();
                views.after_next_frame(Some(tab), done).unwrap();
            }
            Step::Warm => {
                started = Some(Instant::now());
                views.after_next_frame(None, done).unwrap();
            }
            Step::Palette(_) => {
                started = Some(Instant::now());
                views.set_chrome_layout(&window, false, true).unwrap();
                views
                    .push_chrome_event(&Event::OpenPalette {
                        mode: "default".into(),
                    })
                    .unwrap();
                views.after_next_frame(None, done).unwrap();
            }
            Step::Peek => {
                views.set_chrome_layout(&window, true, true).unwrap();
                views.inspect_sidebar(RECORD).unwrap();
                for peeking in [false, true] {
                    views
                        .push_chrome_event(&Event::SidebarState {
                            collapsed: true,
                            peeking,
                            width: 260,
                            locked: false,
                        })
                        .unwrap();
                }
                settle = Instant::now() + Duration::from_millis(900);
                step = Step::PeekRead;
            }
            Step::PeekRead => {
                let slot = frames.clone();
                views
                    .inspect_sidebar_cb(
                        "(() => { const f = window.__frames; return [f.length, \
                         f.reduce((a, b) => a + b, 0) / f.length, Math.max(...f), \
                         document.body.dataset.peek].join(' '); })()",
                        move |raw| {
                            if let Ok(mut s) = slot.lock() {
                                *s = raw.trim_matches('"').to_owned();
                            }
                        },
                    )
                    .unwrap();
                settle = Instant::now() + Duration::from_millis(300);
                step = Step::Done;
            }
            Step::Done => *flow = ControlFlow::Exit,
        }
    });

    let mut passed = 0;
    for (name, wanted, times) in [
        ("TAB-SWITCH", SWITCHES, &mut switches),
        ("PALETTE-OPEN", PALETTES, &mut palettes),
    ] {
        times.sort_by(f64::total_cmp);
        let at = |share: f64| {
            let index = ((times.len() as f64 * share).ceil() as usize).max(1) - 1;
            times.get(index).copied().unwrap_or(f64::NAN)
        };
        let ok = times.len() == wanted && failures == 0 && at(0.95) <= LIMIT_MS;
        passed += usize::from(ok);
        println!(
            "PERF_VERIFY check={name} pass={ok} detail=samples={} median={:.1}ms p95={:.1}ms max={:.1}ms failed_scripts={failures}",
            times.len(),
            at(0.5),
            at(0.95),
            at(1.0),
        );
    }
    // The interface prepares the palette shortly after start-up, so the first opening is quick.
    let ok = first_palette <= LIMIT_MS;
    passed += usize::from(ok);
    println!("PERF_VERIFY check=FIRST-PALETTE-OPEN pass={ok} detail={first_palette:.1}ms");
    // 05 TOL-FPS: at least 58 frames a second on average and none longer than 33 ms.
    let seen = frames.lock().map(|s| s.clone()).unwrap_or_default();
    let mut parts = seen.split(' ');
    let mut number = || parts.next().and_then(|v| v.parse::<f64>().ok());
    let (count, average, longest) = (number(), number(), number());
    let ok = count.is_some_and(|c| c >= 25.0)
        && average.is_some_and(|a| 1000.0 / a >= 58.0)
        && longest.is_some_and(|l| l <= 33.5)
        && seen.ends_with("true");
    passed += usize::from(ok);
    println!(
        "PERF_VERIFY check=SIDEBAR-PEEK-FRAMES pass={ok} detail=frames={} fps={:.1} longest={:.1}ms",
        count.unwrap_or(0.0),
        average.map_or(0.0, |a| 1000.0 / a),
        longest.unwrap_or(f64::NAN),
    );
    println!("PERF_VERIFY_SUMMARY total=4 pass={passed}");
    if passed != 4 {
        std::process::exit(1);
    }
    Ok(())
}
