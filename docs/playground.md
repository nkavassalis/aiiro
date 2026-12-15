# Bare-metal playground — Intel iGPU box (preferred) or VM

## Route 0 (PREFERRED): any old x86 box with an Intel iGPU

If you have a spare PC with an Intel integrated GPU (~2013+ Haswell or
newer is comfortably supported), **use that instead of a VM**. This is
the reference platform for the whole Linux graphics stack — open KMS
driver (`i915`/`xe`), Mesa GL, GBM, no proprietary anything. It
exercises real scanout (page flips, VT-switch, DPMS, hotplug) exactly
like the Spark eventually will, with none of NVIDIA's proprietary
risk and none of the VM's virtualization caveats.

Setup: Ubuntu Server 24.04 (Server not Desktop — we want the console
tty, not GDM eating the seat), then the package list + rustup +
build/launch commands from Route A step 4 below, unchanged. If aiiro
works here, the only risk left for a future Spark day is precisely
the NVIDIA-proprietary one — cleanly isolated.

---

For "play with it" on Windows without spare hardware, you do **not**
need real GPU passthrough. The `--tty-udev` backend needs three
things a VM provides honestly:

1. a real DRM/KMS device with connectors (`/dev/dri/card0`),
2. a render path for EGL/GL,
3. a real logind **seat** (a console tty).

What this proves and doesn't:

- **Proves**: the whole udev backend — seat acquisition, libinput real
  keyboard/mouse, DRM modesetting, page flipping, the GL renderer,
  XWayland, crash-to-log, config hot reload, and daily-driver feel.
- **Does not prove**: anything NVIDIA-proprietary (GB10 + 580 + GBM
  under the closed driver). That risk stays parked for a future Spark
  day; the VM is the right place to burn down everything *else* first.

Both routes below are free with no account-signup nonsense.

## Route A — Hyper-V (Windows Pro/Enterprise; zero downloads)

1. Enable it: `optionalfeatures` → **Hyper-V** (full install) → reboot.
2. Hyper-V Manager → New Virtual Machine → **Generation 2** (turn
   *Secure Boot* off for simplicity, or keep it — Ubuntu ships a
   signed shim), 4 vCPU / 4 GB / 25 GB, attach the **Ubuntu Server
   24.04 LTS** ISO (headless install; Server not Desktop — we want
   the console tty, not GDM eating the seat).
3. The guest gets KMS via the in-kernel `hyperv_drm` driver — real
   `card0`, real connectors, no extra packages. **No 3D acceleration**:
   GL runs on Mesa **llvmpipe** (software). That still exercises the
   entire renderer code path (GBM+llvmpipe is a supported Mesa
   combination), just slowly. If GBM-backed EGL ever fails to init
   here, that is itself a real finding — note it and tell Nick.
4. In the guest, as your user, at the **VM console** (not ssh — a
   seat needs the tty):
   ```
   sudo apt update
   sudo apt install -y build-essential curl libinput-dev libseat-dev \
     libudev-dev libdrm-dev libgbm-dev libegl1-mesa-dev libgl1-mesa-dev \
     libdisplay-info-dev pkg-config xwayland xterm mesa-utils
   curl https://sh.rustup.rs -sSf | sh -s -- -y
   source ~/.cargo/env
   git clone https://github.com/nkavassalis/aiiro.git && cd aiiro
   cargo build --release --no-default-features --features udev,xwayland
   mkdir -p ~/.local/state/aiiro ~/.config/aiiro
   AIIRO_LOG_FILE=~/.local/state/aiiro/log \
   AIIRO_CONFIG=~/.config/aiiro/config.toml \
   ./target/release/aiiro-compositor --tty-udev
   ```
5. **Escape hatches**: `Ctrl+Alt+Backspace` quits aiiro (hard-coded);
   Hyper-V's **Ctrl+Alt+F2**..`F6` (use the Hyper-V "Send key" menu
   if the host eats the combo) VT-switches to a shell. If aiiro dies,
   the log is in `~/.local/state/aiiro/log`.

## Route B — VirtualBox 7 (any Windows edition; fully FOSS)

Same guest and same commands as Route A, with two differences:

1. VM → Display → check **Enable 3D Acceleration** (video memory
   128 MB). The guest then uses the `vboxvideo` KMS driver and VBox's
   (weaker, flakier) GL path — `glxinfo` should show a `VBox` renderer
   instead of `llvmpipe`; if it still says `llvmpipe`, that's fine, it
   just runs slower.
2. If input feels laggy, disable the "Guest Additions" integration
   for the session test — we want the raw libinput path.

## Smoke checklist (maps to what the nested tier cannot cover)

- [ ] Frame around an `xterm` is the measured theme (tan active, gray
      inactive, italic title, two buttons) on a real scanout.
- [ ] Real mouse: title-bar drag moves, buttons click (the seat-
      injection gap in the nested tier gets its first real exercise).
- [ ] Frame menu (right-click chrome), grabs (Move/Size + arrows),
      desks (Ctrl+Alt+arrows), Front Panel launches.
- [ ] Kill aiiro from a VT (`pkill aiiro-compositor`), confirm the
      log holds the death signature; relaunch.
- [ ] `glxinfo | grep renderer` inside aiiro: `llvmpipe` on Hyper-V
      (expected), `VBox`-ish on VirtualBox with 3D on. Either is a
      pass — note which one you tested.

## If you ever want the *actual* Windows GPU passed through

Hyper-V **Discrete Device Assignment** (`Disable-PnpDevice` +
`Add-VMGpuPartitionAdapter` to a Generation-2 Linux VM, Pro/
Enterprise) is the only supported Windows route — but it dedicates
the whole GPU to the VM (the host loses display output unless you
have a second GPU), and NVIDIA consumer drivers officially dislike
Hyper-V. Overkill for play.
