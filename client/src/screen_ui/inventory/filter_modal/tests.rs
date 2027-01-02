use super::*;
use xlqy_core::world::{ItemDef, ItemInstance, ItemReq};
use xlqy_core::ItemKind;

fn sample_world() -> WorldSnapshot {
    WorldSnapshot {
        item_defs: vec![
            ItemDef {
                definition_id: "sword_80".into(),
                name: "太古神剑".into(),
                kind: ItemKind::Weapon,
                req: ItemReq { level: 80, ..Default::default() },
                ..Default::default()
            },
            ItemDef {
                definition_id: "sword_50".into(),
                name: "青铜铁剑".into(),
                kind: ItemKind::Weapon,
                req: ItemReq { level: 50, ..Default::default() },
                ..Default::default()
            },
            ItemDef {
                definition_id: "hat_50".into(),
                name: "附魔玄铁盔".into(),
                kind: ItemKind::Hat,
                req: ItemReq { level: 50, ..Default::default() },
                ..Default::default()
            },
        ]
        .into(),
        bag: vec![
            ItemInstance {
                i: 0,
                definition_id: "sword_80".into(),
                name: "太古神剑".into(),
                qty: 1,
                equippable: true,
                equip_slot: 6,
                item_class: 4,
                v3_innate_affixes: vec!["★ 天生：攻击吸血 +6%".into()],
                ..Default::default()
            },
            ItemInstance {
                i: 1,
                definition_id: "sword_50".into(),
                name: "青铜铁剑".into(),
                qty: 1,
                equippable: true,
                equip_slot: 6,
                item_class: 0,
                ..Default::default()
            },
            ItemInstance {
                i: 2,
                definition_id: "hat_50".into(),
                name: "附魔玄铁盔".into(),
                qty: 1,
                equippable: true,
                equip_slot: 0,
                item_class: 1,
                v3_enchant_label: "破军".into(),
                v3_enchant_remaining_secs: 3600,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn filter_modal_clears_inventory_has_zero_overlap_updates_live_preview_and_emits_save_recycle() {
    // Zero overlap with classic right-docked bag (x=490..799)
    assert!(
        WINDOW.0 + WINDOW.2 < crate::screen_ui::inventory::layout::WINDOW.0,
        "filter modal right edge {} must clear inventory left {}",
        WINDOW.0 + WINDOW.2,
        crate::screen_ui::inventory::layout::WINDOW.0
    );

    let world = sample_world();
    let mut state = V3HudState::default();
    state.equip_filter_open = true;
    state.filter_rule_draft = UiEquipFilterRule::preset_divine_only();
    // With divine_only + protect_enchanted=true: item 0 (Divine) & item 2 (Enchanted) kept, item 1 recycled!
    assert_eq!(
        preview_bag_filter_counts(&world.bag, &world.item_defs, &state.filter_rule_draft),
        (2, 1)
    );

    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            draw(
                &ctx,
                plane,
                &world,
                &mut state,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );

    // Live preview text matches (2 kept, 1 recycled) and zero forbidden copy!
    let preview = trace
        .nodes
        .iter()
        .find(|n| n.id == "v3.filter.preview")
        .and_then(|n| {
            n.paint.iter().find_map(|p| match p {
                xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.as_str()),
                _ => None,
            })
        })
        .expect("missing preview node");
    assert_eq!(preview, "当前背包：保留 2 件 · 回收 1 件");
    for node in &trace.nodes {
        for p in &node.paint {
            if let xlqy_testkit::UiPaintTrace::Text { value, .. } = p {
                assert!(!value.contains("寻道大千"), "forbidden copy found: {value}");
            }
        }
    }

    // Zero overlap across all modal buttons
    let btns: Vec<_> = trace
        .nodes
        .iter()
        .filter(|n| n.kind == UiNodeKind::Button && n.rect.is_some())
        .collect();
    for i in 0..btns.len() {
        for j in (i + 1)..btns.len() {
            let a = btns[i].rect.unwrap();
            let b = btns[j].rect.unwrap();
            let overlap = a.x < b.x + b.width
                && a.x + a.width > b.x
                && a.y < b.y + b.height
                && a.y + a.height > b.y;
            assert!(
                !overlap,
                "filter modal buttons {} and {} overlap: {:?} vs {:?}",
                btns[i].id, btns[j].id, a, b
            );
        }
    }

    // Click 保存并回收(1) -> emits UpdateEquipFilterRule + OneClickRecycle!
    let save_rec = trace
        .nodes
        .iter()
        .find(|n| n.id == "v3.filter.save_and_recycle")
        .and_then(|n| n.rect)
        .expect("missing save_and_recycle button");
    let pt = egui::pos2(
        (save_rec.x as f32 + save_rec.width as f32 * 0.5) / 100.0,
        (save_rec.y as f32 + save_rec.height as f32 * 0.5) / 100.0,
    );
    for step in [None, Some(true), Some(false)] {
        let mut tr = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(pt)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: pt,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |_| {
                let mut inter = Vec::new();
                draw(&ctx, plane, &world, &mut state, &mut inter, &mut events, &mut tr);
            },
        );
    }
    assert!(events
        .iter()
        .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::UpdateEquipFilterRule(_)))));
    assert!(events
        .iter()
        .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::OneClickRecycle))));
}
