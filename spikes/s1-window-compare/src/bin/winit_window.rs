// Same config as tao_window: 1200x800 logical, titled, visible, exits after 2s.
// Lifecycle: winit creates window in resumed() (earliest in-loop point); tao uses NewEvents(Init).
use std::time::{Duration, Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};
struct App {
    t0: Instant,
    deadline: Instant,
    w: Option<Window>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.w.is_some() {
            return;
        }
        println!("MARK before_create {:?}", self.t0.elapsed());
        let a = Window::default_attributes()
            .with_title("s1")
            .with_inner_size(LogicalSize::new(1200.0, 800.0));
        self.w = Some(el.create_window(a).expect("window"));
        println!("MARK after_handle {:?}", self.t0.elapsed());
        el.set_control_flow(ControlFlow::WaitUntil(self.deadline));
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if Instant::now() >= self.deadline {
            println!("MARK exit");
            el.exit()
        }
    }
}
fn main() {
    let t0 = Instant::now();
    println!("MARK start");
    let el = EventLoop::new().expect("loop");
    println!("MARK loop_entry {:?}", t0.elapsed());
    el.run_app(&mut App {
        t0,
        deadline: t0 + Duration::from_secs(2),
        w: None,
    })
    .expect("run");
}
