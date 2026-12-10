//! Live WKWebView check of downloads (FR-DL-01, FR-DL-02): real progress, pause with resume data,
//! resume to a byte-identical file, and a cancel that stops the transfer and removes the file.
//! Local server and a temporary folder only.

use lethe_core::ipc::TabId;
use lethe_platform_macos::{
    DownloadConfig, DownloadEvent, Ev, Views, download_progress, new_download_id,
    set_download_config,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::Event as TaoEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
};

const SIZE: usize = 3_000_000;

fn byte(i: usize) -> u8 {
    (i % 251) as u8
}

/// Serves `SIZE` bytes slowly, with ranges, and counts the ranged requests.
fn fixture(ranged: Arc<AtomicUsize>) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let ranged = ranged.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                if !request.starts_with("get /file") {
                    let body = "<!doctype html><p>page</p>";
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    return;
                }
                let start = request
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|r| r.split('-').next())
                    .and_then(|r| r.parse::<usize>().ok())
                    .unwrap_or(0)
                    .min(SIZE);
                let status = if start > 0 {
                    ranged.fetch_add(1, Ordering::SeqCst);
                    format!(
                        "206 Partial Content\r\nContent-Range: bytes {start}-{}/{SIZE}",
                        SIZE - 1
                    )
                } else {
                    "200 OK".to_owned()
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=data.bin\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nLast-Modified: Mon, 01 Jan 2024 00:00:00 GMT\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    SIZE - start
                );
                let mut at = start;
                while at < SIZE {
                    let end = (at + 60_000).min(SIZE);
                    let chunk: Vec<u8> = (at..end).map(byte).collect();
                    if stream.write_all(&chunk).is_err() {
                        return;
                    }
                    at = end;
                    thread::sleep(Duration::from_millis(40));
                }
            });
        }
    });
    Ok(port)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let dir = std::env::temp_dir()
        .canonicalize()?
        .join(format!("lethe-download-verify-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    set_download_config(DownloadConfig {
        directory: Some(dir.clone()),
        ask_each_time: false,
    });
    let ranged = Arc::new(AtomicUsize::new(0));
    let origin = format!("http://127.0.0.1:{}", fixture(ranged.clone())?);

    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let _menu = lethe_platform_macos::install_menu(event_loop.create_proxy())?;
    let window = hidden
        .with_title("Lethe Download Verify")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, t0, event_loop.create_proxy())?;
    let tab = TabId(1);
    views.open_tab(&window, tab, &format!("{origin}/"))?;

    let url = format!("{origin}/file");
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();
    let mut events: Vec<DownloadEvent> = Vec::new();
    let mut id = 0;
    let mut path = PathBuf::new();
    let mut step = 0;
    let mut since = Instant::now();

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        if let TaoEvent::UserEvent(Ev::Download(event)) = event {
            events.push(event);
        }
        let mut next = false;
        let waited = since.elapsed() > Duration::from_millis(900);
        match step {
            0 if waited => {
                let _ = views.navigate_tab(tab, &url);
                next = true;
            }
            1 => {
                if let Some(DownloadEvent::Started {
                    id: got,
                    path: p,
                    private,
                    ..
                }) = events.pop()
                {
                    id = got;
                    path = p;
                    results.push((
                        "FR-DL-01-STARTED",
                        !private && path.starts_with(&dir),
                        path.display().to_string(),
                    ));
                    next = true;
                }
            }
            2 if waited => {
                let now = download_progress();
                let seen = now.iter().find(|p| p.0 == id).copied();
                let ok = seen.is_some_and(|(_, got, total)| {
                    got > 0 && got < SIZE as u64 && total == Some(SIZE as u64)
                });
                results.push(("FR-DL-02-REAL-PROGRESS", ok, format!("{seen:?}")));
                results.push((
                    "FR-DL-02-PAUSE-ACCEPTED",
                    views.pause_download(id),
                    String::new(),
                ));
                next = true;
            }
            3 if waited => {
                if let Some(DownloadEvent::Paused { resume, .. }) = events.pop() {
                    results.push((
                        "FR-DL-02-RESUME-DATA",
                        resume.is_some(),
                        format!("{:?}", resume.as_ref().map(Vec::len)),
                    ));
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    results.push((
                        "FR-DL-02-PARTIAL-KEPT",
                        size > 0 && size < SIZE as u64,
                        size.to_string(),
                    ));
                    results.push((
                        "FR-DL-02-PAUSED-NOT-RUNNING",
                        download_progress().is_empty(),
                        String::new(),
                    ));
                    id = new_download_id();
                    views.resume_download(id, &url, Some(path.clone()), resume.as_deref());
                    next = true;
                }
            }
            4 => {
                if let Some(at) = events
                    .iter()
                    .position(|e| matches!(e, DownloadEvent::Finished { .. }))
                {
                    if let DownloadEvent::Finished { id: got, error, .. } = events.remove(at) {
                        let bytes = std::fs::read(&path).unwrap_or_default();
                        let same = bytes.len() == SIZE
                            && bytes.iter().enumerate().all(|(i, b)| *b == byte(i));
                        results.push((
                            "FR-DL-02-RESUMED-COMPLETE",
                            got == id && error.is_none() && same,
                            format!("{} bytes, {error:?}", bytes.len()),
                        ));
                        let n = ranged.load(Ordering::SeqCst);
                        results.push(("FR-DL-02-CONTINUED-NOT-RESTARTED", n >= 1, n.to_string()));
                    }
                    events.clear();
                    let _ = views.navigate_tab(tab, &url);
                    next = true;
                }
            }
            5 if waited => {
                if let Some(DownloadEvent::Started {
                    id: got, path: p, ..
                }) = events.first().cloned()
                {
                    results.push(("FR-DL-04-NO-OVERWRITE", p != path, p.display().to_string()));
                    id = got;
                    path = p;
                    events.clear();
                    views.cancel_download(Some(id), Some(path.clone()));
                    next = true;
                }
            }
            6 if since.elapsed() > Duration::from_millis(2500) => {
                results.push((
                    "FR-DL-01-CANCEL-REMOVES-FILE",
                    !path.exists(),
                    String::new(),
                ));
                results.push((
                    "FR-DL-01-CANCEL-STOPS",
                    download_progress().is_empty() && events.is_empty(),
                    format!("{events:?}"),
                ));
                next = true;
            }
            7 => {
                for (name, ok, detail) in &results {
                    println!("DOWNLOAD_VERIFY check={name} pass={ok} detail={detail}");
                }
                let passed = results.iter().filter(|r| r.1).count();
                println!(
                    "DOWNLOAD_VERIFY_SUMMARY total={} pass={passed}",
                    results.len()
                );
                let _ = std::fs::remove_dir_all(&dir);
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
        if t0.elapsed() > Duration::from_secs(40) {
            for (name, ok, detail) in &results {
                println!("DOWNLOAD_VERIFY check={name} pass={ok} detail={detail}");
            }
            eprintln!("DOWNLOAD_VERIFY TIMEOUT at step={step} events={events:?}");
            let _ = std::fs::remove_dir_all(&dir);
            std::process::exit(1);
        }
    });
}
