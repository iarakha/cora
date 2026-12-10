//! Test harnesses run while the user works: no Dock icon, no focus taken, window not shown.
//! `LETHE_SHOW_HARNESS=1` shows it for debugging.

use tao::{
    event_loop::EventLoop,
    platform::macos::{ActivationPolicy, EventLoopExtMacOS},
    window::WindowBuilder,
};

/// Call right after building the event loop; build the window from the returned builder.
pub fn background_window<T: 'static>(event_loop: &mut EventLoop<T>) -> WindowBuilder {
    let show = std::env::var_os("LETHE_SHOW_HARNESS").is_some_and(|v| v == "1");
    if !show {
        event_loop.set_activation_policy(ActivationPolicy::Prohibited);
        event_loop.set_activate_ignoring_other_apps(false);
    }
    WindowBuilder::new().with_visible(show).with_focused(show)
}
