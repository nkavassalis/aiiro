//! CPU-side scene rendering with tiny-skia — the Phase-1 "first real pixels"
//! path and the harness every Phase-2 fidelity/pixel test builds on.
//!
//! This box has no GPU (`/dev/dri` absent) and Xvfb offers no DRI3, so the
//! GL backends cannot run nested here. Rather than fake it, the nested test
//! tier renders the *same scene* (space windows + SSD chrome) into a
//! `tiny_skia::Pixmap` straight from client shm buffers. The GL renderer in
//! `render.rs` is what runs on real hardware (Phase 7); this module is the
//! deterministic, unit-testable reference.
//!
//! Buffer format note: client shm `Argb8888` is a native-endian `0xAARRGGBB`
//! word — little-endian bytes are B,G,R,A. tiny-skia wants premultiplied
//! RGBA bytes. We only accept opaque buffers for now (alpha forced to 255),
//! so no premultiplication is needed.

use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::WindowSurface,
    reexports::wayland_server::protocol::wl_shm,
    wayland::{compositor::with_states, shm::with_buffer_contents},
};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use crate::focus::KeyboardFocusTarget;
use crate::shell::WindowElement;
use crate::state::Backend;
use crate::AnvilState;

/// 4DWM default desktop — steel blue `#4C719E`, measured from the IRIX
/// reference screenshot. Single source of truth: `aiiro_theme::DESKTOP`.
pub fn desktop_rgb() -> [u8; 3] {
    aiiro_theme::DESKTOP
}

fn desktop_color() -> Color {
    let [r, g, b] = aiiro_theme::DESKTOP;
    Color::from_rgba8(r, g, b, 255)
}

/// Decode one window's current client buffer into a Pixmap, or `None` if
/// the surface has no buffer / an unsupported format.
fn surface_pixmap(window: &WindowElement) -> Option<Pixmap> {
    // Canonical source: RendererSurfaceState, keyed by the surface's
    // CURRENT wl_surface resource (toplevel.wl_surface()). Note the
    // double-buffering scar (2026-12-14): `window.0.wl_surface()` is the
    // *pending* handle — a client that commits twice (attach-less commit,
    // then attach+commit) gets a fresh current WlSurface resource, and the
    // old handle's surface data is dead (stale RendererSurfaceState, no
    // buffer). Always go through toplevel().wl_surface() for current state.
    let surface = match window.0.underlying_surface() {
        WindowSurface::Wayland(toplevel) => toplevel.wl_surface(),
        // X11 surfaces: Phase 6 — their contents are X shm/pixmaps, not wl
        // buffers; deliberately unhandled here.
        #[cfg(feature = "xwayland")]
        WindowSurface::X11(_) => return None,
    };
    let buffer = with_renderer_surface_state(surface, |state| state.buffer().cloned()).flatten()?;
    with_buffer_contents(&buffer, |ptr, len, data| {
        let (w, h, stride) = (data.width as usize, data.height as usize, data.stride as usize);
        if data.format != wl_shm::Format::Argb8888 {
            return None;
        }
        if w == 0 || h == 0 || len < (h - 1) * stride + w * 4 {
            return None;
        }
        let mut pm = Pixmap::new(w as u32, h as u32)?;
        for y in 0..h {
            for x in 0..w {
                let src = unsafe { ptr.add(y * stride + x * 4) };
                // ARGB8888 little-endian memory order: [B, G, R, A]
                let (b, g, r) = (unsafe { *src }, unsafe { *src.add(1) }, unsafe { *src.add(2) });
                // alpha forced opaque (255) ⇒ premultiplied == straight
                pm.pixels_mut()[y * w + x] =
                    PremultipliedColorU8::from_rgba(r, g, b, 255).expect("opaque is valid");
            }
        }
        Some(pm)
    })
    .ok()
    .flatten()
}

/// The client-set toplevel title (xdg role data), for the SSD title bar.
fn window_title(window: &WindowElement) -> String {
    let Some(surface) = window.0.toplevel().map(|t| t.wl_surface().clone()) else {
        return String::new();
    };
    with_states(&surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .map(|d| d.lock().unwrap().title.clone())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

impl<BackendData: Backend + 'static> AnvilState<BackendData> {
    /// Render the current scene (desktop fill + every mapped window, back
    /// to front, framed by the 4DWM theme where SSD is active) into a
    /// fresh Pixmap. Pure: touches no backend state, safe to call from
    /// tests.
    pub fn render_offscreen(&self, width: u32, height: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(width, height).expect("valid size");
        pixmap.fill(desktop_color());

        let focused: Option<smithay::desktop::Window> = self
            .seat
            .get_keyboard()
            .and_then(|kb| kb.current_focus())
            .and_then(|t| match t {
                KeyboardFocusTarget::Window(w) => Some(w),
                _ => None,
            });

        // space.elements() is z-order back-to-front.
        for window in self.space.elements() {
            let Some(loc) = self.space.element_location(window) else {
                continue;
            };

            // Iconified windows are not rendered (4DWM: they live on the
            // Front Panel, Phase 5). Off-desk windows neither render nor
            // hit-test (see desk_element_under).
            if window.decoration_state().minimized || !self.window_on_current_desk(window) {
                continue;
            }
            let shaded = window.decoration_state().shaded;

            if window.decoration_state().is_ssd {
                // Full 4DWM frame around the content hole, painted by
                // aiiro-theme (the single source of truth for chrome
                // pixels; hit areas derive from the same geometry).
                let content = window.0.geometry();
                // Shade (roll-up): chrome only — the client area collapses.
                let content_h = if shaded { 1 } else { content.size.h.max(1) };
                let (fw, fh) =
                    aiiro_theme::frame_size(content.size.w.max(1) as u32, content_h as u32);
                let hb = &window.decoration_state().header_bar;
                // anvil's SSD tracks two hovers; the right-hand one maps
                // to our Realize button (the frame's only right button).
                let hovered = if hb.maximize_button_hover {
                    Some(aiiro_theme::Button::Realize)
                } else {
                    None
                };
                let active = focused.as_ref().is_some_and(|w| *w == window.0);
                let state = aiiro_theme::FrameState {
                    active,
                    hovered,
                    pressed: None,
                };
                let frame = aiiro_theme::draw_frame(fw, fh, &window_title(window), &state);
                let inset = (aiiro_theme::OUTLINE_PX + aiiro_theme::BORDER_STRIP) as i32;
                pixmap.draw_pixmap(
                    loc.x - inset,
                    loc.y - aiiro_theme::TOP_CHROME as i32,
                    frame.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Nearest,
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }

            // Shaded windows show no client contents.
            if shaded {
                continue;
            }
            let Some(pix) = surface_pixmap(window) else {
                continue;
            };
            pixmap.draw_pixmap(
                loc.x,
                loc.y,
                pix.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Nearest,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }

        // The Front Panel is always on top of windows (4DWM) and below
        // menus. Iconified windows show as panel icons (the restore
        // path that replaced the Super+Shift+Tab-only stopgap).
        if self.panel_enabled {
            let icons: Vec<String> = self
                .minimized_windows
                .iter()
                .map(|w| {
                    w.0.toplevel()
                        .map(|t| {
                            let surface = t.wl_surface().clone();
                            smithay::wayland::compositor::with_states(&surface, |states| {
                                states
                                    .data_map
                                    .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                                    .map(|d| d.lock().unwrap().title.clone())
                                    .unwrap_or_default()
                            })
                            .unwrap_or_default()
                        })
                        .unwrap_or_default()
                })
                .collect();
            let panel = aiiro_theme::draw_panel(height, self.current_desk, self.desk_count, &icons);
            pixmap.draw_pixmap(
                0,
                0,
                panel.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Nearest,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }

        // The frame menu paints above everything (compositor-owned
        // overlay; aiiro-theme is the single source of its pixels).
        if let Some(menu) = self.frame_menu.borrow().as_ref() {
            let pm = aiiro_theme::draw_menu(&menu.items, menu.width, Some(menu.selected), None);
            pixmap.draw_pixmap(
                menu.pos.x as i32,
                menu.pos.y as i32,
                pm.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Nearest,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }

        pixmap
    }
}
