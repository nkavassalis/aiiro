# Phase 2 — SSD engine + 4DWM theme

What shipped on `feat/ssd-theme`, and how it was verified.

## The fidelity loop that actually happened

The first draft was memory-based (gray face, 50% stipple inactive bar,
centered bold title, close button, gray desktop). Nick supplied a real
IRIX 6.5 screenshot (`tests/reference/Irixnetscape.png`, local-only —
never committed) and pixel sampling overturned almost all of it. The
crate now encodes the **measured** truth:

- Active title bar **tan `#A59F80`** (hilite `#DAD7CA`, shadow
  `#5B5746`); inactive **solid gray `#808080`** (hilite `#C6C6C6`,
  shadow `#424242`). **No stipple on the bar at all.**
- **1px black outline** around the window; black separators above/below
  the bar; border strip 2 hilite + 3 base + 1 shadow. Top chrome 32px
  (== compositor `HEADER_BAR_HEIGHT`, cross-crate test).
- **Two buttons**: minimize left (underscore glyph), realize right
  (square outline) — black-outlined beveled 27×21 rects. No close
  button, no menu button (the bold-"4" placeholder is gone; close stays
  Alt+F4 / frame menu until Phase 3).
- Title: **black italic, left-aligned** after the minimize button —
  TeX Gyre Heros **Italic** bundled (GUST license committed), fontdue
  rasterized, no fontconfig, byte-deterministic (tested).
- Desktop **steel blue `#4C719E`** (`aiiro_theme::DESKTOP`, single
  source of truth used by `render_offscreen`).

## What shipped

- **`crates/aiiro-theme`** — tokens + `draw_frame` + `button_rect`/
  `hit_test_button` (painting and hit-testing derive from one function) +
  `content_rect`/`frame_size` + `measure_text`/`text_box_height`/
  `draw_text`. Deps: tiny-skia + fontdue only — **no wayland link**
  (AGENTS invariant; `cargo tree -p aiiro-theme | grep -c wayland` → 0).
- **Compositor integration** (`render_offscreen.rs`): themed frame around
  the content hole; active/inactive follows keyboard focus; hover maps
  anvil's right-button hover to Realize; title from xdg role data;
  desktop fill from `aiiro_theme::DESKTOP`.
- **Decoration negotiation tested end-to-end**: `aiiro-testclient --ssd`
  requests `zxdg_toplevel_decoration_v1` server-side mode; nested tests
  assert `is_ssd` *and* outline/tan-bar/realize-outline/left-aligned
  title-ink/content-hole pixels.
- **`theme-diff`** binary: six states byte-compared against committed
  `tests/golden/` (zero tolerance — rendering is deterministic).
  `AIIRO_BLESS=1` re-blesses only after Nick's sign-off.
- **gitignore corrected** (was inverted): goldens now committable and
  committed; `tests/reference/` genuinely ignored (probe-verified).

## Commands run (all green, 2026-12-14)

```
cargo test -p aiiro-theme                                  # 8 pixel tests
cargo run  -p aiiro-theme --bin theme-diff                 # 6 goldens ok
cargo test -p aiiro-compositor --no-default-features       # nested tier green
cargo clippy -p aiiro-theme --all-targets                  # clean
cargo clippy -p aiiro-compositor --no-default-features --tests
cargo clippy -p aiiro-compositor --tests                   # clean
cargo clippy -p aiiro-testclient                           # clean
cargo tree -p aiiro-theme | grep -c wayland                # 0
```

## Scars (so we don't repeat them)

1. **fontdue `Metrics.ymin` is the bbox BOTTOM above the baseline**
   (PositiveYUp). Correct screen top = `baseline − (ymin + height)`.
   Two successive bugs: bitmap-top alignment (floated round letters —
   Nick caught it in review), then `baseline − ymin` (shifted the run
   down a cap height, clipping titles at the bar separator). Pinned by
   `glyphs_share_a_baseline_not_bitmap_tops`.
2. **TeX Gyre OTFs (CFF) have no `vertical_line_metrics` in fontdue** —
   `None`. Fallbacks are measured constants (cap 0.79·px, box 1.08·px);
   if the font changes, re-measure.
3. **Bevel corner precedence**: dark edges first, light over them.
4. **`PixmapMut` has no `make_mut`** in tiny-skia 0.11 — index
   `pixels_mut()` with `y*width+x`.
5. **xdg-decoration mode is `Mode::ServerSide`** under
   `wayland_protocols::xdg::decoration::zv1` (feature `unstable`).
6. **`thiserror` is only used by feature-gated modules** — now an
   optional dep enabled by `udev`/`xwayland`.
7. **`.gitignore` was inverted**: `!tests/reference/**/*.png` un-ignored
   the IRIX crops (legal line!) while `*.png` silently excluded our own
   goldens from the first Phase-2 commit. Verify ignore rules by
   `git ls-files` / probe-staging, not by reading the file.
8. **Transparent pixels are (0,0,0,0)** — pixel tests must check alpha
   before calling a pixel "ink".

## Not verified / Nick should check

- **Pressed/hover treatments** (inverted bevel, darker face) are not in
  any reference we have — send a crop of a pressed button or a
  frame-menu-open shot and I'll match it.
- **Border strip around the content** reads right at 1:1 in review
  shots; compare against the reference's window edges at 100%.
- **Realize/minimize glyph proportions** — eyeball vs the reference's
  buttons; they're close but mine may be a hair small.
- GL renderer still draws anvil SSD colors (Phase 7, needs the Spark —
  no GPU on this box).
- Button *press* from real pointer grabs is not wired (hover is);
  pressed visuals exist in the theme + goldens only.
