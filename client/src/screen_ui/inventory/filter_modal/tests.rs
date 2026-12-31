use super::*;
use xlqy_core::v3_ui::UiAffixLine;

fn sample_bag_equips() -> Vec<UiEquipEntry> {
    vec![
        UiEquipEntry {
            item_uid: 1,
            name: "太古神剑".into(),
            slot_kind: 7,
            tier: 4,
            level: 80,
            enhance_stars: 0,
            affixes: vec![UiAffixLine {
                id: "lifesteal".into(),
                label: "攻击吸血".into(),
                value: 6,
                unit: "%".into(),
                is_gold: true,
            }],
            enchant_label: None,
            enchant_remaining_secs: 0,
        },
        UiEquipEntry {
            item_uid: 2,
            name: "青铜铁剑".into(),
            slot_kind: 7,
            tier: 0,
            level: 50,
            enhance_stars: 0,
            affixes: vec![],
            enchant_label: None,
            enchant_remaining_secs: 0,
        },
        UiEquipEntry {
            item_uid: 3,
            name: "附魔玄铁盔".into(),
            slot_kind: 1,
            tier: 1,
            level: 50,
            enhance_stars: 0,
            affixes: vec![],
            enchant_label: Some("破军".into()),
            enchant_remaining_secs: 3600,
        },
    ]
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

    let equips = sample_bag_equips();
    let mut state = V3HudState::default();
    state.equip_filter_open = true;
    state.filter_rule_draft = UiEquipFilterRule::preset_divine_only();
    // With divine_only + protect_enchanted=true: item 1 (Divine) & item 3 (Enchanted) kept, item 2 recycled!
    assert_eq!(preview_filter_counts(&equips, &state.filter_rule_draft), (2, 1));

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
                &equips,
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
                draw(&ctx, plane, &equips, &mut state, &mut inter, &mut events, &mut tr);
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
