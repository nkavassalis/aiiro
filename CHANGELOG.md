# Changelog

All notable changes to aiiro (藍色). Dates are `YYYY-MM-DD`.

## Unreleased

### Phase 2 — SSD engine + 4DWM theme (2026-12-14)

- **`aiiro-theme` crate**: the 4DWM frame painter as pure functions to
  pixels (tiny-skia + fontdue only, no wayland link) — 2px raised bevels,
  solid raised active title bar, 50% checkerboard stipple inactive bar,
  beveled square buttons with hover/pressed (inverted bevel), original bold
  "4" menu mark, centered title in **bundled TeX Gyre Heros Bold** (GUST
  Font License committed; fontdue rasterization, no fontconfig anywhere).
- **Compositor SSD**: `render_offscreen` now paints the themed frame around
  the content hole (focus-driven active/inactive, hover states, xdg title)
  instead of the anvil demo bar.
- **Decoration negotiation tested**: `aiiro-testclient --ssd` requests
  server-side mode via `zxdg_decoration_manager_v1`; nested test asserts
  `is_ssd` + bevel/stipple-free solid active face/button/title-ink/content
  pixels.
- **`theme-diff`** golden-image binary: six decoration states byte-compared
  against committed `tests/golden/` (zero tolerance — rendering is
  deterministic); `AIIRO_BLESS=1` re-blesses only after Nick's sign-off.
- Naming prose fixed: 藍色 (*ai-iro*) is **indigo**, not "blue"
  (README/PLAN).

### Phase 1 — minimal compositor: first real pixels (2026-12-14)

- **CPU rendering**: `render_offscreen` (tiny-skia) paints the IRIX-gray
  desktop, SSD header bars, and client ARGB8888 buffers back-to-front;
  `aiiro-headless` writes a proof screenshot once the first window has a
  buffer. Verified: 320×240 of client gray `(179,179,179)` on desktop gray
  `(152,152,152)`.
- **Window management**: click-to-focus + raise (was anvil's), `Super+Tab`
  view cycling (MRU ring in `state.rs`), window close → space unmap +
  view-ring prune + focus clear via a destruction-hook + reap timer
  (anvil left dead windows in the space forever).
- **4DWM drags**: Super+left-drag moves a window from anywhere;
  Super+right-drag resizes from the bottom-right (`try_super_drag_move` /
  `try_super_drag_resize`, `resize_request_xdg` extracted for compositor-
  initiated resize).
- **`headless::map_headless_output()`**: virtual 1280×1024 output —
  focus/raise hit-testing runs through outputs; without one nothing ever
  focuses, silently.
- **`aiiro-testclient` grew real toolkit behavior**: acks every configure,
  allocates a fresh correctly-sized buffer per configure, calls
  `set_window_geometry`, flushes after every commit (the flush was a real
  bug: unflushed mapped-buffer commits never reached the compositor).
- **Nested tier 2 → 7 tests** (+ shared `tests/common` harness, pixel
  tests, state-transition tests, Super-drag move/resize tests); clippy
  clean on all targets; `main.rs` de-anvilled. `docs/phase-1.md` records
  the eight scars.
- Fixed the `airoo` → `aiiro` typo across README/PLAN/Cargo descriptions.

### Phase 0 — spike (2026-12-14)

- Workspace scaffolded: `crates/aiiro-compositor` (Smithay `v0.7.0` anvil
  copy, renamed `anvil::` → `aiiro::`) and `crates/aiiro-testclient`
  (toolkit-free xdg-shell client).
- `aiiro-headless` dev binary + `scripts/dev-nested-test.sh` (pidfile-based
  restart) for nested runs on the GPU-less dev box.
- Nested test tier: `tests/bare_server.rs` (raw server liveness) and
  `tests/nested_headless.rs` (full handshake: registry → toplevel map →
  configure-ack → attach, confirmed from both server and client sides).
  Run with `--no-default-features` (pure-Rust server backend).
- `docs/spike-0.md`: exact crate versions, commands, and the four real bugs
  found (client-side `dispatch_pending` never reads; server must
  `flush_clients()` after dispatch; system libwayland backend never flushes
  nested; client must `conn.flush()` its initial commit).
- PLAN.md, README (aiiro (藍色) naming convention), MIT LICENSE.
