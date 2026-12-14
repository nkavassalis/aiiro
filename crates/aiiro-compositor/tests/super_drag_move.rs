//! Phase-1 Super+drag window move (4DWM "drag anywhere").
//!
//! Input is injected at the compositor's own entry points (pointer
//! motion/button events through `PointerHandle`, then
//! `try_super_drag_move`) — the backend device plumbing is smithay's and
//! this box has no real devices. What is under test is OUR move grab.

mod common;

use common::Harness;
use aiiro::focus::PointerFocusTarget;
use smithay::{
    backend::input::ButtonState,
    input::pointer::{ButtonEvent, MotionEvent},
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER},
};
use std::time::Duration;

fn wait_for_buffered_window(h: &mut Harness, title: &str) -> aiiro::shell::WindowElement {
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

#[test]
fn super_drag_moves_window_and_plain_drag_does_not() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut child = Some(harness.spawn_client("draggable", 320, 240, 30));
    let window = wait_for_buffered_window(&mut harness, "draggable");
    harness
        .state
        .space
        .map_element(window.clone(), Point::from((400, 300)), true);

    let pointer = harness.state.seat.get_pointer().unwrap();
    let keyboard = harness.state.seat.get_keyboard().unwrap();
    let center: Point<f64, Logical> = Point::from((400.0 + 160.0, 300.0 + 120.0));

    // Park the pointer over the window.
    let surface = window.0.toplevel().unwrap().wl_surface().clone();
    pointer.motion(
        &mut harness.state,
        Some((PointerFocusTarget::WlSurface(surface.clone()), center)),
        &MotionEvent {
            location: center,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );

    // --- plain drag (no Super): must NOT start a move grab --------------
    let serial = SERIAL_COUNTER.next_serial();
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x110, // BTN_LEFT
            state: ButtonState::Pressed,
            serial,
            time: 0,
        },
    );
    pointer.frame(&mut harness.state);
    assert!(
        !harness.state.try_super_drag_move(0x110, serial),
        "plain drag must not move the window"
    );
    let released = SERIAL_COUNTER.next_serial();
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x110,
            state: ButtonState::Released,
            serial: released,
            time: 0,
        },
    );
    pointer.frame(&mut harness.state);
    assert_eq!(
        harness.state.space.element_location(&window),
        Some((400, 300).into()),
        "window did not move without Super"
    );

    // --- Super+drag: press with logo held, drag, release -----------------
    keyboard.set_modifier_state(smithay::input::keyboard::ModifiersState {
        logo: true,
        ..Default::default()
    });
    let serial = SERIAL_COUNTER.next_serial();
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x110,
            state: ButtonState::Pressed,
            serial,
            time: 0,
        },
    );
    pointer.frame(&mut harness.state);
    assert!(
        harness.state.try_super_drag_move(0x110, serial),
        "Super+drag started no move grab"
    );

    // Drag 100 right, 50 down; the grab consumes motions until release.
    pointer.motion(
        &mut harness.state,
        Some((PointerFocusTarget::WlSurface(surface.clone()), center + Point::from((100.0, 50.0)))),
        &MotionEvent {
            location: center + Point::from((100.0, 50.0)),
            serial: SERIAL_COUNTER.next_serial(),
            time: 100,
        },
    );
    pointer.frame(&mut harness.state);
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x110,
            state: ButtonState::Released,
            serial: SERIAL_COUNTER.next_serial(),
            time: 150,
        },
    );
    pointer.frame(&mut harness.state);
    harness
        .state
        .display_handle
        .flush_clients()
        .unwrap();

    assert_eq!(
        harness.state.space.element_location(&window),
        Some((500, 350).into()),
        "Super+drag moved the window by the pointer delta"
    );
    assert!(window.0.alive(), "window still alive after move");

    let _ = child.as_mut().unwrap().kill();
    let _ = child.as_mut().unwrap().wait();
    harness.cleanup();
}

#[test]
fn super_right_drag_resizes_window() {
    skip_if_system_lib!();

    let mut harness = Harness::boot();
    let mut child = Some(harness.spawn_client("resizable", 320, 240, 30));
    let window = wait_for_buffered_window(&mut harness, "resizable");
    harness
        .state
        .space
        .map_element(window.clone(), Point::from((200, 200)), true);

    let pointer = harness.state.seat.get_pointer().unwrap();
    let keyboard = harness.state.seat.get_keyboard().unwrap();
    let center: Point<f64, Logical> = Point::from((200.0 + 160.0, 200.0 + 120.0));
    let surface = window.0.toplevel().unwrap().wl_surface().clone();
    pointer.motion(
        &mut harness.state,
        Some((PointerFocusTarget::WlSurface(surface.clone()), center)),
        &MotionEvent {
            location: center,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );

    keyboard.set_modifier_state(smithay::input::keyboard::ModifiersState {
        logo: true,
        ..Default::default()
    });
    let serial = SERIAL_COUNTER.next_serial();
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x111, // BTN_RIGHT
            state: ButtonState::Pressed,
            serial,
            time: 0,
        },
    );
    pointer.frame(&mut harness.state);
    assert!(
        harness.state.try_super_drag_resize(0x111, serial),
        "Super+right-drag started no resize grab"
    );

    // Drag 80 wider, 40 taller.
    pointer.motion(
        &mut harness.state,
        Some((
            PointerFocusTarget::WlSurface(surface.clone()),
            center + Point::from((80.0, 40.0)),
        )),
        &MotionEvent {
            location: center + Point::from((80.0, 40.0)),
            serial: SERIAL_COUNTER.next_serial(),
            time: 100,
        },
    );
    pointer.frame(&mut harness.state);
    pointer.button(
        &mut harness.state,
        &ButtonEvent {
            button: 0x111,
            state: ButtonState::Released,
            serial: SERIAL_COUNTER.next_serial(),
            time: 150,
        },
    );
    pointer.frame(&mut harness.state);

    // The client must ack+commit the final configure for the geometry to
    // settle — pump until it does (the test client commits every configure).
    harness.pump_until(Duration::from_secs(10), |h| {
        h.state
            .space
            .element_location(&window)
            .map(|_| window.0.geometry().size.w == 400 && window.0.geometry().size.h == 280)
            .unwrap_or(false)
    });
    let size = window.0.geometry().size;
    assert_eq!(
        (size.w, size.h),
        (400, 280),
        "Super+right-drag resized the window (320x240 + 80x40 drag)"
    );
    assert_eq!(
        harness.state.space.element_location(&window),
        Some(Point::from((200, 200))),
        "BOTTOM_RIGHT resize keeps the top-left corner"
    );

    let _ = child.as_mut().unwrap().kill();
    let _ = child.as_mut().unwrap().wait();
    harness.cleanup();
}
