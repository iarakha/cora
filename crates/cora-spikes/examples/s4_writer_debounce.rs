//! S4 headless: single SQLite writer thread + trailing 500 ms debounce.
//! Proves: burst -> one write of latest snapshot; each new snapshot restarts the deadline;
//! shutdown flushes pending snapshot and joins. Not a power-loss claim (no crash/fsync test).
//! Run: `cargo run -p cora-spikes --example s4_writer_debounce`. Exit 0 PASS, 1 FAIL.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cora_store::{Error, SessionTab, Store};

const DEBOUNCE: Duration = Duration::from_millis(500);
const SLACK: Duration = Duration::from_millis(250);
const WAIT_MAX: Duration = Duration::from_secs(5);

fn tab(n: i64) -> SessionTab {
    SessionTab {
        id: n,
        url: format!("https://e.test/{n}"),
        title: format!("t{n}"),
        pinned: false,
        position: 0,
        active: true,
        interaction_state: None,
    }
}

/// Writer owns the only Store; returns Err from the thread on any save failure.
fn spawn_writer(
    mut store: Store,
    writes: Arc<AtomicUsize>,
) -> (mpsc::Sender<Vec<SessionTab>>, JoinHandle<Result<(), Error>>) {
    let (tx, rx) = mpsc::channel::<Vec<SessionTab>>();
    let h = thread::spawn(move || {
        let mut pending: Option<Vec<SessionTab>> = None;
        let mut deadline = Instant::now();
        loop {
            let msg = match &pending {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(_) => rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            };
            match msg {
                Ok(s) => {
                    pending = Some(s);
                    deadline = Instant::now() + DEBOUNCE;
                }
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                    let closed = !matches!(msg, Err(RecvTimeoutError::Timeout));
                    if let Some(s) = pending.take() {
                        store.save_session(&s)?;
                        writes.fetch_add(1, SeqCst);
                    }
                    if closed {
                        return Ok(());
                    }
                }
            }
        }
    });
    (tx, h)
}

fn check(c: bool, m: &str) -> Result<(), String> {
    if c { Ok(()) } else { Err(m.into()) }
}

fn wait_writes(w: &AtomicUsize, n: usize) -> Result<Instant, String> {
    let end = Instant::now() + WAIT_MAX;
    while w.load(SeqCst) < n {
        check(Instant::now() < end, "timeout waiting for write")?;
        thread::sleep(Duration::from_millis(5));
    }
    Ok(Instant::now())
}

fn run() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("cora-s4-debounce-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("s.db");
    let reader = Store::open(&path).map_err(|e| e.to_string())?; // read-only use; writer is the sole writer
    let writes = Arc::new(AtomicUsize::new(0));
    let (tx, h) = spawn_writer(
        Store::open(&path).map_err(|e| e.to_string())?,
        writes.clone(),
    );

    // Burst of 5 snapshots, 100 ms apart: each restarts the deadline.
    let mut last = Instant::now();
    for n in 1..=5 {
        tx.send(vec![tab(n)]).map_err(|e| e.to_string())?;
        last = Instant::now();
        if n < 5 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    thread::sleep(Duration::from_millis(400)); // 400 ms after last: > 500 ms after first, < 500 after last
    check(
        writes.load(SeqCst) == 0,
        "wrote before trailing deadline (no restart)",
    )?;
    let t = wait_writes(&writes, 1)?;
    let el = t.duration_since(last);
    check(
        el >= DEBOUNCE && el < DEBOUNCE + SLACK,
        &format!("write {el:?} after last, want 500ms..+250ms"),
    )?;
    thread::sleep(DEBOUNCE + SLACK); // no extra write
    check(writes.load(SeqCst) == 1, "burst produced != 1 write")?;
    check(
        reader.load_session().map_err(|e| e.to_string())? == vec![tab(5)],
        "stored != latest snapshot",
    )?;

    // Shutdown with pending: flushed once, thread joins promptly.
    tx.send(vec![tab(6)]).map_err(|e| e.to_string())?;
    drop(tx);
    let s = Instant::now();
    h.join()
        .map_err(|_| "writer panicked")?
        .map_err(|e| e.to_string())?;
    check(
        s.elapsed() < DEBOUNCE,
        "shutdown waited for debounce instead of flushing",
    )?;
    check(writes.load(SeqCst) == 2, "shutdown flush count != 1")?;
    check(
        reader.load_session().map_err(|e| e.to_string())? == vec![tab(6)],
        "shutdown snapshot lost",
    )?;
    reader.integrity_check().map_err(|e| e.to_string())?;
    println!(
        "S4 writer debounce: burst_commits=1 observed_delay_ms={:.1} shutdown_commits=1",
        el.as_secs_f64() * 1000.0
    );
    drop(reader);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn main() {
    match run() {
        Ok(()) => println!("S4 writer debounce: PASS"),
        Err(e) => {
            eprintln!("S4 writer debounce: FAIL: {e}");
            std::process::exit(1);
        }
    }
}
