//! Hermetic pixel asserts on the SSD frame painter (PLAN.md §6 hermetic
//! tier). These are the fidelity regression guards for Phase 2: exact
//! colors in bevel/stipple/button regions, glyph presence, and byte-exact
//! determinism (no fontconfig, no randomness).

use aiiro_theme::*;

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm.pixel(x, y).unwrap_or_else(|| panic!("pixel ({x},{y}) in {}x{}", pm.width(), pm.height()));
    (p.red(), p.green(), p.blue(), p.alpha())
}

fn rgb(t: [u8; 3]) -> (u8, u8, u8) {
    (t[0], t[1], t[2])
}

fn framed(w: u32, h: u32, title: &str, st: &FrameState) -> tiny_skia::Pixmap {
    let (fw, fh) = frame_size(w, h);
    draw_frame(fw, fh, title, st)
}

#[test]
fn frame_geometry_bevels_and_hole() {
    let pm = framed(160, 60, "Files", &FrameState::active_frame());
    let (fw, fh) = frame_size(160, 60);
    assert_eq!((pm.width(), pm.height()), (fw, fh));

    // Outer bevel: light top/left, dark bottom/right (2px).
    assert_eq!(rgb(HILITE), (255, 255, 255));
    for t in 0..BEVEL {
        assert_eq!(px(&pm, fw - 1, t), (HILITE[0], HILITE[1], HILITE[2], 255), "top bevel");
        assert_eq!(px(&pm, t, fh - 1), (HILITE[0], HILITE[1], HILITE[2], 255), "left bevel");
        assert_eq!(px(&pm, t, fh - 1), (HILITE[0], HILITE[1], HILITE[2], 255));
        assert_eq!(px(&pm, fw - 1 - t, fh - 1), (SHADOW[0], SHADOW[1], SHADOW[2], 255), "bottom bevel");
        assert_eq!(px(&pm, fw - 1, fh - 1 - t), (SHADOW[0], SHADOW[1], SHADOW[2], 255), "right bevel");
    }

    // Content hole is fully transparent and correctly placed.
    let (hx, hy, hw, hh) = content_rect(fw, fh);
    assert_eq!((hx, hy), (BEVEL, TOP_CHROME));
    assert_eq!((hw, hh), (160, 60));
    assert_eq!(px(&pm, hx + hw / 2, hy + hh / 2), (0, 0, 0, 0), "hole transparent");
    assert_eq!(px(&pm, hx, hy), (0, 0, 0, 0));
    assert_eq!(px(&pm, hx + hw - 1, hy + hh - 1), (0, 0, 0, 0));
}

#[test]
fn active_bar_is_solid_face_inactive_is_50_stipple() {
    let pm = framed(200, 40, "x", &FrameState::active_frame());
    let row = BEVEL + HEADER_H / 2;
    // Mid-header, away from buttons and title: solid face.
    let x = BEVEL + BUTTON * 2 + BUTTON_GAP * 3 + 4;
    assert_eq!(px(&pm, x, row), (FACE[0], FACE[1], FACE[2], 255), "active bar solid face");

    let pm = framed(200, 40, "", &FrameState::inactive_frame());
    // Stipple: adjacent pixels alternate face/dark (50% checkerboard).
    let x = BEVEL + BUTTON + BUTTON_GAP * 2 + 2;
    let a = px(&pm, x, row);
    let b = px(&pm, x + 1, row);
    let set = [rgb(FACE), rgb(STIPPLE)];
    assert!(set.contains(&(a.0, a.1, a.2)) && set.contains(&(b.0, b.1, b.2)), "stipple colors {a:?} {b:?}");
    assert_ne!(a, b, "stipple alternates");
    // And it is really ~50%: count over the whole band.
    let mut dark = 0;
    let mut total = 0;
    // Interior of the band only: its own 1px bevel edges are not stipple.
    for y in BEVEL + 1..BEVEL + HEADER_H - 1 {
        // Well clear of BOTH button clusters (right cluster starts at
        // fw - BEVEL - 3*BUTTON - 2*BUTTON_GAP).
        for x in BEVEL + BUTTON + 4..200 + BEVEL - BUTTON * 3 - BUTTON_GAP * 2 - 4 {
            let p = px(&pm, x, y);
            if (p.0, p.1, p.2) == rgb(STIPPLE) {
                dark += 1;
            }
            total += 1;
        }
    }
    let ratio = dark as f64 / total as f64;
    assert!((ratio - 0.5).abs() < 0.02, "stipple density {ratio} not ~50%");
}

#[test]
fn buttons_are_beveled_and_press_inverts() {
    let (fw, _) = frame_size(200, 40);
    let plain = framed(200, 40, "", &FrameState::active_frame());
    let pressed = framed(
        200,
        40,
        "",
        &FrameState { active: true, hovered: None, pressed: Some(Button::Close) },
    );
    let (bx, by, bw, bh) = button_rect(fw, Button::Close);

    // Raised: top edge highlight. Sunken (pressed): top edge shadow.
    assert_eq!(px(&plain, bx + bw / 2, by), (HILITE[0], HILITE[1], HILITE[2], 255), "raised top");
    assert_eq!(px(&pressed, bx + bw / 2, by), (SHADOW[0], SHADOW[1], SHADOW[2], 255), "pressed inverts bevel");
    assert_eq!(px(&plain, bx + bw / 2, by + bh - 1), (SHADOW[0], SHADOW[1], SHADOW[2], 255));

    // Close glyph: dark ink pixels exist inside the button.
    let has_ink = |pm: &tiny_skia::Pixmap| {
        (bx + 2..bx + bw - 2).any(|x| {
            (by + 2..by + bh - 2).any(|y| {
                let p = px(pm, x, y);
                p.0 < 40 && p.1 < 40 && p.2 < 40
            })
        })
    };
    assert!(has_ink(&plain), "close button has a glyph");
}

#[test]
fn hovered_button_darkens_background() {
    let (fw, _) = frame_size(200, 40);
    let pm = framed(
        200,
        40,
        "",
        &FrameState { active: true, hovered: Some(Button::Minimize), pressed: None },
    );
    let (bx, by, _bw, bh) = button_rect(fw, Button::Minimize);
    // A corner pixel of the button interior (away from glyph/bevel).
    let p = px(&pm, bx + 2, by + 2);
    assert_eq!((p.0, p.1, p.2), rgb(HOVER_FACE), "hover darkens button face");
    let _ = bh;
}

#[test]
fn title_text_is_painted_and_empty_title_is_not() {
    let (fw, _) = frame_size(240, 40);
    let titled = framed(240, 40, "Tool Chest", &FrameState::active_frame());
    let plain = framed(240, 40, "", &FrameState::active_frame());

    let ink_count = |pm: &tiny_skia::Pixmap| -> usize {
        let x0 = BEVEL + BUTTON + BUTTON_GAP * 2 + 2;
        let x1 = fw - BEVEL - BUTTON * 3 - BUTTON_GAP * 3;
        (x0..x1)
            .map(|x| {
                (BEVEL..BEVEL + HEADER_H)
                    .filter(|&y| {
                        let p = px(pm, x, y);
                        p.0 < 60 && p.1 < 60 && p.2 < 60
                    })
                    .count()
            })
            .sum()
    };
    assert!(ink_count(&titled) > 50, "title glyphs painted between the buttons");
    assert_eq!(ink_count(&plain), 0, "no stray ink without a title");
}

#[test]
fn rendering_is_deterministic() {
    let a = framed(180, 50, "Indigo", &FrameState::active_frame());
    let b = framed(180, 50, "Indigo", &FrameState::active_frame());
    assert_eq!(a.data(), b.data(), "same inputs ⇒ byte-identical pixels (no fontconfig/randomness)");
}

#[test]
fn hit_testing_agrees_with_painted_rects() {
    let (fw, _) = frame_size(200, 40);
    for b in [Button::Menu, Button::Minimize, Button::Maximize, Button::Close] {
        let (x, y, w, h) = button_rect(fw, b);
        assert_eq!(hit_test_button(fw, x + w / 2, y + h / 2), Some(b), "center of {b:?}");
        assert_eq!(hit_test_button(fw, x, y), Some(b), "top-left of {b:?}");
        assert_eq!(hit_test_button(fw, x + w, y + h), None, "just outside {b:?}");
    }
    assert_eq!(hit_test_button(fw, fw / 2, BEVEL + HEADER_H / 2), None, "title area is not a button");
}
