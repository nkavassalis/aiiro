//! First real pixels (Phase 1): the offscreen tiny-skia renderer must put
//! the client's actual buffer contents at the window's location on the
//! IRIX-gray desktop. This is the harness every Phase-2 fidelity test uses.

mod common;

use common::Harness;
use std::time::Duration;

/// Test client's solid fill (aiiro-testclient IRIX_GRAY = 0xFFB3B3B3).
const CLIENT_GRAY: u8 = 0xB3;
/// Desktop fill from render_offscreen::DESKTOP_GRAY.
const DESKTOP_GRAY: u8 = 0x98;

#[test]
fn offscreen_render_shows_client_pixels() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut child = Some(harness.spawn_client("pixel-probe", 320, 240, 3));

    // Gate on the SERVER having the buffer while the client is alive —
    // RendererSurfaceState survives the commit handler (SurfaceAttributes
    // does not; see render_offscreen.rs note).
    harness.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().next().is_some_and(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |st| {
                    st.buffer().is_some()
                })
                .unwrap_or(false)
            })
        })
    });
    // Render while the client is STILL ALIVE (after client death the
    // surface's RendererSurfaceState is gone — 2026-12-14 scar).
    let window = harness
        .state
        .space
        .elements()
        .next()
        .expect("window mapped")
        .clone();
    let loc = harness
        .state
        .space
        .element_location(&window)
        .expect("located window");
    let pixmap = harness.state.render_offscreen(1280, 1024);

    let output = harness
        .pump_until_child_exit(&mut child, Duration::from_secs(10))
        .unwrap();
    harness.cleanup();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        stdout.contains("mapped 'pixel-probe' 320x240"),
        "client never mapped; stdout: {stdout}"
    );

    let px = |x: u32, y: u32| {
        pixmap
            .pixel(x, y)
            .unwrap_or_else(|| panic!("pixel ({x},{y}) out of bounds"))
    };

    // Center of the window: the client's gray, exactly as it wrote it.
    let center = px((loc.x + 160) as u32, (loc.y + 120) as u32);
    assert_eq!(
        (center.red(), center.green(), center.blue()),
        (CLIENT_GRAY, CLIENT_GRAY, CLIENT_GRAY),
        "window center does not show the client's buffer (window at {loc:?})"
    );

    // Top-left corner of the window content.
    let corner = px(loc.x as u32, loc.y as u32);
    assert_eq!(
        (corner.red(), corner.green(), corner.blue()),
        (CLIENT_GRAY, CLIENT_GRAY, CLIENT_GRAY),
        "window top-left is not client content"
    );

    // Just outside the bottom-right corner: desktop gray. (Windows are
    // placed within [0,532] and are 320x240, so this is inside 1280x1024
    // and outside the window box.)
    let outside = px((loc.x + 321) as u32, (loc.y + 241) as u32);
    assert_eq!(
        (outside.red(), outside.green(), outside.blue()),
        (DESKTOP_GRAY, DESKTOP_GRAY, DESKTOP_GRAY),
        "pixel outside the window is not the IRIX desktop gray"
    );

    // Far corner of the canvas: desktop gray too (no stray fills).
    let far = px(1279, 1023);
    assert_eq!(
        (far.red(), far.green(), far.blue()),
        (DESKTOP_GRAY, DESKTOP_GRAY, DESKTOP_GRAY),
        "canvas corner is not desktop gray"
    );
}
