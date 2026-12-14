# Phase 3 — Window operations (in progress)

Dated record. Append; do not rewrite.

## 2026-12-14 — Frame menu (the canonical 4DWM interaction)

Right-click the SSD frame → menu at the pointer with Move, Size,
Minimize, Maximize, Shade, Stick, Above, Below, Close (+ Extras
separator). This is the interaction PLAN §3 called the biggest
behavioral tell.

What is compositor state vs. pixels: `aiiro_theme::draw_menu` paints
(every menu pixel is theme-owned, goldens pin it); `shell/menu.rs` owns
the state machine (`FrameMenuState`), modal input routing, and actions.

### Decisions

- **Modal while open.** Every key and pointer event goes to the menu,
  never the window underneath — 4DWM menus swallowed all input. The
  keyboard intercept lives inside `keyboard.input`'s closure because
  the modified keysym only exists on the inner handle.
- **Release activates** (press that opened must not select); release
  outside dismisses without acting (Motif-style; no reference capture
  shows menu button semantics — era-standard choice, not measured).
- **Menu clamped into the output** — 4DWM menus could leave the screen.
- **Stick's ✓ reflects window state** at open (measured: Toolchest
  checked items show ✓).
- Minimize = unmap + flag; the Front Panel (Phase 5) is the restore
  path, as in 4DWM. Shade = chrome-only render (client hidden). Above/
  Below = `Window::override_z_index(31/29)` + `raise_element(w, false)`
  to force Space's insert-time re-sort.
- Move/Size are deliberate stubs until the interactive-grab commit.

### Scars (the expensive ones, all silent HANGS — no panic, no trace)

1. `data.pointer.current_location()` called from inside a
   `PointerTarget` handler self-deadlocks: smithay's
   `PointerHandle::button` holds the pointer's inner mutex across
   dispatch, and `current_location` locks the same mutex. The fix is to
   use the SSD's own `header_bar.pointer_loc` (tracked by enter/motion).
   Anvil's own handlers only get away with `current_location()` because
   `SeatHandler::pointer_button` runs *outside* that lock — the test
   path (`pointer.button` directly) skips `SeatHandler` entirely, which
   is why the nested tier found what the real binary never would.
2. Holding a `decoration_state()` `RefMut` across `open_frame_menu`
   (which re-enters `decoration_state()`) is a `RefCell` double-borrow —
   and inside pointer dispatch it *also* manifested as a hang, not the
   `BorrowMutError` panic you'd expect. Scope borrows before re-entering.
3. Test harness: `XDG_RUNTIME_DIR` is process-global but calloop's
   `ListeningSocketSource` reads it at bind time — parallel test threads
   in one binary raced (`PermissionDenied`, lost sockets). `boot()` now
   takes a boot lock and gives each thread a unique runtime dir.

## 2026-12-14 — Interactive Move / Size (the "very 4DWM" interaction)

Menu Move/Size now start modal compositor-side grabs: pointer motion
drags the window (Move) or the bottom-right corner (Size); arrow keys
nudge 1 px (Shift 10 px — our choice, no reference); Enter or click
confirms; Escape restores the geometry **as of grab start**.

Not pointer grabs: keyboard-Enter menu activation has no button serial
to grant one, and 4DWM's grab is keyboard+pointer hybrid anyway. State
machine in `shell/menu.rs` (`InteractiveGrab`), hooks in
`input_handler` (motion/button/key all consumed while active, same
modal pattern as the menu).

Scar: arrow deltas must accumulate in the grab struct — toplevel
`current_state().size` only advances on client ACK, so five presses
before a pump collapsed into one resize step.

Harness scar: the per-test runtime dir name must stay short — the
Wayland socket path must fit `SUN_LEN` (~108 bytes); full test names
broke every boot with `path must be shorter than SUN_LEN`.

## 2026-12-14 — Keyboard ops + minimize stopgap

- Alt+space -> frame menu on the focused window (Motif idiom; ORIGINAL,
  no reference). Menu is fully keyboard-operable.
- Super+Shift+Tab -> restore most-recently-minimized (STOPGAP until the
  Phase-5 Front Panel). Binding order matters: the shift branch must be
  checked before logo+Tab (same keysym) or Super+Tab eats it.
- Minimized windows are UNMAPPED and the Space only holds mapped
  elements, so they live in `AnvilState::minimized_windows` with
  `minimized_loc` + `minimized_at` (most-recent-first restore). Dead
  entries are reaped lazily via `IsAlive`.

### Test coverage added

`tests/frame_menu.rs` (12 nested tests; +3 grabs, +2 keyboard ops: arrows+Escape
restore, drag+click-confirm, size-grow+Enter+Escape-restores-grab-start): open-on-right-click + menu
pixels (outline + silver face, unselected row), client-area right-click
does NOT open, keyboard nav → Minimize unmaps, Close exits the client,
Escape and outside-release dismiss without acting, pointer motion
selects + release acts, Above/Below change stacking order.

### Verified / unverified

Verified in-session: 7/7 frame-menu nested tests, full nested tier
(10 binaries) green, 12/12 theme tests, 8/8 goldens byte-exact, clippy
0 warnings both crates, secret-scan clean.

Unverified: real keyboard injection through the seat (menu modal
routing tested via `menu_key` directly — same device gap as all
keyboard paths); Move/Size (stubbed); menu visuals for pressed rows
(no reference); the "release activates vs press activates" choice (no
reference).
