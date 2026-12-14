//! Headless dev/test compositor: full global set, no output, no renderer.
//! Prints the Wayland socket name on stdout. Used by hand and by the
//! nested integration tier on GPU-less boxes (see tests/nested_headless.rs).

use aiiro::headless::{map_headless_output, HeadlessData};
use aiiro::state::AnvilState;
use smithay::{
    reexports::calloop::EventLoop,
    reexports::wayland_server::Display,
};

fn main() {
    tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    ).init();

    let mut event_loop = EventLoop::try_new().unwrap();
    let display = Display::new().unwrap();
    let mut state = AnvilState::init(display, event_loop.handle(), HeadlessData, true);
    state.shm_state.update_formats(vec![
        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888,
    ]);
    map_headless_output(&mut state, 1280, 1024);

    println!("WAYLAND_DISPLAY={}", state.socket_name.clone().unwrap());

    let running = state.running.clone();
    let mut screenshot_taken = false;
    while running.load(std::sync::atomic::Ordering::Relaxed) {
        event_loop.dispatch(Some(std::time::Duration::from_millis(100)), &mut state).unwrap();
        // Same as every anvil backend's render loop: responses are queued on
        // dispatch and only reach sockets on flush.
        state.display_handle.flush_clients().unwrap();

        // One screenshot once the first window has a BUFFER (not merely a
        // mapped role — that happens before the client's attach+commit
        // lands; 2026-12-14). The manual proof of real pixels without a
        // GPU (see docs/spike-0.md, AGENTS.md).
        if !screenshot_taken
            && state.space.elements().next().is_some_and(|w| {
                w.0.toplevel().is_some_and(|t| {
                    let surface = t.wl_surface().clone();
                    smithay::backend::renderer::utils::with_renderer_surface_state(
                        &surface,
                        |st| st.buffer().is_some(),
                    )
                    .unwrap_or(false)
                })
            })
        {
            let pixmap = state.render_offscreen(1280, 1024);
            let path = std::env::var("AIIRO_SCREENSHOT").unwrap_or_else(|_| "/tmp/aiiro-frame.png".into());
            let result = pixmap.encode_png().map_err(|e| e.to_string()).and_then(|png| {
                std::fs::write(&path, png).map_err(|e| e.to_string())
            });
            match result {
                Ok(()) => println!("screenshot written {path}"),
                Err(e) => eprintln!("screenshot failed: {e}"),
            }
            screenshot_taken = true;
        }
    }
}
