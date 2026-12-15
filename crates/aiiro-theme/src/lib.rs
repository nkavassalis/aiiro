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
        // saturating: a frame narrower than its own buttons is degenerate
        // (never painted), but the theme must never panic on input.
        Button::Realize => width
            .saturating_sub(inset)
            .saturating_sub(BUTTON_GAP)
            .saturating_sub(BUTTON_W),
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

/// Text smoothing mode. **`Bit` is the era default**: the lossless IRIX
/// reference has exactly 4 color levels in the title text (pure ink on
/// face, zero intermediate grays) — X11 core drew 1bpp bitmap glyphs.
/// `Antialiased` exists for future HiDPI presentation, not for fidelity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smoothing {
    Bit,
    Antialiased,
}

/// Rasterize `text` and paint it with its top-left at `(x, y)` in `ink`,
/// with the era-default [`Smoothing::Bit`]. Returns the painted
/// (width, height), or `None` if nothing was drawn.
pub fn draw_text(
    px: &mut PixmapMut<'_>,
    x: u32,
    y: u32,
    text: &str,
    px_size: f32,
    ink: PremultipliedColorU8,
) -> Option<(u32, u32)> {
    draw_text_smoothed(px, x, y, text, px_size, ink, Smoothing::Bit)
}

/// [`draw_text`] with explicit smoothing.
pub fn draw_text_smoothed(
    px: &mut PixmapMut<'_>,
    x: u32,
    y: u32,
    text: &str,
    px_size: f32,
    ink: PremultipliedColorU8,
    smoothing: Smoothing,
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
                match smoothing {
                    // 1bpp: threshold, no intermediate levels — matches
                    // the reference's exactly-two-levels-per-glyph look.
                    Smoothing::Bit => {
                        if coverage >= 128 {
                            *dst = ink;
                        }
                    }
                    Smoothing::Antialiased => {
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

// ---------------------------------------------------------------------------
// Frame menu (the canonical 4DWM interaction: click the frame, get
// Move / Size / Minimize / Maximize / Shade / Stick / Above / Below / Close)
//
// ORIGINAL DESIGN, in the measured visual language (black outline, gray
// palette, bevels, italic Heros — menu text is italic everywhere in the
// reference: Netscape's menu bar, the Toolchest). The reverse-video
// selected item is the era-standard Motif idiom, NOT reference-verified:
// no 4DWM menu-open screenshot in tests/reference/ yet. When one arrives,
// measure it and update these tokens + tests together.
// ---------------------------------------------------------------------------

/// Menu / dialog face — IRIX silver `#C0C0C0`. Measured from the Toolchest
/// menu-open frame and the "Shut Down the System" dialog body of
/// `tests/reference/video-Dr6ShfOED1o-*.png` (YouTube 360p, black floor
/// ~35, so 216 ⇒ ~191 true ⇒ `#C0C0C0`). NOTE: this is the DIALOG/MENU
/// face and is lighter than the inactive title-bar gray `#808080` — they
/// are genuinely different surfaces, do not unify them.
pub const MENU_FACE: [u8; 3] = [0xC0, 0xC0, 0xC0];
pub const MENU_HILITE: [u8; 3] = [0xE8, 0xE8, 0xE8];
pub const MENU_SHADOW: [u8; 3] = [0x70, 0x70, 0x70];
/// Selected menu item: reverse video (original choice, see note above).
pub const MENU_SELECT_BG: [u8; 3] = [0x00, 0x00, 0x00];
pub const MENU_SELECT_FG: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// Disabled item text (etched: hilite shadow-offset, face base).
pub const MENU_DISABLED: [u8; 3] = [0x6E, 0x6E, 0x6E];

/// One row of a frame menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub enabled: bool,
    /// Draw a separator line above this item (group boundary).
    pub separator_before: bool,
    /// Leading check mark (toggle items like Stick, measured from the
    /// Toolchest's checked items).
    pub checked: bool,
    /// Trailing submenu arrow ▸ (measured from the Toolchest's Customize ▸).
    pub submenu: bool,
}

impl MenuItem {
    pub fn item(label: &str) -> Self {
        Self {
            label: label.to_string(),
            enabled: true,
            separator_before: false,
            checked: false,
            submenu: false,
        }
    }
    pub fn separator(label: &str) -> Self {
        Self {
            label: label.to_string(),
            enabled: false,
            separator_before: true,
            checked: false,
            submenu: false,
        }
    }
    pub fn with_check(mut self) -> Self {
        self.checked = true;
        self
    }
    pub fn with_submenu(mut self) -> Self {
        self.submenu = true;
        self
    }
}

/// Row height including the inter-row bevel.
pub const MENU_ITEM_H: u32 = 20;
/// Horizontal text inset inside the menu.
pub const MENU_PAD: u32 = 10;
/// Vertical inset above the first row.
pub const MENU_PAD_V: u32 = 3;
/// Menu font size — same italic Heros as the title bar.
pub const MENU_PX: f32 = 13.0;

/// The canonical 4DWM frame-menu item list (labels are the era's; the
/// rendering is ours).
pub fn frame_menu_items() -> Vec<MenuItem> {
    let mut v = vec![
        MenuItem::item("Move"),
        MenuItem::item("Size"),
        MenuItem::item("Minimize"),
        MenuItem::item("Maximize"),
        MenuItem::item("Shade"),
        MenuItem::item("Stick"),
        MenuItem::item("Above"),
        MenuItem::item("Below"),
        MenuItem::item("Close"),
    ];
    v.push(MenuItem::separator("Extras"));
    v
}

/// Pixel size of a menu with `n` items (width fits `widest label`).
pub fn menu_size(items: &[MenuItem], widest_label_px: f32) -> (u32, u32) {
    let w = widest_label_px.ceil() as u32 + 2 * MENU_PAD + 2 * OUTLINE_PX + 8;
    let h = MENU_PAD_V * 2 + MENU_ITEM_H * items.len() as u32 + 2 * OUTLINE_PX;
    (w, h)
}

/// Which item covers `(x, y)` in a menu of `n` items — same row math as
/// [`draw_menu`], so painting and hit-testing cannot disagree.
pub fn hit_test_menu(n_items: usize, x: u32, y: u32, width: u32) -> Option<usize> {
    let inset = OUTLINE_PX;
    if x < inset || x >= width - inset || y < inset + MENU_PAD_V {
        return None;
    }
    let row = (y - inset - MENU_PAD_V) / MENU_ITEM_H;
    if (row as usize) < n_items {
        Some(row as usize)
    } else {
        None
    }
}

/// Paint a frame menu. `selected` gets reverse video (keyboard nav);
/// `hovered` is treated identically (pointer). Disabled items are etched.
pub fn draw_menu(items: &[MenuItem], width: u32, selected: Option<usize>, hovered: Option<usize>) -> Pixmap {
    let height = MENU_PAD_V * 2 + MENU_ITEM_H * items.len() as u32 + 2 * OUTLINE_PX;
    let mut pixmap = Pixmap::new(width, height).expect("valid size");
    let mut px = pixmap.as_mut();
    let pal = Palette { face: MENU_FACE, hilite: MENU_HILITE, shadow: MENU_SHADOW };

    fill(&mut px, 0, 0, width, height, pc(MENU_FACE));
    // Black outline + raised bevel inside, like the frame itself.
    let black = pc(OUTLINE);
    fill(&mut px, 0, 0, width, OUTLINE_PX, black);
    fill(&mut px, 0, height - OUTLINE_PX, width, OUTLINE_PX, black);
    fill(&mut px, 0, 0, OUTLINE_PX, height, black);
    fill(&mut px, width - OUTLINE_PX, 0, OUTLINE_PX, height, black);
    draw_bevel(&mut px, (OUTLINE_PX, OUTLINE_PX, width - 2 * OUTLINE_PX, height - 2 * OUTLINE_PX), 1, false, pal);

    let inset = OUTLINE_PX;
    for (i, it) in items.iter().enumerate() {
        let row_y = inset + MENU_PAD_V + (i as u32) * MENU_ITEM_H;
        if it.separator_before {
            // Etched separator: shadow line then hilite line.
            fill(&mut px, inset + 2, row_y + 3, width - 2 * inset - 4, 1, pc(MENU_SHADOW));
            fill(&mut px, inset + 2, row_y + 4, width - 2 * inset - 4, 1, pc(MENU_HILITE));
            continue;
        }
        let is_sel = selected == Some(i) || hovered == Some(i);
        if is_sel {
            fill(&mut px, inset + 2, row_y + 1, width - 2 * inset - 4, MENU_ITEM_H - 2, pc(MENU_SELECT_BG));
        }
        let ink_rgb = if is_sel {
            MENU_SELECT_FG
        } else if it.enabled {
            INK
        } else {
            MENU_DISABLED
        };
        let ink = pc(ink_rgb);
        let th = text_box_height(MENU_PX);
        let ty = row_y + (MENU_ITEM_H - th) / 2;
        draw_text(&mut px, inset + MENU_PAD, ty, &it.label, MENU_PX, ink);
        // Leading check mark ✓ in the left gutter (measured: Toolchest
        // checked items). Explicit pixels — the first attempt drew two
        // strokes that did not share their vertex and rendered as two
        // disconnected smudges (Nick, 2026-12-14).
        if it.checked {
            let cx = inset + 2;
            let cy = row_y + (MENU_ITEM_H - 5) / 2;
            const CHECK: [(u32, u32); 7] =
                [(0, 2), (1, 3), (2, 4), (3, 3), (4, 2), (5, 1), (6, 0)];
            for (dx, dy) in CHECK {
                fill(&mut px, cx + dx, cy + dy, 1, 1, pc(ink_rgb));
            }
        }
        // Trailing submenu arrow ▸.
        if it.submenu {
            let ax = width - inset - 8;
            let ay = row_y + MENU_ITEM_H / 2 - 3;
            for r in 0..7u32 {
                let w = 4i32 - (r as i32 - 3).abs();
                if w > 0 {
                    fill(&mut px, ax, ay + r, w as u32, 1, pc(ink_rgb));
                }
            }
        }
    }

    pixmap
}

// ---------------------------------------------------------------------------
// Front Panel + Toolchest
//
// The TOOLCHEST is MEASURED from tests/reference/Irixnetscape.png (top-left
// window: gray #808080 face, black outlines, italic labels, header row
// "Toolchest") and the Toolchest menu-open video frame. The canonical item
// set is the era's (SOFTIMAGE Products in the reference is that user's
// install, not canonical).
//
// The PANEL BODY (desk switcher + iconified windows) is ORIGINAL DESIGN in
// the measured language: no reference capture shows the full-height Front
// Panel (both our captures have it closed/moved). Do not present it as
// fidelity; re-measure if a panel-open capture arrives.
// ---------------------------------------------------------------------------

/// Panel width — from the measured Toolchest (~114 px + borders).
pub const PANEL_W: u32 = 118;
/// Toolchest header + item row heights (measured ~20 px rows).
pub const PANEL_ROW_H: u32 = 20;
/// Panel body face (menu/dialog silver — original choice, see note).
pub const PANEL_FACE: [u8; 3] = MENU_FACE;
/// Toolchest face (MEASURED from the reference: #808080).
pub const TOOLCHEST_FACE: [u8; 3] = INACTIVE_FACE;
pub const TOOLCHEST_HILITE: [u8; 3] = INACTIVE_HILITE;
pub const TOOLCHEST_SHADOW: [u8; 3] = INACTIVE_SHADOW;
/// Section header text (Desks / Iconified) — original labels.
pub const PANEL_PX: f32 = 13.0;

/// The canonical 4DWM Toolchest items (labels are the era's; the
/// user-specific extras like "SOFTIMAGE Products" are not canonical).
pub fn toolchest_items() -> Vec<&'static str> {
    vec!["Desktop", "Selected", "Internet", "Find", "System", "Help"]
}

/// A hoverable/clickable region of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelHit {
    Toolchest(usize),
    Desk(u8),
    Icon(usize),
}

/// Panel layout geometry, shared by painting and hit-testing so they
/// cannot disagree (same discipline as button_rect / menu rows).
pub struct PanelLayout {
    pub toolchest_y: u32,
    pub toolchest_h: u32,
    pub desks_y: u32,
    pub desks_h: u32,
    pub icons_y: u32,
    pub icons_h: u32,
}

impl PanelLayout {
    pub fn new(desk_count: u8, n_icons: usize) -> Self {
        let toolchest_h = PANEL_ROW_H * (toolchest_items().len() as u32 + 1); // + header
        let desks_h = PANEL_ROW_H + PANEL_ROW_H * 2 * desk_count as u32 + 4; // label + button+gap each
        let icons_h = PANEL_ROW_H + (PANEL_ROW_H + 8) * n_icons as u32 + 4;
        Self {
            toolchest_y: 4,
            toolchest_h,
            desks_y: 4 + toolchest_h + 8,
            desks_h,
            icons_y: 4 + toolchest_h + 8 + desks_h + 8,
            icons_h,
        }
    }
}

/// Paint the Front Panel at the left edge, `height` tall (full output).
pub fn draw_panel(height: u32, current_desk: u8, desk_count: u8, iconified: &[String]) -> Pixmap {
    let mut pixmap = Pixmap::new(PANEL_W, height).expect("valid size");
    let mut px = pixmap.as_mut();
    let layout = PanelLayout::new(desk_count, iconified.len());

    // Panel body: silver with a black right border + raised bevel.
    fill(&mut px, 0, 0, PANEL_W, height, pc(PANEL_FACE));
    fill(&mut px, PANEL_W - OUTLINE_PX, 0, OUTLINE_PX, height, pc(OUTLINE));
    draw_bevel(&mut px, (0, 0, PANEL_W - OUTLINE_PX, height), 1, false, Palette {
        face: PANEL_FACE,
        hilite: MENU_HILITE,
        shadow: MENU_SHADOW,
    });

    // --- Toolchest (measured) ------------------------------------------
    let pal = Palette { face: TOOLCHEST_FACE, hilite: TOOLCHEST_HILITE, shadow: TOOLCHEST_SHADOW };
    let ty = layout.toolchest_y;
    fill(&mut px, 4, ty, PANEL_W - 8, layout.toolchest_h, pc(TOOLCHEST_FACE));
    draw_bevel(&mut px, (4, ty, PANEL_W - 8, layout.toolchest_h), 1, false, pal);
    let black = pc(OUTLINE);
    fill(&mut px, 4, ty, PANEL_W - 8, OUTLINE_PX, black);
    fill(&mut px, 4, ty + layout.toolchest_h - OUTLINE_PX, PANEL_W - 8, OUTLINE_PX, black);
    fill(&mut px, 4, ty, OUTLINE_PX, layout.toolchest_h, black);
    fill(&mut px, 4 + PANEL_W - 9, ty, OUTLINE_PX, layout.toolchest_h, black);
    // Header row.
    let th = text_box_height(PANEL_PX);
    draw_text(&mut px, 4 + 8, ty + OUTLINE_PX + (PANEL_ROW_H - th) / 2, "Toolchest", PANEL_PX, pc(INK));
    fill(&mut px, 5, ty + PANEL_ROW_H, PANEL_W - 10, OUTLINE_PX, black);
    for (i, item) in toolchest_items().iter().enumerate() {
        let row_y = ty + OUTLINE_PX + (i as u32 + 1) * PANEL_ROW_H;
        draw_text(&mut px, 4 + 8, row_y + (PANEL_ROW_H - th) / 2, item, PANEL_PX, pc(INK));
        fill(&mut px, 5, row_y + PANEL_ROW_H - OUTLINE_PX, PANEL_W - 10, OUTLINE_PX, black);
    }

    // --- Desk switcher (original, see note) ----------------------------
    draw_text(&mut px, 4 + 8, layout.desks_y + 1, "Desks", PANEL_PX, pc(INK));
    for d in 0..desk_count {
        let by = layout.desks_y + PANEL_ROW_H + (d as u32) * (PANEL_ROW_H + 4);
        let selected = d == current_desk;
        let face = if selected { MENU_SELECT_BG } else { PANEL_FACE };
        fill(&mut px, 8, by, PANEL_W - 16, PANEL_ROW_H, pc(face));
        draw_bevel(&mut px, (8, by, PANEL_W - 16, PANEL_ROW_H), 1, !selected, Palette {
            face: PANEL_FACE,
            hilite: MENU_HILITE,
            shadow: MENU_SHADOW,
        });
        let label = (d + 1).to_string();
        let tw = measure_text(&label, PANEL_PX).ceil() as u32;
        let ink = if selected { MENU_SELECT_FG } else { INK };
        draw_text(&mut px, (PANEL_W - tw) / 2, by + (PANEL_ROW_H - th) / 2, &label, PANEL_PX, pc(ink));
    }

    // --- Iconified windows (original; the 4DWM panel showed icons) -----
    if !iconified.is_empty() {
        draw_text(&mut px, 4 + 8, layout.icons_y + 1, "Iconified", PANEL_PX, pc(INK));
        for (i, title) in iconified.iter().enumerate() {
            let by = layout.icons_y + PANEL_ROW_H + (i as u32) * (PANEL_ROW_H + 8);
            fill(&mut px, 8, by, PANEL_W - 16, PANEL_ROW_H + 4, pc(PANEL_FACE));
            draw_bevel(&mut px, (8, by, PANEL_W - 16, PANEL_ROW_H + 4), 1, true, Palette {
                face: PANEL_FACE,
                hilite: MENU_HILITE,
                shadow: MENU_SHADOW,
            });
            let shown: String = title.chars().take(12).collect();
            draw_text(&mut px, 8 + 6, by + (PANEL_ROW_H + 4 - th) / 2, &shown, PANEL_PX, pc(INK));
        }
    }

    pixmap
}

/// Which panel region covers `(x, y)` — same geometry as [`draw_panel`].
pub fn hit_test_panel(
    x: u32,
    y: u32,
    desk_count: u8,
    n_icons: usize,
) -> Option<PanelHit> {
    let layout = PanelLayout::new(desk_count, n_icons);
    if x >= PANEL_W {
        return None;
    }
    let items = toolchest_items().len();
    if y >= layout.toolchest_y + PANEL_ROW_H && y < layout.toolchest_y + layout.toolchest_h {
        let idx = (y - layout.toolchest_y - PANEL_ROW_H) / PANEL_ROW_H;
        if (idx as usize) < items {
            return Some(PanelHit::Toolchest(idx as usize));
        }
    }
    if y >= layout.desks_y + PANEL_ROW_H {
        let rel = y - (layout.desks_y + PANEL_ROW_H);
        if rel < desk_count as u32 * (PANEL_ROW_H + 4) {
            let d = rel / (PANEL_ROW_H + 4);
            if d < desk_count as u32 {
                return Some(PanelHit::Desk(d as u8));
            }
        }
    }
    if y >= layout.icons_y + PANEL_ROW_H && n_icons > 0 {
        let rel = y - (layout.icons_y + PANEL_ROW_H);
        if rel < n_icons as u32 * (PANEL_ROW_H + 8) {
            let i = rel / (PANEL_ROW_H + 8);
            if (i as usize) < n_icons {
                return Some(PanelHit::Icon(i as usize));
            }
        }
    }
    None
}
