# aiiro (藍色)

*A 4DWM-style Wayland compositor in native Rust — the beveled-gray look of SGI's
4D Window Manager on a modern Linux desktop.*

`aiiro (藍色)` — *ai-iro*, Japanese for **indigo** — is a nod to the Indigo-era
machines whose window manager this recreates (SGI's Indigo2 line, IRIX 6.x). It is **not** an IRIX emulator: it is a real, modern Wayland
compositor (built on [Smithay](https://smithay.github.io/)) whose decorations,
window operations, and overall feel are a careful re-creation of 4DWM — server-side
frames with 2px bevels, stippled inactive title bars, the Motif-style frame menu
(Move, Size, Minimize, Maximize, Shade, Stick, Above, Below, Close), and the Front
Panel.

**Status: early development.** Phase 0 (compositor skeleton) is in progress; see
[PLAN.md](PLAN.md) for the full roadmap. There is no usable release yet.

## What it is / is not

| It is | It is not |
|---|---|
| A Wayland compositor (like Sway, but stacking, not tiling) | An IRIX or X11 emulator |
| Native Rust, no C runtime deps beyond system libs | A Motif toolkit reimplementation |
| Server-side decorations drawn by the compositor, 4DWM-style | A theme for an existing compositor |
| Stacking/overlapping window management, click-to-focus | A tiling WM |
| A from-scratch re-creation of the 4DWM look | Shipping any SGI/IRIX assets (see PLAN.md) |

## Building (development notes — subject to change)

Requires a recent Rust toolchain (1.80+) and Wayland/X11 development libraries.

```sh
cargo build                 # workspace
cargo run -p aiiro-compositor -- --x11   # nested dev backend (X11 window)
```

The primary bare-metal (DRM/GBM) session target is wired in a later phase; until
then the X11 backend is the way to see it run.

## Controls (current)

| Left-click panel | Toolchest item → menu; desk button → switch desk; iconified icon → restore |
| Input | Action |
|---|---|
| Click | focus + raise |
| Super+left-drag | move window (4DWM drag-anywhere) |
| Super+right-drag | resize from bottom-right |
| **Right-click frame** | frame menu (Move, Size, Minimize, Maximize, Shade, Stick, Above, Below, Close) |
| Alt+space | frame menu on focused window (Motif idiom — our convenience, not a 4DWM reference) |
| menu: ↑/↓, Enter, Esc | navigate / activate / dismiss |
| grab: arrows / Shift+arrows | nudge 1 px / 10 px (coarse step ours) |
| grab: Enter or click / Esc | confirm / restore grab-start geometry |
| Ctrl+Alt+←/→ | switch desk (4 desks; bindings ours — 4DWM used the panel switcher, Phase 5) |
| Ctrl+Alt+Shift+←/→ | send focused window to another desk |
| Super+Tab | cycle windows (MRU, current desk only) |
| Super+Shift+Tab | restore most-recently-minimized (**stopgap** — Phase 5 Front Panel is the 4DWM way) |
| Alt+F4 | close focused window |
| Super+q | quit |

Toolchest items launch commands from `AIIRO_CMD_<LABEL>` env vars
(upper snake case, e.g. `AIIRO_CMD_HELP_BROWSER`), run with the
compositor's `WAYLAND_DISPLAY` — unset means an honest no-op.
(`config.toml` will own these later; see PLAN phase 4.)

## Configuration

`$AIIRO_CONFIG` (or `$XDG_CONFIG_HOME/aiiro/config.toml`) — see
[`config.example.toml`](config.example.toml) for every key: desk count,
panel on/off, terminal, Toolchest commands, keybindings. Bad config
never takes the compositor down (defaults survive a bad load; the last
good config survives a bad reload), and ctrl+alt+BackSpace always quits.

## Testing

```sh
cargo test                  # hermetic tier: theme pixels, config, protocol codec
```

A nested-compositor integration tier (real clients against a running aiiro) lands
with phase 1; see PLAN.md §6.

## License

MIT — see [LICENSE](LICENSE).
