//! Frame menu — the canonical 4DWM interaction: click the frame, get
//! Move / Size / Minimize / Maximize / Shade / Stick / Above / Below /
//! Close.
//!
//! The menu is compositor-owned state (no client surface): the offscreen
//! renderer paints it with `aiiro_theme::draw_menu`, and input routing
//! consults it ahead of normal dispatch (the menu is modal while open —
//! keys and pointer events go to the menu, never the window underneath).
//!
//! Activation is on button RELEASE (the pointer press that opened the
//! menu must not also select an item). Keyboard: Up/Down move, Return
//! activates, Escape dismisses.

use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;

use smithay::wayland::shell::xdg::XdgShellHandler;

use smithay::utils::{Logical, Point, Size};

use smithay::{
    desktop::WindowSurface,
    input::keyboard::Keysym,
    utils::{IsAlive, SERIAL_COUNTER},
};

use super::WindowElement;
use crate::state::{AnvilState, Backend};

/// The open frame menu (at most one at a time — 4DWM had no stacked menus).
#[derive(Debug, Clone)]
pub struct FrameMenuState {
    /// Which menu this is: frame actions target `window`; the Toolchest
    /// menu has no window (its items launch apps — Phase 6).
    pub kind: MenuKind,
    pub window: Option<WindowElement>,
    pub items: Vec<aiiro_theme::MenuItem>,
    pub selected: usize,
    /// Top-left of the menu in global logical coordinates.
    pub pos: Point<f64, Logical>,
    pub width: u32,
    pub height: u32,
}



/// The client-set toplevel title (xdg role data).
fn window_title_of(window: &WindowElement) -> String {
    let Some(surface) = window.0.toplevel().map(|t| t.wl_surface().clone()) else {
        return String::new();
    };
    smithay::wayland::compositor::with_states(&surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .map(|d| d.lock().unwrap().title.clone())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// BTN_RIGHT (Linux input-event-codes).
pub const BTN_RIGHT: u32 = 273;

/// Open-menu provenance (drives activation semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Frame,
    Toolchest,
}

/// Which 4DWM interactive grab is running (activated from the frame
/// menu; pointer motion AND arrow keys drive it — the "very 4DWM must
/// feel right" item from PLAN §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrabKind {
    Move,
    Size,
}

/// Compositor-side interactive grab started by the frame menu's Move /
/// Size. Unlike the Super+drag grabs this is NOT a pointer grab: 4DWM's
/// menu-driven Move/Size is modal keyboard+pointer interaction that
/// begins without a fresh button serial (keyboard Enter activates the
/// menu item), so we run it from compositor state instead.
///
/// Motion: the window follows the pointer delta. Arrows nudge (1 px,
/// Shift+arrow 10 px). Enter or a click confirms; Escape restores the
/// original geometry.
#[derive(Debug, Clone)]
pub struct InteractiveGrab {
    pub window: WindowElement,
    pub kind: GrabKind,
    pub pointer_origin: Point<f64, Logical>,
    pub start_loc: Point<i32, Logical>,
    pub start_size: Size<i32, Logical>,
    /// Accumulated arrow-key deltas. MUST live here, not in the
    /// toplevel's `current_state`: that only advances on client ACK, so
    /// consecutive arrow presses before a pump collapsed onto each other
    /// (5 presses produced one 10-px step).
    pub arrow_dx: i32,
    pub arrow_dy: i32,
}

/// Arrow step in pixels (4DWM nudged by one pixel; Shift is our
/// documented coarse step — no reference for the coarse value).
pub const GRAB_STEP: i32 = 1;
pub const GRAB_STEP_COARSE: i32 = 10;

impl<BackendData: Backend + 'static> AnvilState<BackendData> {
    /// Open the frame menu for `window` with its top-left at `at`
    /// (clamped into the output the pointer is on). Re-opening replaces
    /// any currently open menu.
    pub fn open_frame_menu(&mut self, window: &WindowElement, at: Point<f64, Logical>) {
        let mut items = aiiro_theme::frame_menu_items();
        // The Stick toggle reflects current window state (measured: the
        // Toolchest shows ✓ on active toggles).
        let stuck = window.decoration_state().stuck;
        if let Some(stick) = items.iter_mut().find(|i| i.label == "Stick") {
            stick.checked = stuck;
        }

        let widest = items
            .iter()
            .map(|i| aiiro_theme::measure_text(&i.label, aiiro_theme::MENU_PX))
            .fold(0f32, f32::max);
        let (width, height) = aiiro_theme::menu_size(&items, widest);

        // Clamp into the output under the pointer so the menu is never
        // partially off-screen (4DWM menus could not leave the screen).
        let mut pos = at;
        if let Some(output) = self.space.outputs().find(|o| {
            self.space
                .output_geometry(o)
                .is_some_and(|g| g.contains(at.to_i32_round()))
        }) {
            if let Some(g) = self.space.output_geometry(output) {
                let right = g.loc.x as f64 + g.size.w as f64;
                let bottom = g.loc.y as f64 + g.size.h as f64;
                pos.x = pos.x.min(right - width as f64).max(g.loc.x as f64);
                pos.y = pos.y.min(bottom - height as f64).max(g.loc.y as f64);
            }
        }

        *self.frame_menu.borrow_mut() = Some(FrameMenuState {
            kind: MenuKind::Frame,
            window: Some(window.clone()),
            items,
            selected: 0,
            pos,
            width,
            height,
        });
        tracing::debug!(?pos, width, height, "frame menu opened");
    }

    /// Open the Toolchest menu for item `idx` at `at` (measured items;
    /// actions are Phase 6 app launches).
    pub fn open_toolchest_menu(&mut self, idx: usize, at: Point<f64, Logical>) {
        let Some(label) = aiiro_theme::toolchest_items().get(idx).copied() else {
            return;
        };
        let items: Vec<aiiro_theme::MenuItem> = match label {
            "Desktop" => vec![
                aiiro_theme::MenuItem::item("Access Files").with_check(),
                aiiro_theme::MenuItem::item("Shared Resources").with_check(),
                aiiro_theme::MenuItem::item("Customize").with_submenu(),
                aiiro_theme::MenuItem::separator("Group"),
                aiiro_theme::MenuItem::item("Wallpaper"),
                aiiro_theme::MenuItem::item("Background"),
                aiiro_theme::MenuItem::item("Color Schemes"),
                aiiro_theme::MenuItem::item("Screen Saver"),
            ],
            "Selected" => vec![
                aiiro_theme::MenuItem::item("Extra Docs"),
                aiiro_theme::MenuItem::item("Empty Dumpster"),
                aiiro_theme::MenuItem::item("Eject Media"),
                aiiro_theme::MenuItem::separator("Actions"),
                aiiro_theme::MenuItem::item("Lay Out"),
            ],
            "Internet" => vec![
                aiiro_theme::MenuItem::item("Web Browser"),
                aiiro_theme::MenuItem::item("Mail"),
                aiiro_theme::MenuItem::item("Conferencing"),
            ],
            "Find" => vec![
                aiiro_theme::MenuItem::item("File Find"),
                aiiro_theme::MenuItem::item("Man Page Browser"),
            ],
            "System" => vec![
                aiiro_theme::MenuItem::item("Performance Monitor"),
                aiiro_theme::MenuItem::item("Style Manager"),
                aiiro_theme::MenuItem::item("Tool Manager"),
                aiiro_theme::MenuItem::separator("Session"),
                aiiro_theme::MenuItem::item("Lock Display"),
                aiiro_theme::MenuItem::item("Shutdown"),
            ],
            "Help" => vec![aiiro_theme::MenuItem::item("Help Browser")],
            _ => vec![aiiro_theme::MenuItem::item(label)],
        };
        let widest = items
            .iter()
            .map(|i| aiiro_theme::measure_text(&i.label, aiiro_theme::MENU_PX))
            .fold(0f32, f32::max);
        let (width, height) = aiiro_theme::menu_size(&items, widest);
        *self.frame_menu.borrow_mut() = Some(FrameMenuState {
            kind: MenuKind::Toolchest,
            window: None,
            items,
            selected: 0,
            pos: at,
            width,
            height,
        });
    }

    /// Command line for a Toolchest menu item: `config.toml`
    /// `[toolchest.commands]` first, then the `AIIRO_CMD_*` env
    /// override (nested tier + quick hacks), then None (honest no-op).
    fn toolchest_command_for(&self, label: &str) -> Option<String> {
        let key = crate::config::command_key(label);
        let from_config = self
            .config
            .borrow()
            .toolchest
            .commands
            .get(&key)
            .cloned()
            .filter(|v| !v.trim().is_empty());
        from_config.or_else(|| {
            std::env::var(format!("AIIRO_CMD_{key}"))
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
    }

    /// Spawn a Toolchest app with the compositor's socket in its env.
    fn launch_toolchest_app(&mut self, cmd: &str) {
        tracing::info!(cmd, "toolchest launch");
        let envs = self
            .socket_name
            .clone()
            .map(|v| ("WAYLAND_DISPLAY", v))
            .into_iter()
            .chain(
                self.runtime_dir
                    .as_ref()
                    .map(|d| ("XDG_RUNTIME_DIR", d.display().to_string())),
            )
            .collect::<Vec<_>>();
        if let Err(e) = std::process::Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .envs(envs)
            .spawn()
        {
            tracing::warn!(cmd, err = %e, "toolchest launch failed");
        }
    }

    /// Pointer press inside the panel strip: act on the hit region.
    /// Returns true when the panel consumed the event.
    pub fn panel_button_press(&mut self, loc: Point<f64, Logical>) -> bool {
        if !self.panel_enabled || loc.x < 0.0 || loc.x >= aiiro_theme::PANEL_W as f64 {
            return false;
        }
        let icons: Vec<String> = self
            .minimized_windows
            .iter()
            .map(window_title_of)
            .collect();
        let Some(hit) = aiiro_theme::hit_test_panel(
            loc.x.max(0.0) as u32,
            loc.y.max(0.0) as u32,
            self.desk_count,
            icons.len(),
        ) else {
            return true; // inside the strip but no actionable region: consume
        };
        match hit {
            aiiro_theme::PanelHit::Toolchest(idx) => {
                self.open_toolchest_menu(idx, loc);
            }
            aiiro_theme::PanelHit::Desk(d) => {
                self.switch_desk(d);
            }
            aiiro_theme::PanelHit::Icon(i) => {
                if i < self.minimized_windows.len() {
                    self.restore_minimized_index(i);
                }
            }
        }
        true
    }

    pub fn frame_menu_open(&self) -> bool {
        self.frame_menu.borrow().is_some()
    }

    pub fn close_frame_menu(&mut self) {
        *self.frame_menu.borrow_mut() = None;
    }

    /// Pointer motion while the menu is open: update the selected row.
    /// Returns true when the event was consumed by the menu.
    pub fn menu_pointer_motion(&mut self, loc: Point<f64, Logical>) -> bool {
        let mut borrow = self.frame_menu.borrow_mut();
        let Some(menu) = borrow.as_mut() else {
            return false;
        };
        if let Some(idx) = aiiro_theme::hit_test_menu(menu.items.len(), (loc.x - menu.pos.x).max(0.0) as u32, (loc.y - menu.pos.y).max(0.0) as u32, menu.width) {
            if menu.items[idx].enabled {
                menu.selected = idx;
            }
        }
        true
    }

    /// Button release while the menu is open: release inside selects the
    /// row under the pointer; release outside dismisses (Motif-style).
    /// Returns true when the event was consumed.
    pub fn menu_button_release(&mut self, loc: Point<f64, Logical>) -> bool {
        let Some(menu) = self.frame_menu.borrow().clone() else {
            return false;
        };
        let local_x = (loc.x - menu.pos.x).max(0.0) as u32;
        let local_y = (loc.y - menu.pos.y).max(0.0) as u32;
        let inside = loc.x >= menu.pos.x
            && loc.y >= menu.pos.y
            && local_x < menu.width
            && local_y < menu.height;
        self.close_frame_menu();
        if inside {
            // Select the row under the pointer, falling back to the
            // keyboard-selected row when released over a separator.
            let idx = aiiro_theme::hit_test_menu(menu.items.len(), local_x, local_y, menu.width)
                .filter(|i| menu.items[*i].enabled)
                .unwrap_or(menu.selected);
            self.activate_menu(&menu, &menu.items[idx].label);
        }
        true
    }

    /// Key event while the menu is open. The menu is modal: every key is
    /// consumed; only these act. Returns true when consumed (always, when
    /// a menu is open).
    pub fn menu_key(&mut self, keysym: Keysym, pressed: bool) -> bool {
        if self.frame_menu.borrow().is_none() {
            return false;
        }
        if !pressed {
            return true; // swallow releases too
        }
        match keysym {
            Keysym::Up => self.menu_move_selection(-1),
            Keysym::Down => self.menu_move_selection(1),
            Keysym::Return | Keysym::KP_Enter => {
                let Some(menu) = self.frame_menu.borrow().clone() else {
                    return true;
                };
                self.close_frame_menu();
                self.activate_menu(&menu, &menu.items[menu.selected].label);
            }
            Keysym::Escape => self.close_frame_menu(),
            _ => {} // modal: swallowed
        }
        true
    }

    fn menu_move_selection(&mut self, delta: i32) {
        let mut borrow = self.frame_menu.borrow_mut();
        let Some(menu) = borrow.as_mut() else { return };
        let n = menu.items.len() as i32;
        let mut idx = menu.selected as i32;
        // Skip separators and disabled rows in the movement direction.
        for _ in 0..n {
            idx = (idx + delta + n) % n;
            if menu.items[idx as usize].enabled {
                break;
            }
        }
        menu.selected = idx as usize;
    }

    /// Dispatch a menu activation by provenance.
    fn activate_menu(&mut self, menu: &FrameMenuState, label: &str) {
        match menu.kind {
            MenuKind::Toolchest => {
                // Phase 6: launch the command configured for this item.
                // No default apps are baked in (this box has none of the
                // era's); AIIRO_CMD_<LABEL> (upper snake, non-alnum -> _)
                // sets the command line, run via `sh -c` with
                // WAYLAND_DISPLAY set. Unset -> honest no-op.
                if let Some(cmd) = self.toolchest_command_for(label) {
                    self.launch_toolchest_app(&cmd);
                } else {
                    tracing::debug!(label, "toolchest item has no AIIRO_CMD_* binding");
                }
            }
            MenuKind::Frame => {
                if let Some(window) = &menu.window {
                    self.activate_menu_item(window, label);
                }
            }
        }
    }

    /// Run one frame-menu action on `window`. Labels are the stable
    /// identifiers (from `aiiro_theme::frame_menu_items`).
    pub fn activate_menu_item(&mut self, window: &WindowElement, label: &str) {
        match label {
            "Close" => match window.0.underlying_surface() {
                WindowSurface::Wayland(toplevel) => toplevel.send_close(),
                #[cfg(feature = "xwayland")]
                WindowSurface::X11(surface) => {
                    let _ = surface.close();
                }
            },
            "Minimize" => {
                // Unmaps the window; the Front Panel (Phase 5) restores
                // it, as in 4DWM (minimized windows iconify to the panel).
                // Until then, Super+Shift+Tab is the documented stopgap.
                let loc = self.space.element_location(window);
                self.space.unmap_elem(window);
                self.minimize_seq += 1;
                let seq = self.minimize_seq;
                let mut state = window.decoration_state();
                state.minimized = true;
                state.minimized_loc = loc;
                state.minimized_at = seq;
                // The Space only holds MAPPED windows; iconified ones
                // live in this list until restored (or reaped when dead).
                self.minimized_windows.retain(|w| w.alive());
                self.minimized_windows.push(window.clone());
            }
            "Maximize" => {
                if let Some(toplevel) = window.0.toplevel() {
                    let maximized = toplevel
                        .current_state()
                        .states
                        .contains(xdg_toplevel::State::Maximized);
                    if maximized {
                        // Mirrors XdgShellHandler::unmaximize_request (a
                        // trait method, not callable from here).
                        toplevel.with_pending_state(|state| {
                            state.states.unset(xdg_toplevel::State::Maximized);
                            state.size = None;
                        });
                        toplevel.send_pending_configure();
                    } else {
                        self.maximize_request(toplevel.clone());
                    }
                }
            }
            "Shade" => {
                let mut state = window.decoration_state();
                state.shaded = !state.shaded;
            }
            "Stick" => {
                // State-only until workspaces exist (Phase 4); the frame
                // menu's ✓ already reflects it.
                let mut state = window.decoration_state();
                state.stuck = !state.stuck;
            }
            // Smithay sorts Space elements by Window z_index (default
            // RenderZindex::Shell = 30); override_z_index is the lever.
            "Above" => {
                window.0.override_z_index(31);
                self.space.raise_element(window, false);
                window.decoration_state().below = false;
                window.decoration_state().above = true;
            }
            "Below" => {
                window.0.override_z_index(29);
                // Space only sorts on insert — remove+insert (raise_element)
                // is the re-sort lever; the new z_index sinks it.
                self.space.raise_element(window, false);
                window.decoration_state().above = false;
                window.decoration_state().below = true;
            }
            "Move" => self.start_interactive_grab(window, GrabKind::Move),
            "Size" => self.start_interactive_grab(window, GrabKind::Size),
            other => tracing::debug!(other, "unknown frame menu item"),
        }
        // Move keyboard focus to the next visible window if the target
        // just went away (Close/Minimize), then ask for a repaint.
        // Unmapped windows leave the Space entirely (Space::unmap_elem).
        if !self.space.elements().any(|w| w == window) {
            if let Some(kb) = self.seat.get_keyboard() {
                let next = self
                    .space
                    .elements()
                    .rev()
                    .find(|w| !w.decoration_state().minimized)
                    .map(|w| crate::focus::KeyboardFocusTarget::Window(w.0.clone()));
                kb.set_focus(self, next, SERIAL_COUNTER.next_serial());
            }
        }
        crate::shell::fixup_positions(&mut self.space, self.pointer.current_location());
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
    }

    /// Keyboard access to the frame menu (no mouse): open it on the
    /// keyboard-focused window, anchored under its header bar.
    /// ORIGINAL convenience in the Motif idiom (Alt+space system menu) —
    /// no 4DWM reference shows a keyboard-triggered frame menu.
    pub fn open_frame_menu_for_focused(&mut self) {
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|kb| kb.current_focus())
            .and_then(|t| match t {
                crate::focus::KeyboardFocusTarget::Window(w) => {
                    self.space.elements().find(|e| e.0 == w).cloned()
                }
                _ => None,
            });
        if let Some(window) = focused {
            let Some(loc) = self.space.element_location(&window) else {
                return;
            };
            let at = Point::from((
                loc.x as f64,
                (loc.y - aiiro_theme::TOP_CHROME as i32 + aiiro_theme::HEADER_H as i32) as f64,
            ));
            self.open_frame_menu(&window, at);
        }
    }

    /// Restore a specific iconified window (panel icon click).
    pub fn restore_minimized_index(&mut self, idx: usize) {
        if idx >= self.minimized_windows.len() {
            return;
        }
        let window = self.minimized_windows.remove(idx);
        self.map_restored_window(window);
    }

    /// Restore the most recently minimized window (Super+Shift+Tab
    /// stopgap until the Phase-5 Front Panel; 4DWM restored via panel
    /// icon, which this box has no reference replacement for).
    pub fn restore_minimized(&mut self) {
        // Collect minimized windows from the whole desktop: minimized
        // windows are UNMAPPED, so they are not in the Space — they are
        // reachable only through the shell's window list. The Space's
        // elements() misses them; use the keyboard-focusable registry
        // via space + user_data sweep on every known window instead.
        self.minimized_windows.retain(|w| w.alive());
        let mut best: Option<(u64, usize)> = None;
        for (i, window) in self.minimized_windows.iter().enumerate() {
            let at = window.decoration_state().minimized_at;
            match &best {
                Some((prev, _)) if *prev >= at => {}
                _ => best = Some((at, i)),
            }
        }
        if let Some((_, idx)) = best {
            let window = self.minimized_windows.remove(idx);
            self.map_restored_window(window);
        }
    }

    /// Shared restore mechanics: un-flag, jump to the window's desk,
    /// re-map at its saved location, focus it.
    fn map_restored_window(&mut self, window: WindowElement) {
            let loc = window
                .decoration_state()
                .minimized_loc
                .unwrap_or_else(|| Point::from((100, 100)));
            let target_desk = {
                let mut state = window.decoration_state();
                state.minimized = false;
                state.minimized_loc = None;
                state.desk
            };
            // 4DWM panel-restore jumps to the window's desk (the panel
            // switcher follows the icon's desk).
            if !window.decoration_state().stuck && target_desk != self.current_desk {
                self.current_desk = target_desk;
            }
            self.space.map_element(window.clone(), loc, true);
            if let Some(kb) = self.seat.get_keyboard() {
                kb.set_focus(
                    self,
                    Some(crate::focus::KeyboardFocusTarget::Window(window.0.clone())),
                    SERIAL_COUNTER.next_serial(),
                );
            }
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
    }

    // -- Interactive Move / Size (4DWM menu-driven grabs) ----------------

    /// Start the modal Move or Size grab on `window`. `pointer_origin` is
    /// the current pointer position (call OUTSIDE pointer-target
    /// dispatch — see the pointer-dispatch scars in AGENTS.md).
    pub fn start_interactive_grab(&mut self, window: &WindowElement, kind: GrabKind) {
        let Some(loc) = self.space.element_location(window) else {
            return;
        };
        let size = window.0.geometry().size;
        self.interactive_grab = Some(InteractiveGrab {
            window: window.clone(),
            kind,
            pointer_origin: self.pointer.current_location(),
            start_loc: loc,
            start_size: size,
            arrow_dx: 0,
            arrow_dy: 0,
        });
        tracing::debug!(?kind, "interactive grab started");
    }

    /// Pointer motion during an interactive grab: the window follows the
    /// delta. Returns true when the event was consumed.
    pub fn interactive_grab_motion(&mut self, loc: Point<f64, Logical>) -> bool {
        let Some(grab) = self.interactive_grab.clone() else {
            return false;
        };
        let dx = (loc.x - grab.pointer_origin.x).round() as i32 + grab.arrow_dx;
        let dy = (loc.y - grab.pointer_origin.y).round() as i32 + grab.arrow_dy;
        match grab.kind {
            GrabKind::Move => {
                let new_loc = Point::from((grab.start_loc.x + dx, grab.start_loc.y + dy));
                self.space.map_element(grab.window.clone(), new_loc, false);
            }
            GrabKind::Size => {
                self.grab_resize(&grab, dx, dy);
            }
        }
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
        true
    }

    /// Key during an interactive grab. Modal: every key is consumed.
    /// Arrows nudge (1 px, Shift 10 px), Enter confirms, Escape cancels.
    pub fn interactive_grab_key(&mut self, keysym: Keysym, shift: bool, pressed: bool) -> bool {
        if self.interactive_grab.is_none() {
            return false;
        }
        if !pressed {
            return true;
        }
        let step = if shift { GRAB_STEP_COARSE } else { GRAB_STEP };
        let (dx, dy) = match keysym {
            Keysym::Left => (-step, 0),
            Keysym::Right => (step, 0),
            Keysym::Up => (0, -step),
            Keysym::Down => (0, step),
            Keysym::Return | Keysym::KP_Enter => {
                self.interactive_grab = None;
                return true;
            }
            Keysym::Escape => return self.finish_interactive_grab(true),
            _ => (0, 0), // modal: swallowed
        };
        if dx != 0 || dy != 0 {
            let grab = self.interactive_grab.as_mut().expect("checked above");
            grab.arrow_dx += dx;
            grab.arrow_dy += dy;
            let (adx, ady) = (grab.arrow_dx, grab.arrow_dy);
            let kind = grab.kind;
            let window = grab.window.clone();
            match kind {
                GrabKind::Move => {
                    let new_loc = Point::from((grab.start_loc.x + adx, grab.start_loc.y + ady));
                    self.space.map_element(window, new_loc, false);
                }
                GrabKind::Size => {
                    let Some(toplevel) = window.0.toplevel() else {
                        return true;
                    };
                    let new_size =
                        Size::from(((grab.start_size.w + adx).max(50), (grab.start_size.h + ady).max(50)));
                    toplevel.with_pending_state(|state| {
                        state.size = Some(new_size);
                    });
                    toplevel.send_pending_configure();
                }
            }
            for output in self.space.outputs().cloned().collect::<Vec<_>>() {
                self.backend_data.reset_buffers(&output);
            }
        }
        true
    }

    /// Button press during an interactive grab confirms it (4DWM: click
    /// to drop). Returns true when consumed.
    pub fn interactive_grab_button(&mut self) -> bool {
        if self.interactive_grab.is_some() {
            self.interactive_grab = None;
            return true;
        }
        false
    }

    /// Cancel: restore the geometry captured at grab start.
    fn finish_interactive_grab(&mut self, cancel: bool) -> bool {
        let Some(grab) = self.interactive_grab.take() else {
            return false;
        };
        if cancel {
            match grab.kind {
                GrabKind::Move => {
                    self.space.map_element(grab.window.clone(), grab.start_loc, false);
                }
                GrabKind::Size => {
                    if let Some(toplevel) = grab.window.0.toplevel() {
                        toplevel.with_pending_state(|state| {
                            state.size = Some(grab.start_size);
                        });
                        toplevel.send_pending_configure();
                    }
                }
            }
        }
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
        true
    }

    /// Size grab: bottom-right corner follows the pointer delta from the
    /// grab origin (4DWM's corner-grip semantics, like Super+right-drag).
    fn grab_resize(&mut self, grab: &InteractiveGrab, dx: i32, dy: i32) {
        let Some(toplevel) = grab.window.0.toplevel() else {
            return;
        };
        let new_size = Size::from((
            (grab.start_size.w + dx).max(50),
            (grab.start_size.h + dy).max(50),
        ));
        toplevel.with_pending_state(|state| {
            state.size = Some(new_size);
        });
        toplevel.send_pending_configure();
    }

}
