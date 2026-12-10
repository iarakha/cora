//! Live WKWebView check of tab audio (FR-TAB-04, FR-TAB-05): a background tab reports its sound, muting the
//! page covers media made afterwards, and silent media does not count. Sound made by Web Audio alone
//! or inside another site's frame counts too, which keeps such a tab from being put to sleep. The
//! sound is one step above silence, so nothing is heard. Local server only.

use lethe_core::ipc::TabId;
use lethe_platform_macos::{Ev, Views, mute_script};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event_loop::{ControlFlow, EventLoopBuilder},
};

/// Eight seconds of near silence, 8 kHz 16-bit mono.
fn wav() -> Vec<u8> {
    let samples = 64_000u32;
    let data = samples * 2;
    let mut out = Vec::from(*b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(*b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(8_000u32.to_le_bytes());
    out.extend(16_000u32.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(*b"data");
    out.extend(data.to_le_bytes());
    for i in 0..samples {
        out.extend(i16::from(i % 2 == 0).to_le_bytes());
    }
    out
}

fn fixture() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    // The same server under another name is another site, for the frame check.
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                let (kind, body) = if request.starts_with("GET /a.wav") {
                    ("audio/wav", wav())
                } else if request.starts_with("GET /outer") {
                    let frame = format!(
                        "<!doctype html><iframe allow=autoplay src=http://localhost:{port}/inner></iframe>"
                    );
                    ("text/html", frame.into_bytes())
                } else if request.starts_with("GET /inner") {
                    (
                        "text/html",
                        b"<!doctype html><audio src=/a.wav autoplay loop></audio>".to_vec(),
                    )
                } else {
                    (
                        "text/html",
                        b"<!doctype html><title>Sound</title><audio id=a src=/a.wav loop></audio>"
                            .to_vec(),
                    )
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            });
        }
    });
    Ok(port)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let page = format!("http://127.0.0.1:{}/", fixture()?);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Audio Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let (sound, other) = (TabId(1), TabId(2));
    let (web_audio, framed) = (TabId(3), TabId(4));
    views.open_tab(&window, sound, &page)?;

    let reply: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut step = 0;
    let mut since = Instant::now();

    event_loop.run(move |_, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        let run = |views: &Views, script: &str| {
            let slot = reply.clone();
            if let Ok(mut s) = slot.lock() {
                *s = None;
            }
            let _ = views.inspect_tab(sound, script, move |raw| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(raw);
                }
            });
        };
        let said = || reply.lock().ok().and_then(|s| s.clone()).unwrap_or_default();
        let waited = since.elapsed() > Duration::from_millis(1500);
        let mut next = false;
        match step {
            0 if waited => {
                let silent = views.tab_playing_audio(sound);
                results.push(("FR-TAB-04-SILENT-PAGE", silent == Some(false), format!("{silent:?}")));
                run(&views, "document.getElementById('a').play(); 0");
                let _ = views.open_tab(&window, other, &page);
                next = true;
            }
            1 if since.elapsed() > Duration::from_secs(3) => {
                let background = views.tab_playing_audio(sound);
                let quiet = views.tab_playing_audio(other);
                let ok = background == Some(true) && quiet == Some(false);
                results.push(("FR-TAB-04-BACKGROUND-TAB-HEARD", ok, format!("{background:?} {quiet:?}")));
                let _ = views.set_tab_muted(sound, true);
                run(
                    &views,
                    "window.b = new Audio('/a.wav'); window.b.play(); document.getElementById('a').muted",
                );
                next = true;
            }
            2 if waited => {
                // The page is muted as a whole: its elements are not touched.
                let ok = said() == "false" && views.tab_playing_audio(sound) == Some(true);
                results.push(("FR-TAB-05-PAGE-LEVEL-MUTE", ok, said()));
                let _ = views.set_tab_muted(sound, false);
                run(
                    &views,
                    &format!(
                        "{}; window.c = document.createElement('audio'); window.c.src = '/a.wav'; \
                         document.body.append(window.c); window.c.play(); 0",
                        mute_script(true)
                    ),
                );
                next = true;
            }
            3 if waited => {
                run(&views, "[document.getElementById('a').muted, window.c.muted].join()");
                next = true;
            }
            4 if waited => {
                results.push(("FR-TAB-05-SCRIPT-FALLBACK-NEW-MEDIA", said() == "\"true,true\"", said()));
                run(
                    &views,
                    "window.__letheMuted = false; for (const e of [window.b, window.c, document.getElementById('a')]) e.pause(); 0",
                );
                next = true;
            }
            5 if since.elapsed() > Duration::from_secs(3) => {
                let after = views.tab_playing_audio(sound);
                results.push(("FR-TAB-04-PAUSED-CLEARS", after == Some(false), format!("{after:?}")));
                next = true;
            }
            6 => {
                let _ = views.open_tab(&window, web_audio, &page);
                let _ = views.open_tab(&window, framed, &format!("{page}outer"));
                next = true;
            }
            7 if waited => {
                let _ = views.inspect_tab(
                    web_audio,
                    "const c = new AudioContext(); const o = c.createOscillator(); \
                     const g = c.createGain(); g.gain.value = 0.00005; \
                     o.connect(g).connect(c.destination); o.start(); c.resume(); 0",
                    |_| {},
                );
                next = true;
            }
            8 if since.elapsed() > Duration::from_secs(3) => {
                let alone = views.tab_playing_audio(web_audio);
                results.push(("FR-TAB-13-WEB-AUDIO-HEARD", alone == Some(true), format!("{alone:?}")));
                let inner = views.tab_playing_audio(framed);
                results.push(("FR-TAB-13-OTHER-SITE-FRAME-HEARD", inner == Some(true), format!("{inner:?}")));
                next = true;
            }
            9 => {
                for (name, ok, detail) in &results {
                    println!("AUDIO_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!("AUDIO_VERIFY_SUMMARY total={} pass={passed}", results.len());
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
        if t0.elapsed() > Duration::from_secs(45) {
            eprintln!("AUDIO_VERIFY TIMEOUT at step={step}");
            std::process::exit(1);
        }
    });
}
