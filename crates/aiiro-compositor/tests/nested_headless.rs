//! Nested integration tier, headless shape (PLAN.md §6).
//! Boots the real compositor, spawns the real test client, asserts the full
//! xdg map handshake completes (server-side space AND client-side report).

mod common;

use common::Harness;
use std::time::Duration;

#[test]
fn nested_client_maps_window() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut child = Some(harness.spawn_client("aiiro-testclient", 320, 240, 3));

    // Gate on the SERVER seeing the buffer commit while the client is
    // still alive (after the client dies, surface state is destroyed and
    // the read below would be vacuous).
    fn server_has_buffer(h: &Harness) -> bool {
        h.state.space.elements().next().is_some_and(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                // Canonical committed-buffer read (on_commit_buffer_handler
                // consumes SurfaceAttributes.buffer; RendererSurfaceState is
                // what survives the commit — see render_offscreen.rs note).
                smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |st| {
                    st.buffer().is_some()
                })
                .unwrap_or(false)
            })
        })
    }
    harness.pump_until(Duration::from_secs(10), |h| server_has_buffer(h));
    let server_saw_buffer = server_has_buffer(&harness);

    let output = harness
        .pump_until_child_exit(&mut child, Duration::from_secs(10))
        .unwrap();
    harness.cleanup();

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        server_saw_buffer,
        "compositor never received/applied the client's buffer commit.\n--- client stdout ---\n{stdout}\n--- client stderr ---\n{stderr}"
    );
    // The client only prints this line after acking configure + attaching a
    // buffer — the full map handshake completed.
    assert!(
        stdout.contains("mapped 'aiiro-testclient' 320x240"),
        "client never reported a painted map; stdout was: {stdout}"
    );
}
