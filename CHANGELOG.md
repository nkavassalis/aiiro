# Changelog

All notable changes to aiiro (藍色). Dates are `YYYY-MM-DD`.

## Unreleased

### Phase 0 — spike (2026-12-14)

- Workspace scaffolded: `crates/aiiro-compositor` (Smithay `v0.7.0` anvil
  copy, renamed `anvil::` → `aiiro::`) and `crates/aiiro-testclient`
  (toolkit-free xdg-shell client).
- `aiiro-headless` dev binary + `scripts/dev-nested-test.sh` (pidfile-based
  restart) for nested runs on the GPU-less dev box.
- Nested test tier: `tests/bare_server.rs` (raw server liveness) and
  `tests/nested_headless.rs` (full handshake: registry → toplevel map →
  configure-ack → attach, confirmed from both server and client sides).
  Run with `--no-default-features` (pure-Rust server backend).
- `docs/spike-0.md`: exact crate versions, commands, and the four real bugs
  found (client-side `dispatch_pending` never reads; server must
  `flush_clients()` after dispatch; system libwayland backend never flushes
  nested; client must `conn.flush()` its initial commit).
- PLAN.md, README (aiiro (藍色) naming convention), MIT LICENSE.
