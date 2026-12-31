//! Headless software-renderer snapshot + action dispatch test for `window.V3MapGuide`.

use super::*;
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use xlqy_core::v3_ui::{CombatPowerUiView, MapRecUiView, V3ActionRequest, V3LiveState};
use xlqy_core::UiEvent;

fn sample_state() -> V3LiveState {
    V3LiveState {
        ok: true,
        combat_power: Some(CombatPowerUiView {
            total_cp: 31_800,
            offense_score: 23_974,
            survival_score: 19_008,
            gear_score: 7_600,
            pet_score: 4_500,
            mount_title_score: 3_600,
            realm_label: "元婴出窍".into(),
            advice: "各项战力均衡扎实，可按推荐前往中2·华中中阶！".into(),
        }),
        map_recommendations: vec![
            MapRecUiView {
                map_name: "桐柏山".into(),
                track_code: 2,
                difficulty_tier: 3,
                tier_label: "中1·华中初阶".into(),
                recommended_cp_min: 10_000,
                recommended_cp_optimal: 22_000,
                status_code: 0,
                equip_drop_mult_x100: 100,
                gold_affix_mult_x100: 100,
                rare_drop_mult_x100: 100,
                material_tier_label: "T4 仙材(初)".into(),
                land_scroll_selectable: true,
                entrance_x: 935,
                entrance_y: 651,
            },
            MapRecUiView {
                map_name: "巫山".into(),
                track_code: 2,
                difficulty_tier: 4,
                tier_label: "中2·华中中阶".into(),
                recommended_cp_min: 24_000,
                recommended_cp_optimal: 48_000,
                status_code: 1,
                equip_drop_mult_x100: 118,
                gold_affix_mult_x100: 122,
                rare_drop_mult_x100: 125,
                material_tier_label: "T4 仙材(高)".into(),
                land_scroll_selectable: true,
                entrance_x: 499,
                entrance_y: 4738,
            },
            MapRecUiView {
                map_name: "衡山山洞".into(),
                track_code: 2,
                difficulty_tier: 6,
                tier_label: "中4·华中险境".into(),
                recommended_cp_min: 118_000,
                recommended_cp_optimal: 195_000,
                status_code: 3,
                equip_drop_mult_x100: 172,
                gold_affix_mult_x100: 188,
                rare_drop_mult_x100: 210,
                material_tier_label: "T5 神材".into(),
                land_scroll_selectable: true,
                entrance_x: 12128,
                entrance_y: 9872,
            },
        ],
        ..Default::default()
    }
}

#[test]
fn map_guide_renders_combat_power_ladder_and_dispatches_land_scroll_travel() {
    let mut renderer = EguiSoftwareRenderer::new();
    let live = sample_state();
    let mut state = V3HudState {
        map_guide_open: true,
        ..V3HudState::default()
    };

    let mut rects = Vec::new();
    let (rgba, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw(ctx, plane, Some(&live), None, &mut state, &mut rects, ev, trace);
    });
    let lit = rgba.chunks_exact(4).filter(|px| px[0] > 20 || px[1] > 20 || px[2] > 20).count();
    assert!(lit as f64 / (rgba.len() / 4) as f64 > 0.25);
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3MapGuide"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.map_guide.go_best"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.map_guide.go.巫山"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.map_guide.go.衡山山洞"));

    // Click best recommended map CTA ("v3.map_guide.go_best") -> emits LandScrollTravel("巫山")!
    let btn = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.map_guide.go_best")
        .and_then(|n| n.rect)
        .expect("go_best button rect");
    let cx = (btn.x + btn.width / 2) as f32 / 100.0;
    let cy = (btn.y + btn.height / 2) as f32 / 100.0;
    let pos = egui::pos2(cx, cy);
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(pos)], None, |ctx, plane, ev, trace| {
        draw(ctx, plane, Some(&live), None, &mut state, &mut rects, ev, trace);
    });
    let mut dispatched = Vec::new();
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
                draw(ctx, plane, Some(&live), None, &mut state, &mut rects, ev, trace);
            },
        );
        dispatched.extend(ev);
    }
    assert!(
        dispatched
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::LandScrollTravel(m)) if m == "巫山")),
        "expected LandScrollTravel(\"巫山\") in {} events",
        dispatched.len()
    );
}
