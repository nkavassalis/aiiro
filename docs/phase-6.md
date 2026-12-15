# Phase 6 — XWayland + polish

Dated record. Append; do not rewrite.

## 2026-12-14 — XWayland tier, Toolchest launches, Shade, hit-model fix

XWayland (PLAN §5 phase 6): `--features xwayland` compiles clean; the
nested tier boots the headless compositor, calls `start_xwayland()`,
spawns a REAL `xterm` against `:{display}`, and asserts the themed
active title bar pixel + reap-on-kill. Skips at runtime without the
`Xwayland` binary (dev box now has `xwayland` + `xterm` from apt).
X11 windows clamp right of the panel and take `current_desk` like xdg.

Toolchest actions: `AIIRO_CMD_<LABEL>` (upper snake) → `sh -c` with
WAYLAND_DISPLAY. No era apps baked in. Tested: Help → Help Browser →
testclient window maps on the compositor socket.

Shade: content collapses to zero (`frame_size(w, 0)`), clicks below the
chrome reach through (`window_visible_bbox` shrinks shaded windows to
the title bar for hit-testing).

**The hit-model scar (read before touching SSD).** anvil's copied model
put the header hit at rel `0..32` and grew the bbox downward, while our
render paints the frame at `loc - (inset, TOP_CHROME)` — a 32 px
misalignment invisible to every test that called `surface_under` with
window-relative coords, but on a real device the painted title bar was
unclickable and clicks inside the content triggered header actions.
The legacy `HeaderBar::clicked` also closed on the rightmost button —
the spot where the MEASURED theme paints Realize. Now bbox == drawn
frame rect, header hit = painted rows [OUTLINE+BORDER+1, +HEADER_H),
button hits via `aiiro_theme::hit_test_button(frame_width, …)`, and
`HeaderBar` stores FRAME-local pointer + FRAME width. Test helpers
must pass focus point = window loc and event location = global over
the painted bar (smithay derives the relative coord).

GL render path (element.rs draw) still assumes the old positions —
Phase 7 GPU-box work, unchanged and still unverified there.

Verified: 13 nested binaries green (incl. xwayland 1/1 with real
xterm), theme 14/14, goldens 10/10 byte-exact, lib 7, clippy 0
(defaults-off, and with `xwayland`), secret-scan clean.

Unverified: GL-path geometry after the hit-model change (Phase 7);
GTK2-era app checklist (needs a richer X client; xterm is the only X
app installed); real-device pointer clicks (tier injects via
PointerHandle — same device gap as all keyboard paths).
