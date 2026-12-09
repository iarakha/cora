//! S4 kill test. `write <db>` / `verify <db>`; driven by scripts/s4_kill.sh.
use lethe_store::{SessionTab, Store};
use std::time::Instant;

fn tabs(gen_: u64) -> Vec<SessionTab> {
    (0..5)
        .map(|i| SessionTab {
            id: i,
            url: format!("https://example.com/{i}?g={gen_}"),
            title: format!("tab {i}"),
            pinned: i < 2,
            position: i,
            active: i == 3,
            interaction_state: Some(vec![i as u8; 4096]),
        })
        .collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(mode), Some(db)) = (a.get(1), a.get(2)) else {
        eprintln!("usage: s4_kill write|verify <db>");
        std::process::exit(2);
    };
    match mode.as_str() {
        "write" => {
            let Ok(mut s) = Store::open(db) else {
                std::process::exit(1)
            };
            if s.save_session(&tabs(0)).is_err() {
                std::process::exit(1);
            }
            println!("SAVED");
            let mut g = 1;
            while s.save_session(&tabs(g)).is_ok() {
                g += 1;
            }
            std::process::exit(1);
        }
        _ => {
            let t = Instant::now();
            let r = Store::open(db).and_then(|s| {
                s.integrity_check()?;
                s.load_session()
            });
            let ms = t.elapsed().as_millis();
            let ok = matches!(&r, Ok(v) if v.len() == 5
            && v.iter().enumerate().all(|(i, t)| {
                t.id == i as u64 as i64 && t.position == i as i64 && t.pinned == (i < 2)
                    && t.active == (i == 3) && t.url.starts_with(&format!("https://example.com/{i}?g="))
                    && t.interaction_state.as_ref().is_some_and(|b| b.len() == 4096)
            }));
            println!(
                "{} restore_ms={ms} integrity=ok {:?}",
                if ok { "PASS" } else { "FAIL" },
                r.as_ref().map(|v| v.len())
            );
            std::process::exit(i32::from(!ok));
        }
    }
}
