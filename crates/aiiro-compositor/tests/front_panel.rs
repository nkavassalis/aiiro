//! Phase 5 — Front Panel: Toolchest (measured), desk switcher and
//! iconified-window icons (original design in the measured language).

mod common;

use common::Harness;
use aiiro::shell::WindowElement;
use aiiro_theme::{PanelLayout, PANEL_ROW_H, PANEL_W};
use smithay::{
    backend::input::ButtonState,
    desktop::WindowSurfaceType,
    input::{
        keyboard::Keysym,
        pointer::{ButtonEvent, MotionEvent},
    },
    utils::{Point, SERIAL_COUNTER},
};
use std::time::Duration;

fn right_click_header(h: &mut Harness, window: &WindowElement, x_in_win: f64) -> bool {
    let loc = h
        .state
        .space
        .element_location(window)
        .map(|l| Point::from((l.x as f64 + x_in_win, l.y as f64 - 10.0)))
        .expect("window mapped");
    let (target, _) = window
        .surface_under(Point::from((x_in_win, -10.0)), WindowSurfaceType::ALL)
        .expect("header hit area is hit-testable (painted title bar)");
    let pointer = h.state.seat.get_pointer().unwrap();
    let win_loc = h.state.space.element_location(window).unwrap().to_f64();
    // Focus point = window loc; event location = global over the
    // PAINTED title bar (loc.y - 10).
    pointer.motion(
        &mut h.state,
        Some((target, win_loc)),
        &MotionEvent {
            location: loc,
            serial: SERIAL_COUNTER.next_serial(),
            time: 4000,
        },
    );
    pointer.button(
        &mut h.state,
        &ButtonEvent {
            button: 0x111, // BTN_RIGHT
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: 4010,
        },
    );
    pointer.frame(&mut h.state);
    h.state.frame_menu_open()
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

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
    (p.red(), p.green(), p.blue(), p.alpha())
}

/// Drive a panel press directly — the same call `on_pointer_button`
/// makes for a real device event. Seat-level injection of panel clicks
/// is the known device gap (see AGENTS.md unverified list).
fn panel_click(h: &mut Harness, x: f64, y: f64) -> bool {
    h.state.panel_button_press(Point::from((x, y)))
}

#[test]
fn panel_renders_on_top_and_desktop_shows_right_of_it() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let c = h.spawn_client_opts("panelwin", 320, 240, 30, true);
    let w = wait_for_buffered_window(&mut h, "panelwin");
    h.state.space.map_element(w.clone(), Point::from((200, 200)), true);

    let pm = h.state.render_offscreen(1024, 768);
    // Panel body silver below the toolchest/desk blocks.
    assert_eq!(
        px(&pm, 110, 310),
        (
            aiiro_theme::PANEL_FACE[0],
            aiiro_theme::PANEL_FACE[1],
            aiiro_theme::PANEL_FACE[2],
            255
        ),
        "panel body must be the silver face"
    );
    // Desktop right of the panel.
    let [r, g, b] = aiiro_theme::DESKTOP;
    assert_eq!(px(&pm, 900, 700), (r, g, b, 255), "desktop right of panel");
    // A window mapped at x=100 must NOT paint over the panel (always-on-top).
    h.state.space.map_element(w.clone(), Point::from((100, 200)), true);
    let pm = h.state.render_offscreen(1024, 768);
    assert_eq!(
        px(&pm, 110, 310),
        (
            aiiro_theme::PANEL_FACE[0],
            aiiro_theme::PANEL_FACE[1],
            aiiro_theme::PANEL_FACE[2],
            255
        ),
        "panel must paint above windows"
    );
    let mut c = c;
    let _ = c.kill();
    let _ = c.wait();
}

#[test]
fn toolchest_click_opens_menu_desk_click_switches() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let layout = PanelLayout::new(h.state.desk_count, 0);

    // "Desktop" (first item row) opens the Toolchest menu.
    let row_y = layout.toolchest_y + PANEL_ROW_H + PANEL_ROW_H / 2;
    assert!(panel_click(&mut h, 59.0, row_y as f64), "panel must consume the press");
    assert!(h.state.frame_menu_open(), "toolchest click must open a menu");
    {
        let m = h.state.frame_menu.borrow();
        let m = m.as_ref().unwrap();
        assert_eq!(m.kind, aiiro::shell::MenuKind::Toolchest);
        assert!(m.window.is_none(), "toolchest menu has no window");
        assert_eq!(m.items[0].label, "Access Files");
        assert!(m.items[0].checked, "Access Files shows the measured check");
    }
    // Escape closes it.
    h.state.menu_key(Keysym::Escape, true);
    assert!(!h.state.frame_menu_open());

    // Desk 2 button switches desks.
    let by = layout.desks_y + PANEL_ROW_H + 2 * (PANEL_ROW_H + 4) + PANEL_ROW_H / 2;
    panel_click(&mut h, 59.0, by as f64);
    assert_eq!(h.state.current_desk, 2, "desk button must switch desks");
    // And the render shows desk 2 selected (reverse-video button).
    let pm = h.state.render_offscreen(1024, 768);
    assert_eq!(
        px(&pm, PANEL_W - 24, by),
        (0, 0, 0, 255),
        "selected desk button is reverse video"
    );
}

#[test]
fn iconified_window_shows_panel_icon_and_click_restores() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    let c = h.spawn_client_opts("iconize", 320, 240, 30, true);
    let w = wait_for_buffered_window(&mut h, "iconize");
    h.state.space.map_element(w.clone(), Point::from((300, 300)), true);

    // Minimize via the frame menu.
    assert!(right_click_header(&mut h, &w, 100.0));
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Down, true);
    h.state.menu_key(Keysym::Return, true);
    assert!(!h.state.space.elements().any(|x| x == &w));
    assert_eq!(h.state.minimized_windows.len(), 1);

    // The panel shows one icon row.
    let layout = PanelLayout::new(h.state.desk_count, 1);
    let icon_y = layout.icons_y + PANEL_ROW_H + PANEL_ROW_H / 2;
    let pm = h.state.render_offscreen(1024, 768);
    let has_ink = (14..100).any(|x| {
        let (r, g, b, a) = px(&pm, x, icon_y);
        a > 128 && r < 60 && g < 60 && b < 60
    });
    assert!(has_ink, "iconified window must paint a titled row on the panel");

    // Clicking the icon restores it (the 4DWM restore path).
    panel_click(&mut h, 59.0, icon_y as f64);
    assert!(
        h.state.space.elements().any(|x| x == &w),
        "panel icon click must restore the window"
    );
    assert!(h.state.minimized_windows.is_empty());
    let mut c = c;
    let _ = c.kill();
    let _ = c.wait();
}

#[test]
fn toolchest_item_launches_its_configured_app() {
    skip_if_system_lib!();
    let mut h = Harness::boot();
    // The Help toolchest item's single entry is "Help Browser"; point it
    // at our testclient so the launch is observable end to end.
    let exe = common::sibling_binary("aiiro-testclient");
    std::env::set_var(
        "AIIRO_CMD_HELP_BROWSER",
        format!("{} --title toolchestapp --width 200 --height 150 --lifetime-secs 40 --ssd", exe.display()),
    );

    let layout = PanelLayout::new(h.state.desk_count, 0);
    let help_row = layout.toolchest_y + PANEL_ROW_H + 5 * PANEL_ROW_H + PANEL_ROW_H / 2;
    panel_click(&mut h, 59.0, help_row as f64);
    assert!(h.state.frame_menu_open());
    h.state.menu_key(Keysym::Return, true); // activate "Help Browser"

    h.pump_until(Duration::from_secs(15), |h| {
        h.state.space.elements().any(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::wayland::compositor::with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .map(|d| d.lock().unwrap().title.as_deref() == Some("toolchestapp"))
                        .unwrap_or(false)
                })
            })
        })
    });
    assert!(
        h.state.space.elements().any(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::wayland::compositor::with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .map(|d| d.lock().unwrap().title.as_deref() == Some("toolchestapp"))
                        .unwrap_or(false)
                })
            })
        }),
        "toolchest activation must launch the AIIRO_CMD_* app on our socket"
    );
    std::env::remove_var("AIIRO_CMD_HELP_BROWSER");
}
