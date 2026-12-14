//! aiiro-theme — 4DWM theme tokens and the server-side-decoration frame
//! painter: **pure functions to pixels**. This crate must never link
//! wayland (AGENTS.md invariant): everything here is unit-testable without
//! a compositor, and the compositor is the only consumer.
//!
//! The look is an original re-implementation of SGI 4DWM's window frames,
//! measured pixel-by-pixel from Nick's IRIX 6.5 reference screenshot
//! (`tests/reference/Irixnetscape.png`, local-only — never committed).
//! No SGI/IRIX assets are used or referenced by bytes.
//!
//! The measured truth (2026-12-14, supersedes the memory-based Phase-2
//! first draft — the "50% stipple / gray face / centered bold title /
//! close button" model was WRONG and is gone):
//!
//! * **Active** title bar is **tan** `#A59F80` (hilite `#DAD7CA`, shadow
//!   `#5B5746`); **inactive** is solid **gray** `#808080` (hilite
//!   `#C6C6C6`, shadow `#424242`). No stipple anywhere on the bar.
//! * A **1px black outline** wraps the window; black separator lines
//!   border the title bar top and bottom.
//! * Border strip: 2 hilite + 3 base + 1 shadow; title bar: 1 hilite +
//!   21 base + 1 shadow → total top chrome 32px (== compositor
//!   `HEADER_BAR_HEIGHT`, cross-crate test).
//! * **Two** buttons only, black-outlined squares inside the bar:
//!   **Minimize** on the left (underscore glyph), **Realize** on the
//!   right (square-outline glyph). No close button, no menu button
//!   (close is Alt+F4 / the frame menu, Phase 3).
//! * Title text: **black italic**, left-aligned after the minimize
//!   button — TeX Gyre Heros Italic, bundled (GUST Font License),
//!   rasterized via fontdue (no fontconfig anywhere, byte-deterministic).
//! * Desktop background: steel blue `#4C719E`.
//!
//! Colors are measured; hover/pressed treatments are NOT in the reference
//! (pressed keeps the inverted bevel, hover darkens the face — both
//! unverified against IRIX).

use std::sync::OnceLock;

use tiny_skia::{Pixmap, PixmapMut, PremultipliedColorU8, Rect, Transform};

// ---------------------------------------------------------------------------
// Tokens (measured from tests/reference/Irixnetscape.png)
// ---------------------------------------------------------------------------

/// Active title-bar / border base — IRIX tan `#A59F80`.
pub const ACTIVE_FACE: [u8; 3] = [0xA5, 0x9F, 0x80];
/// Active bevel highlight (light source top-left).
pub const ACTIVE_HILITE: [u8; 3] = [0xDA, 0xD7, 0xCA];
/// Active bevel shadow.
pub const ACTIVE_SHADOW: [u8; 3] = [0x5B, 0x57, 0x46];

/// Inactive title-bar / border base — gray `#808080`.
pub const INACTIVE_FACE: [u8; 3] = [0x80, 0x80, 0x80];
pub const INACTIVE_HILITE: [u8; 3] = [0xC6, 0xC6, 0xC6];
pub const INACTIVE_SHADOW: [u8; 3] = [0x42, 0x42, 0x42];

/// 1px outline around the whole frame and separators around the bar.
pub const OUTLINE: [u8; 3] = [0x00, 0x00, 0x00];
/// Title text and button glyphs.
pub const INK: [u8; 3] = [0x00, 0x00, 0x00];
/// Button background while hovered (unverified vs IRIX).
pub const HOVER_FACE: [u8; 3] = [0x6E, 0x6E, 0x6E];
/// 4DWM default desktop — steel blue `#4C719E`.
pub const DESKTOP: [u8; 3] = [0x4C, 0x71, 0x9E];

/// Full window outline + border strip + bar separators: 1 + (2+3+1) + …
/// The measured chrome above the content is exactly 32px, which must
/// equal the compositor's SSD header height (cross-crate test in the
/// compositor's nested tier).
pub const TOP_CHROME: u32 = 32;
/// Black outline thickness around the whole frame.
pub const OUTLINE_PX: u32 = 1;
/// Border strip between the outline and the title bar / content sides.
pub const BORDER_STRIP: u32 = 6;
/// Title-bar band height (1 hilite + 21 base + 1 shadow).
pub const HEADER_H: u32 = 23;
/// Frame button size (measured: wider than tall).
pub const BUTTON_W: u32 = 27;
pub const BUTTON_H: u32 = 21;
/// Gap from the border strip to the button.
pub const BUTTON_GAP: u32 = 1;
/// Gap between the minimize button and the title text.
pub const TITLE_GAP: u32 = 8;
/// Title font size in px (TeX Gyre Heros Italic).
pub const TITLE_PX: f32 = 14.0;

fn pc(rgb: [u8; 3]) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255).expect("opaque is valid")
}

/// The palette for one decoration state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub face: [u8; 3],
    pub hilite: [u8; 3],
    pub shadow: [u8; 3],
}

pub const ACTIVE_PALETTE: Palette = Palette {
    face: ACTIVE_FACE,
    hilite: ACTIVE_HILITE,
    shadow: ACTIVE_SHADOW,
};
pub const INACTIVE_PALETTE: Palette = Palette {
    face: INACTIVE_FACE,
    hilite: INACTIVE_HILITE,
    shadow: INACTIVE_SHADOW,
};

// ---------------------------------------------------------------------------
// Frame state / geometry
// ---------------------------------------------------------------------------

/// A frame button. 4DWM's default frame has exactly these two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// Left edge — iconify.
    Minimize,
    /// Right edge — realize/zoom.
    Realize,
}

/// Visual state of one framed window's decoration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameState {
    /// Active = tan palette; inactive = gray palette.
    pub active: bool,
    pub hovered: Option<Button>,
    pub pressed: Option<Button>,
}

impl FrameState {
    pub fn active_frame() -> Self {
        Self { active: true, hovered: None, pressed: None }
    }
    pub fn inactive_frame() -> Self {
        Self { active: false, hovered: None, pressed: None }
    }
}

/// Frame size for a window whose client content is `content_w`×`content_h`.
pub fn frame_size(content_w: u32, content_h: u32) -> (u32, u32) {
    (
        content_w + 2 * (OUTLINE_PX + BORDER_STRIP),
        content_h + TOP_CHROME + OUTLINE_PX + BORDER_STRIP,
    )
}

/// The content hole inside a `width`×`height` frame.
pub fn content_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let inset = OUTLINE_PX + BORDER_STRIP;
    (
        inset,
        TOP_CHROME,
        width.saturating_sub(2 * inset),
        height.saturating_sub(TOP_CHROME + inset),
    )
}

/// Which button covers point `(x, y)` of a `width`-wide frame, if any.
/// Painting and hit-testing both derive from [`button_rect`], so they can
/// never disagree.
pub fn hit_test_button(width: u32, x: u32, y: u32) -> Option<Button> {
    for b in [Button::Minimize, Button::Realize] {
        let (bx, by, bw, bh) = button_rect(width, b);
        if x >= bx && x < bx + bw && y >= by && y < by + bh {
            return Some(b);
        }
    }
    None
}

/// The rect of one button inside a `width`-wide frame. Buttons sit inside
/// the title bar, flush against the border strip.
pub fn button_rect(width: u32, button: Button) -> (u32, u32, u32, u32) {
    let inset = OUTLINE_PX + BORDER_STRIP;
    // Centered on the bar's base rows (bar_y = OUTLINE_PX + 7, base
    // starts one row lower).
    let y = OUTLINE_PX + 8;
    let x = match button {
        Button::Minimize => inset + BUTTON_GAP,
        Button::Realize => width - inset - BUTTON_GAP - BUTTON_W,
    };
    (x, y, BUTTON_W, BUTTON_H)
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

/// Draw a bevel of `t` px around rect `(x, y, w, h)`: light top/left,
/// dark bottom/right (inside-out when `sunken`). Dark edges are laid
/// first so the light edges win the corners.
pub fn draw_bevel(
    px: &mut PixmapMut<'_>,
    rect: (u32, u32, u32, u32),
    t: u32,
    sunken: bool,
    pal: Palette,
) {
    let (x, y, w, h) = rect;
    let (light, dark) = if sunken {
        (pal.shadow, pal.hilite)
    } else {
        (pal.hilite, pal.shadow)
    };
    let (light, dark) = (pc(light), pc(dark));
    fill(px, x, y + h - t, w, t, dark);
    fill(px, x + w - t, y, t, h, dark);
    fill(px, x, y, w, t, light);
    fill(px, x, y, t, h, light);
}

// ---------------------------------------------------------------------------
// Text (fontdue; deterministic, no fontconfig)
// ---------------------------------------------------------------------------

fn title_font() -> &'static fontdue::Font {
    static FONT: OnceLock<fontdue::Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = include_bytes!("../assets/texgyreheros-italic.otf");
        fontdue::Font::from_bytes(&bytes[..], fontdue::FontSettings::default())
            .expect("bundled TeX Gyre Heros Italic must parse")
    })
}

/// Rasterize `text` and paint it with its top-left at `(x, y)` in `ink`.
/// Returns the painted (width, height), or `None` if nothing was drawn.
pub fn draw_text(
    px: &mut PixmapMut<'_>,
    x: u32,
    y: u32,
    text: &str,
    px_size: f32,
    ink: PremultipliedColorU8,
) -> Option<(u32, u32)> {
    let font = title_font();
    // `y` is the TOP of the text box. Glyphs are placed on the font's
    // baseline (baseline_y = y + ascent), NOT by bitmap-top alignment —
    // bitmap-top alignment floats round letters (o, s) above tall ones
    // (d, T) and reads as broken kerning (Nick caught this 2026-12-14).
    let ascent = font
        .vertical_line_metrics(px_size)
        .map(|m| m.ascent)
        // TeX Gyre OTFs (CFF) carry no OS/2 vertical metrics in fontdue;
        // measured Heros at 14px: cap 11, descender 4.
        .unwrap_or(px_size * 0.79);
    let baseline = y as f32 + ascent;
    let mut pen_x = x as f32;
    let mut max_h = 0u32;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px_size);
        if metrics.width == 0 || metrics.height == 0 {
            pen_x += metrics.advance_width;
            continue;
        }
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let coverage = bitmap[row * metrics.width + col];
                if coverage == 0 {
                    continue;
                }
                let ix = pen_x + metrics.xmin as f32 + col as f32;
                // fontdue Metrics.ymin is the bbox BOTTOM above the
                // baseline (PositiveYUp), so the bitmap's TOP row sits at
                // baseline − (ymin + height). Using baseline − ymin here
                // shifts the whole run down by a cap height (2026-12-14
                // scar: Nick caught the clipped titles in review).
                let iy = baseline - (metrics.ymin + metrics.height as i32) as f32 + row as f32;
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

/// Height of the text box [`draw_text`] lays out (ascent − descent), for
/// vertical centering. Same metrics the painter uses.
pub fn text_box_height(px_size: f32) -> u32 {
    let font = title_font();
    font.vertical_line_metrics(px_size)
        .map(|m| (m.ascent - m.descent).ceil() as u32)
        .unwrap_or((px_size * 1.08).ceil() as u32)
}

/// Measured text width without painting. Sums the same per-glyph advances
/// [`draw_text`] walks, so measurement and painting agree by construction.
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
    let pal = if state.active { ACTIVE_PALETTE } else { INACTIVE_PALETTE };
    let inset = OUTLINE_PX + BORDER_STRIP;

    // Base fill, then punch the content hole.
    fill(&mut px, 0, 0, width, height, pc(pal.face));
    let (hx, hy, hw, hh) = content_rect(width, height);
    let transparent = PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap();
    {
        let pixels = px.pixels_mut();
        for py in hy..hy.saturating_add(hh).min(height) {
            for pxx in hx..hx.saturating_add(hw).min(width) {
                pixels[(py * width + pxx) as usize] = transparent;
            }
        }
    }

    // 1px black outline around the whole window.
    let black = pc(OUTLINE);
    fill(&mut px, 0, 0, width, OUTLINE_PX, black);
    fill(&mut px, 0, height - OUTLINE_PX, width, OUTLINE_PX, black);
    fill(&mut px, 0, 0, OUTLINE_PX, height, black);
    fill(&mut px, width - OUTLINE_PX, 0, OUTLINE_PX, height, black);

    // Border strip bevel (2 hilite + 3 base + 1 shadow ≈ a 6px raised
    // strip; the raised bevel with t=2 plus base reads the same at 1:1).
    draw_bevel(
        &mut px,
        (
            OUTLINE_PX,
            OUTLINE_PX,
            width - 2 * OUTLINE_PX,
            height - 2 * OUTLINE_PX,
        ),
        2,
        false,
        pal,
    );

    // Title bar: black separators top and bottom, then the bar itself
    // (1 hilite + base + 1 shadow) between them.
    let bar_x = OUTLINE_PX;
    let bar_w = width - 2 * OUTLINE_PX;
    let sep_top = OUTLINE_PX + 6; // after the top border strip
    fill(&mut px, bar_x, sep_top, bar_w, 1, black);
    let bar_y = sep_top + 1;
    fill(&mut px, bar_x, bar_y, bar_w, HEADER_H, pc(pal.face));
    fill(&mut px, bar_x, bar_y, bar_w, 1, pc(pal.hilite));
    fill(&mut px, bar_x, bar_y + HEADER_H - 1, bar_w, 1, pc(pal.shadow));
    let sep_bot = bar_y + HEADER_H;
    fill(&mut px, bar_x, sep_bot, bar_w, 1, black);

    // Buttons (black-outlined squares, glyph inside).
    for b in [Button::Minimize, Button::Realize] {
        let (bx, by, bw, bh) = button_rect(width, b);
        let sunken = state.pressed == Some(b);
        let bg = if state.hovered == Some(b) && !sunken { HOVER_FACE } else { pal.face };
        fill(&mut px, bx, by, bw, bh, pc(bg));
        fill(&mut px, bx, by, bw, 1, black);
        fill(&mut px, bx, by + bh - 1, bw, 1, black);
        fill(&mut px, bx, by, 1, bh, black);
        fill(&mut px, bx + bw - 1, by, 1, bh, black);
        // inner bevel
        draw_bevel(&mut px, (bx + 1, by + 1, bw - 2, bh - 2), 1, sunken, pal);
        draw_glyph(&mut px, bx, by, b, pc(INK));
    }

    // Title: black italic, left-aligned after the minimize button.
    if !title.is_empty() {
        let (mbx, _mby, mbw, _mbh) = button_rect(width, Button::Minimize);
        let tx = mbx + mbw + TITLE_GAP;
        let right_limit = width - inset - BUTTON_W - BUTTON_GAP - TITLE_GAP;
        if right_limit > tx {
            let th = text_box_height(TITLE_PX);
            let ty = bar_y + 1 + (HEADER_H - 2 - th) / 2;
            draw_text(&mut px, tx, ty, title, TITLE_PX, pc(INK));
        }
    }

    pixmap
}

/// The glyph inside a frame button.
fn draw_glyph(px: &mut PixmapMut<'_>, bx: u32, by: u32, button: Button, ink: PremultipliedColorU8) {
    match button {
        Button::Minimize => {
            // Underscore low in the button (iconify).
            fill(px, bx + 8, by + BUTTON_H - 7, BUTTON_W - 16, 2, ink);
        }
        Button::Realize => {
            // Square outline (realize/zoom).
            let gs = BUTTON_H - 11;
            let (gx, gy) = (bx + (BUTTON_W - gs) / 2, by + 5);
            fill(px, gx, gy, gs, 1, ink);
            fill(px, gx, gy + gs - 1, gs, 1, ink);
            fill(px, gx, gy, 1, gs, ink);
            fill(px, gx + gs - 1, gy, 1, gs, ink);
        }
    }
}
