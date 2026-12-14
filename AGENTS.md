# AGENTS.md — working on aiiro (藍色)

## Project mode: REAL

GitHub `nkavassalis/aiiro`, **public**, default branch `main`, work on
`feat/*` branches + PR. Verify `gh auth status` shows `nkavassalis` before any
push. The full gate (both test tiers, lint/clippy, secret scan) must be green
before anything is pushed — see the `ship-gate` skill.

## Purpose

A native-Rust Wayland compositor that reproduces the look and feel of SGI's
4DWM (4D Window Manager) on modern Linux: stippled/gradient server-side
decorations, the IRIX-gray palette, Front Panel, the whole aesthetic. Single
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
crates/aiiro-compositor/     the compositor (Smithay anvil v0.7.0 copy, renamed anvil:: → aiiro::)
  src/state.rs               AnvilState + init(); the calloop wiring incl. the display Generic source
  src/shell/mod.rs           CompositorHandler — wl_surface commit; initial configure send
  src/shell/xdg.rs           XdgShellHandler — new_toplevel/popups, resize/move grabs
  src/render.rs              output render loop (GL backends only)
  src/x11.rs src/winit.rs    windowed dev backends (feature-gated)
  src/udev.rs                bare-metal backend (Phase 7, feature-gated)
  src/bin/aiiro-headless.rs  nested test host: dispatch + flush_clients loop, no renderer
  tests/bare_server.rs       raw wayland-server + raw-socket client (server liveness tier)
  tests/nested_headless.rs   AnvilState + spawned testclient; asserts map + client report
crates/aiiro-testclient/     pure-Rust xdg-shell client (no toolkit); prints mapped WxH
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
cargo test -p aiiro-compositor --no-default-features   # nested tier: 2 tests (bare_server, nested_headless)
cargo test -p aiiro-compositor                         # default features: both self-SKIP (see below)
```

Current state (2026-12-14): 2/2 nested tests passing under
`--no-default-features`; both skip with a printed message under default
features because the `egl` feature switches the server to the system
libwayland backend, which does not deliver flushed events nested on this box
(`docs/spike-0.md` bug #3). **CI coverage means the
`--no-default-features` invocation.**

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

## Invariants (test-enforced unless noted)

1. A connected xdg client reaches a mapped toplevel in the compositor
   space — `nested_headless::nested_client_maps_window`.
2. The client itself (not just the server's bookkeeping) confirms
   configure-ack + buffer attach — same test asserts the client's own
   `mapped` stdout line.
3. The server event loop flushes after every dispatch — enforced by
   construction in `aiiro-headless.rs` and every GL backend's render loop;
   regression = both nested tests fail simultaneously (no dedicated unit
   test yet).
4. The test client reads the socket via `prepare_read()`/`read()` —
   `dispatch_pending()` alone never reads (wayland-client 0.31 semantics);
   regression = nested test times out with an empty client report.
5. `aiiro-theme` (when it lands, Phase 2) must not link wayland — pure
   functions to pixels, unit-testable. (not automated yet)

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
- No rendering yet: the headless host produces no pixels; first real
  output is Phase 1 (tiny-skia into a windowed backend).
- Decoration negotiation (`zxdg_decoration_manager_v1`) untested — the
  make-or-break SSD bet, first touch Phase 2.
- No input (seat/pointer/keyboard) exercised by any test yet.
- `thiserror` warns as unused without `--features udev` (used only in
  `udev.rs`/`cursor.rs`) — harmless, keep until Phase 7 sorts it.

## Testing limitations / unverified

- **No GPU on the dev box** (`/dev/dri` absent): nothing has ever rendered.
  GL paths in the vendored backends are compile-checked only.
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

## Do-not-touch list

- `tests/reference/` (gitignored) — IRIX screenshots, local-only by
  decision; never commit, never reference by URL.
- `LICENSE` (MIT, Nick's choice) and the naming convention in `README.md`.
- Exact version pins in root `Cargo.toml` + `Cargo.lock` wayland stack —
  bump deliberately, together, with a nested-tier run.
- `crates/aiiro-testclient/` must never gain a GL/toolkit dependency.
- `docs/spike-0.md` — append, don't rewrite; it's the dated record.

## Guardrails in effect

- Org/account: `nkavassalis` only (confirm `gh auth status`); repo public,
  keep it public only while it stays asset-clean (secret scan before every
  commit, model-origin canaries included).
- Branch + PR into `main`; never force-push `main`.
- The full ship-gate (both test tiers incl. the `--no-default-features`
  nested run, clippy, secret scan) green before any push.
