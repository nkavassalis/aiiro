//! aiiro-theme — 4DWM theme tokens and the server-side-decoration frame
//! painter: **pure functions to pixels**. This crate must never link
//! wayland (AGENTS.md invariant): everything here is unit-testable without
//! a compositor, and the compositor is the only consumer.
//!
//! The look is an original re-implementation of SGI 4DWM's window frames
//! (IRIX 6.x era): gray face, 3D bevels (light top/left, dark
//! bottom/right), solid raised active title bar with centered bold title,
//! 50% stippled inactive bar, small beveled square buttons that invert
//! their bevel when pressed. No SGI/IRIX assets are used or referenced by
//! bytes — the title font is TeX Gyre Heros Bold (GUST Font License,
//! bundled in `assets/`, see its license file), rasterized deterministically
//! via fontdue (no fontconfig anywhere).
//!
//! Colors are initial best-effort values; the authoritative check is the
//! side-by-side review against the gitignored `tests/reference/` crops
//! (PLAN.md §3), and the golden tests in `tests/golden/` (our own renders,
//! blessed after Nick's sign-off).

use std::sync::OnceLock;

use tiny_skia::{Pixmap, PixmapMut, PremultipliedColorU8, Rect, Transform};

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

/// IRIX face gray `#b3b3b3` — the base color of every 4DWM surface.
pub const FACE: [u8; 3] = [0xB3, 0xB3, 0xB3];
/// Bevel highlight (light source is top-left).
pub const HILITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// Bevel shadow (bottom/right).
pub const SHADOW: [u8; 3] = [0x6E, 0x6E, 0x6E];
/// The dark half of the inactive-bar 50% stipple.
pub const STIPPLE: [u8; 3] = [0x78, 0x78, 0x78];
/// Title text and button glyphs.
pub const INK: [u8; 3] = [0x00, 0x00, 0x00];
/// Button background while hovered (a touch darker than the face).
pub const HOVER_FACE: [u8; 3] = [0x98, 0x98, 0x98];

/// Outer bevel thickness on all four sides (fidelity checklist: 2px).
pub const BEVEL: u32 = 2;
/// Title-bar band height between the top and bottom outer bevels.
/// `TOP_CHROME` (= BEVEL + HEADER_H + BEVEL) must equal the compositor's
/// SSD header height so painted pixels and hit areas agree; there is a
/// cross-crate test for that (`ssd_chrome_height_matches_compositor`).
pub const HEADER_H: u32 = 28;
/// Edge length of a frame button (beveled square).
pub const BUTTON: u32 = 16;
/// Gap between adjacent frame buttons and to the header edge.
pub const BUTTON_GAP: u32 = 2;
/// Title font size in px (TeX Gyre Heros Bold).
pub const TITLE_PX: f32 = 13.0;

/// Total vertical chrome a framed window spends above its content:
/// top bevel + header band + bevel below the header.
pub const TOP_CHROME: u32 = BEVEL + HEADER_H + BEVEL;

fn pc(rgb: [u8; 3]) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255).expect("opaque is valid")
}

// ---------------------------------------------------------------------------
// Frame state / geometry
// ---------------------------------------------------------------------------

/// A frame button, left-to-right as painted: `Menu` on the left edge,
/// `Minimize Maximize Close` on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Menu,
    Minimize,
    Maximize,
    Close,
}

/// Visual state of one framed window's decoration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameState {
    /// Active = solid raised bar; inactive = 50% stipple.
    pub active: bool,
    pub hovered: Option<Button>,
    pub pressed: Option<Button>,
}

impl FrameState {
    /// A plain active frame with no pointer interaction.
    pub fn active_frame() -> Self {
        Self { active: true, hovered: None, pressed: None }
    }
    pub fn inactive_frame() -> Self {
        Self { active: false, hovered: None, pressed: None }
    }
}

/// Frame size for a window whose client content is `content_w`×`content_h`.
pub fn frame_size(content_w: u32, content_h: u32) -> (u32, u32) {
    (content_w + 2 * BEVEL, content_h + TOP_CHROME + BEVEL)
}

/// The content hole inside a `width`×`height` frame.
pub fn content_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    (
        BEVEL,
        TOP_CHROME,
        width.saturating_sub(2 * BEVEL),
        height.saturating_sub(TOP_CHROME + BEVEL),
    )
}

/// Which button covers point `(x, y)` of a `width`-wide frame, if any.
/// Shared by the compositor's input routing and the tests, so hit-testing
/// and painting can never disagree (they both derive from [`button_rect`]).
pub fn hit_test_button(width: u32, x: u32, y: u32) -> Option<Button> {
    for b in [Button::Menu, Button::Minimize, Button::Maximize, Button::Close] {
        let (bx, by, bw, bh) = button_rect(width, b);
        if x >= bx && x < bx + bw && y >= by && y < by + bh {
            return Some(b);
        }
    }
    None
}

/// The rect of one button inside a `width`-wide frame.
pub fn button_rect(width: u32, button: Button) -> (u32, u32, u32, u32) {
    let y = BEVEL + (HEADER_H - BUTTON) / 2;
    let x = match button {
        Button::Menu => BEVEL + BUTTON_GAP,
        Button::Close => width - BEVEL - BUTTON_GAP - BUTTON,
        Button::Maximize => width - BEVEL - BUTTON_GAP - BUTTON * 2 - BUTTON_GAP,
        Button::Minimize => width - BEVEL - BUTTON_GAP * 2 - BUTTON * 3 - BUTTON_GAP,
    };
    (x, y, BUTTON, BUTTON)
}

// ---------------------------------------------------------------------------
// Painting primitives
// ---------------------------------------------------------------------------

fn fill(px: &mut PixmapMut<'_>, x: u32, y: u32, w: u32, h: u32, color: PremultipliedColorU8) {
    if w == 0 || h == 0 {
        return;
    }
    let Some(rect) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) else {
        return;
    };
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(color.red(), color.green(), color.blue(), color.alpha());
    px.fill_rect(rect, &paint, Transform::default(), None);
}

/// Draw a raised (light top/left, dark bottom/right) bevel of `t` px
/// around rect `(x, y, w, h)`, inside-out for `sunken == true`.
pub fn draw_bevel(px: &mut PixmapMut<'_>, x: u32, y: u32, w: u32, h: u32, t: u32, sunken: bool) {
    let (light, dark) = if sunken { (SHADOW, HILITE) } else { (HILITE, SHADOW) };
    let light = pc(light);
    let dark = pc(dark);
    // Dark edges first, then light over them: the light (top/left) edges
    // win the corners — the canonical top-left-lit look.
    fill(px, x, y + h - t, w, t, dark);
    fill(px, x + w - t, y, t, h, dark);
    fill(px, x, y, w, t, light);
    fill(px, x, y, t, h, light);
}

/// 50% checkerboard stipple over rect — the signature inactive title bar.
pub fn draw_stipple(px: &mut PixmapMut<'_>, x: u32, y: u32, w: u32, h: u32) {
    let face = pc(FACE);
    let dark = pc(STIPPLE);
    let (pw, ph) = (px.width(), px.height());
    let pixels = px.pixels_mut();
    for py in 0..h {
        let gy = y + py;
        if gy >= ph {
            break;
        }
        for pxx in 0..w {
            let gx = x + pxx;
            if gx >= pw {
                break;
            }
            pixels[(gy * pw + gx) as usize] =
                if (pxx + py) % 2 == 0 { dark } else { face };
        }
    }
}

// ---------------------------------------------------------------------------
// Text (fontdue; deterministic, no fontconfig)
// ---------------------------------------------------------------------------

fn title_font() -> &'static fontdue::Font {
    static FONT: OnceLock<fontdue::Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = include_bytes!("../assets/texgyreheros-bold.otf");
        fontdue::Font::from_bytes(&bytes[..], fontdue::FontSettings::default())
            .expect("bundled TeX Gyre Heros Bold must parse")
    })
}

/// Rasterize `text` and paint it with its top-left at `(x, y)` in `ink`.
/// Returns the painted (width, height), or `None` if nothing to draw.
pub fn draw_text(
    px: &mut PixmapMut<'_>,
    x: u32,
    y: u32,
    text: &str,
    px_size: f32,
    ink: PremultipliedColorU8,
) -> Option<(u32, u32)> {
    let font = title_font();
    let mut pen_x = x as f32;
    let mut max_h = 0u32;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px_size);
        if metrics.width == 0 || metrics.height == 0 {
            pen_x += metrics.advance_width;
            continue;
        }
        // `y` is the TOP of the text box (not the baseline): fontdue's
        // metrics.y is ignored so callers can center by measured height.
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let coverage = bitmap[row * metrics.width + col];
                if coverage == 0 {
                    continue;
                }
                let ix = pen_x + metrics.xmin as f32 + col as f32;
                let iy = y as f32 + row as f32;
                if ix < 0.0 || iy < 0.0 {
                    continue;
                }
                let (ix, iy) = (ix as u32, iy as u32);
                if ix >= px.width() || iy >= px.height() {
                    continue;
                }
                let idx = (iy * px.width() + ix) as usize;
                let dst = &mut px.pixels_mut()[idx];
                let a = coverage as u16;
                // source-over: ink at coverage alpha over existing pixel
                let blend = |d: u8, s: u8| -> u8 {
                    ((s as u16 * a + d as u16 * (255 - a)) / 255) as u8
                };
                *dst = PremultipliedColorU8::from_rgba(
                    blend(dst.red(), ink.red()),
                    blend(dst.green(), ink.green()),
                    blend(dst.blue(), ink.blue()),
                    255,
                )
                .expect("opaque blend is valid");
            }
        }
        max_h = max_h.max(metrics.height as u32);
        pen_x += metrics.advance_width;
    }
    let w = (pen_x - x as f32).ceil() as u32;
    if w == 0 || max_h == 0 {
        return None;
    }
    Some((w, max_h))
}

/// Measured text width without painting (for centering). Sums the same
/// per-glyph advances [`draw_text`] walks, so measurement and painting
/// agree by construction.
pub fn measure_text(text: &str, px_size: f32) -> f32 {
    let font = title_font();
    text.chars()
        .map(|ch| font.rasterize(ch, px_size).0.advance_width)
        .sum()
}

// ---------------------------------------------------------------------------
// The frame
// ---------------------------------------------------------------------------

/// Paint a complete SSD frame of `width`×`height` (including the border
/// around the content hole; the hole itself stays transparent).
pub fn draw_frame(width: u32, height: u32, title: &str, state: &FrameState) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).expect("valid size");
    let mut px = pixmap.as_mut();

    // Everything except the content hole is face gray first.
    let (hx, hy, hw, hh) = content_rect(width, height);
    fill(&mut px, 0, 0, width, height, pc(FACE));
    // Punch the hole (transparent).
    let transparent = PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap();
    let pixels = px.pixels_mut();
    for py in hy..hy.saturating_add(hh).min(height) {
        for pxx in hx..hx.saturating_add(hw).min(width) {
            pixels[(py * width + pxx) as usize] = transparent;
        }
    }

    // Outer raised bevel on all four sides.
    draw_bevel(&mut px, 0, 0, width, height, BEVEL, false);

    // Header band.
    let hbx = BEVEL;
    let hby = BEVEL;
    let hbw = width - 2 * BEVEL;
    let hbh = HEADER_H;
    if state.active {
        fill(&mut px, hbx, hby, hbw, hbh, pc(FACE));
        draw_bevel(&mut px, hbx, hby, hbw, hbh, 1, false);
    } else {
        draw_stipple(&mut px, hbx, hby, hbw, hbh);
        draw_bevel(&mut px, hbx, hby, hbw, hbh, 1, true);
    }

    // Title, centered in the band between the buttons.
    let left_edge = hbx + BUTTON_GAP + BUTTON + BUTTON_GAP;
    let right_edge = hbx + hbw - BUTTON_GAP - BUTTON * 3 - BUTTON_GAP * 2;
    if !title.is_empty() && right_edge > left_edge {
        let tw = measure_text(title, TITLE_PX);
        let tx = left_edge + (((hbw - (left_edge - hbx) - (hbx + hbw - right_edge)) as f32 - tw) / 2.0).max(0.0) as u32;
        let th = TITLE_PX.ceil() as u32;
        let ty = hby + (hbh - th) / 2;
        draw_text(&mut px, tx, ty, title, TITLE_PX, pc(INK));
    }

    // Buttons. On frames too narrow to hold both clusters without
    // overlap, drop the menu button (content beats chrome).
    let menu_clears = button_rect(width, Button::Menu).0 + BUTTON
        < button_rect(width, Button::Minimize).0;
    for b in [Button::Menu, Button::Minimize, Button::Maximize, Button::Close] {
        if b == Button::Menu && !menu_clears {
            continue;
        }
        let (bx, by, bw, bh) = button_rect(width, b);
        let sunken = state.pressed == Some(b);
        let bg = if state.hovered == Some(b) && !sunken { HOVER_FACE } else { FACE };
        fill(&mut px, bx, by, bw, bh, pc(bg));
        draw_bevel(&mut px, bx, by, bw, bh, 1, sunken);
        draw_glyph(&mut px, bx, by, b, pc(INK));
    }

    pixmap
}

/// The glyph inside a frame button (drawn 1px down-right when pressed, so
/// the pressed button reads as pushed in even in still images).
fn draw_glyph(px: &mut PixmapMut<'_>, bx: u32, by: u32, button: Button, ink: PremultipliedColorU8) {
    let inset = 4;
    match button {
        Button::Menu => {
            // Original mark: a bold "4" (never the SGI logo).
            draw_text(px, bx + 3, by + 1, "4", 12.0, ink);
        }
        Button::Minimize => {
            fill(px, bx + inset, by + BUTTON - inset - 1, BUTTON - 2 * inset, 1, ink);
        }
        Button::Maximize => {
            // square outline
            fill(px, bx + inset, by + inset, BUTTON - 2 * inset, 1, ink);
            fill(px, bx + inset, by + BUTTON - inset - 1, BUTTON - 2 * inset, 1, ink);
            fill(px, bx + inset, by + inset, 1, BUTTON - 2 * inset, ink);
            fill(px, bx + BUTTON - inset - 1, by + inset, 1, BUTTON - 2 * inset, ink);
        }
        Button::Close => {
            let d = BUTTON - 2 * inset;
            for i in 0..d {
                fill(px, bx + inset + i, by + inset + i, 1, 1, ink);
                fill(px, bx + inset + d - 1 - i, by + inset + i, 1, 1, ink);
            }
        }
    }
}
