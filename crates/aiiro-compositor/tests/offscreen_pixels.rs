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

/// The theme's total top chrome must equal the compositor's SSD header
/// height, or painted pixels and hit areas silently disagree.
#[test]
fn ssd_chrome_height_matches_compositor() {
    assert_eq!(
        aiiro_theme::TOP_CHROME as i32,
        aiiro::shell::HEADER_BAR_HEIGHT,
        "theme TOP_CHROME vs compositor HEADER_BAR_HEIGHT drifted"
    );
}

/// Phase 2: a client that asks for server-side decoration gets the full
/// 4DWM frame — bevels, solid active title bar with the client's title,
/// buttons — painted by aiiro-theme around the content hole.
#[test]
fn ssd_window_gets_themed_frame() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut child = Some(harness.spawn_client_opts("Indigo Tools", 320, 240, 3, true));

    harness.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().next().is_some_and(|w| {
            w.decoration_state().is_ssd
                && w.0.toplevel().is_some_and(|t| {
                    let surface = t.wl_surface().clone();
                    smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |st| {
                        st.buffer().is_some()
                    })
                    .unwrap_or(false)
                })
        })
    });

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
    assert!(
        window.decoration_state().is_ssd,
        "compositor did not take over decoration for the --ssd client"
    );

    // Focus it (center of the content) so the title bar must be the solid
    // ACTIVE variant.
    let at = smithay::utils::Point::from((
        (loc.x + 160) as f64,
        (loc.y + 120) as f64,
    ));
    harness
        .state
        .update_keyboard_focus(at, smithay::utils::SERIAL_COUNTER.next_serial());
    harness.state.display_handle.flush_clients().unwrap();

    let pixmap = harness.state.render_offscreen(1280, 1024);
    let output = harness
        .pump_until_child_exit(&mut child, Duration::from_secs(10))
        .unwrap();
    harness.cleanup();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        stdout.contains("mapped 'Indigo Tools' 320x240"),
        "client never mapped; stdout: {stdout}"
    );

    let px = |x: u32, y: u32| {
        pixmap
            .pixel(x, y)
            .unwrap_or_else(|| panic!("pixel ({x},{y}) out of bounds"))
    };
    let rgb = |p: tiny_skia::PremultipliedColorU8| (p.red(), p.green(), p.blue());

    // Frame origin: BEVEL left of the content, TOP_CHROME above it.
    let fx = (loc.x - aiiro_theme::BEVEL as i32).max(0) as u32;
    let fy = (loc.y - aiiro_theme::TOP_CHROME as i32).max(0) as u32;
    let (fw, _fh) = aiiro_theme::frame_size(320, 240);

    // 1. Outer bevel top edge is highlight white across the frame.
    assert_eq!(rgb(px(fx + fw / 2, fy)), (255, 255, 255), "frame top bevel");
    // 2. Outer bevel right edge is shadow.
    assert_eq!(
        rgb(px(fx + fw - 1, fy + 10)),
        (aiiro_theme::SHADOW[0], aiiro_theme::SHADOW[1], aiiro_theme::SHADOW[2]),
        "frame right bevel"
    );
    // 3. Active title bar interior: solid face gray (not stipple, not the
    // old anvil green tint). Sample left of the centered title text.
    let bar_row = fy + aiiro_theme::BEVEL + aiiro_theme::HEADER_H / 2;
    assert_eq!(
        rgb(px(fx + aiiro_theme::BEVEL + 30, bar_row)),
        (aiiro_theme::FACE[0], aiiro_theme::FACE[1], aiiro_theme::FACE[2]),
        "active title bar is not solid face gray"
    );
    // 4. Close button top edge (raised bevel) at the theme's button rect.
    let (bx, by, bw, _bh) = aiiro_theme::button_rect(fw, aiiro_theme::Button::Close);
    assert_eq!(
        rgb(px(fx + bx + bw / 2, fy + by)),
        (255, 255, 255),
        "close button not raised"
    );
    // 5. Title glyphs are painted somewhere in the title band (dark ink).
    let ink = ((fx + 60)..(fx + fw - 80)).any(|x| {
        ((fy + 2)..(fy + aiiro_theme::TOP_CHROME - 2)).any(|y| {
            let p = px(x, y);
            p.red() < 60 && p.green() < 60 && p.blue() < 60
        })
    });
    assert!(ink, "title 'Indigo Tools' was not painted into the header");
    // 6. Content still renders exactly at the content hole.
    assert_eq!(
        rgb(px((loc.x + 160) as u32, (loc.y + 120) as u32)),
        (CLIENT_GRAY, CLIENT_GRAY, CLIENT_GRAY),
        "client content missing inside the SSD frame"
    );
}
