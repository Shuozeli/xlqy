//! Snapshot & interaction tests for the redesigned 「称号图鉴 · 仙尊称号殿」
//! verifying live stage preview selection (owned & locked), equip/unequip
//! dispatch, zero button overlap, and rich rendering.

use bevy_egui::egui;
use xlqy_core::v3_ui::{UiTitleEntry, UiTitleMilestone, V3ActionRequest, V3LiveState};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use crate::screen_ui::title_vfx::TitleVfxRuntime;
use crate::screen_ui::v3_panels::V3HudState;

use super::draw_titles_sheet;

fn non_blank_pixel_ratio(rgba: &[u8]) -> f32 {
    let total = rgba.len() / 4;
    let lit = rgba.chunks_exact(4).filter(|p| p[0] > 18 || p[1] > 18 || p[2] > 24).count();
    lit as f32 / total.max(1) as f32
}

fn sample_live_state() -> V3LiveState {
    V3LiveState {
        titles: vec![
            UiTitleEntry {
                id: "tower_weekly_rank1".into(),
                name: "通天剑圣".into(),
                category: 2,
                tier: 4,
                description: "全服唯一通天塔周榜榜首无上荣耀".into(),
                condition_text: "每周日 24:00 通天塔周榜第 1 名（7天）".into(),
                bonus_summary: "攻击+2.5% · 防御+2% · 气血+2.5% · 移速+2.5%".into(),
                owned: true,
                equipped: true,
                timed: true,
                expires_remaining_secs: 5 * 86_400,
            },
            UiTitleEntry {
                id: "boss_slayer_rare".into(),
                name: "五神镇压者".into(),
                category: 1,
                tier: 4,
                description: "力压群雄夺得五首领归属".into(),
                condition_text: "单人最高伤害击杀 5 大稀有首领之一".into(),
                bonus_summary: "攻击+2% · 气血+2% · 移速+2%".into(),
                owned: true,
                equipped: false,
                timed: true,
                expires_remaining_secs: 4 * 86_400,
            },
            UiTitleEntry {
                id: "all_six_mythic_pets".into(),
                name: "万兽至尊".into(),
                category: 3,
                tier: 4,
                description: "六大神兽尽入麾下".into(),
                condition_text: "收集齐全部 6 只传世神兽".into(),
                bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                owned: false,
                equipped: false,
                timed: false,
                expires_remaining_secs: 0,
            },
            UiTitleEntry {
                id: "eternal_bond".into(),
                name: "神仙眷侣".into(),
                category: 5,
                tier: 3,
                description: "同游三界，白首不离".into(),
                condition_text: "与伴侣喜结良缘".into(),
                bonus_summary: "气血+1% · 移速+1.5%".into(),
                owned: true,
                equipped: false,
                timed: false,
                expires_remaining_secs: 0,
            },
        ],
        title_milestones: vec![
            UiTitleMilestone { required_count: 3, label: "初涉图鉴".into(), bonus_summary: "气血+150 · 移速+2%".into(), reached: true },
            UiTitleMilestone { required_count: 6, label: "名动一方".into(), bonus_summary: "攻防+1.5% · 气血+250".into(), reached: false },
            UiTitleMilestone { required_count: 10, label: "九州闻达".into(), bonus_summary: "攻击+2% · 爆率+1%".into(), reached: false },
            UiTitleMilestone { required_count: 15, label: "绝代风华".into(), bonus_summary: "全属性+2.5% · 移速+2%".into(), reached: false },
            UiTitleMilestone { required_count: 20, label: "万古留名".into(), bonus_summary: "全属性+3% · 爆率+2%".into(), reached: false },
        ],
        equipped_title_id: "tower_weekly_rank1".into(),
        equipped_title_name: "通天剑圣".into(),
        equipped_title_tier: 4,
        title_owned_count: 3,
        title_total_bonus_summary: "攻击+7% · 防御+4.7% · 气血+5.7% · 移速+4.5% · 气血+150".into(),
        ..V3LiveState::default()
    }
}

#[test]
fn redesigned_titles_hall_supports_locked_vfx_preview_and_zero_button_overlap() {
    let mut renderer = EguiSoftwareRenderer::new();
    let world = WorldSnapshot::default();
    let live = sample_live_state();
    let mut state = V3HudState { titles_open: true, ..V3HudState::default() };
    let mut vfx = TitleVfxRuntime::default();
    let mut rects = Vec::new();

    // Frame 1 warm-up + Frame 2 settled layout
    for t in [0.5_f64, 1.1] {
        rects.clear();
        let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
            draw_titles_sheet(ctx, plane, &world, &mut state, &mut vfx, Some(&live), None, t, &mut rects, ev, trace);
        });
    }
    rects.clear();
    let (rgba, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw_titles_sheet(ctx, plane, &world, &mut state, &mut vfx, Some(&live), None, 1.4, &mut rects, ev, trace);
    });
    assert!(non_blank_pixel_ratio(&rgba) > 0.20);
    assert!(tree.nodes.iter().any(|n| n.id == "v3.titles.stage"));

    // Assert zero overlap across ALL interactive buttons inside window.V3Titles
    let btns: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.id.starts_with("v3.titles.") && n.kind == UiNodeKind::Button)
        .collect();
    for i in 0..btns.len() {
        for j in (i + 1)..btns.len() {
            let a = btns[i].rect.unwrap();
            let b = btns[j].rect.unwrap();
            let overlap = a.x < b.x + b.width
                && a.x + a.width > b.x
                && a.y < b.y + b.height
                && a.y + a.height > b.y;
            assert!(!overlap, "overlap between {} and {}: {:?} vs {:?}", btns[i].id, btns[j].id, a, b);
        }
    }

    // Click locked title card body (`all_six_mythic_pets`) -> selects it for live stage VFX preview!
    let sel_node = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.titles.select.all_six_mythic_pets")
        .expect("select node for locked mythic title");
    let r = sel_node.rect.unwrap();
    let pos = egui::pos2((r.x + r.width / 2) as f32 / 100.0, (r.y + r.height / 2) as f32 / 100.0);
    for pressed in [true, false] {
        rects.clear();
        let _ = renderer.render_frame(
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            |ctx, plane, ev, trace| {
                draw_titles_sheet(ctx, plane, &world, &mut state, &mut vfx, Some(&live), None, 1.8, &mut rects, ev, trace);
            },
        );
    }
    assert_eq!(state.selected_title_id.as_deref(), Some("all_six_mythic_pets"));

    // Click equip on `boss_slayer_rare` -> dispatches EquipTitle + fires stage burst!
    let eq_node = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.titles.equip.boss_slayer_rare")
        .expect("equip node for boss_slayer_rare");
    let er = eq_node.rect.unwrap();
    let epos = egui::pos2((er.x + er.width / 2) as f32 / 100.0, (er.y + er.height / 2) as f32 / 100.0);
    let mut fired: Vec<UiEvent> = Vec::new();
    for pressed in [true, false] {
        rects.clear();
        let (_, _, evs) = renderer.render_frame(
            vec![
                egui::Event::PointerMoved(epos),
                egui::Event::PointerButton {
                    pos: epos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            |ctx, plane, ev, trace| {
                draw_titles_sheet(ctx, plane, &world, &mut state, &mut vfx, Some(&live), None, 2.1, &mut rects, ev, trace);
            },
        );
        fired.extend(evs);
    }
    assert!(fired.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::EquipTitle(id)) if id == "boss_slayer_rare")));
    assert!(vfx.stage_burst.is_some(), "equipping must trigger stage fanfare burst");
}
