//! Phase-3 frame menu: right-click the frame, navigate, act.
//!
//! Input is injected at the compositor's own entry points (pointer
//! motion/button through `PointerHandle`, then the menu's own methods) —
//! same pattern as the Super+drag tests; this box has no real devices.

mod common;

use common::Harness;
use aiiro::shell::WindowElement;
use smithay::{
    backend::input::ButtonState,
    desktop::WindowSurfaceType,
    input::{keyboard::Keysym, pointer::ButtonEvent},
    input::pointer::MotionEvent,
    utils::{Point, SERIAL_COUNTER},
};
use std::process::Child;
use std::time::Duration;

/// Kill+reap a test client (no zombies, no `wait()` lint).
fn end_client(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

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

/// Park the pointer over the window's header bar (SSD hit area) and
/// press+release BTN_RIGHT there. Returns true if the menu opened.
fn right_click_header(h: &mut Harness, window: &WindowElement, x_in_win: f64) -> bool {
    let loc = h
        .state
        .space
        .element_location(window)
        .map(|l| Point::from((l.x as f64 + x_in_win, l.y as f64 - 10.0)))
        .expect("window mapped");
    // surface_under takes a WINDOW-RELATIVE location.
    let (target, _) = window
        .surface_under(Point::from((x_in_win, -10.0)), WindowSurfaceType::ALL)
        .expect("header hit area is hit-testable (painted title bar)");
    let pointer = h.state.seat.get_pointer().unwrap();
    let win_loc = h.state.space.element_location(window).unwrap().to_f64();
    // Focus point = window loc; event location = global over the
    // PAINTED title bar (loc.y - 10) — smithay derives the target-
    // relative position the SSD handler sees.
    pointer.motion(
        &mut h.state,
        Some((target, win_loc)),
        &MotionEvent {
            location: loc,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );
    pointer.button(
        &mut h.state,
        &ButtonEvent {
            button: 0x111, // BTN_RIGHT
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );
    pointer.frame(&mut h.state);
    h.state.frame_menu_open()
}

fn menu_px(pm: &tiny_skia::Pixmap, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
    (p.red(), p.green(), p.blue(), p.alpha())
}

#[test]
fn right_click_frame_opens_menu_and_renders_it() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("menuhost", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "menuhost");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    assert!(
        right_click_header(&mut h, &window, 100.0),
        "right-click on the frame must open the menu"
    );

    let (pos, width) = {
        let m = h.state.frame_menu.borrow();
        let m = m.as_ref().unwrap();
        (m.pos, m.width)
    };
    let pm = h.state.render_offscreen(1024, 768);
    // Black outline across the top, IRIX-silver face inside.
    assert_eq!(
        menu_px(&pm, pos.x as i32 + (width / 2) as i32, pos.y as i32),
        (0, 0, 0, 255),
        "menu top outline"
    );
    // Row 1 (unselected — row 0 is reverse-video black by design).
    assert_eq!(
        menu_px(
            &pm,
            pos.x as i32 + width as i32 - 6,
            (pos.y as i32)
                + aiiro_theme::OUTLINE_PX as i32
                + aiiro_theme::MENU_PAD_V as i32
                + aiiro_theme::MENU_ITEM_H as i32
                + (aiiro_theme::MENU_ITEM_H / 2) as i32
        ),
        (
            aiiro_theme::MENU_FACE[0],
            aiiro_theme::MENU_FACE[1],
            aiiro_theme::MENU_FACE[2],
            255
        ),
        "menu face is IRIX silver"
    );
    end_client(child);
}

#[test]
fn right_click_on_client_area_does_not_open_menu() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("clientclick", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "clientclick");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    let loc = Point::from((300.0 + 160.0, 300.0 + 120.0)); // middle of client
    let (target, _) = window
        .surface_under(Point::from((160.0, 120.0 + aiiro::shell::HEADER_BAR_HEIGHT as f64)), WindowSurfaceType::ALL)
        .expect("client hit area");
    let pointer = h.state.seat.get_pointer().unwrap();
    let win_loc = h.state.space.element_location(&window).unwrap().to_f64();
    // Focus point = window loc; event location = global over the
    // PAINTED title bar (loc.y - 10) — smithay derives the target-
    // relative position the SSD handler sees.
    pointer.motion(
        &mut h.state,
        Some((target, win_loc)),
        &MotionEvent {
            location: loc,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );
    pointer.button(
        &mut h.state,
        &ButtonEvent {
            button: 0x111,
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
        },
    );
    pointer.frame(&mut h.state);
    assert!(
        !h.state.frame_menu_open(),
        "right-click in the client area must not open the frame menu"
    );
    end_client(child);
}

#[test]
fn keyboard_nav_and_minimize_unmaps_window() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("minimeme", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "minimeme");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);
    assert!(right_click_header(&mut h, &window, 100.0));

    // Down Down -> "Minimize" (index 2), Enter activates.
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Down, true);
    assert_eq!(h.state.frame_menu.borrow().as_ref().unwrap().selected, 2);
    h.state.menu_key(Keysym::Return, true);

    assert!(!h.state.frame_menu_open(), "menu closes after activation");
    assert!(
        !h.state.space.elements().any(|w| w == &window),
        "Minimize must remove the window from the Space"
    );
    assert!(window.decoration_state().minimized);
    end_client(child);
}

#[test]
fn menu_close_item_closes_the_window() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let mut child = Some(h.spawn_client_opts("closer", 320, 240, 30, true));
    let window = wait_for_buffered_window(&mut h, "closer");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);
    assert!(right_click_header(&mut h, &window, 100.0));

    // Close is index 8 (Move..Close are all enabled rows).
    for _ in 0..8 {
        h.state.menu_key(Keysym::Down, true);
    }
    assert_eq!(
        h.state.frame_menu.borrow().as_ref().unwrap().items
            [h.state.frame_menu.borrow().as_ref().unwrap().selected]
            .label,
        "Close"
    );
    h.state.menu_key(Keysym::Return, true);

    // The client receives xdg close and exits.
    let out = h
        .pump_until_child_exit(&mut child, Duration::from_secs(10))
        .expect("client exits after menu Close");
    assert!(out.status.success(), "client exited cleanly: {out:?}");
}

#[test]
fn escape_and_outside_release_dismiss_without_action() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("keeper", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "keeper");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    // Escape closes.
    assert!(right_click_header(&mut h, &window, 100.0));
    h.state.menu_key(Keysym::Escape, true);
    assert!(!h.state.frame_menu_open(), "Escape must dismiss the menu");
    assert!(
        h.state.space.elements().any(|w| w == &window),
        "dismissed menu must not act"
    );

    // Release outside closes without acting.
    assert!(right_click_header(&mut h, &window, 100.0));
    h.state
        .menu_button_release(Point::from((50.0, 50.0))); // far away
    assert!(!h.state.frame_menu_open(), "outside release dismisses");
    assert!(
        h.state.space.elements().any(|w| w == &window),
        "outside release must not act"
    );
    end_client(child);
}

#[test]
fn pointer_motion_over_menu_selects_rows_and_release_acts() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("pointerpick", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "pointerpick");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);
    assert!(right_click_header(&mut h, &window, 100.0));

    let (pos, width) = {
        let m = h.state.frame_menu.borrow();
        let m = m.as_ref().unwrap();
        (m.pos, m.width)
    };
    // Motion onto row 2 (Minimize).
    let row2 = pos.y + aiiro_theme::OUTLINE_PX as f64 + aiiro_theme::MENU_PAD_V as f64
        + (2.0 * aiiro_theme::MENU_ITEM_H as f64)
        + (aiiro_theme::MENU_ITEM_H as f64 / 2.0);
    assert!(h.state.menu_pointer_motion(Point::from((pos.x + width as f64 / 2.0, row2))));
    assert_eq!(h.state.frame_menu.borrow().as_ref().unwrap().selected, 2);

    // Release there activates Minimize.
    h.state
        .menu_button_release(Point::from((pos.x + width as f64 / 2.0, row2)));
    assert!(!h.state.frame_menu_open());
    assert!(
        !h.state.space.elements().any(|w| w == &window),
        "release on Minimize row must minimize"
    );
    end_client(child);
}

#[test]
fn above_below_change_stacking_order() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let a = h.spawn_client_opts("stackA", 320, 240, 30, true);
    let wa = wait_for_buffered_window(&mut h, "stackA");
    h.state.space.map_element(wa.clone(), Point::from((300, 300)), true);
    let b = h.spawn_client_opts("stackB", 320, 240, 30, true);
    let wb = wait_for_buffered_window(&mut h, "stackB");
    h.state.space.map_element(wb.clone(), Point::from((360, 360)), true);

    // B is on top (mapped last). Send it Below.
    assert!(right_click_header(&mut h, &wb, 100.0));
    for _ in 0..7 {
        h.state.menu_key(Keysym::Down, true); // Move..Below = index 7
    }
    assert_eq!(
        h.state.frame_menu.borrow().as_ref().unwrap().items
            [h.state.frame_menu.borrow().as_ref().unwrap().selected]
            .label,
        "Below"
    );
    h.state.menu_key(Keysym::Return, true);

    // elements() is back-to-front: B must now come first.
    let order: Vec<_> = h.state.space.elements().cloned().collect();
    assert_eq!(order.first(), Some(&wb), "Below must sink the window");

    // And Above brings it back to the front.
    assert!(right_click_header(&mut h, &wb, 100.0));
    for _ in 0..6 {
        h.state.menu_key(Keysym::Down, true); // Above = index 6
    }
    assert_eq!(
        h.state.frame_menu.borrow().as_ref().unwrap().items
            [h.state.frame_menu.borrow().as_ref().unwrap().selected]
            .label,
        "Above"
    );
    h.state.menu_key(Keysym::Return, true);
    let order: Vec<_> = h.state.space.elements().cloned().collect();
    assert_eq!(order.last(), Some(&wb), "Above must raise the window");
    end_client(a);
    end_client(b);
}

// --- Interactive Move / Size (4DWM menu-driven grabs) --------------------

fn open_grab(h: &mut Harness, window: &WindowElement, item_index: usize) {
    assert!(right_click_header(h, window, 100.0));
    for _ in 0..item_index {
        h.state.menu_key(Keysym::Down, true);
    }
    h.state.menu_key(Keysym::Return, true);
    assert!(h.state.interactive_grab.is_some(), "grab must start");
}

#[test]
fn move_grab_arrows_nudge_and_escape_restores() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("moveme", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "moveme");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    open_grab(&mut h, &window, 0); // Move (index 0)

    // Five Down presses nudge 5 px (1 px step).
    for _ in 0..5 {
        h.state.interactive_grab_key(Keysym::Down, false, true);
    }
    assert_eq!(
        h.state.space.element_location(&window),
        Some(Point::from((300, 305))),
        "arrow must nudge the window 1 px per press"
    );
    // Shift+Left: 10 px coarse step.
    h.state.interactive_grab_key(Keysym::Left, true, true);
    assert_eq!(
        h.state.space.element_location(&window),
        Some(Point::from((290, 305))),
        "Shift+arrow must nudge 10 px"
    );
    // Escape restores the original location and ends the grab.
    h.state.interactive_grab_key(Keysym::Escape, false, true);
    assert_eq!(
        h.state.space.element_location(&window),
        Some(Point::from((300, 300))),
        "Escape must restore the pre-grab location"
    );
    assert!(h.state.interactive_grab.is_none());
    end_client(child);
}

#[test]
fn move_grab_pointer_drag_and_click_confirms() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("dragme", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "dragme");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    open_grab(&mut h, &window, 0); // Move
    let origin = h.state.interactive_grab.as_ref().unwrap().pointer_origin;

    // Drag: window follows the pointer delta.
    assert!(h.state.interactive_grab_motion(origin + Point::from((50.0, 40.0))));
    assert_eq!(
        h.state.space.element_location(&window),
        Some(Point::from((350, 340))),
        "window must follow the pointer"
    );
    // Click confirms; position sticks.
    assert!(h.state.interactive_grab_button());
    assert!(h.state.interactive_grab.is_none(), "click must confirm");
    assert_eq!(h.state.space.element_location(&window), Some(Point::from((350, 340))));
    // Motion after confirming no longer drags.
    assert!(!h.state.interactive_grab_motion(origin + Point::from((500.0, 500.0))));
    assert_eq!(h.state.space.element_location(&window), Some(Point::from((350, 340))));
    end_client(child);
}

#[test]
fn size_grab_grows_via_arrows_and_enter_confirms_escape_restores() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("sizeme", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "sizeme");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    open_grab(&mut h, &window, 1); // Size (index 1)
    let toplevel = window.0.toplevel().unwrap().clone();

    // Shift+Right x5 = +50 width via coarse arrow steps.
    for _ in 0..5 {
        h.state.interactive_grab_key(Keysym::Right, true, true);
    }
    // current_state() reflects the last ACKed configure — pump so the
    // testclient can ack (it behaves like a real toolkit).
    h.pump_until(std::time::Duration::from_secs(5), |_h| {
        window
            .0
            .toplevel()
            .is_some_and(|t| t.current_state().size == Some((370, 240).into()))
    });
    assert_eq!(
        toplevel.current_state().size,
        Some((370, 240).into()),
        "Size grab must configure the new size"
    );
    // Enter confirms.
    h.state.interactive_grab_key(Keysym::Return, false, true);
    assert!(h.state.interactive_grab.is_none(), "Enter must confirm");

    // A second Size grab starts from the CONFIRMED 370; grow, Escape ->
    // back to that grab's own start size (4DWM restores the geometry as
    // it was when the grab began, not the original spawn size).
    open_grab(&mut h, &window, 1);
    let origin = h.state.interactive_grab.as_ref().unwrap().pointer_origin;
    h.state.interactive_grab_motion(origin + Point::from((60.0, 0.0)));
    h.state.interactive_grab_key(Keysym::Escape, false, true);
    assert!(h.state.interactive_grab.is_none());
    // The restore configure must reach the client (it re-acks); pump.
    h.pump_until(std::time::Duration::from_secs(5), |_h| {
        window
            .0
            .toplevel()
            .is_some_and(|t| t.current_state().size == Some((370, 240).into()))
    });
    assert_eq!(
        toplevel.current_state().size,
        Some((370, 240).into()),
        "Escape must restore the size as of grab start"
    );
    end_client(child);
}

#[test]
fn super_shift_tab_stopgap_restores_minimized_window() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("iconify", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "iconify");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    // Minimize via the menu (index 2, Enter activates).
    assert!(right_click_header(&mut h, &window, 100.0));
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Return, true);
    assert!(!h.state.space.elements().any(|w| w == &window));

    // The stopgap restore (Super+Shift+Tab action) brings it back,
    // at the same location, focused.
    h.state.restore_minimized();
    assert!(
        h.state.space.elements().any(|w| w == &window),
        "restore must re-map the window into the Space"
    );
    assert_eq!(
        h.state.space.element_location(&window),
        Some(Point::from((300, 300))),
        "restore must use the pre-minimize location"
    );
    assert!(!window.decoration_state().minimized);
    assert!(h.state.minimized_windows.is_empty(), "list must be drained");
    end_client(child);
}

#[test]
fn alt_space_opens_frame_menu_on_focused_window() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("kbdmenu", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "kbdmenu");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);
    let keyboard = h.state.seat.get_keyboard().unwrap();
    keyboard.set_focus(
        &mut h.state,
        Some(aiiro::focus::KeyboardFocusTarget::Window(window.0.clone())),
        SERIAL_COUNTER.next_serial(),
    );

    h.state.open_frame_menu_for_focused();
    assert!(h.state.frame_menu_open(), "Alt+space must open the menu");
    {
        let m = h.state.frame_menu.borrow();
        let m = m.as_ref().unwrap();
        assert_eq!(m.window.as_ref(), Some(&window), "menu must belong to the focused window");
        // Anchored under the header bar.
        assert!(m.pos.y >= 300.0 - aiiro_theme::TOP_CHROME as f64);
    }

    // And keyboard navigation works from this entry point too.
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Return, true);
    assert!(
        !h.state.space.elements().any(|w| w == &window),
        "menu must be fully keyboard-operable"
    );
    end_client(child);
}

#[test]
fn shade_rolls_up_to_title_bar_only() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let child = h.spawn_client_opts("shade", 320, 240, 30, true);
    let window = wait_for_buffered_window(&mut h, "shade");
    h.state
        .space
        .map_element(window.clone(), Point::from((300, 300)), true);

    // Shade via the frame menu (index 4: Move Size Minimize Maximize Shade).
    assert!(right_click_header(&mut h, &window, 100.0));
    for _ in 0..4 {
        h.state.menu_key(Keysym::Down, true);
    }
    h.state.menu_key(Keysym::Return, true);
    assert!(window.decoration_state().shaded);

    // Menu activation does not itself focus; focus it the way a click
    // would (the render pass reads keyboard focus for active/inactive).
    h.state.seat.get_keyboard().unwrap().set_focus(
        &mut h.state,
        Some(aiiro::focus::KeyboardFocusTarget::Window(window.0.clone())),
        SERIAL_COUNTER.next_serial(),
    );
    let pm = h.state.render_offscreen(1024, 768);
    let px = |x: u32, y: u32| {
        let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
        (p.red(), p.green(), p.blue(), p.alpha())
    };
    // The chrome still paints.
    let [r, g, b] = aiiro_theme::ACTIVE_FACE;
    assert_eq!(px(300 + 120, 300 - 10), (r, g, b, 255), "title bar remains");
    // Where the body used to be: pure desktop (no frame, no content).
    let [dr, dg, db] = aiiro_theme::DESKTOP;
    assert_eq!(px(300 + 160, 300 + 100), (dr, dg, db, 255), "body rolled up");

    // Clicks below the title bar reach through the rolled-up window.
    use smithay::utils::Point as P;
    // The chrome occupies loc.y - TOP_CHROME .. loc.y (+ bottom strip).
    assert!(
        h.state.desk_element_under(P::from((460.0, 290.0))).is_some(),
        "title bar is still clickable"
    );
    assert!(
        h.state.desk_element_under(P::from((460.0, 400.0))).is_none(),
        "below the chrome a shaded window must not swallow clicks"
    );
    end_client(child);
}
