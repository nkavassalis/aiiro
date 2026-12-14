//! Phase 4 — 4DWM desks: one Space, per-window desk tag, hard visibility
//! boundaries (off-desk windows neither render nor hit-test).

mod common;

use common::Harness;
use aiiro::shell::WindowElement;
use smithay::utils::{Logical, Point};
use std::time::Duration;

fn wait_for_buffered_window(h: &mut Harness, title: &str) -> WindowElement {
    h.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().any(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                let has_buffer =
                    smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |st| {
                        st.buffer().is_some()
                    })
                    .unwrap_or(false);
                let is_title = smithay::wayland::compositor::with_states(
                    &surface,
                    |states| {
                        states
                            .data_map
                            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                            .map(|d| d.lock().unwrap().title.as_deref() == Some(title))
                            .unwrap_or(false)
                    },
                );
                has_buffer && is_title
            })
        })
    });
    h.state
        .space
        .elements()
        .find(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::wayland::compositor::with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .map(|d| d.lock().unwrap().title.as_deref() == Some(title))
                        .unwrap_or(false)
                })
            })
        })
        .cloned()
        .expect("window with title in space")
}

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
    (p.red(), p.green(), p.blue(), p.alpha())
}

/// Client content is the testclient's solid fill; the desktop is steel
/// blue. Sampling a window's centre tells us if it rendered.
fn is_desktop(color: (u8, u8, u8, u8)) -> bool {
    let [r, g, b] = aiiro_theme::DESKTOP;
    color == (r, g, b, 255)
}

#[test]
fn desk_switch_shides_and_shows_windows() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let a = h.spawn_client_opts("deskA", 320, 240, 30, true);
    let wa = wait_for_buffered_window(&mut h, "deskA");
    h.state.space.map_element(wa.clone(), Point::from((100, 100)), true);
    let b = h.spawn_client_opts("deskB", 320, 240, 30, true);
    let wb = wait_for_buffered_window(&mut h, "deskB");
    h.state.space.map_element(wb.clone(), Point::from((600, 400)), true);
    wb.decoration_state().desk = 1;

    // Desk 0: A renders, B is gone (desktop blue where B would be).
    let pm = h.state.render_offscreen(1024, 768);
    assert!(!is_desktop(px(&pm, 260, 220)), "A must render on its desk");
    assert!(is_desktop(px(&pm, 760, 520)), "off-desk B must not render");

    // Desk 1: B renders, A is gone.
    h.state.switch_desk(1);
    assert_eq!(h.state.current_desk, 1);
    let pm = h.state.render_offscreen(1024, 768);
    assert!(is_desktop(px(&pm, 260, 220)), "A must vanish with its desk");
    assert!(!is_desktop(px(&pm, 760, 520)), "B must render on its desk");

    // Back to desk 0 restores the original view.
    h.state.switch_desk(0);
    let pm = h.state.render_offscreen(1024, 768);
    assert!(!is_desktop(px(&pm, 260, 220)));
    assert!(is_desktop(px(&pm, 760, 520)));

    let (mut a, mut b) = (a, b);
    let _ = a.kill();
    let _ = b.kill();
    let _ = a.wait();
    let _ = b.wait();
}

#[test]
fn stuck_window_is_visible_on_every_desk() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let a = h.spawn_client_opts("stuck", 320, 240, 30, true);
    let wa = wait_for_buffered_window(&mut h, "stuck");
    h.state.space.map_element(wa.clone(), Point::from((100, 100)), true);
    wa.decoration_state().desk = 2;
    wa.decoration_state().stuck = true;

    for desk in 0..h.state.desk_count {
        h.state.switch_desk(desk);
        let pm = h.state.render_offscreen(1024, 768);
        assert!(
            !is_desktop(px(&pm, 260, 220)),
            "stuck window must render on desk {desk}"
        );
    }
    let _ = wa; // keep alive
    let mut a = a;
    let _ = a.kill();
    let _ = a.wait();
}

#[test]
fn off_desk_window_is_not_clickable_or_draggable() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let b = h.spawn_client_opts("hidden", 320, 240, 30, true);
    let wb = wait_for_buffered_window(&mut h, "hidden");
    h.state.space.map_element(wb.clone(), Point::from((600, 400)), true);
    wb.decoration_state().desk = 1;

    // Over the window's centre: nothing is under the pointer on desk 0.
    let center: Point<f64, Logical> = Point::from((760.0, 520.0));
    assert!(
        h.state.desk_element_under(center).is_none(),
        "off-desk windows must not be hit-testable"
    );
    // On its own desk it is.
    h.state.switch_desk(1);
    assert!(h.state.desk_element_under(center).is_some());

    let mut b = b;
    let _ = b.kill();
    let _ = b.wait();
}

#[test]
fn move_focused_window_to_next_desk_and_restore_jumps_desks() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let a = h.spawn_client_opts("mover", 320, 240, 30, true);
    let wa = wait_for_buffered_window(&mut h, "mover");
    h.state.space.map_element(wa.clone(), Point::from((100, 100)), true);
    let kb = h.state.seat.get_keyboard().unwrap();
    kb.set_focus(
        &mut h.state,
        Some(aiiro::focus::KeyboardFocusTarget::Window(wa.0.clone())),
        smithay::utils::SERIAL_COUNTER.next_serial(),
    );

    // Send it to desk 1 (Ctrl+Alt+Shift+Right action).
    h.state.move_focused_window_desk(1);
    assert_eq!(wa.decoration_state().desk, 1);
    let pm = h.state.render_offscreen(1024, 768);
    assert!(is_desktop(px(&pm, 260, 220)), "moved window must leave desk 0");

    // Minimize it (on desk 1), come back to desk 0, restore: the desk
    // follows the window (4DWM panel-restore behavior).
    h.state.switch_desk(1);
    h.state.space.unmap_elem(&wa);
    h.state.minimize_seq += 1;
    let seq = h.state.minimize_seq;
    {
        let mut st = wa.decoration_state();
        st.minimized = true;
        st.minimized_loc = Some(Point::from((100, 100)));
        st.minimized_at = seq;
    }
    h.state.minimized_windows.push(wa.clone());
    h.state.switch_desk(0);
    h.state.restore_minimized();
    assert_eq!(h.state.current_desk, 1, "restore must jump to the window's desk");
    assert!(!wa.decoration_state().minimized);
    let pm = h.state.render_offscreen(1024, 768);
    assert!(!is_desktop(px(&pm, 260, 220)), "restored window must be visible");

    let mut a = a;
    let _ = a.kill();
    let _ = a.wait();
}
