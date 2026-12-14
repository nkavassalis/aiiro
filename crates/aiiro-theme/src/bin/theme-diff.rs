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

fn main() {
    let bless = std::env::var("AIIRO_BLESS").is_ok_and(|v| v == "1");
    let golden_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    std::fs::create_dir_all(&golden_dir).expect("golden dir");

    let (fw, fh) = frame_size(280, 100);
    let mut failures = 0;
    for (name, state) in states() {
        let pixmap = aiiro_theme::draw_frame(fw, fh, "Indigo Tools", &state);
        let png = pixmap.encode_png().expect("encode");
        let path = golden_dir.join(format!("{name}.png"));
        if bless {
            std::fs::write(&path, &png).expect("write golden");
            println!("blessed {}", path.display());
            continue;
        }
        match std::fs::read(&path) {
            Ok(expected) => {
                if expected != png {
                    let mut diff = 1;
                    if expected.len() == png.len() {
                        diff = expected.iter().zip(&png).filter(|(a, b)| a != b).count();
                    }
                    eprintln!(
                        "FAIL {name}: {diff} differing bytes vs {}",
                        path.display()
                    );
                    failures += 1;
                } else {
                    println!("ok   {name}");
                }
            }
            Err(_) => {
                eprintln!("FAIL {name}: no golden at {} (bless with AIIRO_BLESS=1)", path.display());
                failures += 1;
            }
        }
    }
    if failures > 0 {
        eprintln!("theme-diff: {failures} state(s) differ from goldens");
        std::process::exit(1);
    }
}
