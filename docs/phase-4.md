# Phase 4 — Desks (workspaces)

Dated record. Append; do not rewrite.

## 2026-12-14 — Desk model + bindings

One `Space<WindowElement>` + `WindowState::desk` (u8) +
`AnvilState::{current_desk, desk_count=4}`. Rationale: 4DWM desks are
per-window assignments, not sliding viewports, so the multi-Space
refactor (render, focus, fixup, maximize all per-desk) buys nothing
over a visibility filter.

Hard boundaries: off-desk windows neither render nor hit-test.
`desk_element_under` is the ONLY sanctioned topmost hit-test;
`Space::element_under` silently ignores desks (footgun).

Stick = visible on all desks (the frame-menu toggle finally means
something). New windows open on the current desk. Restore-from-minimize
jumps to the window's desk (4DWM panel behavior).

Bindings Ctrl+Alt+(Shift+)Left/Right are ORIGINAL — 4DWM had no desk
keyboard bindings (the Front Panel switcher was the widget; Phase 5
will add it and these bindings become the keyboard equivalent).

Verified: 4 new nested tests (render/hit-test boundaries, stuck
visibility, move-to-desk + restore-jump), 1 keybinding unit test, full
nested tier green, theme 12/12, goldens 8/8, clippy 0.

Unverified: real key injection (bindings unit-tested, actions driven
directly — same device gap as all keyboard paths); desk count/behavior
vs real 4DWM beyond the reference screenshot (four desks shown in the
netscape reference's panel area).
