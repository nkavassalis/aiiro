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

use smithay::{
    desktop::WindowSurface,
    input::keyboard::Keysym,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use super::WindowElement;
use crate::state::{AnvilState, Backend};

/// The open frame menu (at most one at a time — 4DWM had no stacked menus).
#[derive(Debug, Clone)]
pub struct FrameMenuState {
    pub window: WindowElement,
    pub items: Vec<aiiro_theme::MenuItem>,
    pub selected: usize,
    /// Top-left of the menu in global logical coordinates.
    pub pos: Point<f64, Logical>,
    pub width: u32,
    pub height: u32,
}

/// BTN_RIGHT (Linux input-event-codes).
pub const BTN_RIGHT: u32 = 273;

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
            window: window.clone(),
            items,
            selected: 0,
            pos,
            width,
            height,
        });
        tracing::debug!(?pos, width, height, "frame menu opened");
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
            self.activate_menu_item(&menu.window, &menu.items[idx].label);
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
                self.activate_menu_item(&menu.window, &menu.items[menu.selected].label);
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
                self.space.unmap_elem(window);
                window.decoration_state().minimized = true;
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
            "Move" | "Size" => {
                // Interactive pointer/arrow grabs are the next commit on
                // this branch (4DWM's signature interaction).
                tracing::debug!(label, "frame menu action not yet implemented");
            }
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
}
