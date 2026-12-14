#!/usr/bin/env bash
# Dev helper: restart the headless compositor and run the test client against it.
set -u
cd "$(dirname "$0")/.."
RT=/tmp/aiiro-rt
# Kill previous instance by pidfile only (never pattern-match).
if [[ -f /tmp/aiiro-headless.pid ]]; then
  kill "$(cat /tmp/aiiro-headless.pid)" 2>/dev/null
  sleep 0.5
fi
rm -rf "$RT"; mkdir -m700 "$RT"
# The nested/headless tier uses the pure-Rust wayland-server backend; the
# default `egl` feature pulls smithay's use_system_lib (libwayland-server.so),
# which does not deliver flushed client events in this nested environment.
cargo build -q -p aiiro-compositor --no-default-features --bin aiiro-headless
cargo build -q -p aiiro-testclient
XDG_RUNTIME_DIR=$RT RUST_LOG=${RUST_LOG:-info} ./target/debug/aiiro-headless > /tmp/aiiro-headless.log 2>&1 &
echo $! > /tmp/aiiro-headless.pid
for _ in $(seq 50); do
  SOCK=$(grep -oP 'WAYLAND_DISPLAY=\K\S+' /tmp/aiiro-headless.log 2>/dev/null) && [[ -n "$SOCK" ]] && break
  sleep 0.1
done
[[ -z "${SOCK:-}" ]] && { echo "server never printed socket"; tail -5 /tmp/aiiro-headless.log; exit 1; }
echo "server pid=$(cat /tmp/aiiro-headless.pid) socket=$SOCK"
XDG_RUNTIME_DIR=$RT WAYLAND_DISPLAY=$SOCK timeout 10 ./target/debug/aiiro-testclient --lifetime-secs "${1:-3}"
echo "client exit: $?"
