# Spike 0 — does a Smithay skeleton boot and map a window nested?

**Verdict: PASS** (2026-12-14). `aiiro-compositor` (anvil copy of Smithay
`v0.7.0`) boots headless on this GPU-less dev box, a real Wayland client
connects over the socket, completes the xdg-shell handshake
(`get_registry → bind → create_surface → get_xdg_surface → get_toplevel →
commit → configure → ack → attach → commit`), and the compositor holds a
mapped toplevel in its space. Both nested tests pass.

## What the spike is

PLAN.md Phase 0 asks for proof that the chosen stack actually runs before we
build theme/SSD machinery on top of it. Three artifacts:

- `crates/aiiro-compositor/` — Smithay's `anvil` example copied from tag
  `v0.7.0` and renamed (`anvil::` → `aiiro::`). Binary `aiiro-compositor`
  (real backends) plus `aiiro-headless` (a minimal calloop loop with no
  renderer/output — the nested test host).
- `crates/aiiro-testclient/` — a ~250-line pure-Rust xdg-shell client
  (wayland-client, no toolkit). It paints a solid IRIX-gray ARGB8888 buffer
  and prints `mapped '<title>' WxH` only after configure-ack + attach.
- `crates/aiiro-compositor/tests/` — two nested tiers:
  - `bare_server.rs` — raw `wayland-server` + calloop, raw-socket client.
    Isolates "can the server dispatch and flush at all".
  - `nested_headless.rs` — full `AnvilState` + spawned `aiiro-testclient`
    subprocess; asserts the toplevel lands in the space **and** the client
    reports its own painted map.

## Exact versions (Cargo.lock, 2026-12-14)

| crate | version |
|---|---|
| smithay | 0.7.0 (`=0.7.0`, default-features off + `desktop`, `wayland_frontend`) |
| wayland-server | 0.31.9 |
| wayland-client | 0.31.10 |
| wayland-backend | 0.3.10 |
| wayland-protocols | 0.32.8 |
| wayland-protocols-wlr | 0.3.8 |
| wayland-sys | 0.31.6 |
| calloop | 0.13.0 |
| rustix | 0.38.44 |
| xkbcommon | 0.8.0 |

Vendored anvil source: Smithay/smithay tag `v0.7.0` (commit `a166cf4`,
2025-06-24). The workspace pins the whole wayland stack to these
0.7.0-era versions (see the pin comment in the root `Cargo.toml`).

## Commands

```bash
# nested test tier (pure-Rust server backend — see gotcha #3)
cargo test -p aiiro-compositor --no-default-features

# default features (egl/x11): the two nested tests self-skip with a message
cargo test -p aiiro-compositor

# manual: boot headless compositor, run client against it, print both logs
./scripts/dev-nested-test.sh [client-lifetime-secs]
```

## What broke (the four real bugs)

1. **`EventQueue::dispatch_pending()` does not read the socket.** In
   wayland-client 0.31 it only drains events *already read* into the queue.
   Our client loop called it forever; the xdg configure sat in the kernel
   buffer, `poll()` on the connection fd said POLLIN every 20 ms, and the
   library returned `Ok(0)` forever. The read path is
   `queue.prepare_read()` → poll `guard.connection_fd()` (create the guard
   *before* polling — multi-thread read-sync contract) → `guard.read()`, or
   just `blocking_dispatch()`. This was the hours-long bug; everything else
   was one-liners.
2. **The server never flushed.** Requests are dispatched and responses
   *queued* by `dispatch_clients()`; bytes hit sockets only on
   `display_handle.flush_clients()`. Anvil's GL backends call it in their
   render loops (`x11.rs`/`winit.rs`/`udev.rs`) — a custom headless loop
   that doesn't render must call it after every dispatch or clients sit
   forever on queued globals/configures.
3. **System libwayland server backend does not deliver in this nested
   environment.** With the `egl` feature (→ smithay `use_system_lib` →
   `wayland-backend/server_system`, libwayland-server.so), responses were
   queued and `flush_clients()` returned `Ok` but the kernel Send-Q stayed
   pinned at 768 bytes — nothing reached the client. The pure-Rust server
   backend (no `egl` feature) works. Root cause in the sys path not
   investigated (see Unverified). Consequence: **the nested/headless test
   tier runs `--no-default-features`**, and both tests self-skip with a
   message when built with `egl`.
4. **The client must flush its own writes too.** Same lesson mirrored:
   `dispatch_pending` doesn't flush either; the initial commit needed an
   explicit `conn.flush()` (the library's `blocking_dispatch`/`roundtrip`
   flush for you, which is why early handshake steps always "worked").

## Gotchas worth remembering

- `registry_queue_init::<State>` requires `Dispatch<WlRegistry,
  GlobalListContents> for State`; passive interfaces are one-liners via
  `delegate_noop!(State: ignore ...)`. `Dispatch<I, UserData>` takes
  `&mut Self` as its first parameter.
- `wl_shm::Format::Argb8888` bytes are native-endian `A,R,G,B` words →
  little-endian wire order B,G,R,A.
- `XDG_RUNTIME_DIR` must exist, be `chmod 700`, and be set for **both**
  server and client; the dev script owns `/tmp/aiiro-rt`.
- Pattern-killing dev processes: use a pidfile (the script does) or the
  bracket trick `pgrep -f '[a]iiro-headless'` — plain `pkill -f
  aiiro-headless` matches the killing shell itself.
- `weston-simple-egl` is useless as a reference client on this box: no
  GPU means no EGL context, it dies before mapping. The pure-Rust
  `aiiro-testclient` exists precisely so the spike tier has a client that
  can't fail for renderer reasons.
- Touching `~/.cargo/registry/src/...` to build upstream examples
  pollutes the registry cache (checksum mismatch later). Copy out, build
  elsewhere, or `rm -rf` the extracted dir and let cargo re-extract.
- anvil's `Cargo.toml` uses `path = ".."` for smithay; the workspace
  replaces it with `version = "=0.7.0"`.

## Unverified / not covered by this spike

- **Why the sys (libwayland-server) backend never flushes nested here.**
  Deferred: the test tier uses the rust backend, and the GL backends get
  exercised for real in Phase 7 on the DGX Spark. If X11/udev backends
  misbehave there, start this side of the investigation from Send-Q
  forensics (`ss -x -tnp`) — it immediately distinguishes "server never
  wrote" from "client never read".
- Rendering. The headless host has no renderer and no output — no pixels
  were produced, only protocol-level map. First real pixels are Phase 1
  (tiny-skia into a winit/x11 window).
- xdg_toplevel decoration negotiation (`zxdg_decoration_manager_v1`) —
  the make-or-break SSD bet — is untested; the client never requests SSD.
  First touch in Phase 2 with golden-image tests.
- No seat/pointer/keyboard input path was exercised (client maps without
  focus).
- `cargo test` with default features compiles but skips both nested tests
  by design; CI must run the `--no-default-features` invocation to get
  real coverage.
