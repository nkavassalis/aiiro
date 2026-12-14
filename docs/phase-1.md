# Phase 1 — minimal compositor (first real pixels), 2026-12-14

What shipped, what we ran, and the scars. Phase exit conditions per
`PLAN.md` §5 row 1: xdg toplevels map, focus (click + Super+Tab), raise,
close, move/resize via Super+drag, hermetic state-transition tests.

## What exists now

- **`src/headless.rs`** — `HeadlessData` (no-output `Backend` impl) **plus
  `map_headless_output()`**: a virtual 1280×1024 output mapped into the
  `Space`. Not cosmetic — see scar #4.
- **`src/render_offscreen.rs`** — tiny-skia CPU compositor: IRIX-gray
  desktop fill (`#989898`), SSD header bar for SSD-decorated windows,
  client ARGB8888 shm buffers blitted back-to-front from
  `Space::elements()`. `AnvilState::render_offscreen(w, h) -> Pixmap` is
  pure and used by both the pixel test and `aiiro-headless`'s screenshot.
- **View history + `Super+Tab`** (`state.rs`) — `view_history:
  Vec<WindowElement>` MRU ring, `note_view_focus()` on every focus/raise
  path, `change_view()` = focus-LRU-and-raise with lazy prune;
  `KeyAction::ChangeView` wired in `process_keyboard_shortcut`.
- **Window lifecycle reap** (`state.rs`) — destruction hook queues dead
  windows; a 100 ms calloop `Timer` drains the queue: `space.unmap_elem`,
  view-ring prune, focus clear. Anvil never cleaned up killed clients.
- **Super+drag** (`input_handler.rs`) — `try_super_drag_move` (left,
  compositor-side move grab via `move_request_xdg`) and
  `try_super_drag_resize` (right, `BOTTOM_RIGHT` edges via the extracted
  `resize_request_xdg`). Split out as pub methods so the nested tier can
  drive them without backend devices.
- **`aiiro-testclient` behaves like a real toolkit**: acks *every*
  configure, allocates a fresh correctly-sized shm buffer per configure,
  calls `set_window_geometry`, flushes after every commit.
- **Test harness** `tests/common/mod.rs` — `Harness::boot()` (private
  runtime dir, shm formats advertised, headless output mapped),
  `spawn_client()`, `pump_until(cond)`, `pump_until_child_exit()`,
  `skip_if_system_lib!()`.

## What we ran (all green 2026-12-14)

```
cargo test -p aiiro-compositor --no-default-features   # 3 unit + 7 nested
cargo clippy -p aiiro-compositor --no-default-features --tests   # clean
cargo clippy -p aiiro-compositor --tests                          # clean
cargo clippy -p aiiro-testclient                                  # clean
./scripts/dev-nested-test.sh 3   # screenshot: 320×240 of (179,179,179)
                                 # client gray on the (152,152,152) desktop
```

Suites: `bare_server`, `nested_headless` (map + server-side buffer
receipt), `offscreen_pixels` (exact client pixels at window center and
corner, desktop gray outside), `state_transitions` (click focus+raise,
Super+Tab MRU cycle, close → unmap + view-ring prune), `super_drag_move`
(Super+left moves by the pointer delta; plain drag does not; Super+right
resizes 320×240 → 400×280 keeping the top-left).

## Scars (each one cost real time; all reproduced by tests now)

1. **`SurfaceAttributes.current().buffer` is consumed at commit.**
   `on_commit_buffer_handler` → `RendererSurfaceState::update_buffer`
   *takes* the buffer out of current attributes. Any post-commit reader
   must use `with_renderer_surface_state(|st| st.buffer())` — the
   attributes read returns `None` forever. (Our first offscreen renderer
   read attributes and rendered nothing.)
2. **Client must flush after the mapped-buffer commit.** wayland-client
   queues writes lazily; `dispatch_pending()` neither reads nor flushes.
   Without `conn.flush()` in the configure handler the attach+commit sat
   in the userspace buffer until exit and the compositor never saw a
   buffer. Symptom: client prints `mapped` (it lies — it only means
   "configure acked"), server has no buffer.
3. **Never assert surface state after killing the client.** Client death
   destroys surface data; `with_states` on a dead surface returns
   default-constructed state (`buffer: None`) instead of failing. Gate
   server-side assertions while the client is alive; reap afterwards.
4. **Focus/raise hit-testing runs *through outputs*.**
   `Space::element_under` and `update_keyboard_focus` only see elements
   on a mapped output; with zero outputs nothing ever focuses or raises —
   silently. Hence `map_headless_output()`.
5. **Window geometry is `set_window_geometry` ∩ buffer bbox.** A client
   that commits without `set_window_geometry` keeps `geometry()` ==
   buffer bounds no matter what size you configure it to. Resize looked
   broken until the test client grew real toolkit behavior.
6. **Anvil leaves dead windows in the `Space` forever** (no
   `ClientDisconnectEvent` in wayland-server 0.31; `ClientData::disconnected`
   can't reach the state). Our destruction-hook + reap timer fixes it;
   the close test is the regression guard.
7. **Destruction hooks need `Fn(&mut D, &WlSurface)` + `Send + Sync`** —
   no `LoopHandle` capture (Rc). Queue into an `Arc<Mutex<…>>` and drain
   from a timer/idle source registered at init.
8. **Click tests need non-overlapping windows.** Anvil's cascade places
   new windows at *random* locations; overlapping windows make
   "click A while B is on top" hit B (correct WM behavior, useless test).
   `map_element` to fixed positions first.

## Not verified (hand-check or later phases)

- Real-device input (libinput) paths into `on_pointer_button` /
  `process_keyboard_shortcut` — tests inject at the compositor's own
  entry points; the backend plumbing is smithay's and untested here.
- SSD header bar pixels (title text, bevels) — the SSD engine is Phase 2;
  the offscreen renderer's header fill is only exercised for SSD-decorated
  windows, which no test client requests yet.
- GPU/GL paths: compile-checked only (no `/dev/dri` on this box).
- System libwayland nested backend still broken (Phase 7 forensics).
- Default-features `cargo test` skips the nested tier — green there means
  nothing; the gate is `--no-default-features`.
