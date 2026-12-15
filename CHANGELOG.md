# Changelog

All notable changes to aiiro (藍色). Dates are `YYYY-MM-DD`.

## Unreleased

### Phase-7 prep: the udev backend builds at all (2026-12-14, `feat/phase7-prep`)

- **The `udev` feature had never compiled** — missing
  `smithay/backend_session` + `backend_session_libseat`. Fixed; clippy
  0 under `--no-default-features --features udev`.
- Removed a dead `renderer_sync` cfg block (no such feature in smithay
  0.7.0); fixed the clippy nits that only surface under `udev`.
- **File logging**: `AIIRO_LOG_FILE=/path` tees to stderr + file
  (append; disk failures never kill the compositor; no new dep).
  Default level `info` when `RUST_LOG` unset.
- `docs/playground.md`: try `--tty-udev` on a free VM — Hyper-V
  (in-kernel `hyperv_drm` KMS, llvmpipe GL) or VirtualBox 7 with 3D
  accel — real seat, real KMS, no paid software, no account-signup
  requirements. Smoke checklist included. NVIDIA-specific risk stays
  parked for a future Spark day.
- `packaging/aiiro.session` + `docs/phase-7-prep.md` (Spark survey:
  GB10, driver 580.173.02, **nvidia-drm not loaded / no connectors**,
  headless server config; gating risks + bring-up runbook — each
  system change needs Nick's explicit OK).

### GL-path re-anchor (2026-12-14, `feat/gl-reanchor`)

The Phase-6 hit-model fix left the GL renderer (Phase-7 GPU box) on the
old anvil model. Aligned — and found it was wrong in the same way plus
one more:

- **Header now draws at the frame origin** (`loc - (inset, TOP_CHROME)`)
  and content at its own location; the old code drew the header AT loc
  and pushed content down by the header height.
- **GL button placement comes from `aiiro_theme::button_rect`** — the
  same geometry the offscreen painter and `HeaderBar::clicked` use. The
  old code used anvil's close/maximize-right-of-width math, which does
  not match the measured theme. (SolidColor buffers remain Phase-7
  placeholders for theme-painted buttons.)
- **`geometry()` is now the CONTENT rect** (the old model grew it
  downward by the header height — clicks 0..32 px below any window were
  swallowed). The frame belongs to `bbox()` (the input region). The
  smithay anchor trap: `Element::bbox = element.bbox() + location -
  element.geometry().loc` — extending BOTH double-shifts the frame;
  pinned by unit tests (`ssd_frame_origin`, button placement).
- `ssd_frame_origin` is the single source of the frame-origin math for
  the offscreen pass, the GL path and the hit model.
- x11 `configure` / `OldGeometry` now pass the CONTENT rect (an X
  client must never be told its geometry includes our chrome).
- Two test-lifetime flakes fixed (toolchest launch 15 s lifetime vs
  15 s pump; offscreen pixel test 3 s lifetime): clients died while the
  pump was still waiting under parallel load. 4 consecutive clean
  full-tier runs after.
- Gate note: the xwayland feature must be in the gate — the x11.rs
  edits only compile under `--features xwayland` and a broken
  `Rectangle::from_loc_and_dims` slipped through a defaults-off gate.

+2 unit tests (lib tier 9).

### config.toml (PLAN phase 4, 2026-12-14, `feat/config-toml`)

- `$AIIRO_CONFIG` or `$XDG_CONFIG_HOME/aiiro/config.toml`; defaults are
  the built-in table. Sections: `[desks] count`, `[panel] enabled`,
  `[apps] terminal`, `[toolchest] commands` (label → command line;
  `AIIRO_CMD_*` env still overrides), `[shortcuts]` (action → combo
  like `"Super+Shift+Tab"`, replacing defaults per action).
- **Never fatal**: a bad file logs and keeps defaults; a bad hot reload
  keeps the last good config. `deny_unknown_fields` catches typos.
- **Hot reload** on a 1 s mtime timer (desks/panel apply live;
  shortcuts and commands are read through `config` at use time).
- **Hard-coded escape hatches, deliberately NOT configurable**:
  ctrl+alt+BackSpace quits (a broken config can't lock you out),
  VT-switch, Super+1..9. Super+q is now a *configurable default* — the
  hatch is the BackSpace one.
- Key matching is now **exact** (extra held modifiers no longer fire
  the legacy table's loose matches).
- Flake fixed: Toolchest-launched apps inherit the compositor's
  `XDG_RUNTIME_DIR` (captured at socket-bind) instead of the
  process-global env, which parallel tests (or any later setenv) could
  move under them. 4 consecutive clean full-tier runs after.
- `config.example.toml` documents every key. Fuzz test: 20k seeded
  garbage inputs, parser never panics. 4 new nested tests + 5 config
  unit tests (lib tier 7).
- Still deferred (recorded): theme-color overrides (measured colors
  belong behind Style-Manager-era UI, not a string parser) and
  per-app CSD overrides.

### Phase 6 + polish (2026-12-14, `feat/phase6-polish`)

- **XWayland (PLAN phase 6)**: `--features xwayland` compiles and runs;
  real `xterm` maps against the compositor's Xwayland, gets the themed
  SSD frame (pixel-checked), and is reaped when the client dies.
  Runtime-skips when no `Xwayland` binary exists. X11 windows clamp
  right of the panel and land on the current desk like xdg ones.
  (`xterm`/`xwayland` apt packages installed on the dev box for the tier.)
- **Toolchest actions launch real apps**: `AIIRO_CMD_<LABEL>` env vars
  (upper snake, non-alnum → `_`) hold a command line run via `sh -c`
  with `WAYLAND_DISPLAY` set. No era apps are baked in — unset is an
  honest no-op. Tested end to end (Help → testclient window appears).
- **Shade is a real roll-up**: shaded windows paint chrome-only (no
  content strip) and no longer swallow clicks below the title bar
  (`window_visible_bbox`).
- **Alt+F4** closes the focused window (era-standard; named in PLAN).
- **Hit model re-anchored to the render (major latent bug fixed).**
  The anvil-copied SSD model put the header hit area at `loc..loc+32`
  and extended the bbox DOWNWARD, while the render paints the chrome
  ABOVE `loc` — the visible title bar was unclickable on a real device
  and clicks 0–23 px *inside the content* triggered header actions.
  Worse, the legacy `HeaderBar::clicked` closed the window on the
  rightmost button — where the MEASURED theme paints Realize (no close
  button exists). Now: bbox == drawn frame rect; header hit = painted
  chrome rows only; button hits go through `aiiro_theme::hit_test_button`
  (painting and clicking share one geometry, invariant #12 discipline);
  Minimize→minimize, Realize→maximize, plain bar press→move (4DWM).
  `aiiro_theme::button_rect` made panic-proof (saturating) for
  degenerate widths.
- Tests: +1 xwayland, +1 shade, +1 toolchest-launch, +1 keybinding
  (lib tier 7); frame_menu tier 13.

### Deviations from PLAN §5 numbering (honesty note)

Actual order so far: desks (PLAN-5 part) early in Phase 4; Front Panel
in-compositor (not a layer-shell `aiiro-panel` app) in Phase 5;
PLAN-4 `config.toml` still open — Toolchest commands are env vars for
now and should migrate into it.

### Phase 5 — Front Panel (2026-12-14, `feat/front-panel`)

- **Toolchest painted from measurement** (`tests/reference/
  Irixnetscape.png` top-left): gray `#808080` face, black outlines,
  italic labels, header row. Canonical items Desktop / Selected /
  Internet / Find / System / Help (the reference's "SOFTIMAGE Products"
  is that user's install, not canonical). Clicking an item opens its
  menu (items from the video frame: checks + submenu arrows); actions
  are stubs — app launching is Phase 6.
- **Panel body is ORIGINAL design in the measured language** (desk
  switcher + iconified-window rows): no reference capture shows the
  full-height Front Panel. Do not present it as fidelity.
- Panel is **always on, always on top** (4DWM): rendered above windows,
  below menus; its strip owns pointer events; new windows are clamped
  right of it.
- **Iconified windows now restore by clicking their panel icon** — the
  real 4DWM path. Super+Shift+Tab stays as the keyboard stopgap.
- `FrameMenuState` gained `kind: MenuKind::{Frame,Toolchest}` +
  `window: Option<..>`; activation dispatches by provenance.
- Fixed a latent panic: `HeaderBar::clicked` subtracted button widths
  from the header width unguarded — windows narrower than 54 px
  overflowed (found by a misrouted test click; now `saturating_sub`).
- 3 new nested tests (`tests/front_panel.rs`), 2 new theme tests
  (14 total), 2 new goldens (`panel_desk0`, `panel_desk2`) — 10 goldens
  byte-exact.

### Phase 4 — 4DWM desks (2026-12-14, `feat/desks`)

- Desks implemented as **one Space + per-window desk tag + visibility
  filter** (4DWM desks are window assignments, not viewports — the
  multi-Space refactor wasn't worth it). `desk_count = 4`, new windows
  land on the desk they were opened on.
- **Hard boundaries**: off-desk windows neither render nor hit-test.
  Every hit-test path must go through `desk_element_under` (or filter
  with `window_on_current_desk`) — `Space::element_under` is now a
  footgun (Super+drag hit-tests were converted; any new caller must be
  too).
- `Stick` (frame menu) now means what 4DWM meant: visible on ALL desks.
- Bindings (ORIGINAL — 4DWM switched desks via the Front Panel
  switcher, which is Phase 5): **Ctrl+Alt+Left/Right** switch desks
  (wrapping, focuses the topmost window of the new desk);
  **Ctrl+Alt+Shift+Left/Right** send the focused window to another
  desk. Shift branches must precede plain ones (same keysym).
- Minimize-restore jumps to the window's desk (4DWM panel-restore
  behavior).
- 4 new nested tests (`tests/desks.rs`) + 1 keybinding unit test.

### Keyboard operations + minimize stopgap (2026-12-14, `feat/keyboard-ops`)

- **Alt+space** opens the frame menu on the keyboard-focused window
  (Motif system-menu idiom — ORIGINAL convenience, no 4DWM reference
  shows a keyboard-triggered frame menu). Fully keyboard-operable from
  there (↑/↓, Enter, Esc).
- **Super+Shift+Tab** restores the most recently minimized window —
  documented STOPGAP until the Phase-5 Front Panel (4DWM restored via
  the panel icon). Minimized windows now live in a `minimized_windows`
  list (the Space holds only mapped windows) with their pre-minimize
  location and a monotonic stamp for most-recent-first restore.
- README gained a Controls table (first user-facing input doc).
- 2 new nested tests (frame_menu tier now 12) + 2 keybinding unit tests
  (lib tier now 5), incl. Super+Shift+Tab beating Super+Tab on the same
  keysym.

### Interactive Move / Size grabs — 4DWM's signature interaction (2026-12-14, `feat/interactive-grabs`)

- Frame-menu **Move** and **Size** are live (no longer stubs). Modal
  compositor-side grabs (not pointer grabs — menu activation via keyboard
  Enter has no button serial): pointer motion drags the window / bottom-
  right corner; **arrow keys nudge 1 px, Shift+arrow 10 px** (the coarse
  step is our choice — no reference); Enter or click confirms; Escape
  restores the geometry **as of grab start** (4DWM semantics), not the
  spawn geometry.
- Arrow deltas accumulate in `InteractiveGrab` — reading the toplevel's
  `current_state` between presses collapsed them (it only advances on
  client ACK; five presses produced one step).
- Input routing: the grab consumes pointer motion/buttons and all keys
  while active (same modal pattern as the menu).
- 3 new nested tests (frame_menu tier now 10): arrows+Escape restore,
  pointer drag + click-confirm, Size grow via coarse arrows + Enter
  confirm + Escape-restores-grab-start-size.
- Harness scar: the unique runtime-dir name must stay SHORT — the
  Wayland socket path must fit `SUN_LEN` (~108 B); full test names
  overflowed it.

### Frame menu operations — Phase 3 begins (2026-12-14, `feat/frame-menu`)

- Right-click the SSD frame opens the 4DWM frame menu at the pointer
  (Move, Size, Minimize, Maximize, Shade, Stick, Above, Below, Close +
  Extras separator). Compositor-owned modal overlay: while open, every
  key and pointer event goes to the menu, never the client (4DWM menus
  swallowed all input).
- Actions wired: Close (xdg close), Minimize (unmap + flag; Front Panel
  restores it in Phase 5), Maximize/Unmaximize toggle, Shade (roll-up:
  chrome only, client hidden), Stick (state until Phase 4), Above/Below
  (`Window::override_z_index` + remove/re-insert — Space only sorts on
  insert). Move/Size interactive grabs are the next commit on this
  branch.
- Pointer: motion selects, release activates (inside) or dismisses
  (outside). Keyboard: Up/Down (skipping separators), Return, Escape.
  Menu clamped into the output; Stick's ✓ reflects window state.
- New nested tier `tests/frame_menu.rs` (7 tests): open+render pixels,
  client-area right-click does NOT open, keyboard nav + Minimize,
  Close exits the client, Escape/outside-release dismiss without acting,
  pointer select+release, Above/Below stacking.
- **Scar (do-not-touch grade)**: calling `data.pointer.current_location()`
  from inside a `PointerTarget` handler self-deadlocks — smithay's
  `PointerHandle::button` holds the pointer's inner mutex across
  dispatch and `current_location` takes the same lock. It hangs SILENTLY
  (no panic). Use the SSD's tracked `header_bar.pointer_loc` instead.
  Also: `RefCell` double-borrow of `decoration_state()` across a
  re-entrant call inside pointer dispatch surfaced as a hang, not a
  panic — scope your borrows.
- Test harness: `XDG_RUNTIME_DIR` is process-global while calloop reads
  it at socket-bind — `Harness::boot` now serializes under a boot lock
  and gives every test thread its own runtime dir.

### Text is 1-bit by default — era-correct (2026-12-14, `feat/dynamic-chrome`)

- Measured the lossless reference: IRIX title text has **exactly 4 color
  levels** (pure ink on face, zero intermediate grays) — X11 core drew
  1bpp bitmap glyphs. Our antialiased text was the anachronism, not the
  aliased check mark.
- `Smoothing::{Bit, Antialiased}` + `draw_text_smoothed`; `draw_text`
  defaults to **Bit** (threshold at coverage ≥128). `Antialiased` is for
  future HiDPI presentation, not fidelity. Test pins Bit = exactly 2
  levels on a solid face, AA > 4 levels.
- PLAN §7.6 "bitmap title font toggle (post-v1)" is now this default —
  the toggle exists; the hand-tuned bitmap font stays post-v1 polish.

### Frame menu painter — original design (2026-12-14, `feat/dynamic-chrome`)

- `aiiro-theme` gained the frame menu: `MenuItem`/`frame_menu_items()`
  (Move, Size, Minimize, Maximize, Shade, Stick, Above, Below, Close +
  separator), `draw_menu`, `menu_size`, `hit_test_menu` (painting and
  hit-testing share row math).
- **Original design, honestly labeled**: black outline + gray palette +
  bevels + **italic** Heros (menu text is italic everywhere in the
  reference), reverse-video selection is the era-standard Motif idiom —
  NOT IRIX-verified (no menu-open screenshot in `tests/reference/` yet).
  Goldens `frame_menu[_hover].png`; 2 new pixel tests (10 total).
- Pressed/hover chrome remain original-but-in-style (documented as such).
- **Video reference mined** (Nick's link, YouTube `Dr6ShfOED1o`, IRIX 6.5
  on real INDY hardware): Toolchest menus-open frame + "Shut Down the
  System" dialog frame saved to `tests/reference/` (gitignored). Measured
  corrections: menu/dialog face is IRIX silver **`#C0C0C0`** (was
  `#808080` — too dark; calibrated for the video's ~35 black floor),
  separator etch direction confirmed, check-mark gutter and submenu ▸
  added to `MenuItem` (measured from the Toolchest). Active dialog title
  bar confirmed tan + italic. Reverse-video selection still unverified
  (no selected item in any capture).

### Phase 2 — SSD engine + 4DWM theme (2026-12-14)

- **`aiiro-theme` crate**: the 4DWM frame painter as pure functions to
  pixels (tiny-skia + fontdue only, no wayland link), **measured pixel-by-
  pixel from Nick's IRIX 6.5 reference screenshot** (`tests/reference/`,
  local-only): tan `#A59F80` active title bar / solid gray `#808080`
  inactive (no stipple — the memory-based first draft was wrong and the
  fidelity checklist is corrected), 1px black outline + bar separators,
  2px raised border strip, **two** black-outlined buttons (minimize left,
  realize right — no close/menu button), left-aligned **italic** title in
  **bundled TeX Gyre Heros Italic** (GUST Font License committed;
  fontdue, no fontconfig, byte-deterministic), steel-blue `#4C719E`
  desktop.
- **Compositor SSD**: `render_offscreen` paints the themed frame around
  the content hole (focus-driven active/inactive, hover, xdg title)
  instead of the anvil demo bar.
- **Decoration negotiation tested**: `aiiro-testclient --ssd` requests
  server-side mode via `zxdg_decoration_manager_v1`; nested tests assert
  `is_ssd` + outline/tan/realize-outline/left-aligned-title-ink/content
  pixels.
- **`theme-diff`** golden-image binary: six decoration states byte-compared
  against committed `tests/golden/` (zero tolerance — rendering is
  deterministic); `AIIRO_BLESS=1` re-blesses only after Nick's sign-off.
- **Baseline rendering regression caught in review** (Nick): per-glyph
  bitmap-top alignment floated round letters; then `baseline − ymin`
  shifted runs down a cap height. fontdue `ymin` is the bbox **bottom**
  above baseline → top = `baseline − (ymin + height)`. Pinned by a pixel
  test (`glyphs_share_a_baseline_not_bitmap_tops`).
- **gitignore fix**: goldens were being ignored (never committed with the
  first Phase-2 push) while IRIX reference crops were *un*-ignored — both
  directions corrected and verified.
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
