use cora_platform_macos::Ev;
use std::time::{Duration, Instant};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};

fn main() -> anyhow::Result<()> {
    let t0 = Instant::now();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    // Spike S1: opt-in auto resize + exit, for log-only verification.
    let exit_at = std::env::var("CORA_SPIKE_AUTOEXIT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| t0 + Duration::from_millis(ms));
    // Opt-in benchmark (docs/03 10): about:blank content, plain-stderr timestamps.
    let bench = std::env::var_os("CORA_BENCH").is_some_and(|v| v == "1");
    let mark = move |ev: &str| {
        if bench {
            eprintln!(
                "CORA_BENCH event={ev} ms={:.1}",
                t0.elapsed().as_secs_f64() * 1e3
            );
        }
    };
    // Opt-in S1 experiment (bench only): build content webview after chrome_ready_ipc.
    let defer = bench && std::env::var_os("CORA_BENCH_DEFER_CONTENT").is_some_and(|v| v == "1");
    mark(&format!("main_entry pid={}", std::process::id()));
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    mark("event_loop_created");
    let window = WindowBuilder::new()
        .with_title("Cora")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)?;
    mark("window_built");
    let mut views = cora_platform_macos::Views::new(
        &window,
        if bench {
            "about:blank"
        } else {
            "https://example.com"
        },
        t0,
        event_loop.create_proxy(),
        defer,
    )?;
    mark("window_created"); // after all webviews built
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "window+webviews created"
    );
    let mut loaded = 0;
    // pending programmatic resizes: (when, w, h)
    let mut steps: Vec<(Instant, f64, f64)> = vec![];
    event_loop.run(move |event, _, flow| {
        let next = steps.first().map(|s| s.0).into_iter().chain(exit_at).min();
        *flow = next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        match event {
            Event::UserEvent(Ev::ChromeReady) => {
                mark("chrome_ready_ipc");
                if defer && let Err(e) = views.start_content(&window) {
                    tracing::error!(%e, "deferred content failed");
                }
            }
            // FCP value is page-reported (since chrome nav start); ms= is IPC receipt, not paint time.
            Event::UserEvent(Ev::ChromePaint(fcp)) => {
                mark(&format!("chrome_fcp_ipc fcp_ms={fcp:.1}"))
            }
            Event::UserEvent(Ev::Download(event)) => {
                use cora_platform_macos::DownloadEvent::*;
                match event {
                    Started { path, .. } => tracing::info!(?path, "download started"),
                    Rejected { reason, .. } => tracing::warn!(%reason, "download rejected"),
                    Completed { path, success, .. } => {
                        tracing::info!(?path, success, "download completed")
                    }
                }
            }
            Event::UserEvent(Ev::Finished(p)) => {
                mark(&format!("page_finished pane={p:?}"));
                if !bench && let Err(e) = views.probe(p) {
                    tracing::error!(%e, "probe failed");
                }
                loaded += 1;
                if loaded == 2 && exit_at.is_some() {
                    let n = Instant::now();
                    steps = vec![
                        (n + Duration::from_millis(500), 1000.0, 700.0),
                        (n + Duration::from_millis(1500), 1400.0, 900.0),
                    ];
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();
                if exit_at.is_some_and(|t| now >= t) {
                    tracing::info!(ms = t0.elapsed().as_millis() as u64, "autoexit");
                    *flow = ControlFlow::Exit;
                } else if steps.first().is_some_and(|s| now >= s.0) {
                    let (_, w, h) = steps.remove(0);
                    tracing::info!(w, h, "set_inner_size");
                    window.set_inner_size(LogicalSize::new(w, h));
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                if let Err(e) = views.resize(&window) {
                    tracing::error!(%e, "resize failed");
                }
            }
            _ => {}
        }
    });
}
