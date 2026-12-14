# Phase 2 — SSD engine + 4DWM theme

What shipped on `feat/ssd-theme`, and how it was verified.

## What shipped

- **`crates/aiiro-theme`** — the theme crate. **Links no wayland** (AGENTS.md
  invariant): deps are `tiny-skia` + `fontdue` only. Single source of truth
  for chrome pixels *and* chrome geometry:
  - tokens: `FACE #b3b3b3`, `HILITE #fff`, `SHADOW #6e6e6e`, `STIPPLE #787878`,
    `INK #000`, `HOVER_FACE #989898`, `BEVEL = 2`, `HEADER_H = 28`
    (`TOP_CHROME = 32`), `BUTTON = 16`, `TITLE_PX = 13`;
  - `draw_frame(w, h, title, &FrameState) -> Pixmap` — outer 2px raised bevel,
    solid raised active bar / **50% checkerboard stipple** inactive bar with
    sunken bevel, centered bold title, beveled square buttons
    (`Menu` left — an original bold "4" mark, never the SGI logo — and
    `Minimize Maximize Close` right), pressed = inverted bevel, hovered =
    darker face;
  - `button_rect` / `hit_test_button` — painting and hit-testing derive from
    the same function so they can never disagree;
  - `content_rect` / `frame_size` — the transparent content hole;
  - font: **TeX Gyre Heros Bold bundled** in `assets/` (135 KB OTF from the
    official CTAN `tex-gyre` package, sha256 `b170162835f4efc2…`, GUST Font
    License text committed beside it). Rasterized via `fontdue` — no
    fontconfig anywhere, so rendering is byte-deterministic (there is a test
    for exactly that).
- **Compositor integration** (`render_offscreen.rs`): the SSD path now paints
  the real themed frame around the content hole (was the anvil green demo
  bar). Active/inactive follows the keyboard focus; hover maps from the
  existing `HeaderBar` hover flags. Title comes from the xdg role data.
- **Decoration negotiation tested end-to-end**: `aiiro-testclient --ssd`
  requests `zxdg_toplevel_decoration_v1` server-side mode; the nested test
  asserts the compositor takes over (`decoration_state().is_ssd`) *and* that
  the rendered frame has bevel/button/title/content pixels in the right
  places.
- **`theme-diff` binary** (PLAN §6 fidelity diffs): renders six decoration
  states and byte-compares against committed goldens in
  `crates/aiiro-theme/tests/golden/`. Tolerance is **zero** because rendering
  is deterministic. Re-bless only after Nick's visual sign-off:
  `AIIRO_BLESS=1 cargo run -p aiiro-theme --bin theme-diff`.

## Commands run (all green, 2026-12-14)

```
cargo test -p aiiro-theme                                  # 7 pixel tests
cargo run  -p aiiro-theme --bin theme-diff                 # 6 goldens ok
cargo test -p aiiro-compositor --no-default-features       # 10 nested tests
cargo clippy -p aiiro-theme --all-targets                  # clean
cargo clippy -p aiiro-compositor --no-default-features --tests
cargo clippy -p aiiro-compositor --tests                   # clean
cargo clippy -p aiiro-testclient                           # clean
```

## Scars (so we don't repeat them)

1. **Bevel corner precedence**: draw the dark bottom/right edges *first*,
   then light top/left over them, or the corners read sunken on a raised
   frame. (First version drew light first; the top-right corner came out
   shadow.)
2. **`PixmapMut` has no `make_mut`** in tiny-skia 0.11 (it's on `Pixmap`);
   for sub-rect pixel loops, index `pixels_mut()` directly with
   `y * width + x`.
3. **fontdue 0.9 `Metrics`** fields are `xmin`/`ymin` (not `x`/`y`);
   `from_bytes` wants `&[u8]` (`&bytes[..]`, not the `include_bytes!` array
   reference).
4. **Test sampling windows must clear the button clusters** — the first
   "stipple density 0.43" failure was the test sampling *under* the minimize
   button, not a renderer bug. Same for narrow frames: `draw_frame` drops
   the menu button when the clusters would overlap.
5. **xdg-decoration mode enum is `Mode::ServerSide`/`ClientSide`** (the
   wire entries are `server_side`/`client_side`), and the module lives under
   `wayland_protocols::xdg::decoration::zv1` behind the `unstable` feature.
6. **`thiserror` is only used by feature-gated modules** (`udev`,
   `cursor`/xwayland) — it is now an optional dep enabled by those features,
   otherwise the `--no-default-features` build warns "unused dependency".

## Not verified / Nick should check

- **Color fidelity vs real 4DWM.** The token values are best-effort from
  memory of IRIX screenshots; the authoritative check is side-by-side
  against the gitignored `tests/reference/` crops. Drop the crops in and
  eyeball `crates/aiiro-theme/tests/golden/*.png`, then tell me which
  tokens to nudge (stipple darkness and SHADOW tone are the likely ones).
  Re-bless goldens after sign-off.
- **Title vertical centering** at 13 px Heros in a 28 px band — eyeball
  `active.png`.
- The compositor's GL path (`render.rs`, real hardware) still draws the
  anvil SSD colors; wiring the theme there is Phase 7 work on the Spark
  (this box has no GPU, so the GL path cannot even start nested).
- Button *press* from a real pointer press (mouse-down visuals) — hover is
  wired, press needs the SSD pointer-grab path; pressed visuals are
  unit-tested in the theme and exercised in goldens only.
