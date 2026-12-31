//! Unit & EguiSoftwareRenderer visual verification tests for 60fps chasing-border
//! slot glows across 神器, 传世神兽, 仙器, 宝器, and 凡器.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::{UiAffixLine, UiEquipEntry, UiStackEntry, V3ItemCategory};
use xlqy_core::ItemView;

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;

use super::geometry::perimeter_point;
use super::{
    classify_item_view, classify_v3_equip, classify_v3_stack, paint_slot_aura_back,
    paint_slot_aura_front, SlotAuraFlags, SlotAuraTier,
};

#[test]
fn classifier_distinguishes_mythic_pets_divine_gear_immortal_and_common_items() {
    let divine_eq = UiEquipEntry {
        item_uid: 1,
        name: "青锋剑".into(),
        slot_kind: 1,
        tier: 4,
        level: 80,
        enhance_stars: 0,
        affixes: vec![
            UiAffixLine { id: "atk_pct".into(), label: "攻击百分比".into(), value: 12, unit: "%".into(), is_gold: true },
            UiAffixLine { id: "lifesteal".into(), label: "攻击吸血".into(), value: 6, unit: "%".into(), is_gold: true },
            UiAffixLine { id: "crit_dmg".into(), label: "暴击伤害".into(), value: 22, unit: "%".into(), is_gold: true },
        ],
        enchant_label: Some("破军".into()),
        enchant_remaining_secs: 86_000,
    };
    let (tier, flags) = classify_v3_equip(&divine_eq);
    assert_eq!(tier, SlotAuraTier::Divine);
    assert!(flags.enchanted && flags.god_roll);

    let mythic_pet = UiStackEntry {
        item_uid: 2,
        name: "齐天大圣".into(),
        category: V3ItemCategory::PetsMounts,
        quantity: 1,
        mount_affixes: vec![],
    };
    let (ptier, _) = classify_v3_stack(&mythic_pet);
    assert_eq!(ptier, SlotAuraTier::MythicPet);

    for name in ["红斗篷", "极品红斗篷", "从从", "冬之幻灵", "启娴幻灵", "噬炎鸟", "冥光狼"] {
        let entry = UiStackEntry {
            item_uid: 20,
            name: name.into(),
            category: V3ItemCategory::PetsMounts,
            quantity: 1,
            mount_affixes: vec![],
        };
        assert_eq!(
            classify_v3_stack(&entry).0,
            SlotAuraTier::MythicPet,
            "{name} must get MythicPet prismatic glow"
        );
    }
    for name in ["扣扣", "人参果", "小飞鱼", "盘丝仙子", "团团", "圆圆", "腐骨恶灵", "双尾浣熊"] {
        let entry = UiStackEntry {
            item_uid: 21,
            name: name.into(),
            category: V3ItemCategory::PetsMounts,
            quantity: 1,
            mount_affixes: vec![],
        };
        assert_eq!(
            classify_v3_stack(&entry).0,
            SlotAuraTier::Immortal,
            "{name} must get Immortal violet glow"
        );
    }

    let rare_mount = UiStackEntry {
        item_uid: 3,
        name: "天灵焰".into(),
        category: V3ItemCategory::PetsMounts,
        quantity: 1,
        mount_affixes: vec![UiAffixLine {
            id: "move_speed_pct".into(),
            label: "移速加成".into(),
            value: 15,
            unit: "%".into(),
            is_gold: true,
        }],
    };
    assert_eq!(classify_v3_stack(&rare_mount).0, SlotAuraTier::Immortal);

    let mortal = ItemView {
        name: "红药".into(),
        icon: String::new(),
        qty: 10,
        enchant: 0,
        item_class: 0,
        has_v3_enchant: false,
        equip_kind: None,
        equippable: false,
        usable: true,
    };
    assert_eq!(classify_item_view(&mortal).0, SlotAuraTier::None);
    assert!(!SlotAuraTier::Treasure.is_animated());
    assert!(SlotAuraTier::Divine.is_animated());
    assert!(SlotAuraTier::MythicPet.is_animated());
}

#[test]
fn perimeter_sampler_stays_strictly_on_rounded_rect_boundary_without_jumps() {
    let rect = Rect::from_min_size(Pos2::new(100.0, 100.0), egui::vec2(48.0, 48.0));
    let r = 6.0;
    let mut prev = perimeter_point(rect, r, 0.0);
    for i in 1..=100 {
        let u = i as f32 / 100.0;
        let cur = perimeter_point(rect, r, u);
        assert!(cur.x >= rect.left() - 0.5 && cur.x <= rect.right() + 0.5);
        assert!(cur.y >= rect.top() - 0.5 && cur.y <= rect.bottom() + 0.5);
        let step_dist = (cur - prev).length();
        assert!(step_dist < 4.0, "perimeter jump at u={u}: dist={step_dist}");
        prev = cur;
    }
}

#[test]
fn slot_aura_showcase_renders_vivid_chasing_borders_for_all_tiers() {
    let mut renderer = EguiSoftwareRenderer::new();
    let cases: [(&str, &str, SlotAuraTier, SlotAuraFlags); 6] = [
        ("神器·青锋剑", "神·附魔", SlotAuraTier::Divine, SlotAuraFlags { enchanted: true, god_roll: true }),
        ("神器·太古刃", "神·双轨金", SlotAuraTier::Divine, SlotAuraFlags::default()),
        ("传世神兽·齐天大圣", "幻彩旋光", SlotAuraTier::MythicPet, SlotAuraFlags::default()),
        ("传世神兽·冬之仙子", "幻彩星辉", SlotAuraTier::MythicPet, SlotAuraFlags::default()),
        ("仙器·霜冥刃", "紫霄单轨", SlotAuraTier::Immortal, SlotAuraFlags::default()),
        ("宝器·玄铁剑", "沧澜静光", SlotAuraTier::Treasure, SlotAuraFlags::default()),
    ];

    let mut run_frame = |time: f64| {
        renderer.render_frame(vec![], None, |ctx, plane, _ev, _trace| {
            ctx.input_mut(|i| i.time = time);
            egui::Area::new(egui::Id::new("slot_aura_showcase"))
                .fixed_pos(plane.origin)
                .show(ctx, |ui| {
                    ui.set_min_size(plane.rect.size());
                    ui.painter().rect_filled(plane.rect, 0.0, Color32::from_rgb(12, 16, 22));
                    let s = plane.scale;
                    for (idx, (title, sub, tier, flags)) in cases.iter().enumerate() {
                        let col = idx % 3;
                        let row = idx / 3;
                        let bx = 64.0 + col as f32 * 234.0;
                        let by = 72.0 + row as f32 * 232.0;
                        let card = plane.rect(bx, by, 206.0, 198.0);
                        ui.painter().rect_filled(card, 10.0 * s, Color32::from_rgb(18, 26, 30));
                        ui.painter().rect_stroke(card, 10.0 * s, Stroke::new(1.0 * s, Color32::from_rgb(66, 78, 72)), StrokeKind::Inside);

                        let slot = Rect::from_center_size(Pos2::new(card.center().x, card.top() + 74.0 * s), egui::vec2(72.0 * s, 72.0 * s));
                        ui.painter().rect_filled(slot, CornerRadius::same((6.0 * s) as u8), Color32::from_rgb(14, 20, 24));
                        paint_slot_aura_back(ui, slot, 6.0 * s, s * 1.45, *tier, *flags);
                        ui.painter().text(slot.center(), Align2::CENTER_CENTER, "✦", crate::screen_ui::fonts::modern(22.0 * s), Color32::from_rgb(240, 232, 206));
                        paint_slot_aura_front(ui, slot, 6.0 * s, s * 1.45, *tier, *flags);

                        ui.painter().text(Pos2::new(card.center().x, card.bottom() - 48.0 * s), Align2::CENTER_CENTER, *title, crate::screen_ui::fonts::modern(12.5 * s), Color32::from_rgb(245, 226, 174));
                        ui.painter().text(Pos2::new(card.center().x, card.bottom() - 24.0 * s), Align2::CENTER_CENTER, *sub, crate::screen_ui::fonts::modern(10.0 * s), Color32::from_rgb(154, 186, 182));
                    }
                });
        })
    };
    let _ = run_frame(0.5);
    let (rgba, _, _) = run_frame(1.42);
    if let Ok(path) = std::env::var("XLQY_DUMP_SLOT_AURA_PNG") {
        let img = image::RgbaImage::from_raw(800, 600, rgba.clone()).expect("800x600 rgba");
        img.save(&path).expect("save slot aura showcase");
    }
    let lit = rgba.chunks_exact(4).filter(|p| p[0] > 42 || p[1] > 42 || p[2] > 48).count();
    assert!(lit as f32 / (800.0 * 600.0) > 0.03, "expected glowing slot borders & labels, got lit={lit}");
}

#[test]
fn the_light_runs_alike_on_every_slot() {
    // Arrange: two slots of one tier, and one of each other tier with a
    // running light, at a moment without a sheen.
    let tiers = [
        SlotAuraTier::Divine,
        SlotAuraTier::Divine,
        SlotAuraTier::MythicPet,
        SlotAuraTier::Immortal,
    ];
    let mut renderer = EguiSoftwareRenderer::new();
    let (side, step) = (72, 150);

    // Act
    let (rgba, _, _) = renderer.render_frame(vec![], None, |ctx, plane, _ev, _trace| {
        ctx.input_mut(|i| i.time = 1.42);
        egui::Area::new(egui::Id::new("slot_aura_alike")).fixed_pos(plane.origin).show(ctx, |ui| {
            ui.set_min_size(plane.rect.size());
            ui.painter().rect_filled(plane.rect, 0.0, Color32::BLACK);
            for (at, tier) in tiers.iter().enumerate() {
                let corner = Pos2::new(100.0 + (at * step) as f32, 100.0);
                let slot = Rect::from_min_size(corner, egui::Vec2::splat(side as f32));
                paint_slot_aura_back(ui, slot, 6.0, 1.0, *tier, SlotAuraFlags::default());
                paint_slot_aura_front(ui, slot, 6.0, 1.0, *tier, SlotAuraFlags::default());
            }
        });
    });

    // Assert
    let pixels = |at: usize| -> Vec<[u8; 4]> {
        (0..side * side)
            .map(|i| {
                let (x, y) = (100 + at * step + i % side, 100 + i / side);
                rgba[(y * 800 + x) * 4..][..4].try_into().unwrap()
            })
            .collect()
    };
    // Where the light is in the upper half: the middle of its brightest pixels.
    let head = |at: usize| -> [f32; 2] {
        let mut lit: Vec<_> = pixels(at)[..side * side / 2]
            .iter()
            .enumerate()
            .map(|(i, p)| (*p[..3].iter().min().unwrap(), i))
            .collect();
        lit.sort_unstable_by(|a, b| b.cmp(a));
        let sum = lit[..10].iter().fold([0, 0], |sum, (_, i)| [sum[0] + i % side, sum[1] + i / side]);
        sum.map(|v| v as f32 / 10.0)
    };
    // The software renderer rounds differently from place to place.
    let differ = pixels(0)
        .iter()
        .zip(pixels(1))
        .filter(|(a, b)| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 8))
        .count();
    assert_eq!(differ, 0, "two slots of one tier differ");
    for at in 2..tiers.len() {
        let (first, other) = (head(0), head(at));
        let apart = (first[0] - other[0]).hypot(first[1] - other[1]);
        assert!(apart < 8.0, "{:?}: {other:?} is not at {first:?}", tiers[at]);
    }
}
