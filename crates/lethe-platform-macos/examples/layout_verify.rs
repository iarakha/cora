//! FR-NAV-09 and FR-ADV-01: which view takes the click in each layout state, and the split view's
//! divider and pane focus. Runs unseen, loads nothing.
#![allow(clippy::unwrap_used)]

use lethe_core::ipc::TabId;
use lethe_platform_macos::{Ev, Mouse, Views, post_mouse};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::{
        macos::{WindowBuilderExtMacOS, WindowExtMacOS},
        run_return::EventLoopExtRunReturn,
    },
};

/// The window's corner radius (a private getter, for this check only) and where the close button
/// sits: left edge, and centre measured down from the top of the window.
#[allow(unsafe_code)]
fn window_shape(window: &tao::window::Window) -> (f64, f64, f64) {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSRect;
    // SAFETY: a live `NSWindow *` on the main thread; plain getters.
    unsafe {
        let win = &*(window.ns_window() as *const AnyObject);
        let radius: f64 = msg_send![win, _cornerRadius];
        let frame: NSRect = msg_send![win, frame];
        let close: Retained<AnyObject> = msg_send![win, standardWindowButton: 0_isize];
        let bounds: NSRect = msg_send![&*close, bounds];
        let at: NSRect =
            msg_send![&*close, convertRect: bounds, toView: std::ptr::null::<AnyObject>()];
        (
            radius,
            at.origin.x,
            frame.size.height - at.origin.y - at.size.height / 2.0,
        )
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let hidden = lethe_platform_macos::background_window(&mut event_loop);
    let window = hidden
        .with_title("Lethe Layout Verify")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        // The same frame as the app's window (`build_browser_window`).
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(
            16.0,
            28.0 + lethe_platform_macos::traffic_light_offset(),
        ))
        .build(&event_loop)?;
    let mut views = Views::new(&window, Instant::now(), event_loop.create_proxy())?;
    views.open_tab(&window, TabId(1), "about:blank")?;
    views.set_address_top(&window, true)?;

    let mut total = 0;
    let mut passed = 0;
    let (mut extra_total, mut extra_passed) = (0, 0);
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
    // Clicks in the title bar's height still reach the chrome (U-21 makes it 66 pt tall).
    check(
        "TITLE-BAR-AREA-TAKES-CLICKS",
        &views,
        &[
            (700.0, 14.0, "toolbar"),
            (700.0, 50.0, "toolbar"),
            (700.0, 60.0, "page"),
            (240.0, 26.0, "sidebar"),
            (100.0, 60.0, "sidebar"),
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
    // The link address (U-08): bottom right of the page, never in the way of a click, and gone
    // while something covers the page. At 1200x800 the page ends 8 pt from the right and bottom.
    views.show_hover_url(&window, TabId(1), Some("https://example.com/target"));
    let shown = views.hover_url_frame();
    let corner = shown.is_some_and(|[x, y, w, h]| {
        (x + w - 1184.0).abs() < 1.0 && (y - 16.0).abs() < 1.0 && h > 0.0 && w > 100.0
    });
    check(
        "LINK-ADDRESS-PASSES-CLICKS",
        &views,
        &[(1170.0, 773.0, "page")],
    );
    views.set_chrome_layout(&window, false, true)?;
    let covered = views.hover_url_frame().is_none();
    views.set_chrome_layout(&window, false, false)?;
    let check_hover_address = corner && covered;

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

    // The update banner takes a strip under the toolbar only while the sidebar is hidden.
    views.set_update_strip(&window, true)?;
    check(
        "HIDDEN-SIDEBAR-UPDATE-STRIP",
        &views,
        &[(700.0, 70.0, "sidebar"), (700.0, 98.0, "page")],
    );
    views.set_update_strip(&window, false)?;
    check("UPDATE-STRIP-GONE", &views, &[(700.0, 70.0, "page")]);

    // Two 320 pt panes need 648 pt of page area.
    views.set_chrome_layout(&window, false, false)?;
    let wide_fits = views.split_fits(&window);
    window.set_inner_size(LogicalSize::new(900.0, 800.0));
    let narrow_fits = views.split_fits(&window);
    window.set_inner_size(LogicalSize::new(1200.0, 800.0));
    let check_split_room = wide_fits && !narrow_fits;

    // Split view (FR-ADV-01): at 1200 pt the panes are 268..726 and 734..1192, 56..792 down.
    views.set_chrome_layout(&window, false, false)?;
    views.open_tab(&window, TabId(2), "about:blank")?;
    views.activate_tab(&window, TabId(1))?;
    views.set_split_state(&window, true, Some(TabId(2)), 50)?;
    check(
        "SPLIT-DIVIDER-IN-THE-GAP",
        &views,
        &[
            (500.0, 400.0, "page"),
            (730.0, 400.0, "divider"),
            (900.0, 400.0, "page"),
        ],
    );
    views.set_chrome_layout(&window, false, true)?;
    check(
        "SPLIT-DIVIDER-UNDER-OVERLAY",
        &views,
        &[(730.0, 400.0, "sidebar")],
    );
    views.set_chrome_layout(&window, false, false)?;

    let height = window
        .inner_size()
        .to_logical::<f64>(window.scale_factor())
        .height;
    let mut report = |name: &str, ok: bool, detail: String| {
        extra_total += 1;
        extra_passed += usize::from(ok);
        println!("LAYOUT_VERIFY check={name} pass={ok} detail={detail}");
    };
    report(
        "LINK-ADDRESS-AT-THE-CORNER",
        check_hover_address,
        "bottom right of the page, hidden under an overlay".into(),
    );
    report(
        "SPLIT-NEEDS-ROOM",
        check_split_room,
        "fits at 1200 pt wide, not at 900".into(),
    );
    let panes: Vec<_> = [500.0, 730.0, 900.0, 100.0]
        .iter()
        .map(|&x| views.pane_at(&window, x, height - 400.0))
        .collect();
    report(
        "SPLIT-PANE-AT-POINT",
        panes == [Some(TabId(1)), None, Some(TabId(2)), None],
        format!("{panes:?}"),
    );
    let ratios = [
        views.divider_ratio(&window, 600.0),
        views.divider_ratio(&window, 0.0),
        views.divider_ratio(&window, 1200.0),
    ];
    report(
        "SPLIT-DRAG-KEEPS-MINIMUM-WIDTH",
        ratios == [Some(36), Some(35), Some(65)],
        format!("{ratios:?}"),
    );

    // A click through the application's event queue, and a drag and double click on the divider.
    let mut seen: Vec<String> = Vec::new();
    let mut posted = false;
    let started = Instant::now();
    let deadline = started + Duration::from_secs(8);
    // The snapshot waits for the blank pages to commit.
    lethe_platform_macos::draw_unseen(&window);
    let pixel: Rc<Cell<Option<[f64; 4]>>> = Rc::default();
    let mut asked = false;
    let card: Arc<Mutex<Option<String>>> = Arc::default();
    // A notice (U-09): its own view, bottom right above the page, gone once nothing is left. The
    // point is 24 pt in from the right and 56 pt up, inside the notice and over the page.
    views.show_toast(
        &window,
        &lethe_core::ipc::Event::Toast {
            level: lethe_core::ipc::ToastLevel::Error,
            message: "Could not save the file".into(),
            detail: Some("The disk is full.".into()),
        },
    )?;
    let corner = (1176.0, height - 56.0);
    let mut heights = Vec::new();
    let mut over_notice = "";
    event_loop.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(20));
        if !posted {
            posted = true;
            post_mouse(&window, Mouse::Down, 900.0, 400.0, 1);
            post_mouse(&window, Mouse::Up, 900.0, 400.0, 1);
            views.mouse_on_divider(&window, Mouse::Down, 730.0, 400.0, 1);
            views.mouse_on_divider(&window, Mouse::Dragged, 600.0, 400.0, 1);
            views.mouse_on_divider(&window, Mouse::Up, 600.0, 400.0, 1);
            views.mouse_on_divider(&window, Mouse::Down, 730.0, 400.0, 2);
            views.mouse_on_divider(&window, Mouse::Up, 730.0, 400.0, 2);
        }
        if !asked && started.elapsed() > Duration::from_millis(1500) {
            asked = true;
            let slot = card.clone();
            let _ = views.inspect_sidebar_cb(
                "getComputedStyle(document.documentElement).getPropertyValue('--card-radius').trim()",
                move |seen| *slot.lock().unwrap() = Some(seen),
            );
            let slot = pixel.clone();
            views
                .page_pixel(TabId(1), move |seen| slot.set(seen))
                .unwrap();
        }
        match event {
            Event::UserEvent(Ev::PointerDown { x, y, .. }) => {
                seen.push(format!("pane={:?}", views.pane_at(&window, x, y)));
            }
            Event::UserEvent(Ev::SplitDivider { x, .. }) => seen.push(format!("divider={x:?}")),
            Event::UserEvent(Ev::ChromeRequest {
                result: Ok(request),
                ..
            }) => {
                if let lethe_core::ipc::Command::ToastLayout { height } = request.cmd {
                    heights.push(height);
                    views.toast_layout(&window, height).unwrap();
                    if height > 0 {
                        over_notice = views.view_hit_at(&window, corner.0, corner.1).unwrap();
                    }
                }
            }
            _ => {}
        }
        if seen.len() >= 3 && pixel.get().is_some() && !over_notice.is_empty()
            || Instant::now() > deadline
        {
            *flow = ControlFlow::Exit;
        }
    });
    report(
        "SPLIT-CLICK-AND-DRAG-EVENTS",
        // The divider answers at once; the queued click arrives with the event loop.
        seen == ["divider=Some(600.0)", "divider=None", "pane=Some(TabId(2))"],
        format!("{seen:?}"),
    );
    views.toast_layout(&window, 0)?;
    let after = views.view_hit_at(&window, corner.0, corner.1)?;
    report(
        "NOTICE-AT-THE-CORNER",
        over_notice == "toast" && after == "page",
        format!("heights={heights:?} over={over_notice} after={after}"),
    );
    // A page that sets no background of its own must still be on white, not on the dark window:
    // otherwise its text is unreadable and the scrollbar track is a dark strip.
    report(
        "PAGE-HAS-ITS-OWN-BACKGROUND",
        pixel
            .get()
            .is_some_and(|[r, g, b, a]| a > 0.99 && r.min(g).min(b) > 0.99),
        format!("{:?}", pixel.get()),
    );
    // The macOS 26 window shape (U-21) must not move the window buttons off PRD 13.4.
    window.set_traffic_light_inset(LogicalPosition::new(
        16.0,
        28.0 + lethe_platform_macos::traffic_light_offset(),
    ));
    window.set_title("Lethe Layout Verify");
    let (radius, close_x, close_y) = window_shape(&window);
    let tahoe = objc2_foundation::NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion
        >= 26;
    report(
        "WINDOW-CORNERS-AND-BUTTONS",
        (!tahoe || radius >= 24.0) && (close_x - 16.0).abs() < 1.0 && (close_y - 26.0).abs() < 1.0,
        format!("radius={radius} close_x={close_x} close_y={close_y}"),
    );
    let want = if tahoe { "18px" } else { "12px" };
    let got = card.lock().unwrap().clone();
    report(
        "CARD-RADIUS-IN-THE-CHROME",
        got.as_deref().is_some_and(|g| g.contains(want)),
        format!("{got:?}"),
    );
    let total = total + extra_total;
    let passed = passed + extra_passed;

    println!("LAYOUT_VERIFY_SUMMARY total={total} pass={passed}");
    if passed != total {
        std::process::exit(1);
    }
    Ok(())
}
