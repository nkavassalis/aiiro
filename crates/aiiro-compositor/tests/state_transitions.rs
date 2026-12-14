//! Phase-1 window-management state transitions (PLAN.md §5 exit condition):
//! map, click-to-focus + raise, Super+Tab view cycling, close.
//!
//! Input is injected at the compositor's own entry points
//! (`update_keyboard_focus`, `change_view`) rather than through backend
//! event plumbing — that plumbing is smithay's, and the box has no real
//! devices; what is under test here is OUR focus/stacking logic. Keybinding
//! mapping is covered by the unit tests in input_handler.rs.

mod common;

use common::Harness;
use smithay::{utils::{Logical, Point, SERIAL_COUNTER}, wayland::compositor::with_states};
use std::time::Duration;

/// Current keyboard-focused window title, if any.
fn focused_title(h: &Harness) -> Option<String> {
    h.state
        .seat
        .get_keyboard()
        .unwrap()
        .current_focus()
        .and_then(|target| {
            use aiiro::focus::KeyboardFocusTarget;
            match target {
                KeyboardFocusTarget::Window(w) => toplevel_title(&w),
                _ => None,
            }
        })
}

/// Client-set toplevel title, read from the xdg role attributes (smithay
/// keeps `title` in the role data, not in `ToplevelState`).
fn toplevel_title(window: &smithay::desktop::Window) -> Option<String> {
    let surface = window.toplevel()?.wl_surface().clone();
    with_states(&surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .unwrap()
            .lock()
            .unwrap()
            .title
            .clone()
    })
}

fn window_title(window: &aiiro::shell::WindowElement) -> Option<String> {
    toplevel_title(&window.0)
}

fn click(h: &mut Harness, at: Point<f64, Logical>) {
    let serial = SERIAL_COUNTER.next_serial();
    h.state.update_keyboard_focus(at, serial);
    // Flush so focus-driven events reach clients (keeps the loop honest).
    h.state.display_handle.flush_clients().unwrap();
}

#[test]
fn click_focus_raise_and_super_tab_cycle() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut a = harness.spawn_client("win-a", 320, 240, 30);
    harness.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().count() == 1
    });
    let mut b = harness.spawn_client("win-b", 320, 240, 30);
    harness.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().count() == 2
    });
    // Hit-testing (element_under) uses the window geometry, which is the
    // BUFFER geometry — pump until both clients' buffers have landed or
    // clicks hit nothing (2026-12-14).
    harness.pump_until(Duration::from_secs(10), |h| {
        h.state.space.elements().count() == 2
            && h.state.space.elements().all(|w| {
                w.0.toplevel().is_some_and(|t| {
                    let surface = t.wl_surface().clone();
                    smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |st| {
                        st.buffer().is_some()
                    })
                    .unwrap_or(false)
                })
            })
    });
    assert_eq!(harness.state.space.elements().count(), 2, "both windows mapped");

    let win_a = harness
        .state
        .space
        .elements()
        .find(|w| window_title(w).as_deref() == Some("win-a"))
        .cloned()
        .expect("win-a in space");
    let win_b = harness
        .state
        .space
        .elements()
        .find(|w| window_title(w).as_deref() == Some("win-b"))
        .cloned()
        .expect("win-b in space");
    // Deterministic, NON-OVERLAPPING placement: the compositor's cascade is
    // random, and overlapping windows make "click A while B is on top" hit
    // B (correct WM behavior, useless for this test). element_under uses
    // buffer geometry, so re-map after buffers exist.
    harness
        .state
        .space
        .map_element(win_a.clone(), Point::from((100, 100)), true);
    harness
        .state
        .space
        .map_element(win_b.clone(), Point::from((700, 100)), true);
    let loc_a = harness.state.space.element_location(&win_a).unwrap();
    let loc_b = harness.state.space.element_location(&win_b).unwrap();
    assert_eq!(loc_a, Point::from((100, 100)));
    assert_eq!(loc_b, Point::from((700, 100)));

    // --- click-to-focus: clicking inside B focuses B -------------------
    let at = loc_b.to_f64() + Point::from((10.0, 10.0));
    click(&mut harness, at);
    assert_eq!(focused_title(&harness).as_deref(), Some("win-b"), "click focuses");

    // --- raise: B is now topmost (space.elements() is back-to-front) ----
    let top = harness.state.space.elements().last().cloned().expect("non-empty");
    assert_eq!(top, win_b, "click raises the clicked window");

    // --- click A: focus + raise A ---------------------------------------
    click(&mut harness, loc_a.to_f64() + Point::from((10.0, 10.0)));
    assert_eq!(focused_title(&harness).as_deref(), Some("win-a"), "click focuses A");
    let top = harness.state.space.elements().last().cloned().unwrap();
    assert_eq!(top, win_a, "click raises A");

    // --- Super+Tab: focus the least-recently-used (B), raise it ----------
    harness.state.change_view();
    harness.state.display_handle.flush_clients().unwrap();
    assert_eq!(focused_title(&harness).as_deref(), Some("win-b"), "Super+Tab cycles to LRU");
    let top = harness.state.space.elements().last().cloned().unwrap();
    assert_eq!(top, win_b, "Super+Tab raises the newly focused window");

    // --- repeated presses rotate: back to A ------------------------------
    harness.state.change_view();
    harness.state.display_handle.flush_clients().unwrap();
    assert_eq!(focused_title(&harness).as_deref(), Some("win-a"), "second press rotates");

    // --- close B (kill the client): window leaves the space, view ring
    // prunes it, and cycling with a single live window is a no-op ----------
    let _ = b.kill();
    let _ = b.wait();
    harness.pump_until(Duration::from_secs(5), |h| {
        h.state.space.elements().count() == 1
    });
    assert_eq!(harness.state.space.elements().count(), 1, "closed window unmapped");
    // The dead window must not survive in the view ring after a prune.
    harness.state.change_view();
    harness.state.display_handle.flush_clients().unwrap();
    assert_eq!(focused_title(&harness).as_deref(), Some("win-a"), "single window: focus stays");
    assert_eq!(
        harness.state.view_history.len(),
        1,
        "view ring prunes closed windows"
    );

    let _ = a.kill();
    let _ = a.wait();
    harness.cleanup();
}
