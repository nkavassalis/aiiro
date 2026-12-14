# aiiro (藍色) — plan

**Naming convention (Nick, 2026-12-14):** the project's display name is
**aiiro (藍色)** — *ai-iro*, Japanese for **indigo** (the Indigo-era machines).
Use it in README/docs titles and
prose; keep `aiiro` alone for the repo name, crate/binary names, paths, and code.

**What it is.** A native-Rust Wayland compositor that reproduces the look and feel of
SGI's 4DWM (the IRIX 4D Window Manager) on a modern Linux desktop. Not an emulator,
not X11 — a real Wayland compositor whose *skin and behavior* are 4DWM: beveled gray
server-side decorations (tan active / gray inactive title bars — see §3),
the frame-menu window operations, the
Front Panel, the IRIX feel.

**Mode.** REAL — public GitHub repo `nkavassalis/aiiro`, **MIT license** (Nick's call,
2026-12-14), branch + PR, full gate before any push.

**Copyright discipline (non-negotiable).** No SGI logos, no IRIX binaries, bitmaps,
fonts, or **IRIX screenshots** in the repo — ever. Reference screenshots of real IRIX
live only in a gitignored local dir (`tests/reference/`); what gets committed is our
own regenerated golden images (`tests/golden/`) produced by `aiiro-theme`. All visual
assets are re-implemented from scratch as code.

---

## 1. The core insight that shapes everything

On X11, 4DWM was a window manager: it owned the frame around every client's window.
On Wayland there is no "window manager" separate from the compositor — **aiiro *is*
the compositor**, and it must:

1. **Force server-side decorations.** Most xdg-shell clients do client-side
   decorations (CSD) and draw their own title bars. aiiro advertises the
   `xdg_decoration_manager_v1` protocol with mode `server_side` and draws the 4DWM
   frame itself. Clients that ignore the negotiation (some Electron apps) need a
   per-app override list in config. This is the single biggest fidelity risk in the
   whole project — everything visual hangs off SSD.
2. **Draw the frame in software.** The 4DWM look (1–2px bevels, flat shaded bars, occasional dithers,
   carved grooves) is trivial for a 2D software canvas and is *identical* whether the
   output is GPU or CPU. Render decorations with `tiny-skia` (pure-Rust 2D canvas)
   into a CPU buffer, upload as a texture. No skia, no cairo, no GPU shader deps.
3. **Behave like a stacking WM.** 4DWM is overlapping/stacking (it predates tiling
   culture), so aiiro is a stacking compositor: click-to-focus, raise, shade, stick.
   No tiling in v1. That's a deliberate design decision, not an omission.

## 2. Stack

| Layer | Choice | Why / rejected |
|---|---|---|
| Compositor framework | **Smithay** (+ start from its `anvil` example) | The only mature pure-Rust Wayland framework; Sway-like compositors are built on it. Rejected: wlroots via bindings (not native Rust), building protocols on `wayland-rust` raw (years of work), Mir/Cosmic stacks (pull their own opinionated shells) |
| Event loop | `calloop` (comes with Smithay) | — |
| Rendering | Smithay renderer; decorations via `tiny-skia` CPU canvas | pure Rust, no C dep; the 4DWM look is flat shading + bevels, not gradients |
| Input | `xkbcommon` crate | house-standard, Smithay-integrated |
| XWayland | Smithay's **XWL** feature (Xwayland as a child Wayland client) | needed for any app without native Wayland; phase 6, not phase 1 |
| Config | single TOML file (`~/.config/aiiro/config.toml`) + hot-reload on change | house rule: one config file, deep-merged over defaults |
| Logging | `tracing` + `tracing-subscriber`, file + stderr | compositor crashes with no terminal attached; logs must go to a file |
| Tests | `cargo test` hermetic tier + nested-session integration tier (below) | no Playwright here — the "browser tier" equivalent is a nested compositor + scripted Wayland clients |
| Assets | **recreated from scratch**, never extracted from IRIX | SGI binaries/bitmaps are copyrighted; bevel/stipple patterns and icons are re-implemented from screenshots, pixel by pixel, as code-generated patterns |

**New dependencies need Nick's OK** (house rule). The list above is the proposal;
the big ones are `smithay`, `anvil`, `tiny-skia`, `tracing`, `serde`/`toml`,
`xkbcommon`, `calloop`.

## 3. What "accurate 4DWM" means — the fidelity checklist

The spec we hold ourselves to, in priority order. (Reference: IRIX 6.x 4Dwm
screenshots and the 4Dwm Style Manager docs; source of truth is side-by-side
screenshot diffs, kept in `tests/reference/`.)

**Window frames** — CORRECTED 2026-12-14 against `tests/reference/Irixnetscape.png`
(IRIX 6.5, local-only). The first draft of this checklist (memory-based: gray face,
50% stippled inactive bar, centered bold title, close button) was **wrong**; the
following is pixel-measured from the reference and encoded in `aiiro-theme` tests:
- **Active** title bar: IRIX tan `#A59F80` (hilite `#DAD7CA`, shadow `#5B5746`).
  **Inactive**: solid gray `#808080` (hilite `#C6C6C6`, shadow `#424242`). No
  stipple anywhere on the bar.
- 1px **black outline** around the whole window; black separator lines above and
  below the title bar. Border strip: 2 hilite + 3 base + 1 shadow. Total top
  chrome 32px (== compositor `HEADER_BAR_HEIGHT`, cross-crate test).
- Title text: **black italic** (TeX Gyre Heros Italic, bundled), **left-aligned**
  after the minimize button — not centered, not bold.
- **Two** buttons only: **minimize** left (underscore glyph), **realize** right
  (square outline) — black-outlined beveled squares, ~27×21. No close button, no
  menu button in the default frame (close = Alt+F4 / frame menu, Phase 3). The
  earlier bold-"4" menu mark is gone.
- Desktop background: steel blue `#4C719E` (not gray).
- Pressed = inverted bevel, hover = darker face (both NOT in the reference —
  unverified until we see pressed/hover crops).

**Frame menu** (click the left button — the canonical 4DWM interaction)
- Motif-style menu, beveled, gray: **Move, Size, Minimize, Maximize, Shade,
  Stick, Above, Below, Close**, separator, and per-window extras later.
- Keyboard: `Alt+F3` opens it at the pointer; `Alt+F4` closes.
- Move/Size enter an interactive grab driven by pointer *or arrows*, Enter/Esc
  commit/cancel — this is very 4DWM and must feel right.

**Front Panel** (the icon of the whole platform)
- Persistent panel (wlr-layer-shell, bottom or side), beveled tool buttons with
  the SGI-era layout: a big "IRIS"-style logo button (original mark) opening the
  main menu, then tool slots. v1 tools: workspaces/screen list, screen-saver
  (idle-inhibit + blank), a "Realize/Iconify" window group, load monitor (real
  `/proc/loadavg` sparkline — the era's Load Meter was real too), and a Quit.
- Panel is a **separate binary in the workspace** (`aiiro-panel`) speaking
  layer-shell + a small private aiiro-control protocol over a Unix socket —
  dogfoods the public protocol surface instead of hard-coding the shell.

**Behavioral tells**
- Click-to-focus with raise; focus-follows-mouse as a config option (IRIX people
  argue about this — support both, default click).
- Sticky windows survive workspace switches; shaded windows roll up to title bar.
- Icon box for minimized windows (4DWM had an IconBox) — v1: a simple beveled
  grid window, not per-window icon pixmaps.
- Bell/visual feedback: no audio in v1; frame-flash on urgent instead.
- Workspaces: 4 virtual desktops, switch via panel + `Super+1..4`.

**Explicitly out of scope for v1:** IRIX Motif widget toolkit emulation, screen
savers with actual content, Color Editor/Tool Chest app clones, xterm fonts,
colormaps, audio, multi-GPU hotplug edge cases, HDR. **Post-v1 roadmap:**
handcrafted bitmap title font toggle (§7.6).

## 4. Architecture

```
crates/
  aiiro-core/        # types: geometry, theme tokens, config schema, error types
  aiiro-compositor/  # the compositor binary (smithay/anvil based)
    src/
      main.rs        # backend selection (wayland-nested | drm), run loop
      state.rs       # compositor State: spaces, focus stack, per-toplevel 4DwmState
      shell/         # xdg-shell handling, toplevel lifecycle, focus, shade/stick
      decor/         # SSD engine: layout (titlebar/buttons) + tiny-skia painting
      frame_menu/    # the Motif-style menu: model, painting, pointer/keyboard grab
      input.rs       # keyboard: keymap, keybindings, compositor shortcuts
      panel_svc/     # unix-socket control protocol server for aiiro-panel
      render.rs      # output render pass: background, surfaces, decorations
  aiiro-panel/       # Front Panel: layer-shell client + control-protocol client
  aiiro-theme/       # theme tokens: colors, bevel widths, stipple patterns, fonts
                     # pure data + painting helpers; unit-testable without a display
  aiiroctl/          # CLI: query/steer the running compositor (list windows, etc.)
tests/
  hermetic/          # cargo tests: theme painting (pixel asserts on tiny-skia
                     # buffers), config parsing, geometry math, protocol codec
  nested/            # integration: spawn aiiro on the wayland backend inside a
                     # headless reference compositor, drive real xdg clients
                     # (weston-headless-run or a tiny rust test compositor),
                     # assert window list / focus / decoration geometry via
                     # aiiroctl + wayland-client test harness
  reference/         # LOCAL-ONLY (gitignored): real IRIX 4DWM screenshots for
                     # side-by-side review. Never committed — SGI copyright.
  golden/            # OUR OWN committed expected renders (tiny-skia output)
```

Key invariants:
- **`aiiro-theme` knows nothing about Wayland.** Every visual token (stipple
  pattern, bevel width, color) is a pure function → pixels → unit-testable with
  pixel-exact asserts. Fidelity bugs become failing image tests, not vibes.
- **All client-visible behavior goes through the xdg/layer-shell protocols
  properly** — no private hacks in the panel; the control socket is additive.
- **The compositor must be killable from outside at all times** (dashwall rule):
  it runs nested in tests, never hijacks the session unannounced, and on bare
  metal ships `Ctrl+Alt+Backspace`-style escape hatch + a safe-mode flag that
  loads empty config.

## 5. Phases

Each phase ends with something runnable and a green test tier. Estimate is
rough; phases 1–3 are where the project lives or dies.

| # | Phase | Exit condition |
|---|---|---|
| 0 | **Spike** (1–2 days) | `anvil` example runs nested on this box (wayland backend); a test xdg client maps a window. Confirms smithay/anvil versions, dep list, toolchain. Deliverable: `docs/spike-0.md` with exact versions + gotchas |
| 1 | **Minimal compositor** | xdg-shell toplevels: map, focus (click + Super+Tab), raise, close, move/resize via `Super+drag`. Renders on nested backend. Hermetic tests for state transitions |
| 2 | **SSD engine + 4DWM theme** | every toplevel framed in 4DWM style: bevels, stipple inactive bars, buttons with hover/pressed states. `aiiro-theme` pixel tests vs reference crops. Side-by-side screenshot review with Nick (one change per iteration, house style) |
| 3 | **Frame menu + window ops** | Motif frame menu with Move/Size/Minimize/Maximize/Shade/Stick/Above/Below/Close, pointer+keyboard operation, `Alt+F3`/`Alt+F4`. Menu painting tested hermetically; ops tested in nested tier |
| 4 | **Config + keybindings** | `config.toml` (theme overrides, keybinds, per-app CSD overrides, FFM), hot reload, sane defaults. Schema + fuzz-parse tests |
| 5 | **Front Panel + workspaces** | `aiiro-panel` layer-shell app, control protocol, 4 workspaces, icon box, load meter. Panel contract tests over the socket |
| 6 | **XWayland** | XWL wired; xterm + a GTK2-era app run with correct frames (X11 decorations suppressed). Manual checklist — XWayland is its own swamp, isolated late on purpose |
| 7 | **Bare-metal + polish** | DRM/GBM session on Nick's DGX Spark (LAN box, host recorded in the project's private notes, never committed) (`aiiro.session` in `/usr/share/wayland-sessions`), idle screen blank, cursor theme, logging to file, crash = restore session. First real daily-driver use by Nick |
| 8 | **Public hardening** | README with screenshots + build instructions (distro deps), CI (cargo test + clippy + fmt on GitHub Actions), issue templates, LICENSE decision (**Apache-2.0 OR MIT**, house default for Rust — confirm), CONTRIBUTING |

## 6. Testing strategy (the house two-tier, translated)

- **Hermetic tier** (`cargo test`, default, seconds): theme pixel asserts (tiny-skia
  buffer → expected RGBA crops), config fuzz, geometry/bevel math, control-protocol
  codec round-trips, state machine transitions (focus stack, shade, stick).
- **Nested integration tier** (`cargo test --test nested`, the `-m ui` analogue):
  aiiro launched with Smithay's *wayland backend* nested inside a headless reference
  compositor, driven by scripted `wayland-client` test clients that map windows with
  known geometry; assert via `aiiroctl` + protocol state. Auto-skips (exit 0 + SKIP)
  when the nested harness binary is missing, same policy as the Playwright tier.
- **Fidelity diffs**: `cargo run --bin theme-diff` renders each decoration state and
  diffs against committed `tests/golden/` images (our own renders, blessed after
  Nick's visual sign-off) with a documented per-pixel tolerance. Fidelity
  regressions are test failures. Comparison against *real* IRIX screenshots is a
  manual review step using the gitignored `tests/reference/` dir.
- **What tests cannot prove**: real feel (focus latency, grab responsiveness),
  XWayland app zoo, DRM on real GPUs. Those go in the AGENTS.md unverified list and
  get Nick's eyeballs on phase 2/3/7 checkpoints.

## 7. Risks and known hard parts

1. **CSD holdouts** — apps that draw their own decorations regardless. Mitigation:
   per-app override config; document loudly. This will generate the first GitHub
   issues.
2. **Smithay churn** — its API has moved historically; pin exact versions in
   `Cargo.lock`, record the spike's working versions in `docs/spike-0.md` before
   anything else.
3. **This box has no GPU** (`/dev/dri` absent, no systemd) — all dev/test here is
   nested; DRM path (phase 7) can only be verified on a machine with a GPU. Flag
   as unverified until Nick runs it on real hardware.
4. **Trademark/copyright** — no SGI logos, no IRIX bitmaps/fonts/binaries in the
   repo, ever. Original marks that *evoke* the era. The secret scan gets an extra
   rule for anything SGI-asset-shaped if we ever script asset generation.
5. **Keyboard grabs done wrong ruin machines** — the frame-menu and move/size grabs
   take an exclusive pointer/keyboard grab; a bug there can soft-lock a session.
   Nested-tier tests for every grab path + the escape hatch (phase 7) are
   non-negotiable before bare metal (dashwall scar, 2026-12-01).
6. **Fonts** — decided 2026-12-14: bundle **TeX Gyre Heros** (free Helvetica-metric
   clone, closest freely-licensed cousin of IRIX's Bitstream Swiss 721) in the repo
   and rasterize deterministically (swash/fontdue → tiny-skia), bypassing fontconfig,
   so golden-image tests are reproducible on any distro. **Roadmapped (post-v1):** a
   handcrafted 12–13px bitmap title font for period-exact crispness, as a config
   toggle (`theme.title_font = "outline" | "bitmap"`). If Heros reads wrong at small
   sizes in the phase-2 review, fallback candidate is URW Helvetica (GPL+exception).

## 8. Decisions log (was: open questions)

- 2026-12-14 — Repo `nkavassalis/aiiro`, **public**. License **MIT**. Front Panel
  stays at phase 5. Phase-7 hardware: Nick's **DGX Spark** on the house LAN (host
  lives in private notes, never in this repo).
- 2026-12-14 — Title-bar font: bundle **TeX Gyre Heros**, rendered deterministically
  in-repo (no fontconfig) (§7.6). Post-v1 roadmap: handcrafted bitmap title font as a
  `theme.title_font` toggle.
- **Open**: nothing blocking phase 2.

## 9. Status

- **Phase 0 complete** (PR #1, merged 2026-12-14) — see `docs/spike-0.md`.
- **Phase 1 complete** (2026-12-14, `feat/minimal-compositor`) — map /
  focus (click + Super+Tab) / raise / close / Super-drag move+resize, all
  under nested tests; CPU offscreen rendering verified pixel-exact. See
  `docs/phase-1.md`.
- **Phase 2 code-complete** (2026-12-14, `feat/ssd-theme`) — `aiiro-theme`
  crate (bevels, 50% stipple, buttons with hover/pressed, bundled TeX Gyre
  Heros Bold), SSD painted around the content hole in the offscreen
  renderer, `--ssd` decoration negotiation tested nested, `theme-diff`
  goldens. See `docs/phase-2.md`.
- **Open**: Nick's side-by-side color sign-off vs `tests/reference/` crops
  (then re-bless goldens); SSD button *press* visuals from real pointer
  grabs; theme in the GL renderer (Phase 7, needs a GPU box).
- **Next: Phase 3** — per PLAN §2: window operations polish (frame menu,
  Move/Size keyboard grabs, minimize/shade/stick) on top of the new frame.
