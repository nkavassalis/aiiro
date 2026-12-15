# AGENTS.md — working on aiiro (藍色)

## Project mode: REAL

GitHub `nkavassalis/aiiro`, **public**, default branch `main`, work on
`feat/*` branches + PR. Verify `gh auth status` shows `nkavassalis` before any
push. The full gate (both test tiers, lint/clippy, secret scan) must be green
before anything is pushed — see the `ship-gate` skill.

## Purpose

A native-Rust Wayland compositor that reproduces the look and feel of SGI's
4DWM (4D Window Manager) on modern Linux: the measured 4DWM frame
(tan active / gray inactive title bars, black outline, two beveled
buttons — see PLAN §3 and `aiiro-theme`), steel-blue desktop, Front
Panel, the whole aesthetic. Single
user (Nick), personal project, honesty over completeness — every claim in
docs must be something we actually ran. **Spirit: an affectionate,
from-scratch re-implementation — never a reskin of somebody else's
compositor, and never carrying SGI/IRIX bytes.**

The full phase plan, fidelity checklist, and stack rationale live in
`PLAN.md`. Read the section relevant to your task; do not load the whole
file for routine work.

## Layout

```
PLAN.md                      phase plan (0–8), fidelity checklist, risks — the source of truth
docs/spike-0.md              Phase-0 verdict: exact crate versions, commands, the four real bugs
docs/phase-1.md              Phase-1 verdict: what shipped, commands run, the eight scars
docs/phase-2.md              Phase-2 verdict: theme crate, goldens, the eight scars,
                             the reference-measured color table
crates/aiiro-theme/          4DWM theme: tokens + SSD frame painter — pure functions to pixels,
                             NO wayland link (tiny-skia + fontdue only)
  assets/texgyreheros-italic.otf  bundled title font — ITALIC (GUST Font License
                             text committed); bold kept for future chrome
  src/bin/theme-diff.rs      golden-image diff of all decoration states (AIIRO_BLESS=1 to bless)
  tests/pixels.rs            exact-color asserts vs the IRIX reference: outline,
                             tan/gray bars, two buttons, baseline-correct italic,
                             frame menu, determinism
  shell/menu.rs              frame menu state machine: modal input routing,
                             actions, AND the interactive Move/Size grabs
                             (arrow deltas live in InteractiveGrab, not in
                             toplevel current_state — that only advances
                             on client ACK)
  src/lib.rs (menu section)  frame menu painter — face #C0C0C0 MEASURED from
                             tests/reference/video-Dr6ShfOED1o-*.png; reverse-
                             video selection is era-standard Motif idiom, NOT
                             IRIX-verified (see the note there before "fixing")
  tests/golden/*.png         our own blessed renders (never SGI/IRIX assets)
crates/aiiro-compositor/     the compositor (Smithay anvil v0.7.0 copy, renamed anvil:: → aiiro::)
  src/state.rs               AnvilState + init(); calloop wiring, view ring, dead-window reap
  src/headless.rs            HeadlessData (no-output Backend) + map_headless_output() — REQUIRED
                             for focus/raise hit-testing (Space hit-tests through outputs)
  src/shell/mod.rs           CompositorHandler — wl_surface commit; initial configure send
  src/shell/xdg.rs           XdgShellHandler — new_toplevel/popups, move/resize grabs
  src/render.rs              output render loop (GL backends only)
  src/render_offscreen.rs    tiny-skia CPU compositor: desktop + themed SSD frame + client buffers
  src/x11.rs src/winit.rs    windowed dev backends (feature-gated)
  src/udev.rs                bare-metal backend (Phase 7, feature-gated)
  src/bin/aiiro-headless.rs  nested test host: dispatch + flush_clients loop, screenshot
  tests/common/mod.rs        Harness: boot/spawn_client/pump_until(+_child_exit)
  tests/bare_server.rs       raw wayland-server + raw-socket client (server liveness tier)
  tests/nested_headless.rs   AnvilState + spawned testclient; map + server-side buffer receipt
  tests/offscreen_pixels.rs  exact pixel asserts on the CPU-rendered frame
  tests/state_transitions.rs click focus/raise, Super+Tab MRU cycle, close → reap + ring prune
  tests/super_drag_move.rs   Super+left move, plain drag no-op, Super+right resize
crates/aiiro-testclient/     pure-Rust xdg-shell client (no toolkit); acks+commits every configure,
                             fresh buffer + set_window_geometry per configure
scripts/dev-nested-test.sh   build + restart + client run; pidfile-based
```

## How to run

```bash
cargo build -p aiiro-compositor --no-default-features --bin aiiro-headless
XDG_RUNTIME_DIR=/tmp/aiiro-rt ./target/debug/aiiro-headless   # prints WAYLAND_DISPLAY=wayland-N
XDG_RUNTIME_DIR=/tmp/aiiro-rt WAYLAND_DISPLAY=wayland-N ./target/debug/aiiro-testclient
```

You should see the server print `WAYLAND_DISPLAY=...` and the client print
`aiiro-testclient: mapped 'aiiro-testclient' 320x240`. One-shot version:

```bash
./scripts/dev-nested-test.sh          # [client-lifetime-secs]; prints both logs
```

## How to run the tests

```bash
cargo test -p aiiro-compositor --no-default-features   # nested tier: 3 unit + 10 nested tests
cargo test -p aiiro-compositor                         # default features: nested tests self-SKIP
cargo test -p aiiro-theme                              # 8 hermetic pixel tests
cargo run  -p aiiro-theme --bin theme-diff             # goldens byte-diff (must be 0)
```

Current state (2026-12-14): all green under `--no-default-features`; nested
tests skip with a printed message under default features because the `egl`
feature switches the server to the system libwayland backend, which does not
deliver flushed events nested on this box (`docs/spike-0.md` bug #3).
**CI coverage means the `--no-default-features` invocation.**

## Design decisions (and why — don't undo casually)

- **anvil copy, not dependency** — Phase-1+ SSD/theme work must live inside
  the compositor state machine; vendoring anvil (tag `v0.7.0`, commit
  `a166cf4`) and renaming keeps upstream diff-able. Re-syncing with smithay
  means diffing against `anvil` at the same tag, not rewriting.
- **Exact pins** (`=0.7.0` smithay, wayland stack 0.31.9/0.31.10/0.3.10/0.32.8
  in `Cargo.lock`) — the whole stack was frozen at the smithay release we
  vendored from; a stray `cargo update` pulling newer wayland-* minors has
  no test coverage here. If you must bump, bump together and re-run the
  nested tier.
- **Nested tier = pure-Rust server backend** (`--no-default-features`) —
  the system libwayland server (via `egl` → smithay `use_system_lib`)
  queues responses but never writes them to the socket in this nested
  environment (verified: server-side Send-Q pinned at 768 B while
  `flush_clients()` returned `Ok`). The rust backend works; the sys path's
  root cause is deliberately un-investigated until the Phase-7 hardware
  forces the question.
- **Stacking, not tiling** (Nick, PLAN.md §4) — 4DWM predates tiling
  culture; a tiling "improvement" is a fidelity bug.
- **No SGI/IRIX assets ever** — no logos, bitmaps, fonts, screenshots in
  the repo, ever, including tests. Reference screenshots live only in
  gitignored `tests/reference/`; committed goldens in `tests/golden/` are
  our own renders. This is a legal line, not a style preference.
- **`aiiro-testclient` stays toolkit-free** — the spike tier must be able
  to distinguish "compositor broken" from "renderer/toolkit broken". It
  has no EGL, no GL, no deps that can fail for GPU reasons (this box has
  no GPU; `weston-simple-egl` dies here, which is why this client exists).
- **The test client behaves like a real toolkit** (ack + fresh-sized
  buffer + `set_window_geometry` + flush on *every* configure) — a client
  that ignores configures makes interactive resize untestable, and a
  window's `geometry()` is `set_window_geometry` ∩ buffer bbox, not the
  configured size (docs/phase-1.md scar 5).
- **Read committed buffers from `RendererSurfaceState`, never from
  `SurfaceAttributes`** — `on_commit_buffer_handler` *takes* the buffer
  out of current attributes during commit (docs/phase-1.md scar 1).
- **Focus/raise needs a mapped output** — `Space::element_under` /
  `update_keyboard_focus` hit-test through outputs; zero outputs = nothing
  ever focuses, silently. `headless::map_headless_output()` exists for
  exactly this; both the harness and `aiiro-headless` call it.
- **Dead windows are reaped by a destruction hook + 100 ms timer** —
  wayland-server 0.31 has no `ClientDisconnectEvent` and anvil never
  cleans up killed clients; the hook must be `Send + Sync`, so it queues
  to an `Arc<Mutex<Vec<_>>>` and a calloop `Timer` registered in `init()`
  drains it (`reap_dead_windows`: unmap, view-ring prune, focus clear).

## Invariants (test-enforced unless noted)

1. A connected xdg client reaches a mapped toplevel in the compositor
   space — `nested_headless::nested_client_maps_window`.
2. The client itself (not just the server's bookkeeping) confirms
   configure-ack + buffer attach, **and the server must have received and
   applied the buffer commit** (checked while the client is alive —
   post-mortem surface state reads are vacuous, docs/phase-1.md scar 3) —
   same test.
3. The server event loop flushes after every dispatch — enforced by
   construction in `aiiro-headless.rs` and every GL backend's render loop;
   regression = both nested tests fail simultaneously (no dedicated unit
   test yet).
4. The test client reads the socket via `prepare_read()`/`read()` and
   flushes after every commit — `dispatch_pending()` alone neither reads
   nor flushes (wayland-client 0.31 semantics); regression = nested test
   times out or the pixel test renders desktop blue where content belongs.
5. `render_offscreen` paints the client's exact pixels at the window's
   location and the steel-blue `aiiro_theme::DESKTOP` outside —
   `offscreen_pixels::offscreen_render_shows_client_pixels`.
5a0. **Front Panel** (`aiiro_theme::draw_panel` / `hit_test_panel` —
   shared `PanelLayout`, painting and hit-testing cannot disagree):
   always on, always on top, left strip, `panel_button_press` is the
   ONLY entry point for panel clicks (called from `on_pointer_button`
   for real devices; the nested tier drives it directly — seat
   injection is the known device gap). The **Toolchest is MEASURED**
   (Irixnetscape.png: face `#808080`, black outlines, italic labels);
   the **desk switcher and icon rows are ORIGINAL** (no panel-open
   reference exists — re-measure if one arrives, do not "tidy" them
   into fidelity claims). Toolchest menu actions are stubs until
   Phase 6 (app launching). Windows clamp to `x >= PANEL_W + 4`.
5a. **Desks** are one `Space` + `WindowState::desk` + a visibility
   filter — NOT multiple Spaces. **Every** hit-test/render path must
   use `desk_element_under` / `window_on_current_desk`;
   `Space::element_under` ignores desks and is a footgun for new code
   (Super+drag was converted; grep for it before adding callers).
   Desk bindings are Ctrl+Alt+(Shift+)Left/Right — ORIGINAL (4DWM's
   switcher was a panel widget, Phase 5); shift branches precede plain
   ones in the table (same keysym). Restore-from-minimized jumps to
   the window's desk (4DWM panel-restore behavior).
5b. **SSD hit model == the drawn frame** (2026-12-14 re-anchor):
   `WindowElement::bbox` returns the drawn frame rect (extends ABOVE
   `loc` by `TOP_CHROME`, around it by `inset`); header hit rows are
   the PAINTED bar rows in FRAME-local coords; button clicks go
   through `aiiro_theme::hit_test_button(frame_width, ..)` — never
   hand-rolled button math (the legacy anvil close-on-rightmost logic
   contradicted the measured theme and was deleted: Minimize→minimize,
   Realize→maximize, bar press→move). `HeaderBar` stores FRAME-local
   pointer + FRAME width; `hovered_at(fw)` is what the render uses.
   Test pointer helpers must pass focus point = window loc and event
   location = global over the painted bar. **The GL path is re-anchored
   too** (2026-12-14): header at `ssd_frame_origin` (the single source
   of that math), content at loc, GL buttons via
   `aiiro_theme::button_rect`. `geometry()` = CONTENT rect, `bbox()` =
   frame rect — smithay anchors via `bbox() + location - geometry().loc`,
   so extending BOTH double-shifts the frame (the trap that broke the
   first attempt; unit tests pin it). x11 `configure`/`OldGeometry`
   must pass the CONTENT rect — never `element_bbox` (that's the frame).
   **The gate must include `--features xwayland` AND `--features udev`**
   (clippy/check): x11.rs only compiles under xwayland, and the udev
   backend sat broken-until-Phase-7-prep precisely because no gate ever
   built it.
5c. **Shade** = chrome-only render + `window_visible_bbox` (clicks
   below the title bar reach through).
5d. **Toolchest launches** come from `config.toml`
   `[toolchest.commands]` (label upper-snake → command), with
   `AIIRO_CMD_<LABEL>` env as an override; `sh -c` with
   `WAYLAND_DISPLAY` **and the compositor's captured `runtime_dir`**
   in the child env — never the process-global `XDG_RUNTIME_DIR`
   (parallel-test flake, 2026-12-14). No era apps baked in.
5e. **config.toml** (PLAN phase 4): load at init (`$AIIRO_CONFIG` else
   `$XDG_CONFIG_HOME/aiiro/config.toml`), hot reload on a 1 s mtime
   timer; **a bad file is never fatal** (defaults survive load, last
   good survives reload). `[shortcuts]` replaces defaults per action;
   matching is EXACT on modifiers. ctrl+alt+BackSpace quit, VT-switch
   and Super+1..9 are hard-coded escape hatches — keep them
   non-configurable (a broken config must not lock you out). Theme
   colors and per-app CSD are deliberately NOT config keys yet
   (measured colors, invariant #12).
6. Click focuses + raises; `Super+Tab` cycles MRU and raises;
   `Super+Shift+Tab` restores the most-recently-minimized window
   (STOPGAP — the Phase-5 Front Panel is the 4DWM restore path; remove
   the binding then). Minimized windows live in
   `AnvilState::minimized_windows` (Space holds only mapped windows);
   keep that list reaped by `IsAlive`. `Alt+space` opens the frame menu
   on the focused window (Motif idiom, original convenience); the
   shift+Tab branch must precede logo+Tab in the binding table (same
   keysym). Closing a
   client unmaps the window and prunes the view ring —
   `state_transitions::click_focus_raise_and_super_tab_cycle`.
7. Super+left-drag moves a window by the pointer delta; plain drag does
   not; Super+right-drag resizes from the bottom-right —
   `super_drag_move` (both tests).
8. `aiiro-theme` must not link wayland — deps are tiny-skia + fontdue only;
   pure functions to pixels. (Cargo.toml-review enforced; `cargo tree -p
   aiiro-theme` must show no wayland crates.)
9. Theme chrome geometry == compositor SSD geometry:
   `aiiro_theme::TOP_CHROME == crate::shell::HEADER_BAR_HEIGHT` —
   `offscreen_pixels::ssd_chrome_height_matches_compositor`.
10. An `--ssd` client gets the themed frame: compositor reports
    `decoration_state().is_ssd` AND the render shows the 1px black outline,
    tan active bar, black-outlined realize button, left-aligned title ink
    after minimize, and content in the hole —
    `offscreen_pixels::ssd_window_gets_themed_frame`.
11. Theme rendering is byte-deterministic (bundled font, no fontconfig) and
    goldens must match with **zero** differing bytes —
    `pixels::rendering_is_deterministic` + `theme-diff`.
12. Title glyphs share the font **baseline** (top = `baseline − (ymin +
    height)` in fontdue terms) — caps rise above x-height, `g` descends —
    `pixels::glyphs_share_a_baseline_not_bitmap_tops`. **Theme colors are
    pinned to the values measured from `tests/reference/Irixnetscape.png`
    (tan `#A59F80` active / gray `#808080` inactive, black outline,
    steel-blue `#4C719E` desktop) by the pixel tests — do not "tidy" them
    back to the old gray/stipple guesswork.**

## Conventions

- Display name in prose/README is **aiiro (藍色)**; `aiiro` alone for
  repo/crate/binary/path/code identifiers.
- New compositor features start as a failing nested test in
  `crates/aiiro-compositor/tests/`, then the handler code.
- Keep the anvil diff visible: when editing vendored files, prefer minimal
  hunks so `diff -r` against upstream anvil at `v0.7.0` stays reviewable.
- Kill dev processes by pidfile (`/tmp/aiiro-headless.pid`) or bracket
  pattern (`pgrep -f '[a]iiro-headless'`) — never bare `pkill -f
  aiiro-headless` (self-match kills the shell).

## Known issues / TODOs

- Sys-backend nested flush failure — root cause unknown, deliberately
  deferred (see Design decisions; forensics starting point in
  `docs/spike-0.md`).
- Rendering is CPU/offscreen only (tiny-skia → `Pixmap`/PNG). A windowed
  GPU/GBM presentation path is Phase 7; the winit/x11 presentation path is
  un-exercised (no GPU here).
- SSD button **press** from a real pointer press is not wired (hover is);
  pressed visuals are theme-unit-tested and in the goldens only. Corner
  grips (vs Super+right anywhere) also still open — decide with Nick when
  the frame menu lands.
- Theme colors are **measured** from one reference screenshot
  (`tests/reference/Irixnetscape.png`); pressed/hover treatments are NOT
  in any reference yet. Nudge tokens in `aiiro-theme/src/lib.rs` (pixel
  tests will fail if you drift from measured values — update them only
  with a new measurement) and re-bless goldens (`AIIRO_BLESS=1 cargo run
  -p aiiro-theme --bin theme-diff`), never bless blindly.
- The GL renderer (`render.rs`, real hardware) still draws the anvil SSD
  colors — wiring `aiiro-theme` there is Phase 7 (needs the Spark; this box
  has no GPU).

## Testing limitations / unverified

- **No GPU on the dev box** (`/dev/dri` absent): nothing has ever rendered
  on a GPU. GL paths in the vendored backends are compile-checked only.
- **Real-device input plumbing** (libinput → `on_pointer_button` /
  `process_keyboard_shortcut`) is untested — tests inject at the
  compositor's own entry points; the backend event plumbing is smithay's.
- **Theme colors are measured from one reference screenshot**
  (`tests/reference/Irixnetscape.png`, provided by Nick 2026-12-14) —
  single-window-state coverage: pressed/hover chrome and the frame menu
  remain unverified against IRIX until more crops arrive.
- SSD button press visuals from real pointer input, and the GL renderer's
  SSD path, are unverified (see Known issues).
- The **system libwayland server backend nested failure is unrepro'd at
  source level** — we know the symptom precisely (Send-Q stuck) but not the
  why. Phase 7 on the DGX Spark exercises the real backends for the first
  time.
- `cargo test` with default features skips both nested tests — a green
  default-features run means nothing; CI and the gate must run
  `--no-default-features`.
- No CI workflow exists yet; the gate is manual per push (ship-gate).
- Client-side decorations path (clients ignoring SSD negotiation) untested
  — needs a GTK/Qt client on hardware.
- Frame-menu keyboard modal routing (the intercept inside
  `keyboard.input`'s closure) is exercised only through `menu_key`
  directly in tests — real key injection through the seat (needs a real
  keyboard device / `KeyboardHandle::input` with a keymap) is untested
  on this box. Same known gap as all other keyboard paths.
- Interactive Move/Size: the 1 px arrow step matches 4DWM's pixel nudge;
  the Shift coarse step (10 px) is our invention (no reference). Grab
  confirm-on-click and Escape-restores-grab-start are era-consistent
  but unmeasured (no capture shows the grab itself).

## Do-not-touch list

- `tests/reference/` (gitignored) — IRIX screenshots, local-only by
  decision; never commit, never reference by URL.
- `LICENSE` (MIT, Nick's choice) and the naming convention in `README.md`.
- Exact version pins in root `Cargo.toml` + `Cargo.lock` wayland stack —
  bump deliberately, together, with a nested-tier run.
- `crates/aiiro-testclient/` must never gain a GL/toolkit dependency.
- `crates/aiiro-testclient/` must keep real-toolkit configure behavior
  (ack + fresh-sized buffer + `set_window_geometry` + flush on every
  configure) — the resize and geometry tests depend on it.
- `headless::map_headless_output()` must stay mapped in every harness /
  headless run — without an output, focus/raise silently never fire.
- `docs/spike-0.md` — append, don't rewrite; it's the dated record.
- `docs/phase-1.md` — same: append.
- `docs/phase-2.md` — same: append.

### Pointer-dispatch scars (read before touching any input code)


- **Never call `data.pointer.*` (e.g. `current_location()`) from inside a
  `PointerTarget`/`PointerHandle` handler.** smithay's `PointerHandle::button`
  holds the pointer's inner mutex across dispatch; re-locking it from the
  target handler deadlocks SILENTLY (no panic, no backtrace — the nested
  tier just hangs). Get positions from the SSD's `header_bar.pointer_loc`
  (tracked by enter/motion) or pass them in from the event.
- **Do not hold a `decoration_state()` RefMut across a call that re-enters
  the compositor** (`open_frame_menu`, `header_bar.clicked`, …). A
  `RefCell` double-borrow inside pointer dispatch also manifested as a
  hang, not a panic. Scope the borrow, then call.
- **Interactive-grab arrow deltas must accumulate in `InteractiveGrab`.**
  Reading the toplevel's `current_state().size` between presses is wrong:
  it only advances when the client ACKs, so presses before a pump
  collapse onto each other (observed: 5 arrow presses = 1 resize).
- `Space` only sorts by `z_index` **on insert**. After
  `override_z_index`, force a re-sort with `raise_element(w, false)`
  (remove + insert), or the stacking order silently stays stale.
- `tests/common/mod.rs::boot()` must stay under the boot lock:
  `XDG_RUNTIME_DIR` is process-global but read per-socket-bind; parallel
  threads swapping it causes `PermissionDenied` or lost sockets.

## Guardrails in effect

- Org/account: `nkavassalis` only (confirm `gh auth status`); repo public,
  keep it public only while it stays asset-clean (secret scan before every
  commit, model-origin canaries included).
- Branch + PR into `main`; never force-push `main`.
- The full ship-gate (both test tiers incl. the `--no-default-features`
  nested run, clippy, secret scan) green before any push.
