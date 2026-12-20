//! Top-left status strip: KmMenu::Draw layout, KmSkill::DrawUse number and
//! DrawUseHint panel, plus the local one-second countdown.
use bevy_egui::egui;
use xlqy_core::{StatusEffect, StatusEffectKind};
use xlqy_testkit::{UiPaintTrace, UiRenderNode, UiRenderTree};

use super::StatusCountdown;
use crate::screen_ui::root::SourcePlane;

fn effect(kind: StatusEffectKind, id: &str, remaining_seconds: i32) -> StatusEffect {
    StatusEffect {
        kind,
        effect_id: id.into(),
        level: 1,
        remaining_seconds,
        hint: vec![format!("{id}名"), "等级 1/10".into()],
    }
}

fn strip() -> Vec<StatusEffect> {
    vec![
        effect(StatusEffectKind::SelfSkill, "道家/符术/003", 30),
        effect(StatusEffectKind::ReceivedSkill, "怪物/寒冰掌", 5),
        effect(StatusEffectKind::System, "source-flag/0", 3600),
    ]
}

fn render(effects: Vec<StatusEffect>, pointer: Option<(f32, f32)>) -> UiRenderTree {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.status_effects = effects;
    let location = super::super::location::project(&world, &Default::default(), 0);
    let mut trace = UiRenderTree::default();
    let input = egui::RawInput {
        screen_rect: Some(plane.rect),
        events: pointer
            .map(|(x, y)| vec![egui::Event::PointerMoved(egui::pos2(x, y))])
            .unwrap_or_default(),
        ..Default::default()
    };
    let _ = context.run_ui(input, |ui| {
        super::super::draw(
            ui.ctx(),
            plane,
            &world,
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

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> &'a UiRenderNode {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn rect(node: &UiRenderNode) -> (i32, i32, i32, i32) {
    let rect = node.rect.expect("source rect");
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

#[test]
fn countdown_decrements_once_per_elapsed_second() {
    // Arrange
    let mut countdown = StatusCountdown::default();
    countdown.observe(&strip(), 100.0);

    // Act
    let visible = countdown.visible(102.6);

    // Assert
    let remaining = visible.iter().map(|(_, left)| *left).collect::<Vec<_>>();
    assert_eq!(remaining, [28, 3, 3598]);
}

#[test]
fn countdown_removes_received_at_zero_but_keeps_self_zero_for_a_second() {
    // Arrange
    let mut countdown = StatusCountdown::default();
    countdown.observe(
        &[
            effect(StatusEffectKind::SelfSkill, "self", 2),
            effect(StatusEffectKind::ReceivedSkill, "recv", 2),
        ],
        0.0,
    );

    // Act
    let at_two = countdown.visible(2.0);
    let at_three = countdown.visible(3.0);

    // Assert
    let ids = |list: &[(StatusEffect, i32)]| {
        list.iter()
            .map(|(effect, left)| (effect.effect_id.clone(), *left))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&at_two), [("self".to_string(), 0)]);
    assert!(at_three.is_empty());
}

#[test]
fn countdown_rebases_when_the_server_projection_changes() {
    // Arrange
    let mut countdown = StatusCountdown::default();
    countdown.observe(&strip(), 0.0);
    let mut refreshed = strip();
    refreshed[1].remaining_seconds = 5;
    refreshed[0].remaining_seconds = 27;

    // Act
    countdown.observe(&refreshed, 3.2);

    // Assert
    assert_eq!(countdown.visible(3.2)[0].1, 27);
    assert_eq!(countdown.visible(3.2)[1].1, 5);
}

#[test]
fn strip_cells_follow_menu_layout_with_green_draw_use_numbers() {
    // Arrange
    let effects = strip();

    // Act
    let trace = render(effects, None);

    // Assert: one 32px column per entry from (188, 20), clear of top-left CP emblem (8..182).
    let cells = [
        ("hud.status.self.道家/符术/003", 188),
        ("hud.status.received.怪物/寒冰掌", 220),
        ("hud.status.system.source-flag/0", 252),
    ];
    for (id, x) in cells {
        let icon = node(&trace, id);
        assert_eq!(rect(icon), (x, 20, 30, 30));
        assert!(icon.paint.iter().any(|paint| matches!(
            paint,
            UiPaintTrace::Image { asset_id, .. } if id.ends_with(asset_id.as_str())
        )));
    }
    let number = node(&trace, "hud.status.received.怪物/寒冰掌.remaining");
    assert_eq!(text(number), ("5".to_string(), "#00ff00".to_string()));
    assert_eq!(rect(number), (220 + 30 - 6, 38, 6, 12));
    assert!(trace.nodes.iter().all(|node| node.id != "hud.status.hint"));
}

#[test]
fn hovering_an_icon_draws_its_use_hint_below_the_cell() {
    // Arrange
    let effects = strip();

    // Act
    let trace = render(effects, Some((228.0, 30.0)));

    // Assert: DrawUseHint pens white rows from (icon X, 20 + 30).
    assert_eq!(rect(node(&trace, "hud.status.hint")), (220, 50, 120, 24));
    let first = node(&trace, "hud.status.hint.line.0");
    assert_eq!(
        text(first),
        ("怪物/寒冰掌名".to_string(), "#ffffff".to_string())
    );
    assert_eq!(text(node(&trace, "hud.status.hint.line.1")).0, "等级 1/10");
}

#[test]
fn use_hint_flips_left_at_the_canvas_edge() {
    // Arrange
    let icon_x = super::LEFT + 22.0 * super::COLUMN;

    // Act
    let origin = super::hint_origin(icon_x);

    // Assert: X + 30 - W when X + W passes 800.
    assert_eq!(origin, (icon_x + 30.0 - 120.0, 50.0));
}
