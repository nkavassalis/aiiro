//! `config.toml` (PLAN phase 4).
//!
//! Location: `$AIIRO_CONFIG`, else `$XDG_CONFIG_HOME/aiiro/config.toml`,
//! else built-in defaults. A malformed file NEVER takes the compositor
//! down: load errors log and keep defaults; a bad hot-reload keeps the
//! last good config.
//!
//! Deliberate scope (deviations recorded in CHANGELOG): theme color
//! overrides and per-app CSD overrides are NOT here yet — theme colors
//! are MEASURED (invariant #12) and belong behind a Style-Manager-era
//! UI, not a string parser.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;
use smithay::input::keyboard::ModifiersState;
use xkbcommon::xkb;

/// Actions a keybinding can trigger. The string keys in `[shortcuts]`
/// are exactly these names.
pub const SHORTCUT_ACTIONS: &[&str] = &[
    "quit",
    "change_view",
    "restore_minimized",
    "frame_menu",
    "close_focused",
    "prev_desk",
    "next_desk",
    "move_window_prev_desk",
    "move_window_next_desk",
    "run_terminal",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub desks: Desks,
    pub panel: Panel,
    pub apps: Apps,
    pub toolchest: Toolchest,
    /// action name -> combo ("Super+Shift+Tab"). Merged over defaults:
    /// an entry replaces the default binding for that action.
    pub shortcuts: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Desks {
    /// 4DWM's default layout had four desks.
    pub count: u8,
}

impl Default for Desks {
    fn default() -> Self {
        Self { count: 4 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Panel {
    pub enabled: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Apps {
    /// Super+Return.
    pub terminal: String,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            terminal: "weston-terminal".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Toolchest {
    /// Menu-item label (upper snake: `HELP_BROWSER`) -> command line,
    /// run via `sh -c` with `WAYLAND_DISPLAY` set. `AIIRO_CMD_*` env
    /// vars still work as an override (nested tier + quick hacks).
    pub commands: HashMap<String, String>,
}

/// Normalize a label to a command key: "Help Browser" -> "HELP_BROWSER".
pub fn command_key(label: &str) -> String {
    label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
        .collect()
}

/// Parse a combo like `Super+Shift+Tab`. Modifiers: super/win/logo,
/// shift, ctrl/control, alt/meta. Everything after the modifiers is the
/// keysym name (xkb naming, case-insensitive); a trailing `+` means
/// the plus key.
pub fn parse_combo(combo: &str) -> Result<(ModifiersState, xkb::Keysym), String> {
    let mut mods = ModifiersState::default();
    let mut parts: Vec<&str> = Vec::new();
    let mut seen_non_mod = false;
    for part in combo.split('+') {
        if seen_non_mod {
            // Part of the keysym name (e.g. "Super++" splits to
            // ["Super", "", ""]; rejoin everything after the modifiers).
            parts.push(part);
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "super" | "win" | "logo" => mods.logo = true,
            "shift" => mods.shift = true,
            "ctrl" | "control" => mods.ctrl = true,
            "alt" | "meta" => mods.alt = true,
            _ => {
                seen_non_mod = true;
                parts.push(part);
            }
        }
    }
    let name = parts.join("+");
    if name.is_empty() {
        return Err("no keysym in combo".into());
    }
    // "Super++" splits into an empty keysym joined back as "+": the
    // plus key. keysym_from_name wants its name, not the glyph.
    let name = if name == "+" { "plus".into() } else { name };
    let keysym = xkb::keysym_from_name(&name, xkb::KEYSYM_CASE_INSENSITIVE);
    if keysym == xkb::Keysym::NoSymbol || keysym == xkb::Keysym::VoidSymbol {
        return Err(format!("unknown keysym '{name}'"));
    }
    Ok((mods, keysym))
}

impl Config {
    pub fn load() -> (Option<PathBuf>, Self) {
        let path = std::env::var("AIIRO_CONFIG")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("XDG_CONFIG_HOME")
                    .ok()
                    .map(|d| PathBuf::from(d).join("aiiro/config.toml"))
            });
        match path {
            Some(p) if p.exists() => match std::fs::read_to_string(&p) {
                Ok(text) => match Self::parse(&text) {
                    Ok(cfg) => (Some(p), cfg),
                    Err(e) => {
                        tracing::warn!(path = %p.display(), err = %e, "bad config.toml; using defaults");
                        (Some(p), Self::default())
                    }
                },
                Err(e) => {
                    tracing::warn!(path = %p.display(), err = %e, "unreadable config.toml; using defaults");
                    (Some(p), Self::default())
                }
            },
            _ => (None, Self::default()),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        for action in cfg.shortcuts.keys() {
            if !SHORTCUT_ACTIONS.contains(&action.as_str()) {
                return Err(format!("unknown shortcut action '{action}'"));
            }
        }
        for combo in cfg.shortcuts.values() {
            parse_combo(combo)?;
        }
        Ok(cfg)
    }

    /// Resolve a keypress against the (default + overridden) table.
    /// Exact modifier match — unlike the legacy anvil table, holding
    /// extra modifiers does not fire an action.
    pub fn key_action(&self, modifiers: &ModifiersState, keysym: xkb::Keysym) -> Option<KeyBinding> {
        for (action, combo) in self.effective_shortcuts() {
            let (mods, ks) = parse_combo(&combo).ok()?;
            if mods == *modifiers && ks == keysym {
                return Some(action);
            }
        }
        None
    }

    /// Default table with `[shortcuts]` overrides applied.
    fn effective_shortcuts(&self) -> Vec<(KeyBinding, String)> {
        let mut table: Vec<(KeyBinding, String)> = vec![
            (KeyBinding::Quit, "Super+q".into()),
            (KeyBinding::ChangeView, "Super+Tab".into()),
            (KeyBinding::RestoreMinimized, "Super+Shift+Tab".into()),
            (KeyBinding::FrameMenu, "Alt+space".into()),
            (KeyBinding::CloseFocused, "Alt+F4".into()),
            (KeyBinding::PrevDesk, "Ctrl+Alt+Left".into()),
            (KeyBinding::NextDesk, "Ctrl+Alt+Right".into()),
            (KeyBinding::MoveWindowPrevDesk, "Ctrl+Alt+Shift+Left".into()),
            (KeyBinding::MoveWindowNextDesk, "Ctrl+Alt+Shift+Right".into()),
            (KeyBinding::RunTerminal, "Super+Return".into()),
        ];
        for (action, combo) in &self.shortcuts {
            let Some(idx) = table.iter().position(|(a, _)| a.name() == action.as_str()) else {
                continue;
            };
            table[idx].1 = combo.clone();
        }
        table
    }
}

/// The configurable half of KeyAction (VT-switch/screen/anvil-legacy
/// stay static in the input handler).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyBinding {
    Quit,
    ChangeView,
    RestoreMinimized,
    FrameMenu,
    CloseFocused,
    PrevDesk,
    NextDesk,
    MoveWindowPrevDesk,
    MoveWindowNextDesk,
    RunTerminal,
}

impl KeyBinding {
    pub fn name(&self) -> &'static str {
        match self {
            KeyBinding::Quit => "quit",
            KeyBinding::ChangeView => "change_view",
            KeyBinding::RestoreMinimized => "restore_minimized",
            KeyBinding::FrameMenu => "frame_menu",
            KeyBinding::CloseFocused => "close_focused",
            KeyBinding::PrevDesk => "prev_desk",
            KeyBinding::NextDesk => "next_desk",
            KeyBinding::MoveWindowPrevDesk => "move_window_prev_desk",
            KeyBinding::MoveWindowNextDesk => "move_window_next_desk",
            KeyBinding::RunTerminal => "run_terminal",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse_and_resolve() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg.desks.count, 4);
        assert!(cfg.panel.enabled);
        let (mods, ks) = parse_combo("Super+Shift+Tab").unwrap();
        assert!(mods.logo && mods.shift && !mods.ctrl && !mods.alt);
        assert_eq!(ks, xkb::Keysym::Tab);
        assert_eq!(
            cfg.key_action(&ModifiersState { logo: true, shift: true, ..Default::default() }, xkb::Keysym::Tab),
            Some(KeyBinding::RestoreMinimized)
        );
        // Exact match: Super+Ctrl+Tab fires nothing (the legacy table
        // let extra modifiers slide through).
        assert_eq!(
            cfg.key_action(
                &ModifiersState { logo: true, ctrl: true, ..Default::default() },
                xkb::Keysym::Tab
            ),
            None
        );
    }

    #[test]
    fn overrides_replace_and_reject() {
        let cfg = Config::parse("[shortcuts]\nquit = \"Ctrl+Alt+Shift+Q\"\n").unwrap();
        assert_eq!(
            cfg.key_action(
                &ModifiersState { ctrl: true, alt: true, shift: true, ..Default::default() },
                xkb::Keysym::q
            ),
            Some(KeyBinding::Quit)
        );
        // The old Super+q binding is gone.
        assert_eq!(
            cfg.key_action(&ModifiersState { logo: true, ..Default::default() }, xkb::Keysym::q),
            None
        );
        // Unknown action, bad combo, unknown keysym, typo'd key: all errors.
        assert!(Config::parse("[shortcuts]\nnope = \"Super+q\"\n").is_err());
        assert!(Config::parse("[shortcuts]\nquit = \"Super+\"\n").is_err());
        assert!(Config::parse("[shortcuts]\nquit = \"Super+Notakey\"\n").is_err());
        assert!(Config::parse("[desks]\ncound = 2\n").is_err()); // deny_unknown_fields catches typos
        assert!(Config::parse("[desks]\ncount = \"four\"\n").is_err());
    }

    #[test]
    fn combo_edge_cases() {
        // Trailing plus: "Super++" -> the plus key.
        let (mods, ks) = parse_combo("Super++").unwrap();
        assert!(mods.logo);
        assert_eq!(ks, xkb::Keysym::plus);
        // Aliases: win/logo -> super, control -> ctrl, meta -> alt.
        let (a, _) = parse_combo("Win+Tab").unwrap();
        let (b, _) = parse_combo("SUPER+tab").unwrap();
        assert_eq!(a, b);
        let (m, _) = parse_combo("Meta+Ctrl+Shift+space").unwrap();
        assert!(m.alt && m.ctrl && m.shift);
    }

    #[test]
    fn command_key_normalization() {
        assert_eq!(command_key("Help Browser"), "HELP_BROWSER");
        assert_eq!(command_key("Web-Browser!"), "WEB_BROWSER_");
    }

    #[test]
    fn fuzz_never_panics() {
        // Seeded LCG (no new dev-deps): garbage must return Ok or Err,
        // never panic. 20k iterations over a token alphabet that hits
        // every parser branch.
        let tokens = [
            "[", "]", "=", "\"", "+", "Super", "Shift", "Ctrl", "Alt", "Tab", "q", "space",
            "shortcuts", "desks", "count", "panel", "enabled", "apps", "terminal", "toolchest",
            "commands", "quit", "4", "-1", "true", "false", "\n", " ", "0", "HELP_BROWSER",
        ];
        let mut state: u64 = 0x2545F4914F6CDD1D;
        let mut next = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        for _ in 0..20_000 {
            let len = next() % 40;
            let input: String = (0..len)
                .map(|_| tokens[next() % tokens.len()])
                .collect::<Vec<_>>()
                .join(" ");
            let _ = Config::parse(&input);
        }
    }
}
