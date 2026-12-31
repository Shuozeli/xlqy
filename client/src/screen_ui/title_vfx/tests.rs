//! Unit & EguiSoftwareRenderer visual verification tests for the 60fps Xianxia
//! Title VFX engine (all 8 motifs, 5 tiers, world overhead anchors, ground
//! spirit formations, and equip fanfare bursts).

use bevy_egui::egui::{self, Pos2};

use crate::overhead_titles::OverheadTitleAnchor;
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;

use super::{
    classify_motif, draw_world_titles, motif::TitleMotif, paint_burst, paint_showcase_backdrop,
    paint_title_crest, TitleBurst, TitleVfxRuntime,
};

fn non_blank_pixel_ratio(rgba: &[u8]) -> f32 {
    let total = rgba.len() / 4;
    let lit = rgba.chunks_exact(4).filter(|p| p[0] > 18 || p[1] > 18 || p[2] > 24).count();
    lit as f32 / total.max(1) as f32
}

#[test]
fn motif_classifier_maps_canonical_v3_titles_to_distinct_schools() {
    assert_eq!(classify_motif("tower_weekly_rank1", 4), TitleMotif::SwordSovereign);
    assert_eq!(classify_motif("通天剑圣", 4), TitleMotif::SwordSovereign);
    assert_eq!(classify_motif("boss_slayer_rare", 4), TitleMotif::DragonFlame);
    assert_eq!(classify_motif("五神镇压者", 4), TitleMotif::DragonFlame);
    assert_eq!(classify_motif("all_six_mythic_pets", 4), TitleMotif::CelestialBeast);
    assert_eq!(classify_motif("万兽至尊", 4), TitleMotif::CelestialBeast);
    assert_eq!(classify_motif("ascension_4", 3), TitleMotif::ImmortalCloud);
    assert_eq!(classify_motif("eternal_bond", 3), TitleMotif::JadeLotus);
    assert_eq!(classify_motif("金身护体", 2), TitleMotif::JadeLotus);
    assert_eq!(classify_motif("wealth_1b", 3), TitleMotif::ImperialWealth);
    assert_eq!(classify_motif("ascension_3", 2), TitleMotif::AzureCrystal);
    assert_eq!(classify_motif("starter_welcome", 0), TitleMotif::CloudJade);
}

#[test]
fn equip_change_triggers_world_and_stage_fanfare_bursts_without_login_false_positive() {
    let mut rt = TitleVfxRuntime::default();
    // Initial login observation must stay quiet (no burst on first snapshot).
    rt.observe_local_title("通天剑圣", 4, 1.0);
    assert!(rt.world_burst.is_none());
    assert!(!rt.has_active_burst(1.0));

    // Switching to another title fires both world and stage bursts.
    rt.observe_local_title("五神镇压者", 4, 2.5);
    assert!(rt.world_burst.is_some());
    assert!(rt.stage_burst.is_some());
    assert!(rt.has_active_burst(2.8));
    assert_eq!(rt.world_burst.as_ref().unwrap().motif, TitleMotif::DragonFlame);

    // Unequipping clears overhead without triggering a burst.
    rt.world_burst = None;
    rt.stage_burst = None;
    rt.observe_local_title("", 0, 5.0);
    assert!(rt.world_burst.is_none());
}

#[test]
fn all_eight_title_vfx_motifs_and_world_overhead_render_richly_in_software_renderer() {
    let mut renderer = EguiSoftwareRenderer::new();
    let samples: [(&str, u8, TitleMotif); 8] = [
        ("通天剑圣", 4, TitleMotif::SwordSovereign),
        ("五神镇压者", 4, TitleMotif::DragonFlame),
        ("万兽至尊", 4, TitleMotif::CelestialBeast),
        ("四飞登仙", 3, TitleMotif::ImmortalCloud),
        ("神仙眷侣", 3, TitleMotif::JadeLotus),
        ("富甲九州", 3, TitleMotif::ImperialWealth),
        ("三飞问道", 2, TitleMotif::AzureCrystal),
        ("初入仙途", 0, TitleMotif::CloudJade),
    ];

    // Render an 8-card VFX gallery sheet + live burst so we can assert non-blank pixels
    // and optionally dump a high-craft inspection PNG (`XLQY_DUMP_TITLE_VFX_PNG`).
    let mut render_once = |now: f64| {
        renderer.render_frame(vec![], None, |ctx, plane, _ev, _trace| {
            let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new("test.title_vfx"));
            let painter = ctx.layer_painter(layer).with_clip_rect(plane.rect);
            painter.rect_filled(plane.rect, 0.0, egui::Color32::from_rgb(10, 14, 20));
            for (i, (name, tier, motif)) in samples.iter().enumerate() {
                let col = i % 2;
                let row = i / 2;
                let rx = 24.0 + col as f32 * 384.0;
                let ry = 20.0 + row as f32 * 142.0;
                let rect = plane.rect(rx, ry, 368.0, 128.0);
                paint_showcase_backdrop(&painter, rect, plane.scale, *tier, *motif, now);
                let c = Pos2::new(rect.center().x, rect.center().y + 4.0 * plane.scale);
                let plaque = paint_title_crest(&painter, c, plane.scale * 1.45, name, *tier, Some(*motif), now, i as u32 + 1);
                assert!(plaque.width() > 60.0 && plaque.height() > 16.0);
                if i == 0 {
                    let burst = TitleBurst { started_at: 0.0, tier: 4, motif: *motif };
                    paint_burst(&painter, c, plane.scale * 1.1, &burst, 0.32);
                }
            }
        })
    };
    let _ = render_once(0.4);
    let (rgba, _tree, _ev) = render_once(1.25);
    assert!(non_blank_pixel_ratio(&rgba) > 0.25, "title VFX showcase rendered too sparse");
    if let Ok(path) = std::env::var("XLQY_DUMP_TITLE_VFX_PNG") {
        let img = image::RgbaImage::from_raw(800, 600, rgba).expect("800x600 rgba");
        img.save(&path).expect("save title vfx sheet");
    }

    // Verify world-space click-through overhead anchor painting + trace recording.
    let anchors = vec![
        OverheadTitleAnchor {
            actor_id: "player.local".into(),
            title: "通天剑圣".into(),
            tier: 4,
            head_logical: [400.0, 220.0],
            foot_logical: [400.0, 310.0],
            is_local: true,
            on_sale: false,
        },
        OverheadTitleAnchor {
            actor_id: "remote.42".into(),
            title: "五神镇压者".into(),
            tier: 4,
            head_logical: [540.0, 260.0],
            foot_logical: [540.0, 350.0],
            is_local: false,
            on_sale: false,
        },
    ];
    let mut vfx_rt = TitleVfxRuntime::default();
    vfx_rt.observe_local_title("初入仙途", 0, 0.5);
    vfx_rt.observe_local_title("通天剑圣", 4, 1.0);
    let (world_rgba, trace, _ev) = renderer.render_frame(vec![], None, |ctx, plane, _ev, trace| {
        draw_world_titles(ctx, plane, &anchors, &mut vfx_rt, 1.28, trace);
    });
    assert!(non_blank_pixel_ratio(&world_rgba) > 0.03);
    assert!(trace.nodes.iter().any(|n| n.id == "actor.player.local.title_vfx"));
    assert!(trace.nodes.iter().any(|n| n.id == "actor.remote.42.title_vfx"));
}
