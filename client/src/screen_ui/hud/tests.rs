use super::*;
use bevy::prelude::Vec2;
use xlqy_testkit::UiPaintTrace;

fn rendered_location(snapshot: (i64, i64), visible: (f32, f32)) -> String {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.map = "试炼幻境".into();
    world.char.x = snapshot.0;
    world.char.y = snapshot.1;
    let walker = crate::Walker::from(xlqy_movement::Walker {
        have_pos: true,
        last_map: world.char.map.clone(),
        pos: Vec2::new(visible.0, visible.1),
        ..Default::default()
    });
    let location = location::project(&world, &walker, 0);
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(Default::default(), |ui| {
        draw(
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
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == "hud.top.map")
        .unwrap();
    node.paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn hud_uses_original_map_coordinate_units() {
    // Arrange
    let point = (2272, 4528);
    // Act
    let label = rendered_location(point, (point.0 as f32, point.1 as f32));
    // Assert: Menu.cpp divides X by 128, Y by 64.
    assert_eq!(label, "试炼幻境[17,70]");
}

#[test]
fn hud_tracks_the_rendered_player_instead_of_the_old_teleport_snapshot() {
    // Arrange
    let teleport = (6090, 7145);
    let walked_to = (2272.0, 4528.0);
    // Act
    let label = rendered_location(teleport, walked_to);
    // Assert
    assert_eq!(label, "试炼幻境[17,70]");
}

#[test]
fn a_cooling_quick_skill_draws_its_overlay_without_panicking() {
    // Arrange: one quick skill with 3 of 5 seconds left.
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.quick_skill_ids[0] = "道家/炼气符".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/炼气符".into(),
        name: "炼气符".into(),
        level: 1,
        cooldown: 3,
        exp: 0,
    });
    std::sync::Arc::make_mut(&mut world.skill_defs).push(xlqy_core::SkillDef {
        skill_id: "道家/炼气符".into(),
        levels: vec![xlqy_core::SkillLevel {
            cooldown: 5,
            ..Default::default()
        }],
        ..Default::default()
    });
    let location = location::project(&world, &Default::default(), 0);
    let mut trace = UiRenderTree::default();

    // Act
    let _ = context.run_ui(Default::default(), |ui| {
        draw(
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

    // Assert
    let overlay = trace
        .nodes
        .iter()
        .find(|node| node.id.ends_with(".cooldown"))
        .expect("cooldown overlay node");
    assert!(overlay.components.image_present);
}

fn draw_quick_bar(context: &egui::Context, world: &crate::ui::WorldSnapshot, now: f64) -> UiRenderTree {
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
            now,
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

fn quick_skill_overlay(trace: &UiRenderTree) -> Option<String> {
    trace
        .nodes
        .iter()
        .find(|node| node.id == "hud.quick-skill.0.cooldown")
        .and_then(|node| node.paint.first())
        .map(|paint| match paint {
            UiPaintTrace::Image { asset_id, .. } => asset_id.clone(),
            other => format!("{other:?}"),
        })
}

#[test]
fn a_successful_dig_flashes_the_life_skill_quick_slot() {
    // Arrange: 采矿 on F1, no 间隔时间; the first frame records its 熟练度.
    let context = egui::Context::default();
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.quick_skill_ids[0] = "生活/挖矿".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "生活/挖矿".into(),
        name: "采矿".into(),
        level: 3,
        cooldown: 0,
        exp: 120,
    });
    let before = draw_quick_bar(&context, &world, 0.0);

    // Act: the server's SkillList after AddLiveExp carries the gained 熟练度.
    world.skills[0].exp = 124;
    let flash = draw_quick_bar(&context, &world, 0.1);
    let done = draw_quick_bar(&context, &world, 1.2);

    // Assert: 间隔进度.Img frames 31.. over the slot, then nothing.
    assert_eq!(quick_skill_overlay(&before), None);
    assert_eq!(
        quick_skill_overlay(&flash),
        Some(super::assets::cooldown_uri(31))
    );
    assert_eq!(quick_skill_overlay(&done), None);
}

#[test]
fn the_selected_skill_frame_animates_every_two_source_ticks() {
    // Arrange
    let times = [0.0, 0.079, 0.08, 0.88, 0.96];

    // Act
    let frames = times.map(super::bottom::current_skill_frame);

    // Assert: 12-frame 当前技能.Img, 80 ms per frame, looping.
    assert_eq!(frames, [0, 0, 1, 11, 0]);
}
