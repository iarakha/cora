// Same config as winit_window: 1200x800 logical, titled, visible, exits after 2s.
// Lifecycle: tao has no resumed(); window created on NewEvents(Init) (earliest in-loop point). Winit: resumed().
use std::time::{Duration, Instant};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
fn main() {
    let t0 = Instant::now();
    println!("MARK start");
    let el = EventLoop::new();
    let deadline = t0 + Duration::from_secs(2);
    let mut w = None;
    println!("MARK loop_entry {:?}", t0.elapsed());
    el.run(move |ev, target, cf| {
        *cf = ControlFlow::WaitUntil(deadline);
        match ev {
            Event::NewEvents(StartCause::Init) => {
                println!("MARK before_create {:?}", t0.elapsed());
                w = Some(
                    WindowBuilder::new()
                        .with_title("s1")
                        .with_inner_size(LogicalSize::new(1200.0, 800.0))
                        .build(target)
                        .expect("window"),
                );
                println!("MARK after_handle {:?}", t0.elapsed());
            }
            Event::MainEventsCleared if Instant::now() >= deadline => {
                let _ = &w;
                println!("MARK exit");
                *cf = ControlFlow::Exit
            }
            _ => {}
        }
    });
}
