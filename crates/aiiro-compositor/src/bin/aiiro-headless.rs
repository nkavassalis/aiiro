//! Headless dev/test compositor: full global set, no output, no renderer.
//! Prints the Wayland socket name on stdout. Used by hand and by the
//! nested integration tier on GPU-less boxes (see tests/nested_headless.rs).

use aiiro::state::{AnvilState, Backend};
use smithay::{
    input::keyboard::LedState,
    output::Output,
    reexports::calloop::EventLoop,
    reexports::wayland_server::{protocol::wl_surface::WlSurface, Display},
};

#[derive(Debug, Default)]
struct HeadlessData;

impl Backend for HeadlessData {
    fn seat_name(&self) -> String {
        String::from("aiiro-headless")
    }
    fn reset_buffers(&mut self, _output: &Output) {}
    fn early_import(&mut self, _surface: &WlSurface) {}
    fn update_led_state(&mut self, _led_state: LedState) {}
}

fn main() {
    tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    ).init();

    let mut event_loop = EventLoop::try_new().unwrap();
    let display = Display::new().unwrap();
    let mut state = AnvilState::init(display, event_loop.handle(), HeadlessData::default(), true);
    state.shm_state.update_formats(vec![
        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888,
    ]);

    println!("WAYLAND_DISPLAY={}", state.socket_name.clone().unwrap());

    let running = state.running.clone();
    while running.load(std::sync::atomic::Ordering::Relaxed) {
        event_loop.dispatch(Some(std::time::Duration::from_millis(100)), &mut state).unwrap();
        // Same as every anvil backend's render loop: responses are queued on
        // dispatch and only reach sockets on flush.
        state.display_handle.flush_clients().unwrap();
    }
}
