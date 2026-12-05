//! S5 attach probe: top-level navigation to a plain `Content-Disposition: attachment` response.
//! Public wry APIs only (no swizzles). Run: `cargo run -p cora-spikes --example s5_attach`
//! Final line `S5 ATTACH RESULT: PASS|FAIL ...`; exit 0 PASS, 1 FAIL.

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("S5 ATTACH RESULT: FAIL not macOS");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use std::{fs, thread};

    use tao::event::{Event, StartCause};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    const NAME: &str = "attach-probe.txt";
    const LEN: usize = 100_000;
    const DEADLINE: Duration = Duration::from_secs(30);
    // Observation window after first completion to catch duplicate callbacks/requests/files.
    const GRACE: Duration = Duration::from_secs(2);

    fn body() -> Vec<u8> {
        (0..LEN).map(|i| b'a' + (i % 26) as u8).collect()
    }

    fn serve(mut s: TcpStream, hits: &AtomicUsize) -> std::io::Result<()> {
        let mut buf = [0u8; 4096];
        let n = s.read(&mut buf)?;
        if !buf[..n].starts_with(format!("GET /{NAME} ").as_bytes()) {
            return s.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
        hits.fetch_add(1, Ordering::SeqCst);
        // text/plain is displayable: only the attachment header can force a download.
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=\"{NAME}\"\r\nContent-Length: {LEN}\r\nConnection: close\r\n\r\n"
        );
        s.write_all(head.as_bytes())?;
        s.write_all(&body())
    }

    #[derive(Default)]
    struct St {
        started: Vec<(String, PathBuf)>,
        completed: Vec<(String, Option<PathBuf>, bool)>,
    }

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn run() -> i32 {
        match run_inner() {
            Ok(c) => c,
            Err(e) => {
                println!("S5 ATTACH RESULT: FAIL setup error: {e:#}");
                1
            }
        }
    }

    fn run_inner() -> anyhow::Result<i32> {
        // Private (0700) unique dir; create_dir fails on any pre-existing path, so we only
        // ever delete a directory this run created.
        use std::os::unix::fs::DirBuilderExt;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("s5-attach-{}-{nanos}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let guard = Cleanup(dir.clone());
        let dest = dir.join(NAME);

        let l = TcpListener::bind("127.0.0.1:0")?;
        let port = l.local_addr()?.port();
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        thread::spawn(move || {
            for s in l.incoming().flatten() {
                let _ = serve(s, &h);
            }
        });
        let url = format!("http://127.0.0.1:{port}/{NAME}");

        let st = Rc::new(RefCell::new(St::default()));
        let (st_s, st_c, dest_s) = (st.clone(), st.clone(), dest.clone());
        let event_loop = EventLoop::new();
        let window = WindowBuilder::new()
            .with_title("S5 attach")
            .build(&event_loop)?;
        let wv = WebViewBuilder::new()
            .with_url(&url)
            .with_download_started_handler(move |u, d| {
                st_s.borrow_mut().started.push((u, d.clone()));
                *d = dest_s.clone();
                true
            })
            .with_download_completed_handler(move |u, p, ok| {
                st_c.borrow_mut().completed.push((u, p, ok))
            })
            .build(&window)?;

        let t0 = Instant::now();
        let mut done_at: Option<Instant> = None;
        event_loop.run(move |event, _, flow| {
            let _keep = (&window, &wv, &guard);
            *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100));
            if !matches!(
                event,
                Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. })
            ) {
                return;
            }
            let s = st.borrow();
            if !s.completed.is_empty() {
                done_at.get_or_insert_with(Instant::now);
            }
            let settled = done_at.is_some_and(|t| t.elapsed() >= GRACE);
            if !settled && t0.elapsed() < DEADLINE {
                return;
            }
            let mut errs: Vec<String> = Vec::new();
            if s.started.len() != 1 {
                errs.push(format!("started callbacks={} want 1", s.started.len()));
            } else if s.started[0].0 != url {
                errs.push(format!("started url={} want {url}", s.started[0].0));
            }
            if s.completed.len() != 1 {
                errs.push(format!("completed callbacks={} want 1", s.completed.len()));
            } else {
                if s.completed[0].0 != url {
                    errs.push(format!("completed url={} want {url}", s.completed[0].0));
                }
                // None is documented macOS behavior; Some must be our destination.
                if let Some(p) = &s.completed[0].1 {
                    if fs::canonicalize(p).ok() != fs::canonicalize(&dest).ok() {
                        errs.push(format!(
                            "completed path={} want {}",
                            p.display(),
                            dest.display()
                        ));
                    }
                }
                if !s.completed[0].2 {
                    errs.push("completed ok=false".into());
                }
            }
            if hits.load(Ordering::SeqCst) != 1 {
                errs.push(format!(
                    "server hits={} want 1",
                    hits.load(Ordering::SeqCst)
                ));
            }
            match fs::read(&dest) {
                Ok(b) if b == body() => {}
                Ok(b) => errs.push(format!("bytes mismatch len={} want {LEN}", b.len())),
                Err(e) => errs.push(format!("read {}: {e}", dest.display())),
            }
            let n = fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
            if n != 1 {
                errs.push(format!("dest dir entries={n} want 1"));
            }
            println!(
                "[S5 attach] started={:?} completed={:?} elapsed={:?}",
                s.started,
                s.completed,
                t0.elapsed()
            );
            let _ = fs::remove_dir_all(&dir);
            if errs.is_empty() {
                println!("S5 ATTACH RESULT: PASS");
                std::process::exit(0);
            }
            println!("S5 ATTACH RESULT: FAIL {}", errs.join("; "));
            std::process::exit(1);
        })
    }
}
