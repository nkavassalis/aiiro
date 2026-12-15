//! config.toml: load at init + hot reload on the 1 s mtime timer.

mod common;

use common::Harness;
use std::time::Duration;

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm.pixels()[y as usize * pm.width() as usize + x as usize];
    (p.red(), p.green(), p.blue(), p.alpha())
}

#[test]
fn config_sets_desks_and_panel() {
    skip_if_system_lib!();
    let h = Harness::boot_with_config(Some(
        "[desks]\ncount = 2\n\n[panel]\nenabled = false\n",
    ));
    assert_eq!(h.state.desk_count, 2, "config must set desk_count at init");
    assert!(!h.state.panel_enabled);
    // Panel off: the left strip is desktop, not silver.
    let pm = h.state.render_offscreen(1024, 768);
    let [r, g, b] = aiiro_theme::DESKTOP;
    assert_eq!(px(&pm, 59, 310), (r, g, b, 255), "panel disabled -> desktop");
}

#[test]
fn bad_config_keeps_defaults_and_boot_survives() {
    skip_if_system_lib!();
    let h = Harness::boot_with_config(Some("this is not = = toml {{{"));
    assert_eq!(h.state.desk_count, 4, "defaults survive a bad file");
    assert!(h.state.panel_enabled);
}

#[test]
fn hot_reload_applies_desk_count() {
    skip_if_system_lib!();
    let mut h = Harness::boot_with_config(Some("[desks]\ncount = 2\n"));
    assert_eq!(h.state.desk_count, 2);
    std::fs::write(h.state.config_path.clone().unwrap(), "[desks]\ncount = 6\n").unwrap();
    h.pump_until(Duration::from_secs(8), |h| h.state.desk_count == 6);
    assert_eq!(h.state.desk_count, 6, "1 s mtime timer must hot-apply the new count");
}

#[test]
fn toolchest_command_from_config_launches() {
    skip_if_system_lib!();
    let exe = common::sibling_binary("aiiro-testclient");
    let toml = format!(
        "[toolchest.commands]\nHELP_BROWSER = \"{} --title cfglaunch --width 200 --height 150 --lifetime-secs 15 --ssd\"\n",
        exe.display()
    );
    let mut h = Harness::boot_with_config(Some(&toml));

    use aiiro_theme::{PanelLayout, PANEL_ROW_H};
    let layout = PanelLayout::new(h.state.desk_count, 0);
    let help_row = layout.toolchest_y + PANEL_ROW_H + 5 * PANEL_ROW_H + PANEL_ROW_H / 2;
    assert!(h.state.panel_button_press(smithay::utils::Point::from((59.0, help_row as f64))));
    h.state.menu_key(xkbcommon::xkb::Keysym::Return, true);

    h.pump_until(Duration::from_secs(15), |h| {
        h.state.space.elements().any(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::wayland::compositor::with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .map(|d| d.lock().unwrap().title.as_deref() == Some("cfglaunch"))
                        .unwrap_or(false)
                })
            })
        })
    });
    assert!(h
        .state
        .space
        .elements()
        .any(|w| {
            w.0.toplevel().is_some_and(|t| {
                let surface = t.wl_surface().clone();
                smithay::wayland::compositor::with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .map(|d| d.lock().unwrap().title.as_deref() == Some("cfglaunch"))
                        .unwrap_or(false)
                })
            })
        }));
}
