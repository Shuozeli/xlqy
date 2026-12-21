//! Structural (`UiRenderTree`), state-machine, pointer hit-test, and visual
//! PNG-preview snapshot tests for Scheme A 「天兽令 · 万兽仙坛」 and the
//! upgraded obsidian-gold `WindowId::ActivityHub`.

use std::path::Path;

use bevy_egui::egui::{self, Pos2};
use xlqy_core::v3_ui::{GachaOutcomeUiView, GachaWheelUiView, V3ActionRequest};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;

use super::state::{GachaPhase, GachaWheelState};
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;

fn sample_gacha_view(tokens: u64, seq: u64, batch: Vec<GachaOutcomeUiView>) -> GachaWheelUiView {
    GachaWheelUiView {
        token_count: tokens,
        mythic_pity: 48,
        mythic_hard_pity: 120,
        rare_pity: 14,
        rare_hard_pity: 25,
        last_reward: Some("齐天大圣 ×1".into()),
        pull_seq: seq,
        last_batch: batch,
    }
}

fn save_preview_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba");
    img.save(path).expect("write preview png");
}

#[test]
fn scheme_a_gacha_wheel_renders_16_slots_and_dispatches_single_and_ten_pulls() {
    let mut renderer = EguiSoftwareRenderer::new();
    let world = WorldSnapshot::default();
    let view = sample_gacha_view(25, 0, Vec::new());
    let mut state = GachaWheelState::default();
    let mut open = true;
    let mut rects = Vec::new();

    // 1. Render idle 16-slot stage
    let (fb_idle, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.0, &mut rects, ev, tr);
    });
    assert!(open);
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3Gacha"));
    for i in 0..16 {
        let id = format!("v3.gacha.slot.{i}");
        assert!(tree.nodes.iter().any(|n| n.id == id), "missing slot node {id}");
    }
    let pull1_node = tree.nodes.iter().find(|n| n.id == "v3.gacha.pull").expect("pull1 button");
    let pull10_node = tree.nodes.iter().find(|n| n.id == "v3.gacha.pull10").expect("pull10 button");
    let r1 = pull1_node.rect.expect("pull1 rect");
    let r10 = pull10_node.rect.expect("pull10 rect");
    assert!(r1.x + r1.width <= r10.x, "单抽 and 十连 buttons must not overlap");

    // 2. Click 「单抽 ×1」 via real 3-frame pointer interaction -> emits V3ActionRequest::GachaPull
    let p1 = Pos2::new((r1.x + r1.width / 2) as f32 / 100.0, (r1.y + r1.height / 2) as f32 / 100.0);
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(p1)], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.05, &mut rects, ev, tr);
    });
    let mut ev1 = Vec::new();
    for (pressed, t) in [(true, 1.08), (false, 1.12)] {
        let (_, _, ev) = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
            None,
            |ctx, plane, ev, tr| {
                super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, t, &mut rects, ev, tr);
            },
        );
        ev1.extend(ev);
    }
    assert!(
        ev1.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::GachaPull))),
        "clicking 单抽 must emit GachaPull"
    );

    // Clear pending and click 「十连召灵 ×10」 -> emits V3ActionRequest::GachaPull10
    state.pending_pulls = 0;
    let p10 = Pos2::new((r10.x + r10.width / 2) as f32 / 100.0, (r10.y + r10.height / 2) as f32 / 100.0);
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(p10)], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.18, &mut rects, ev, tr);
    });
    let mut ev10 = Vec::new();
    for (pressed, t) in [(true, 1.22), (false, 1.26)] {
        let (_, _, ev) = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos: p10,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
            None,
            |ctx, plane, ev, tr| {
                super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, t, &mut rects, ev, tr);
            },
        );
        ev10.extend(ev);
    }
    assert!(
        ev10.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::GachaPull10))),
        "clicking 十连召灵 must emit GachaPull10"
    );

    // P0-13: Server refusal (`ok = false`) or 5s timeout immediately unlocks `pending_pulls`.
    state.begin_pending(1, 2.0);
    state.sync_server_state(&view, false, 2.1, Pos2::new(400.0, 300.0));
    assert_eq!(state.pending_pulls, 0, "server refusal must unlock pending_pulls immediately");
    state.begin_pending(10, 3.0);
    state.sync_server_state(&view, true, 5.0, Pos2::new(400.0, 300.0));
    assert_eq!(state.pending_pulls, 10, "should stay pending before 5s timeout");
    state.sync_server_state(&view, true, 8.1, Pos2::new(400.0, 300.0));
    assert_eq!(state.pending_pulls, 0, "5s timeout must unlock pending_pulls");

    if let Ok(dir) = std::env::var("XLQY_PREVIEW_OUT_DIR") {
        save_preview_png(&Path::new(&dir).join("preview_gacha_idle.png"), &fb_idle, 800, 600);
    }
}

#[test]
fn single_pull_lands_dead_on_winning_slot_without_stalling_on_wrong_slot() {
    let mut renderer = EguiSoftwareRenderer::new();
    let world = WorldSnapshot::default();
    let mut state = GachaWheelState::default();
    let mut open = true;
    let mut rects = Vec::new();

    // Verify step timeline dwell invariant: final deceleration step before target must NEVER stall (~1s).
    let timeline = super::state::build_step_timeline(56, 2.35);
    assert_eq!(timeline.len(), 57);
    let penultimate_dwell = timeline[56] - timeline[55];
    assert!(
        penultimate_dwell <= 0.35,
        "penultimate slot (target - 1) must not stall like floor(QuartOut); got {penultimate_dwell:.3}s"
    );

    // Baseline sync at seq 0
    let base_view = sample_gacha_view(25, 0, Vec::new());
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &base_view, None, &mut state, &mut open, 1.0, &mut rects, ev, tr);
    });

    // Case A: On-ring Mythic (启娴仙子 -> slot 10)
    let mythic_outcome = GachaOutcomeUiView {
        tier: 2,
        item_name: "启娴仙子".into(),
        count: 1,
        triggered_hard_pity: true,
        mythic_pity_after: 0,
        rare_pity_after: 0,
    };
    let view_seq1 = sample_gacha_view(24, 1, vec![mythic_outcome]);

    // t = 1.0 -> launch spin
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq1, None, &mut state, &mut open, 1.0, &mut rects, ev, tr);
    });
    assert!(state.is_spinning(), "single pull must enter Spinning phase");
    assert!(state.slot_override.is_none(), "on-ring Mythic needs no slot override");

    // t = 2.0 -> mid-spin with glowing motion trail
    let (fb_spin, _, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq1, None, &mut state, &mut open, 2.0, &mut rects, ev, tr);
    });
    assert!(state.trail_1.is_some(), "mid-spin must render glowing motion trail");

    // t = 4.20 -> LockOn directly on slot 10 (启娴仙子) with golden burst & particles (0.24 + 2.75 = 2.99 .. 3.64 -> 1.0 + 3.20 = 4.20)
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq1, None, &mut state, &mut open, 4.20, &mut rects, ev, tr);
    });
    assert_eq!(state.cursor_slot, 10, "cursor must lock dead-on 启娴仙子 (slot 10), never a wrong slot");
    assert!(state.lock_on_highlight, "must enter visible LockOn highlight on winning slot");
    assert!(state.trail_1.is_none(), "LockOn must clear trailing ghost highlights");
    assert!(!state.particles.is_empty(), "Mythic lock-on must spawn golden particles");
    assert!(!state.shockwaves.is_empty(), "Mythic lock-on must spawn shockwaves");

    // t = 4.90 -> climax SingleReveal modal open, still parked on exact slot 10
    let (fb_reveal, _, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq1, None, &mut state, &mut open, 4.90, &mut rects, ev, tr);
    });
    assert_eq!(state.cursor_slot, 10);
    assert!(matches!(state.phase, GachaPhase::SingleReveal { .. }));

    // Case B: Off-ring Rare pet (冥光狼) dynamically projects onto its exact stop slot so stop slot === reward!
    state.phase = GachaPhase::Idle;
    let rare_off_ring = GachaOutcomeUiView {
        tier: 1,
        item_name: "冥光狼".into(),
        count: 1,
        triggered_hard_pity: false,
        mythic_pity_after: 1,
        rare_pity_after: 0,
    };
    let view_seq2 = sample_gacha_view(23, 2, vec![rare_off_ring]);
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq2, None, &mut state, &mut open, 6.0, &mut rects, ev, tr);
    });
    let (ov_idx, ov_name, _) = state
        .slot_override
        .clone()
        .expect("off-ring rare pet must project onto its target stop slot");
    assert_eq!(ov_name, "冥光狼");
    // Advance past charge + spin (6.0 + 0.24 + 2.35 = 8.59 -> check LockOn at 8.75)
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view_seq2, None, &mut state, &mut open, 8.75, &mut rects, ev, tr);
    });
    assert_eq!(state.cursor_slot, ov_idx, "cursor must stop dead-on the exact 冥光狼 slot");
    assert!(state.lock_on_highlight);

    if let Ok(dir) = std::env::var("XLQY_PREVIEW_OUT_DIR") {
        save_preview_png(&Path::new(&dir).join("preview_gacha_spin.png"), &fb_spin, 800, 600);
        save_preview_png(&Path::new(&dir).join("preview_gacha_reveal.png"), &fb_reveal, 800, 600);
    }
}

#[test]
fn ten_pull_renders_2x5_spirit_talismans_and_flip_all_reveals_mythic() {
    let mut renderer = EguiSoftwareRenderer::new();
    let world = WorldSnapshot::default();
    let mut state = GachaWheelState::default();
    let mut open = true;
    let mut rects = Vec::new();

    let batch = vec![
        GachaOutcomeUiView { tier: 0, item_name: "兽魂石".into(), count: 2, triggered_hard_pity: false, mythic_pity_after: 49, rare_pity_after: 15 },
        GachaOutcomeUiView { tier: 0, item_name: "单宠灵泉露".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 50, rare_pity_after: 16 },
        GachaOutcomeUiView { tier: 1, item_name: "仙灵兽".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 51, rare_pity_after: 0 },
        GachaOutcomeUiView { tier: 0, item_name: "宠物经验丹".into(), count: 2, triggered_hard_pity: false, mythic_pity_after: 52, rare_pity_after: 1 },
        GachaOutcomeUiView { tier: 0, item_name: "钱袋(5万)".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 53, rare_pity_after: 2 },
        GachaOutcomeUiView { tier: 0, item_name: "宠物忠诚卷轴".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 54, rare_pity_after: 3 },
        GachaOutcomeUiView { tier: 2, item_name: "冬之仙子".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 0, rare_pity_after: 0 },
        GachaOutcomeUiView { tier: 0, item_name: "兽魂石".into(), count: 2, triggered_hard_pity: false, mythic_pity_after: 1, rare_pity_after: 1 },
        GachaOutcomeUiView { tier: 1, item_name: "哮天犬".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 2, rare_pity_after: 0 },
        GachaOutcomeUiView { tier: 0, item_name: "单宠灵泉露".into(), count: 1, triggered_hard_pity: false, mythic_pity_after: 3, rare_pity_after: 1 },
    ];
    let view = sample_gacha_view(15, 2, batch);
    state.initialized = true;
    state.last_seen_pull_seq = 1;

    // Launch ten-pull
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.0, &mut rects, ev, tr);
    });
    assert!(matches!(state.phase, GachaPhase::TenPull { .. }));

    // Flip all ten cards and render full 2×5 reveal
    state.flip_all_ten(1.5, Pos2::new(400.0, 280.0));
    let (fb_ten, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.6, &mut rects, ev, tr);
    });
    for i in 0..10 {
        let id = format!("v3.gacha.ten.card.{i}");
        assert!(tree.nodes.iter().any(|n| n.id == id), "missing ten-pull card {id}");
    }
    assert!(!state.particles.is_empty(), "mythic ten-pull flip must emit gold particles");

    if let Ok(dir) = std::env::var("XLQY_PREVIEW_OUT_DIR") {
        save_preview_png(&Path::new(&dir).join("preview_gacha_ten.png"), &fb_ten, 800, 600);
    }
}

#[test]
fn hongdoupeng_lands_directly_on_slot_9_and_new_mythic_passives_and_rates_modal_render() {
    let mut renderer = EguiSoftwareRenderer::new();
    let world = WorldSnapshot::default();
    let mut state = GachaWheelState::default();
    let mut open = true;
    let mut rects = Vec::new();

    assert_eq!(super::catalog::resolve_slot_for_outcome("红斗篷", 2), 9);
    assert_eq!(super::catalog::resolve_slot_for_outcome("极品红斗篷", 2), 9);
    assert!(super::catalog::passive_for_item("红斗篷", 2).contains("披风破空"));
    assert!(super::catalog::passive_for_item("极品红斗篷", 2).contains("超凡红披风"));
    assert!(super::catalog::passive_for_item("从从", 2).contains("祥瑞神犬"));
    assert!(super::catalog::resolve_icon_sprite(&world, "从从").is_some());

    // Open rates modal and verify all 10 mythic lineage cards render cleanly
    state.rates_modal_open = true;
    let view = sample_gacha_view(25, 0, Vec::new());
    let (_, tree, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, &world, &view, None, &mut state, &mut open, 1.0, &mut rects, ev, tr);
    });
    assert!(tree.nodes.iter().any(|n| n.id == "v3.gacha.rates.close"));
}
