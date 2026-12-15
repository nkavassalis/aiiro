# Phase 7 prep — bare metal on the DGX Spark (2026-12-14)

Read-only survey of the Spark box (address lives in gitignored `LOCAL-NOTES.md`) + repo-side fixes so the
`udev` backend actually builds. **Nothing on the Spark was modified.**

## Survey (read-only, this session)

- The box: aarch64, Ubuntu 24.04.4, kernel `6.17.0-1031-nvidia`,
  systemd 255. GPU: NVIDIA GB10 (`2e12`), driver **580.173.02**.
- DRM: `card0` + `renderD128` exist, but **no `card0-*` connectors**
  and `/sys/module/nvidia_drm/parameters/modeset` is empty →
  **`nvidia-drm` is not loaded**. This is a headless server config:
  `multi-user.target`, no GDM running, no `who`.
- No rustc/cargo, no weston, no libinput/libseat/libudev dev packages.
  `nick` is in `sudo`/`docker`. Existing sessions: gnome/ubuntu only.

## The gating risks (in order)

1. **nvidia-drm modeset** — GBM/atomic KMS needs `nvidia-drm.modeset=1`
   (`options nvidia-drm modeset=1` in `/etc/modprobe.d` + initramfs
   update + reboot, or module reload). Without it there is no connector
   to scan out to. Needs Nick's go-ahead (system change on his box).
2. **Monitor** — no connected connector was visible; either one is
   attached to the Spark's HDMI or none is. Phase 7 needs a real
   display (a dummy connector is not a daily driver).
3. **GBM under the proprietary driver** — smithay's DRM backend uses
   GBM; NVIDIA 580 ships an EGL/GBM platform, but this exact combo
   (GB10 + 580 + smithay 0.7) is untested territory. Fallback: run the
   GL renderer against `renderD128` (render node) while KMS uses
   card0 — smithay supports separate render nodes.
4. **aarch64** — everything builds natively on the Spark (no
   cross-compile sysroot pain); the nested tier is arch-independent.

## Repo-side prep done this session

- **The `udev` feature had NEVER compiled** (never in any gate): it was
  missing `smithay/backend_session` + `backend_session_libseat`.
  Fixed; `cargo check/clippy --no-default-features --features udev`
  is green, clippy 0.
- Removed a dead `renderer_sync` cfg block in `udev.rs` (feature does
  not exist in smithay 0.7.0) and fixed the 5 clippy nits that only
  surface under `udev` (input_handler match guard, map_or →
  is_some_and, map value iteration).
- **File logging**: `AIIRO_LOG_FILE=/path` tees logs to stderr AND the
  file (append; disk-write failures never kill the compositor; no new
  dependency). Default level is now `info` when `RUST_LOG` is unset.
- `packaging/aiiro.session` (wayland-sessions entry) — for the day a
  display manager exists; not required for the tty bring-up.

## Bring-up runbook (each step needs Nick's OK — system changes)

1. Attach a monitor to the Spark's HDMI (physical).
2. `sudo tee /etc/modprobe.d/aiiro-nvidia-drm.conf <<< 'options nvidia-drm modeset=1'`
   + `sudo update-initramfs -u` + reboot; verify
   `/sys/module/nvidia_drm/parameters/modeset == Y` and a
   `card0-HDMI-*` connector with `status connected`.
3. Install rustup for `nick` (user-local, `~/.cargo`), then
   `git clone` + `cargo build --release --no-default-features --features udev,xwayland`.
   (xwayland adds the XWayland tier — keep it for the daily driver.)
4. Boot stays `multi-user.target`; log in as `nick` on **tty1** (a real
   logind seat) and run
   `AIIRO_LOG_FILE=~/.local/state/aiiro/log AIIRO_CONFIG=~/.config/aiiro/config.toml aiiro-compositor --tty-udev`.
   Ctrl+Alt+BackSpace quits (hard-coded escape hatch); VT-switch
   Ctrl+Alt+F2..F6 works for a shell.
5. Crash forensics: `~/.local/state/aiiro/log` (append-only).

Deferred to the Phase-7 session itself (need hardware to verify):
idle screen blank (DPMS), cursor theme sizing, systemd unit or getty
autologin for the daily-driver feel, first real-use report.

## Unverified / for Nick

- Everything hardware-side (this session touched only the repo and
  read-only ssh probes).
- `--tty-udev` has never run anywhere (no seat exists on the dev box).
- The session file is untested (no display manager on the Spark).
