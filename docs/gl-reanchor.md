# GL-path re-anchor (Phase-7 prep)

Dated record. Append; do not rewrite.

## 2026-12-14 — renderer/hit/painter share one geometry

The Phase-6 hit fix left the GL renderer on anvil's old model. It was
wrong in the same way (header drawn AT loc, content pushed down by the
header height) plus one more (anvil's button math ignored the measured
theme). Now:

- `ssd_frame_origin(loc)` (element.rs) is THE frame-origin math: the
  offscreen pass, the GL path and the hit model all derive from it.
- `geometry()` = CONTENT rect; `bbox()` = frame rect. Smithay computes
  absolute bbox as `element.bbox() + location - element.geometry().loc`
  — extending both by the frame double-shifts it (this broke the first
  attempt and is pinned by unit tests).
- GL buttons place via `aiiro_theme::button_rect` (SolidColor buffers
  remain Phase-7 placeholders for theme-painted buttons; their 32px
  squares overshoot the 27x21 rects — the GPU-box iteration replaces
  them wholesale).
- x11 `configure` and `OldGeometry` store/pass the CONTENT rect —
  `element_bbox` is the frame and an X client must never be told its
  geometry includes our chrome.

Verified: 13/13 nested binaries x4 consecutive runs (two lifetime
flakes fixed on the way: toolchest 15s/15s and offscreen 3s clients
died under parallel load while pumps were still waiting), xwayland
1/1, lib 9, theme 14/14, goldens 10/10 byte-exact, clippy 0 with
default features AND `--features xwayland`.

Unverified: the GL path cannot RUN here (no GPU; nested tier is
software-only by design). The re-anchor is verified by compilation
under `--features egl,x11` and by unit-pinned geometry math — first
DGX Spark boot (Phase 7) is the real acceptance.
