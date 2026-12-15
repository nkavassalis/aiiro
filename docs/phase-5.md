# Phase 5 — Front Panel

Dated record. Append; do not rewrite.

## 2026-12-14 — Toolchest (measured) + panel body (original)

The netscape reference's top-left window IS the Toolchest: gray
#808080 face, 1px black outlines per row, italic labels
(Desktop/Selected/Internet/Find/System/[user extras]/Help), header row
"Toolchest". Painted from those measurements; pixel tests pin the face
and per-row label ink.

Neither reference (netscape PNG, the video frames) shows the
full-height Front Panel — both captures have it closed/moved. The
panel body (desk switcher buttons, iconified rows) is therefore
ORIGINAL design in the measured language: silver #C0C0C0 family,
reverse-video selection, black outlines. Labeled as original in code,
CHANGELOG, and here. If a panel-open capture arrives, re-measure.

Compositor: panel renders after windows, before menus (4DWM's always-
on-top strip); its strip consumes pointer presses via
panel_button_press (single entry point); new windows clamp right of
PANEL_W. Iconified windows restore by panel-icon click — the real
4DWM path (Super+Shift+Tab remains as keyboard stopgap).

FrameMenuState gained provenance (MenuKind::{Frame,Toolchest},
window: Option) — toolchest activations are debug-log stubs until
Phase 6 app launching.

Scar fixed: HeaderBar::clicked did `width - BUTTON_WIDTH*2` unguarded;
a <54px-wide window would panic (debug) or wrap (release). Found by a
misrouted test click, not by design — saturating_sub now.

Verified: 3 new nested tests (panel above windows + desktop beside it;
toolchest menu open/close + desk switch with reverse-video pixel
check; icon row paints + click restores), 2 theme tests (14), 10
goldens byte-exact, clippy 0, full nested tier green.

Unverified: seat-level injection of panel clicks (routing in
on_pointer_button is real-device-only code; the nested tier drives
panel_button_press directly — same device gap as all keyboard paths);
toolchest menu ACTIONS (stubs); panel body fidelity (original by
necessity).
