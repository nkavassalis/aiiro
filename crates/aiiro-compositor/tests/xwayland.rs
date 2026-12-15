//! Phase 6 — XWayland: X11 windows get the aiiro SSD frame (4DWM drew
//! every frame itself; X clients drew none), and close with their
//! client. Runtime-skips when the `Xwayland` binary is absent, so the
//! tier stays green on boxes without it.

#![cfg(feature = "xwayland")]

mod common;

use common::Harness;
use smithay::utils::SERIAL_COUNTER;
use std::path::Path;
use std::time::Duration;

fn xwayland_present() -> bool {
    Path::new("/usr/bin/Xwayland").exists() || Path::new("/usr/bin/X").exists()
}

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
    (p.red(), p.green(), p.blue(), p.alpha())
}

#[test]
fn xterm_gets_an_aiiro_frame_and_reaps_on_exit() {
    skip_if_system_lib!();
    if !xwayland_present() {
        eprintln!("skipping: no Xwayland binary on this box");
        return;
    }
    let mut h = Harness::boot();
    h.state.start_xwayland();
    h.pump_until(Duration::from_secs(20), |h| h.state.xdisplay.is_some());
    let display = h.state.xdisplay.expect("xwayland ready");

    let mut child = std::process::Command::new("xterm")
        .arg("-display")
        .arg(format!(":{}", display))
        .arg("-geometry")
        .arg("300x200")
        .spawn()
        .expect("spawn xterm");

    h.pump_until(Duration::from_secs(20), |h| {
        h.state.space.elements().any(|w| {
            w.0.x11_surface()
                .is_some_and(|s| s.geometry().size.w > 1)
        })
    });
    let win = h
        .state
        .space
        .elements()
        .find(|w| w.0.x11_surface().is_some())
        .cloned()
        .expect("xterm window mapped");

    // 4DWM: the WM draws the frame; the client drew none. Our SSD flag
    // must be ON for a plain X11 app (only MOTIF-CSD clients opt out).
    assert!(
        win.decoration_state().is_ssd,
        "X11 windows must get the compositor frame (4DWM)"
    );

    // Focus it (click-focus uses this same path; the harness has no
    // real pointer device to click with).
    h.state.space.raise_element(&win, true);
    h.state.seat.get_keyboard().unwrap().set_focus(
        &mut h.state,
        Some(aiiro::focus::KeyboardFocusTarget::Window(win.0.clone())),
        SERIAL_COUNTER.next_serial(),
    );

    // The themed chrome paints above the X11 content.
    let loc = h.state.space.element_location(&win).expect("mapped");
    let pm = h.state.render_offscreen(1280, 1024);
    let inset = aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP;
    // Same interior sample point proven in offscreen_pixels.rs (inside
    // the header, clear of bevels/text/buttons).
    let bar_x = (loc.x - inset as i32 + 120).max(0) as u32;
    let bar_y =
        (loc.y - aiiro_theme::TOP_CHROME as i32 + aiiro_theme::OUTLINE_PX as i32 + 7 + aiiro_theme::HEADER_H as i32 / 2).max(0) as u32;
    let [r, g, b] = aiiro_theme::ACTIVE_FACE;
    assert_eq!(
        px(&pm, bar_x, bar_y),
        (r, g, b, 255),
        "xterm must carry the themed active title bar"
    );

    // Closing the client reaps the window.
    let _ = child.kill();
    let _ = child.wait();
    h.pump_until(Duration::from_secs(10), |h| {
        !h.state.space.elements().any(|w| w.0.x11_surface().is_some())
    });
    assert!(!h.state.space.elements().any(|w| w.0.x11_surface().is_some()));
}
