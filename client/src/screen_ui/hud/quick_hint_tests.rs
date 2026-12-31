//! KmItem/KmSkill::DrawQuickHint anchors and the experience label pen.
use super::*;
use xlqy_testkit::{UiPaintTrace, UiRenderNode};

fn render_hovering(world: &crate::ui::WorldSnapshot, pointer: Option<(f32, f32)>) -> UiRenderTree {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let location = location::project(world, &Default::default(), 0);
    let mut input = egui::RawInput::default();
    if let Some((x, y)) = pointer {
        input
            .events
            .push(egui::Event::PointerMoved(egui::pos2(x, y)));
    }
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(input, |ui| {
        draw(
            ui.ctx(),
            plane,
            world,
            &Default::default(),
            &Default::default(),
            0.0,
            &Default::default(),
            &location,
            &Default::default(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut trace,
        );
    });
    trace
}

fn find<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a UiRenderNode> {
    trace.nodes.iter().find(|node| node.id == id)
}

/// LogicalRect stores centi-pixels.
fn px(node: &UiRenderNode) -> (i32, i32, i32, i32) {
    let rect = node.rect.expect("rect");
    (
        rect.x / 100,
        rect.y / 100,
        rect.width / 100,
        rect.height / 100,
    )
}

fn text(node: &UiRenderNode) -> (String, String) {
    node.paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Text { value, color, .. } => Some((value.clone(), color.clone())),
            _ => None,
        })
        .expect("text paint")
}

fn hero_with_quick_skill() -> crate::ui::WorldSnapshot {
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.quick_skill_ids[0] = "道家/炼气符".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/炼气符".into(),
        name: "炼气符".into(),
        level: 1,
        cooldown: 0,
        exp: 0,
    });
    std::sync::Arc::make_mut(&mut world.skill_defs).push(xlqy_core::SkillDef {
        skill_id: "道家/炼气符".into(),
        name: "炼气符".into(),
        description: "恢复法力".into(),
        max_level: 10,
        levels: vec![Default::default(), Default::default()],
        ..Default::default()
    });
    world
}

#[test]
fn hovered_quick_skill_shows_the_full_hint_above_the_slot() {
    // Arrange
    let world = hero_with_quick_skill();
    // Act: hover the F1 slot (197..234, 538..575).
    let trace = render_hovering(&world, Some((210.0, 550.0)));
    // Assert: KmSkill::DrawQuickHint `X = m_X`, `Y = m_Y - H`, without the
    // skill window's ShowNext section.
    let panel = find(&trace, "hud.quick-skill.0.tooltip").expect("quick skill hint");
    let lines: Vec<_> = trace
        .nodes
        .iter()
        .filter(|node| node.id.starts_with("hud.quick-skill.0.tooltip.line."))
        .collect();
    let height = lines.len() as i32 * 12;
    assert_eq!(px(panel), (197, 538 - height, 120, height));
    assert_eq!(text(lines[0]).0, "炼气符");
    assert!(lines.iter().all(|line| text(line).0 != "下级简介"));
}

#[test]
fn hovered_empty_quick_slot_shows_no_hint() {
    // Arrange
    let world = hero_with_quick_skill();
    // Act: hover the empty F2 slot.
    let trace = render_hovering(&world, Some((250.0, 550.0)));
    // Assert: Status.cpp:401-403 only hints an occupied slot.
    assert!(!trace.nodes.iter().any(|node| node.id.contains(".tooltip")));
}

#[test]
fn hovered_quick_item_shows_the_item_hint_above_the_slot() {
    // Arrange
    let mut world = hero_with_quick_skill();
    world.quick_items.push(crate::ui::ItemInstance {
        i: 1,
        name: "金创药".into(),
        icon: "item/potion".into(),
        qty: 12,
        ..Default::default()
    });
    // Act: hover quick item slot 1 (39..76).
    let trace = render_hovering(&world, Some((50.0, 550.0)));
    // Assert: the card ends where the slot begins, so the slot keeps its clicks.
    let panel = find(&trace, "hud.quick-item.1.tooltip").expect("quick item hint");
    let (x, y, width, height) = px(panel);
    assert_eq!((x, y + height, width), (39, 538, 132));
    let first = find(&trace, "hud.quick-item.1.tooltip.line.0").unwrap();
    assert!(text(first).0.starts_with("金创药["));
}

#[test]
fn quick_skill_hint_flips_left_only_past_the_canvas() {
    // Arrange
    let (inside, outside) = (530.0, 700.0);
    // Act
    let (kept, flipped) = (
        quick_hint::skill_origin(inside, 4),
        quick_hint::skill_origin(outside, 4),
    );
    // Assert: `if (X + W > 800) X = X + 30 - W`.
    assert_eq!(kept, (530.0, 538.0 - 48.0));
    assert_eq!(flipped, (610.0, 538.0 - 48.0));
}

#[test]
fn experience_label_centres_like_km_ui_label() {
    // Arrange
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.level = 10;
    world.char.exp = 6_561 + 1_720;
    // Act
    let trace = render_hovering(&world, None);
    // Assert: "50.01%" is 36px; 749 + (55 - 36) / 2 = 758, Y = 535 + 49.
    let label = find(&trace, "hud.experience.label").unwrap();
    assert_eq!(text(label), ("50.01%".into(), "#ffff84".into()));
    assert_eq!(px(label), (758, 584, 36, 12));
}
