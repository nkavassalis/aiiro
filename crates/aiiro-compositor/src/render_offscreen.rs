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
    wayland::shm::with_buffer_contents,
};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use crate::shell::ssd::HEADER_BAR_HEIGHT;
use crate::{shell::WindowElement, state::Backend, AnvilState};

/// IRIX desktop background gray (`#989898`), the canvas every 4DWM screen
/// sat on. Used by the offscreen renderer and asserted by pixel tests.
pub const DESKTOP_GRAY: u8 = 0x98;

fn desktop_color() -> Color {
    Color::from_rgba8(DESKTOP_GRAY, DESKTOP_GRAY, DESKTOP_GRAY, 255)
}

/// The anvil SSD header tint (kept in sync with `shell/ssd.rs` BG_COLOR) so
/// offscreen and GL paths agree until the real 4DWM theme lands in Phase 2.
fn ssd_header_color() -> Color {
    Color::from_rgba8(191, 230, 199, 255)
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

impl<BackendData: Backend + 'static> AnvilState<BackendData> {
    /// Render the current scene (desktop fill + every mapped window,
    /// back-to-front, with SSD header where enabled) into a fresh Pixmap.
    /// Pure: touches no backend state, safe to call from tests.
    pub fn render_offscreen(&self, width: u32, height: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(width, height).expect("valid size");
        pixmap.fill(desktop_color());

        // space.elements() is z-order back-to-front.
        for window in self.space.elements() {
            let Some(loc) = self.space.element_location(window) else {
                continue;
            };
            let content_y = if window.decoration_state().is_ssd {
                // SSD header bar across the top of the frame, content below.
                let mut paint = tiny_skia::Paint::default();
                paint.set_color(ssd_header_color());
                pixmap.fill_rect(
                    tiny_skia::Rect::from_xywh(
                        loc.x.max(0) as f32,
                        loc.y.max(0) as f32,
                        window.0.bbox().size.w.max(0) as f32,
                        HEADER_BAR_HEIGHT as f32,
                    )
                    .unwrap(),
                    &paint,
                    Transform::identity(),
                    None,
                );
                HEADER_BAR_HEIGHT
            } else {
                0
            };

            let Some(pix) = surface_pixmap(window) else {
                continue;
            };
            pixmap.draw_pixmap(
                loc.x,
                loc.y + content_y,
                pix.as_ref(),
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
