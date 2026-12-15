//! Hermetic pixel asserts on the SSD frame painter — these encode the
//! measurements taken from `tests/reference/Irixnetscape.png` (IRIX 6.5,
//! local-only). They are the Phase-2 fidelity regression guards: exact
//! colors in bar/border/outline regions, two-button layout, left-aligned
//! italic title, and byte-exact determinism.

use aiiro_theme::*;

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let p = pm
        .pixel(x, y)
        .unwrap_or_else(|| panic!("pixel ({x},{y}) in {}x{}", pm.width(), pm.height()));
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
fn chrome_geometry_and_hole() {
    assert_eq!(TOP_CHROME, 32, "measured 4DWM top chrome");
    let pm = framed(160, 60, "Files", &FrameState::active_frame());
    let (fw, fh) = frame_size(160, 60);
    assert_eq!((pm.width(), pm.height()), (fw, fh));

    // Content hole: transparent, inset by outline+strip, below the chrome.
    let (hx, hy, hw, hh) = content_rect(fw, fh);
    assert_eq!((hx, hy), (OUTLINE_PX + BORDER_STRIP, TOP_CHROME));
    assert_eq!((hw, hh), (160, 60));
    assert_eq!(px(&pm, hx + hw / 2, hy + hh / 2), (0, 0, 0, 0));
    assert_eq!(px(&pm, hx, hy), (0, 0, 0, 0));
    assert_eq!(px(&pm, hx + hw - 1, hy + hh - 1), (0, 0, 0, 0));
}

#[test]
fn black_outline_and_bar_separators() {
    let pm = framed(200, 40, "x", &FrameState::active_frame());
    let (fw, fh) = frame_size(200, 40);
    let black = (0u8, 0u8, 0u8, 255u8);
    // 1px outline on all four sides.
    assert_eq!(px(&pm, fw / 2, 0), black, "top outline");
    assert_eq!(px(&pm, fw / 2, fh - 1), black, "bottom outline");
    assert_eq!(px(&pm, 0, fh / 2), black, "left outline");
    assert_eq!(px(&pm, fw - 1, fh / 2), black, "right outline");
    // Black separators above and below the title bar, full inner width.
    let sep_top = OUTLINE_PX + 6;
    let bar_y = sep_top + 1;
    let sep_bot = bar_y + HEADER_H;
    assert_eq!(px(&pm, fw / 2, sep_top), black, "bar top separator");
    assert_eq!(px(&pm, fw / 2, sep_bot), black, "bar bottom separator");
}

#[test]
fn active_is_tan_inactive_is_solid_gray_no_stipple() {
    let pm = framed(200, 40, "", &FrameState::active_frame());
    let (fw, _) = frame_size(200, 40);
    let bar_y = OUTLINE_PX + 7;
    let x = OUTLINE_PX + 80; // clear of the minimize button
    assert_eq!(
        px(&pm, x, bar_y + HEADER_H / 2),
        (ACTIVE_FACE[0], ACTIVE_FACE[1], ACTIVE_FACE[2], 255),
        "active bar is IRIX tan"
    );
    // Bar bevels: 1px hilite top, 1px shadow bottom.
    assert_eq!(px(&pm, x, bar_y), (ACTIVE_HILITE[0], ACTIVE_HILITE[1], ACTIVE_HILITE[2], 255));
    assert_eq!(
        px(&pm, x, bar_y + HEADER_H - 1),
        (ACTIVE_SHADOW[0], ACTIVE_SHADOW[1], ACTIVE_SHADOW[2], 255)
    );

    let pm = framed(200, 40, "", &FrameState::inactive_frame());
    assert_eq!(
        px(&pm, x, bar_y + HEADER_H / 2),
        (INACTIVE_FACE[0], INACTIVE_FACE[1], INACTIVE_FACE[2], 255),
        "inactive bar is solid gray — NOT stippled (reference-verified)"
    );
    // No dither anywhere in the inactive bar interior: every pixel is one
    // of exactly three grays.
    let allowed = [rgb(INACTIVE_FACE), rgb(INACTIVE_HILITE), rgb(INACTIVE_SHADOW), (0, 0, 0)];
    for y in bar_y + 1..bar_y + HEADER_H - 1 {
        for x in OUTLINE_PX + 40..fw - OUTLINE_PX - 40 {
            let p = px(&pm, x, y);
            assert!(allowed.contains(&(p.0, p.1, p.2)), "unexpected inactive bar pixel {p:?}");
        }
    }
}

#[test]
fn two_buttons_black_outlined_with_glyphs() {
    let (fw, _) = frame_size(200, 40);
    let plain = framed(200, 40, "", &FrameState::active_frame());
    let pressed = framed(
        200,
        40,
        "",
        &FrameState { active: true, hovered: None, pressed: Some(Button::Realize) },
    );

    // Exactly two buttons; nothing else in the bar is a button.
    for b in [Button::Minimize, Button::Realize] {
        let (bx, by, bw, bh) = button_rect(fw, b);
        // Black outline on all sides of the button.
        assert_eq!(px(&plain, bx, by), (0, 0, 0, 255), "{b:?} outline corner");
        assert_eq!(px(&plain, bx + bw / 2, by), (0, 0, 0, 255), "{b:?} top outline");
        assert_eq!(px(&plain, bx + bw / 2, by + bh - 1), (0, 0, 0, 255), "{b:?} bottom outline");
        // Inner bevel raised: just inside the outline top is hilite.
        assert_eq!(
            px(&plain, bx + bw / 2, by + 1),
            (ACTIVE_HILITE[0], ACTIVE_HILITE[1], ACTIVE_HILITE[2], 255),
            "{b:?} raised inner bevel"
        );
        // Glyph ink exists in the button interior.
        let has_ink = (bx + 3..bx + bw - 3).any(|x| {
            (by + 3..by + bh - 3).any(|y| {
                let p = px(&plain, x, y);
                p.0 < 40 && p.1 < 40 && p.2 < 40
            })
        });
        assert!(has_ink, "{b:?} has a glyph");
    }
    // Pressed inverts the inner bevel.
    let (rx, ry, rw, _rh) = button_rect(fw, Button::Realize);
    assert_eq!(
        px(&pressed, rx + rw / 2, ry + 1),
        (ACTIVE_SHADOW[0], ACTIVE_SHADOW[1], ACTIVE_SHADOW[2], 255),
        "pressed inverts bevel"
    );
    // Mid-bar between the buttons is not a button.
    assert_eq!(hit_test_button(fw, fw / 2, OUTLINE_PX + 15), None);
}

#[test]
fn title_is_left_aligned_italic_ink() {
    let (fw, _) = frame_size(240, 40);
    let titled = framed(240, 40, "Tool Chest", &FrameState::active_frame());
    let plain = framed(240, 40, "", &FrameState::active_frame());

    let ink_count = |pm: &tiny_skia::Pixmap, x0: u32, x1: u32| -> usize {
        let bar_y = OUTLINE_PX + 7;
        (x0..x1)
            .map(|x| {
                (bar_y + 1..bar_y + HEADER_H - 1)
                    .filter(|&y| {
                        let p = px(pm, x, y);
                        p.0 < 60 && p.1 < 60 && p.2 < 60
                    })
                    .count()
            })
            .sum()
    };
    // Immediately after the minimize button: the title starts here.
    let (mbx, _mby, mbw, _mbh) = button_rect(fw, Button::Minimize);
    let start = mbx + mbw + TITLE_GAP;
    assert!(ink_count(&titled, start, start + 60) > 30, "title starts left-aligned after minimize");
    // Far right of the bar (before the realize button): no ink — the
    // title is NOT centered.
    let (rbx, _rby, _rbw, _rbh) = button_rect(fw, Button::Realize);
    assert_eq!(ink_count(&titled, rbx - 60, rbx - 5), 0, "title must not reach the realize button");
    // Empty title paints no ink between the buttons.
    let (mbx, _, mbw, _) = button_rect(fw, Button::Minimize);
    let (rbx, _, _, _) = button_rect(fw, Button::Realize);
    assert_eq!(ink_count(&plain, mbx + mbw + 1, rbx - 1), 0, "no stray ink without a title");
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
    for b in [Button::Minimize, Button::Realize] {
        let (x, y, w, h) = button_rect(fw, b);
        assert_eq!(hit_test_button(fw, x + w / 2, y + h / 2), Some(b), "center of {b:?}");
        assert_eq!(hit_test_button(fw, x, y), Some(b), "top-left of {b:?}");
        assert_eq!(hit_test_button(fw, x + w, y + h), None, "just outside {b:?}");
    }
    assert_eq!(hit_test_button(fw, fw / 2, OUTLINE_PX + 15), None, "title area is not a button");
}

#[test]
fn glyphs_share_a_baseline_not_bitmap_tops() {
    // Regression (Nick 2026-12-14): per-glyph bitmap-top alignment floated
    // round letters above tall ones; and the first fix placed bitmaps at
    // baseline−ymin, shifting the run down by a cap height. Correct: top =
    // baseline − (ymin + height). "Hg": the cap 'H' must rise ABOVE the
    // x-height of 'g', and 'g' must descend BELOW 'H'.
    let mut pm = tiny_skia::Pixmap::new(64, 32).unwrap();
    {
        let mut pmx = pm.as_mut();
        draw_text(
            &mut pmx,
            2,
            4,
            "Hg",
            TITLE_PX,
            tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 255).unwrap(),
        );
    }
    let is_ink = |x: u32, y: u32| -> bool {
        let p = pm.pixel(x, y).unwrap();
        p.alpha() > 128 && p.red() < 60 && p.green() < 60 && p.blue() < 60
    };
    let topmost = |x0: u32, x1: u32| -> u32 {
        (0..pm.height())
            .find(|&y| (x0..x1).any(|x| is_ink(x, y)))
            .expect("ink present")
    };
    let lowest = |x0: u32, x1: u32| -> u32 {
        (0..pm.height())
            .rev()
            .find(|&y| (x0..x1).any(|x| is_ink(x, y)))
            .expect("ink present")
    };
    // 'H' spans roughly x 2..13, 'g' x 13..22 at 14px.
    let h_top = topmost(2, 12);
    let g_top = topmost(13, 22);
    let h_bot = lowest(2, 12);
    let g_bot = lowest(13, 22);
    assert!(
        h_top + 2 <= g_top,
        "cap H (top {h_top}) must rise clearly above x-height g (top {g_top}) — bitmap-top alignment bug"
    );
    assert!(
        g_bot > h_bot,
        "g (bottom {g_bot}) must descend below baseline-sitting H (bottom {h_bot})"
    );
}

// --- Frame menu (original design in the measured language; see the note
// in lib.rs — reverse-video selection is era-standard, NOT IRIX-verified) --

fn menu_pm(selected: Option<usize>) -> (tiny_skia::Pixmap, u32) {
    let items = frame_menu_items();
    let widest = items.iter().map(|i| measure_text(&i.label, MENU_PX)).fold(0f32, f32::max);
    let (w, _h) = menu_size(&items, widest);
    (draw_menu(&items, w, selected, None), w)
}

#[test]
fn menu_outline_bevel_and_rows() {
    let (pm, w) = menu_pm(None);
    let h = pm.height();
    // Black outline on all sides.
    assert_eq!(px(&pm, w / 2, 0), (0, 0, 0, 255), "menu top outline");
    assert_eq!(px(&pm, w / 2, h - 1), (0, 0, 0, 255), "menu bottom outline");
    assert_eq!(px(&pm, 0, h / 2), (0, 0, 0, 255), "menu left outline");
    assert_eq!(px(&pm, w - 1, h / 2), (0, 0, 0, 255), "menu right outline");
    // Menu face is the gray family, not tan.
    assert_eq!(
        px(&pm, w - 6, 2 + MENU_PAD_V + MENU_ITEM_H / 2),
        (MENU_FACE[0], MENU_FACE[1], MENU_FACE[2], 255),
        "menu face gray"
    );
    // Every item label paints ink in its row (Move..Close = rows 0..8).
    let items = frame_menu_items();
    for (i, it) in items.iter().enumerate() {
        if !it.enabled {
            continue;
        }
        let row_y = OUTLINE_PX + MENU_PAD_V + (i as u32) * MENU_ITEM_H;
        let ink = ((OUTLINE_PX + MENU_PAD)..(OUTLINE_PX + MENU_PAD + 50)).any(|x| {
            ((row_y + 2)..(row_y + MENU_ITEM_H - 2)).any(|y| {
                let (r, g, b, a) = px(&pm, x, y);
                a > 128 && r < 60 && g < 60 && b < 60
            })
        });
        assert!(ink, "item '{}' has no label ink", it.label);
    }
    // Separator row: etched pair (shadow then hilite) across the row.
    let sep_idx = items.iter().position(|i| i.separator_before).expect("separator");
    let sep_y = OUTLINE_PX + MENU_PAD_V + (sep_idx as u32) * MENU_ITEM_H;
    assert_eq!(
        px(&pm, w / 2, sep_y + 3),
        (MENU_SHADOW[0], MENU_SHADOW[1], MENU_SHADOW[2], 255),
        "etched separator shadow"
    );
    assert_eq!(
        px(&pm, w / 2, sep_y + 4),
        (MENU_HILITE[0], MENU_HILITE[1], MENU_HILITE[2], 255),
        "etched separator hilite"
    );
}

#[test]
fn menu_selected_is_reverse_video_and_hit_tests_agree() {
    let (pm, w) = menu_pm(Some(2)); // "Minimize"
    let row_y = OUTLINE_PX + MENU_PAD_V + 2 * MENU_ITEM_H;
    // Selected row background is black (reverse video) right of the text.
    assert_eq!(px(&pm, w - 8, row_y + MENU_ITEM_H / 2), (0, 0, 0, 255), "selected reverse video");
    // White label ink inside the selected row.
    let white = ((OUTLINE_PX + MENU_PAD)..(OUTLINE_PX + MENU_PAD + 60)).any(|x| {
        ((row_y + 2)..(row_y + MENU_ITEM_H - 2)).any(|y| {
            let (r, g, b, _a) = px(&pm, x, y);
            r > 200 && g > 200 && b > 200
        })
    });
    assert!(white, "selected label is white on black");
    // Unselected row 0 is normal: black ink on gray.
    let row0 = OUTLINE_PX + MENU_PAD_V;
    assert_eq!(px(&pm, w - 8, row0 + MENU_ITEM_H / 2), (MENU_FACE[0], MENU_FACE[1], MENU_FACE[2], 255));

    // hit_test_menu maps y to the same rows the painter used.
    for i in 0..9usize {
        let y = OUTLINE_PX + MENU_PAD_V + (i as u32) * MENU_ITEM_H + MENU_ITEM_H / 2;
        assert_eq!(hit_test_menu(9, w / 2, y, w), Some(i), "row {i}");
    }
    assert_eq!(hit_test_menu(9, w / 2, 0, w), None, "outline is not an item");
    assert_eq!(hit_test_menu(9, 0, row_y, w), None, "left outline is not an item");
}

#[test]
fn menu_check_and_submenu_glyphs() {
    let items = vec![
        MenuItem::item("Stick").with_check(),
        MenuItem::item("Extras").with_submenu(),
        MenuItem::item("Plain"),
    ];
    let widest = items.iter().map(|i| measure_text(&i.label, MENU_PX)).fold(0f32, f32::max);
    let (w, _h) = menu_size(&items, widest);
    let pm = draw_menu(&items, w, None, None);
    let ink_in = |x0: u32, x1: u32, row: usize| -> bool {
        let row_y = OUTLINE_PX + MENU_PAD_V + (row as u32) * MENU_ITEM_H;
        (x0..x1).any(|x| {
            ((row_y + 2)..(row_y + MENU_ITEM_H - 2)).any(|y| {
                let (r, g, b, a) = px(&pm, x, y);
                a > 128 && r < 80 && g < 80 && b < 80
            })
        })
    };
    // Check mark occupies the left gutter of row 0 (before the text pad).
    assert!(ink_in(OUTLINE_PX + 1, OUTLINE_PX + 8, 0), "check mark in gutter");
    // Exact shape: the 7-px ✓ has its vertex at (inset+2+2, row_y+(H-5)/2+4)
    // with both arms present at their endpoints (guards the disconnected-
    // strokes regression).
    let row0_y = OUTLINE_PX + MENU_PAD_V;
    let is_ink = |x: u32, y: u32| {
        let (r, g, b, a) = px(&pm, x, y);
        a > 128 && r < 80 && g < 80 && b < 80
    };
    let cx = OUTLINE_PX + 2;
    let cy = row0_y + (MENU_ITEM_H - 5) / 2;
    for (dx, dy) in [(0u32, 2u32), (1, 3), (2, 4), (3, 3), (4, 2), (5, 1), (6, 0)] {
        assert!(is_ink(cx + dx, cy + dy), "check pixel ({dx},{dy}) missing");
    }
    // Submenu arrow occupies the right edge of row 1.
    assert!(ink_in(w - OUTLINE_PX - 10, w - OUTLINE_PX - 1, 1), "submenu arrow at right");
    // Plain item: neither gutter has ink.
    assert!(!ink_in(OUTLINE_PX + 1, OUTLINE_PX + 8, 2), "plain has no check");
    assert!(!ink_in(w - OUTLINE_PX - 10, w - OUTLINE_PX - 1, 2), "plain has no arrow");
}

#[test]
fn bit_text_is_1bpp_and_aa_text_is_not() {
    // The lossless IRIX reference has exactly 4 color levels in title
    // text (ink on face, zero grays) — our default must match: on a
    // solid face, bit text produces ONLY {ink, face}. AA text must
    // produce intermediate levels (that's what it's for).
    use aiiro_theme::Smoothing;
    let ink = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 255).unwrap();

    let render = |sm: Smoothing| -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(120, 20).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(
            ACTIVE_FACE[0], ACTIVE_FACE[1], ACTIVE_FACE[2], 255,
        ));
        {
            let mut m = pm.as_mut();
            draw_text_smoothed(&mut m, 2, 2, "Agp 14", TITLE_PX, ink, sm);
        }
        pm
    };
    let distinct = |pm: &tiny_skia::Pixmap| -> Vec<(u8, u8, u8)> {
        let mut v: Vec<_> = pm
            .pixels()
            .iter()
            .map(|p| (p.red(), p.green(), p.blue()))
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        v.sort();
        v
    };
    let bit = distinct(&render(Smoothing::Bit));
    assert_eq!(
        bit.len(), 2,
        "bit text must be exactly ink/face, got {bit:?}"
    );
    let aa = distinct(&render(Smoothing::Antialiased));
    assert!(aa.len() > 4, "aa text must have intermediate levels, got {}", aa.len());
}

// --- Front Panel + Toolchest ---------------------------------------------
// Toolchest face/outline are MEASURED (Irixnetscape.png); the desk
// switcher and icon rows are ORIGINAL (see the note in lib.rs).

#[test]
fn panel_toolchest_measured_face_and_labels() {
    let pm = draw_panel(400, 0, 4, &[]);
    // Toolchest face is the measured #808080 (sample inside a row, away
    // from text/bevels: right side of the "Desktop" row).
    let layout = PanelLayout::new(4, 0);
    let row_y = layout.toolchest_y + OUTLINE_PX + PANEL_ROW_H; // first item row
    assert_eq!(
        px(&pm, PANEL_W - 20, row_y + PANEL_ROW_H / 2),
        (TOOLCHEST_FACE[0], TOOLCHEST_FACE[1], TOOLCHEST_FACE[2], 255),
        "toolchest face is the measured #808080"
    );
    // Every canonical item label paints ink in its row.
    for (i, item) in toolchest_items().iter().enumerate() {
        let ry = layout.toolchest_y + OUTLINE_PX + (i as u32 + 1) * PANEL_ROW_H;
        let ink = (OUTLINE_PX + 8..OUTLINE_PX + 70).any(|x| {
            ((ry + 2)..(ry + PANEL_ROW_H - 2)).any(|y| {
                let (r, g, b, a) = px(&pm, x, y);
                a > 128 && r < 60 && g < 60 && b < 60
            })
        });
        assert!(ink, "toolchest item '{item}' has no label ink");
    }
    // Black outline around the toolchest block.
    assert_eq!(px(&pm, 4, layout.toolchest_y), (0, 0, 0, 255));
}

#[test]
fn panel_desk_buttons_and_hit_test_agree() {
    let icons = vec!["Mail Tool".to_string(), "Shell Tool".to_string()];
    let pm = draw_panel(600, 2, 4, &icons);
    // Desk 2 is selected: reverse video (black face).
    let layout = PanelLayout::new(4, icons.len());
    let by = layout.desks_y + PANEL_ROW_H + 2 * (PANEL_ROW_H + 4);
    assert_eq!(px(&pm, PANEL_W - 24, by + PANEL_ROW_H / 2), (0, 0, 0, 255), "selected desk reverse video");
    // Desk 0 is not selected: silver face.
    let by0 = layout.desks_y + PANEL_ROW_H;
    assert_eq!(px(&pm, PANEL_W - 24, by0 + PANEL_ROW_H / 2), (PANEL_FACE[0], PANEL_FACE[1], PANEL_FACE[2], 255));

    // Hit-test agrees with the painted rows.
    for d in 0..4u8 {
        let y = layout.desks_y + PANEL_ROW_H + (d as u32) * (PANEL_ROW_H + 4) + PANEL_ROW_H / 2;
        assert_eq!(hit_test_panel(PANEL_W / 2, y, 4, icons.len()), Some(PanelHit::Desk(d)), "desk {d}");
    }
    for i in 0..icons.len() {
        let y = layout.icons_y + PANEL_ROW_H + (i as u32) * (PANEL_ROW_H + 8) + PANEL_ROW_H / 2;
        assert_eq!(hit_test_panel(PANEL_W / 2, y, 4, icons.len()), Some(PanelHit::Icon(i)), "icon {i}");
    }
    // Toolchest rows hit-test (skip the header row).
    let header_y = layout.toolchest_y + PANEL_ROW_H / 2;
    assert_eq!(hit_test_panel(PANEL_W / 2, header_y, 4, icons.len()), None, "header is not an item");
    let first_y = layout.toolchest_y + PANEL_ROW_H + PANEL_ROW_H / 2;
    assert_eq!(hit_test_panel(PANEL_W / 2, first_y, 4, icons.len()), Some(PanelHit::Toolchest(0)));
    // Right of the panel is nothing.
    assert_eq!(hit_test_panel(PANEL_W, first_y, 4, icons.len()), None);
}
