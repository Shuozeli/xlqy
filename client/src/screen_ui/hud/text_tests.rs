//! Source coordinates of the text the original paints over HUD icons
//! (Status.cpp DrawQuickItem/DrawQuickSkill, KmItem::DrawItem,
//! KmSkill::DrawQuick/DrawUse).
use super::*;
use xlqy_testkit::{UiPaintTrace, UiRenderNode};

fn render(world: &crate::ui::WorldSnapshot) -> UiRenderTree {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let location = location::project(world, &Default::default(), 0);
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(Default::default(), |ui| {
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

fn hero() -> crate::ui::WorldSnapshot {
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> &'a UiRenderNode {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn rect(node: &UiRenderNode) -> (i32, i32, i32, i32) {
    // LogicalRect stores centi-pixels; source labels sit on whole pixels.
    let rect = node.rect.expect("text rect");
    let px = |value: i32| {
        assert_eq!(value % 100, 0, "{} is off the source pixel grid", node.id);
        value / 100
    };
    (px(rect.x), px(rect.y), px(rect.width), px(rect.height))
}

fn color(node: &UiRenderNode) -> String {
    node.paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Text { color, .. } => Some(color.clone()),
            _ => None,
        })
        .expect("text paint")
}

#[test]
fn quick_skill_hotkeys_pen_at_status_cpp_408() {
    // Arrange
    let world = hero();
    // Act
    let trace = render(&world);
    // Assert: `DrawText(198 + i * 37, Y + 2, "F%d", 0xfff0, TRUE)`.
    for index in 0..10 {
        let label = node(&trace, &format!("hud.quick-skill.{index}.hotkey"));
        let width = if index == 9 { 18 } else { 12 };
        assert_eq!(rect(label), (198 + index * 37, 537, width, 12));
        assert_eq!(color(label), "#ffff84");
        assert!(label.components.text_present);
    }
}

#[test]
fn quick_item_hotkeys_pen_at_status_cpp_393() {
    // Arrange
    let world = hero();
    // Act
    let trace = render(&world);
    // Assert: `DrawText(3 + i * 37, Y + 2, "%d", 0xfff0, TRUE)`.
    for index in 0..5 {
        let label = node(&trace, &format!("hud.quick-item.{index}.hotkey"));
        assert_eq!(rect(label), (3 + index * 37, 537, 6, 12));
        assert_eq!(color(label), "#ffff84");
    }
}

#[test]
fn quick_skill_icon_sits_at_draw_quick_offset_and_shows_no_level() {
    // Arrange
    let mut world = hero();
    world.quick_skill_ids[2] = "道家/炼气符".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/炼气符".into(),
        name: "炼气符".into(),
        level: 12,
        cooldown: 0,
        exp: 0,
    });
    // Act
    let trace = render(&world);
    // Assert: KmSkill::DrawQuick blits the 30x30 icon at slot + (3, 3) and
    // draws no level number on the quick bar.
    let icon = node(&trace, "hud.quick-skill.2.icon");
    assert_eq!(rect(icon), (197 + 2 * 37 + 3, 541, 30, 30));
    assert!(!trace
        .nodes
        .iter()
        .any(|node| node.id.starts_with("hud.quick-skill.2.") && node.id.contains("level")));
}

#[test]
fn quick_item_quantity_right_aligns_in_the_36px_grid() {
    // Arrange
    let mut world = hero();
    world.quick_items.push(crate::ui::ItemInstance {
        i: 3,
        name: "金创药".into(),
        icon: "item/potion".into(),
        qty: 12,
        ..Default::default()
    });
    // Act
    let trace = render(&world);
    // Assert: `DrawText(m_X + X + 36 - n * 6, m_Y + Y + 36 - 12, .., 0xffff)`.
    let slot_x = 2 + 3 * 37;
    let quantity = node(&trace, "hud.quick-item.3.quantity");
    assert_eq!(rect(quantity), (slot_x + 36 - 12, 535 + 3 + 24, 12, 12));
    assert_eq!(color(quantity), "#ffffff");
    assert_eq!(
        rect(node(&trace, "hud.quick-item.3.icon")),
        (slot_x, 538, 36, 36)
    );
}

#[test]
fn status_effect_timer_right_aligns_like_draw_use() {
    // Arrange
    let mut world = hero();
    for remaining_seconds in [7, 125] {
        world.status_effects.push(xlqy_core::StatusEffect {
            kind: xlqy_core::StatusEffectKind::SelfSkill,
            effect_id: format!("buff-{remaining_seconds}"),
            remaining_seconds,
            ..Default::default()
        });
    }
    // Act
    let trace = render(&world);
    // Assert: XLQY 3.0 places buff cells right beside the top-left CP emblem
    // at (188 + i*32, 20); KmSkill.cpp:249 pens the green timer at X + 30 - n*6, Y + 18.
    let one = node(&trace, "hud.status.self.buff-7.remaining");
    let three = node(&trace, "hud.status.self.buff-125.remaining");
    assert_eq!(rect(one), (188 + 30 - 6, 38, 6, 12));
    assert_eq!(rect(three), (220 + 30 - 18, 38, 18, 12));
    assert_eq!(color(one), "#00ff00");
    assert_eq!(rect(node(&trace, "hud.status.self.buff-7")), (188, 20, 30, 30));
}
