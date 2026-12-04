use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let t0 = std::time::Instant::now();
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Cora")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)?;
    let views = cora_platform_macos::Views::new(&window, "https://example.com")?;
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "window+webviews created"
    );
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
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
