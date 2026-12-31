//! EguiSoftwareRenderer snapshot & state-machine tests for the 《魔域》-style
//! Top-Left Combat Power Emblem and 4-Stage Equip Surge Celebration Banner.

use bevy_egui::egui::{self, Pos2};
use xlqy_core::v3_ui::{CombatPowerUiView, MapRecUiView, V3LiveState};

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use crate::screen_ui::v3_panels::V3HudState;

use super::{draw_emblem, draw_surge_banner, CpSurgeRuntime};

fn sample_cp(total: u64, realm: &str) -> CombatPowerUiView {
    CombatPowerUiView {
        total_cp: total,
        offense_score: total / 3,
        survival_score: total / 3,
        gear_score: total / 6,
        pet_score: total / 12,
        mount_title_score: total / 12,
        realm_label: realm.into(),
        advice: "强化主武器".into(),
    }
}

fn sample_recs() -> Vec<MapRecUiView> {
    vec![MapRecUiView {
        map_name: "武当山".into(),
        track_code: 2,
        difficulty_tier: 5,
        tier_label: "中3·华中高阶".into(),
        recommended_cp_min: 52_000,
        recommended_cp_optimal: 96_000,
        status_code: 1,
        equip_drop_mult_x100: 138,
        gold_affix_mult_x100: 148,
        rare_drop_mult_x100: 155,
        material_tier_label: "T4~T5".into(),
        land_scroll_selectable: true,
        entrance_x: 100,
        entrance_y: 100,
    }]
}

#[test]
fn cp_surge_sets_silent_baseline_coalesces_gains_and_detects_realm_breakthrough() {
    let mut rt = CpSurgeRuntime::default();
    let recs = sample_recs();

    // First login snapshot is a silent baseline (zero popup).
    rt.observe(&sample_cp(31_741, "元婴出窍"), &recs, 1.0);
    assert!(rt.active.is_none());
    assert_eq!(rt.displayed_cp(31_741, 1.0), 31_741);

    // Equipping weapon (+3,850) fires surge banner immediately!
    rt.observe(&sample_cp(35_591, "元婴出窍"), &recs, 2.0);
    assert!(rt.is_active(2.2));
    assert_eq!(rt.active.as_ref().unwrap().delta, 3_850);
    assert!(rt.active.as_ref().unwrap().milestone_text.is_none());

    // Equipping mythic pet 0.25s later coalesces into the same roll & fires realm milestone!
    rt.observe(&sample_cp(57_091, "化神圆满"), &recs, 2.25);
    let act = rt.active.as_ref().unwrap();
    assert_eq!(act.from_cp, 31_741);
    assert_eq!(act.to_cp, 57_091);
    assert_eq!(act.delta, 25_350);
    assert!(
        act.milestone_text
            .as_deref()
            .is_some_and(|m| m.contains("化神圆满") && m.contains("武当山")),
        "milestone={:?}",
        act.milestone_text
    );
    // Mid-roll number advances smoothly between from_cp and to_cp
    let mid = rt.displayed_cp(57_091, 2.55);
    assert!(mid > 31_741 && mid < 57_091, "mid={mid}");
}

#[test]
fn cp_emblem_and_surge_render_sculpted_art_text_and_emblem_click_opens_map_guide() {
    let mut renderer = EguiSoftwareRenderer::new();
    let mut state = V3HudState::default();
    let recs = sample_recs();
    state.cp_surge.observe(&sample_cp(31_741, "元婴出窍"), &recs, 1.0);
    state.cp_surge.observe(&sample_cp(57_091, "化神圆满"), &recs, 2.0);

    let live = V3LiveState {
        ok: true,
        combat_power: Some(sample_cp(57_091, "化神圆满")),
        map_recommendations: recs,
        ..Default::default()
    };

    let mut rects = Vec::new();
    // Frame 1 warm-up + Frame 2 settled render
    let _ = renderer.render_frame(vec![], None, |ctx, plane, _ev, trace| {
        draw_emblem(ctx, plane, Some(&live), &mut state, 2.40, &mut rects, trace);
        draw_surge_banner(ctx, plane, &mut state.cp_surge, 2.40, trace);
    });
    rects.clear();
    let (rgba, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, _ev, trace| {
        draw_emblem(ctx, plane, Some(&live), &mut state, 2.45, &mut rects, trace);
        draw_surge_banner(ctx, plane, &mut state.cp_surge, 2.45, trace);
    });
    // Explicitly assert BOTH top-left emblem region (x=8..182, y=22..60) AND surge banner have lit pixels!
    let mut emblem_lit = 0usize;
    for y in 22..60usize {
        for x in 8..182usize {
            let i = (y * 800 + x) * 4;
            if rgba[i] > 45 || rgba[i + 1] > 45 || rgba[i + 2] > 45 {
                emblem_lit += 1;
            }
        }
    }
    assert!(emblem_lit > 1_200, "top-left gilded CP emblem must visibly render, got {emblem_lit} lit px");
    let lit = rgba.chunks_exact(4).filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30).count();
    assert!(lit > 4_000, "expected rich gilded emblem + surge banner pixels, got {lit}");
    if let Ok(path) = std::env::var("XLQY_DUMP_CP_HUD_PNG") {
        let img = image::RgbaImage::from_raw(800, 600, rgba.clone()).expect("800x600 rgba");
        img.save(&path).expect("save cp_hud preview png");
    }
    assert!(tree.nodes.iter().any(|n| n.id == "v3.hud.cp_emblem"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.hud.cp_surge"));

    // Clicking the permanent top-left CP emblem opens V3MapGuide!
    let btn = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.hud.cp_emblem")
        .and_then(|n| n.rect)
        .expect("cp_emblem rect");
    let pos = Pos2::new((btn.x + btn.width / 2) as f32 / 100.0, (btn.y + btn.height / 2) as f32 / 100.0);
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(pos)], None, |ctx, plane, _ev, trace| {
        draw_emblem(ctx, plane, Some(&live), &mut state, 2.50, &mut rects, trace);
    });
    for pressed in [true, false] {
        let _ = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
            None,
            |ctx, plane, _ev, trace| {
                draw_emblem(ctx, plane, Some(&live), &mut state, 2.52, &mut rects, trace);
            },
        );
    }
    assert!(state.map_guide_open, "clicking top-left CP emblem should toggle V3MapGuide");
}

#[test]
fn cp_emblem_and_hud_status_buff_strip_have_zero_overlap() {
    use crate::screen_ui::cp_hud::emblem::EMBLEM_SRC;
    use crate::screen_ui::hud::status;

    let emblem_right = EMBLEM_SRC.0 + EMBLEM_SRC.2;
    assert!(
        status::LEFT >= emblem_right + 4.0,
        "buff strip left ({}) must stay clear of top-left CP emblem right ({emblem_right})",
        status::LEFT
    );
    // Verify up to 16 active buffs (wrapping cleanly after 11) never overlap CP emblem OR right activity bar (x=570)!
    for idx in 0..16usize {
        let (bx, by) = status::cell_origin(idx);
        let overlap_emblem = bx < EMBLEM_SRC.0 + EMBLEM_SRC.2
            && bx + status::ICON > EMBLEM_SRC.0
            && by < EMBLEM_SRC.1 + EMBLEM_SRC.3
            && by + status::ICON > EMBLEM_SRC.1;
        assert!(!overlap_emblem, "buff cell {idx} at ({bx}, {by}) overlaps CP emblem {EMBLEM_SRC:?}");
        assert!(
            bx + status::ICON <= 568.0,
            "buff cell {idx} right ({}) must stay clear of right activity shortcuts (x=570)",
            bx + status::ICON
        );
    }
}

#[test]
fn revert_body_button_is_clear_of_emblem_and_buffs_and_emits_action_on_click() {
    use crate::screen_ui::cp_hud::emblem::{draw_revert_body_button, EMBLEM_SRC, REVERT_BODY_SRC};
    use crate::screen_ui::hud::status;
    use xlqy_core::v3_ui::V3ActionRequest;

    assert!(REVERT_BODY_SRC.1 >= EMBLEM_SRC.1 + EMBLEM_SRC.3 + 2.0);
    assert!(REVERT_BODY_SRC.0 + REVERT_BODY_SRC.2 <= status::LEFT - 4.0);

    let mut renderer = EguiSoftwareRenderer::new();
    let mut rects = Vec::new();
    let (_, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw_revert_body_button(ctx, plane, &mut rects, ev, trace);
    });
    let btn = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.hud.revert_body")
        .and_then(|n| n.rect)
        .expect("revert_body rect");
    let pos = Pos2::new(
        (btn.x + btn.width / 2) as f32 / 100.0,
        (btn.y + btn.height / 2) as f32 / 100.0,
    );
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(pos)], None, |ctx, plane, ev, trace| {
        draw_revert_body_button(ctx, plane, &mut rects, ev, trace);
    });
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        let (_, _, ev) = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
            None,
            |ctx, plane, ev, trace| {
                draw_revert_body_button(ctx, plane, &mut rects, ev, trace);
            },
        );
        emitted.extend(ev);
    }
    assert!(emitted.iter().any(|e| matches!(
        e,
        crate::ui::UiEvent::V3Action(V3ActionRequest::RevertBody)
    )));
}
