//! FR-NAV-09: which view takes the click in each layout state. Runs unseen, loads nothing.
#![allow(clippy::unwrap_used)]

use lethe_core::ipc::TabId;
use lethe_platform_macos::{Ev, Views};
use std::time::Instant;
use tao::{dpi::LogicalSize, event_loop::EventLoopBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let window = hidden
        .with_title("Lethe Layout Verify")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .build(&event_loop)?;
    let mut views = Views::new(&window, Instant::now(), event_loop.create_proxy())?;
    views.open_tab(&window, TabId(1), "about:blank")?;
    views.set_address_top(&window, true)?;

    let mut total = 0;
    let mut passed = 0;
    let mut check = |name: &str, views: &Views, points: &[(f64, f64, &str)]| {
        let seen: Vec<_> = points
            .iter()
            .map(|&(x, y, _)| views.view_hit_at(&window, x, y).unwrap())
            .collect();
        let ok = seen.iter().zip(points).all(|(got, want)| *got == want.2);
        total += 1;
        passed += usize::from(ok);
        println!("LAYOUT_VERIFY check={name} pass={ok} detail={seen:?}");
    };

    views.set_chrome_layout(&window, false, false)?;
    check(
        "SIDEBAR-OPEN",
        &views,
        &[
            (100.0, 400.0, "sidebar"),
            (700.0, 30.0, "toolbar"),
            (700.0, 400.0, "page"),
        ],
    );
    views.set_page_overlay(true);
    views.set_chrome_layout(&window, false, true)?;
    check(
        "LETHE-PAGE-KEEPS-TOOLBAR",
        &views,
        &[(700.0, 30.0, "toolbar"), (700.0, 400.0, "sidebar")],
    );
    views.set_page_overlay(false);
    views.set_chrome_layout(&window, false, true)?;
    check(
        "POPOVER-COVERS-TOOLBAR",
        &views,
        &[(700.0, 30.0, "sidebar")],
    );
    views.set_chrome_layout(&window, false, false)?;
    check(
        "CLOSED-AGAIN",
        &views,
        &[(700.0, 30.0, "toolbar"), (700.0, 400.0, "page")],
    );
    views.set_chrome_layout(&window, true, false)?;
    check(
        "SIDEBAR-HIDDEN-BAR-ON-CARD",
        &views,
        &[
            (700.0, 30.0, "sidebar"),
            (700.0, 54.0, "sidebar"),
            (700.0, 58.0, "page"),
            (100.0, 400.0, "page"),
        ],
    );

    println!("LAYOUT_VERIFY_SUMMARY total={total} pass={passed}");
    if passed != total {
        std::process::exit(1);
    }
    Ok(())
}
