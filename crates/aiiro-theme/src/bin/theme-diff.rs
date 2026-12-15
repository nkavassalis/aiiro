//! theme-diff — render every SSD decoration state and diff against the
//! committed goldens in `tests/golden/` (PLAN.md §6 "Fidelity diffs").
//!
//! Rendering is deterministic (see `rendering_is_deterministic`), so the
//! default tolerance is **zero** differing bytes. Goldens are our own
//! renders, blessed only after Nick's visual sign-off:
//!
//! ```text
//! AIIRO_BLESS=1 cargo run -p aiiro-theme --bin theme-diff   # (re)write goldens
//! cargo run -p aiiro-theme --bin theme-diff                 # verify
//! ```

use std::path::PathBuf;

use aiiro_theme::{frame_size, Button, FrameState};

fn states() -> Vec<(&'static str, FrameState)> {
    vec![
        ("active", FrameState::active_frame()),
        ("inactive", FrameState::inactive_frame()),
        (
            "active_realize_hover",
            FrameState { active: true, hovered: Some(Button::Realize), pressed: None },
        ),
        (
            "active_minimize_pressed",
            FrameState { active: true, hovered: None, pressed: Some(Button::Minimize) },
        ),
        (
            "active_realize_pressed",
            FrameState { active: true, hovered: None, pressed: Some(Button::Realize) },
        ),
        (
            "inactive_minimize_hover",
            FrameState { active: false, hovered: Some(Button::Minimize), pressed: None },
        ),
    ]
}

fn save_or_compare(
    failures: &mut usize,
    bless: bool,
    golden_dir: &std::path::Path,
    name: &str,
    pixmap: &tiny_skia::Pixmap,
) {
    let png = pixmap.encode_png().expect("encode");
    let path = golden_dir.join(format!("{name}.png"));
    if bless {
        std::fs::write(&path, &png).expect("write golden");
        println!("blessed {}", path.display());
        return;
    }
    match std::fs::read(&path) {
        Ok(expected) => {
            if expected != png {
                let mut diff = 1;
                if expected.len() == png.len() {
                    diff = expected.iter().zip(&png).filter(|(a, b)| a != b).count();
                }
                eprintln!("FAIL {name}: {diff} differing bytes vs {}", path.display());
                *failures += 1;
            } else {
                println!("ok   {name}");
            }
        }
        Err(_) => {
            eprintln!("FAIL {name}: no golden at {} (bless with AIIRO_BLESS=1)", path.display());
            *failures += 1;
        }
    }
}

fn main() {
    let bless = std::env::var("AIIRO_BLESS").is_ok_and(|v| v == "1");
    let golden_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    std::fs::create_dir_all(&golden_dir).expect("golden dir");

    let (fw, fh) = frame_size(280, 100);
    let mut failures = 0;
    // The frame menu (original design — see lib.rs note) gets goldens too.
    let mut menu_items = aiiro_theme::frame_menu_items();
    // Exercise the check + submenu affordances in the golden (Stick is a
    // real toggle; the trailing Extras group carries a submenu example).
    if let Some(stick) = menu_items.iter_mut().find(|i| i.label == "Stick") {
        stick.checked = true;
    }
    if let Some(extras) = menu_items.iter_mut().find(|i| i.label == "Extras") {
        extras.submenu = true;
    }
    let menu_widest = menu_items
        .iter()
        .map(|i| aiiro_theme::measure_text(&i.label, aiiro_theme::MENU_PX))
        .fold(0f32, f32::max);
    let (mw, _mh) = aiiro_theme::menu_size(&menu_items, menu_widest);
    for (name, sel, hov) in [("frame_menu", Some(2usize), None), ("frame_menu_hover", None, Some(5usize))] {
        let pixmap = aiiro_theme::draw_menu(&menu_items, mw, sel, hov);
        save_or_compare(&mut failures, bless, &golden_dir, name, &pixmap);
    }
    for (name, desk, icons) in [
        ("panel_desk0", 0u8, vec![]),
        ("panel_desk2", 2u8, vec!["Mail Tool".to_string(), "Shell Tool".to_string()]),
    ] {
        let pixmap = aiiro_theme::draw_panel(400, desk, 4, &icons);
        save_or_compare(&mut failures, bless, &golden_dir, name, &pixmap);
    }
    for (name, state) in states() {
        let pixmap = aiiro_theme::draw_frame(fw, fh, "Indigo Tools", &state);
        save_or_compare(&mut failures, bless, &golden_dir, name, &pixmap);
    }
    if failures > 0 {
        eprintln!("theme-diff: {failures} state(s) differ from goldens");
        std::process::exit(1);
    }
}
