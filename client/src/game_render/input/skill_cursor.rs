//! The mouse state `KmGame::UseQuickSkill` reads for a hotkey or skill-bar
//! cast (GameClient/Src/GameMain.cpp:2302-2312): `m_SelObj`, the object under
//! the cursor, and the world point `m_MouseX + m_Map.GetX()`.

use bevy::prelude::*;

use crate::action_dispatch::SkillCursor;
use crate::game_ui::root::logical_scale;
use crate::movement_sync::WorldView;

/// World point under `cursor` for a hero camera at `camera` in the 画面缩放
/// `view`. The source mouse never leaves the 800 x 600 plane, so the plane
/// offset is clamped to it before it is unzoomed into world pixels.
pub fn cursor_world_point(window: &Window, cursor: Vec2, (camera, view): (Vec2, WorldView)) -> Vec2 {
    let scale = logical_scale(window.width(), window.height());
    let screen = Vec2::new(
        cursor.x - window.width() * 0.5,
        cursor.y - window.height() * 0.5,
    );
    camera + view.clamped_screen_offset_to_world(scale, screen, Vec2::new(400.0, 300.0))
}

/// The cursor a quick-skill cast aims with; empty when the cursor is unknown.
/// The hovered object is `m_SelObj`: the same `KmObj::PtInObj` frame box the
/// cursor and world clicks use (`object_selection`), so a hotkey cast at a
/// monster's body or head aims at it, not only a click on its feet. Loot and
/// corpses in front of an actor do not hide it from a skill.
pub fn skill_cursor(
    window: Option<&Window>,
    camera: (Vec2, WorldView),
    (world, frames): (&xlqy_core::WorldSnapshot, &crate::object_selection::ActorFrames),
) -> SkillCursor {
    let Some((window, cursor)) =
        window.and_then(|window| Some((window, window.cursor_position()?)))
    else {
        return SkillCursor::default();
    };
    let point = cursor_world_point(window, cursor, camera);
    // The pickers work on the 100% source plane: `400 + world - camera`.
    let source = Vec2::new(400.0, 300.0) + point - camera.0;
    let hovered_id =
        crate::object_selection::hover_skill_target_for_world(world, frames, camera.0, source.x, source.y)
            .map(|entity| entity.id.clone());
    let coordinate = |value: f32| value.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    SkillCursor {
        hovered_id,
        locked_target_id: None,
        point: Some((coordinate(point.x), coordinate(point.y))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window_with_cursor(cursor: Vec2) -> Window {
        let mut window = Window {
            resolution: (800, 600).into(),
            ..Default::default()
        };
        window.set_cursor_position(Some(cursor));
        window
    }

    #[test]
    fn cursor_offsets_from_the_camera_give_the_world_point() {
        // Arrange
        let window = window_with_cursor(Vec2::new(500.0, 200.0));
        let world = xlqy_core::WorldSnapshot::default();

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), (&world, &Default::default()));

        // Assert
        assert_eq!(cursor.point, Some((1100, 1900)));
        assert_eq!(cursor.hovered_id, None);
    }

    #[test]
    fn zoomed_cursor_targets_the_world_point_drawn_under_it() {
        // Arrange: 100 plane px right / 100 up at 80% is 125 world px.
        let window = window_with_cursor(Vec2::new(500.0, 200.0));
        let world = xlqy_core::WorldSnapshot::default();
        let view = WorldView::for_map(0.8, 8_000.0, 8_000.0);

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), view), (&world, &Default::default()));

        // Assert
        assert_eq!(cursor.point, Some((1125, 1875)));
    }

    #[test]
    fn fifty_percent_cursor_targets_the_world_point_drawn_under_it() {
        // Arrange: 100 plane px right / 100 up at 50% is 200 world px; a
        // cursor past the plane corner clamps to the 1600x1200 view edge.
        let world = xlqy_core::WorldSnapshot::default();
        let view = WorldView::for_map(0.5, 8_000.0, 8_000.0);
        let camera = (Vec2::new(1000.0, 2000.0), view);

        // Act
        let inside = skill_cursor(Some(&window_with_cursor(Vec2::new(500.0, 200.0))), camera, (&world, &Default::default()));
        let corner = skill_cursor(Some(&window_with_cursor(Vec2::new(0.0, 0.0))), camera, (&world, &Default::default()));

        // Assert
        assert_eq!(inside.point, Some((1200, 1800)));
        assert_eq!(corner.point, Some((200, 1400)));
    }

    #[test]
    fn an_actor_under_the_cursor_is_hovered() {
        // Arrange
        let window = window_with_cursor(Vec2::new(500.0, 200.0));
        let mut world = xlqy_core::WorldSnapshot::default();
        world.entities.push(xlqy_core::Entity {
            id: "entity/npc/1".into(),
            kind: "enemy".into(),
            x: 1110,
            y: 1905,
            ..Default::default()
        });

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), (&world, &Default::default()));

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("entity/npc/1"));
    }

    fn tall_monster() -> (xlqy_core::WorldSnapshot, crate::object_selection::ActorFrames) {
        let mut world = xlqy_core::WorldSnapshot::default();
        world.entities.push(xlqy_core::Entity {
            id: "enemy/tall".into(),
            kind: "enemy".into(),
            hp: 100,
            hp_max: 100,
            x: 1100,
            y: 2000,
            ..Default::default()
        });
        let mut frames = crate::object_selection::ActorFrames::default();
        frames.insert(
            "enemy/tall",
            crate::object_selection::ActorFrame {
                feet: Vec2::new(1100.0, 2000.0),
                min: Vec2::new(-45.0, -150.0),
                max: Vec2::new(45.0, 0.0),
            },
        );
        (world, frames)
    }

    #[test]
    fn a_hotkey_cast_at_a_monsters_head_aims_at_the_monster() {
        // Arrange: the cursor is 120 px above the feet, far from the 36 px
        // feet radius the hotkey aim used to require.
        let window = window_with_cursor(Vec2::new(500.0, 180.0));
        let (world, frames) = tall_monster();

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), (&world, &frames));

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("enemy/tall"));
    }

    #[test]
    fn a_hotkey_cast_beside_a_monster_aims_at_the_ground() {
        // Arrange: 60 px right of the feet, outside the 45 px half-width.
        let window = window_with_cursor(Vec2::new(560.0, 260.0));
        let (world, frames) = tall_monster();

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), (&world, &frames));

        // Assert
        assert_eq!(cursor.hovered_id, None);
        assert_eq!(cursor.point, Some((1160, 1960)));
    }

    #[test]
    fn loot_and_a_corpse_under_the_cursor_do_not_hide_the_monster() {
        // Arrange: both lie where the monster stands.
        let window = window_with_cursor(Vec2::new(500.0, 260.0));
        let (mut world, frames) = tall_monster();
        for (id, kind) in [("item/1", "item"), ("corpse/1", "corpse")] {
            world.entities.push(xlqy_core::Entity {
                id: id.into(),
                kind: kind.into(),
                x: 1100,
                y: 2000,
                ..Default::default()
            });
        }

        // Act
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), (&world, &frames));

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("enemy/tall"));
    }

    #[test]
    fn no_window_cursor_leaves_the_aim_unknown() {
        // Arrange
        let world = xlqy_core::WorldSnapshot::default();

        // Act
        let cursor = skill_cursor(None, (Vec2::ZERO, WorldView::default()), (&world, &Default::default()));

        // Assert
        assert_eq!(cursor, SkillCursor::default());
    }

    #[test]
    fn upper_body_hover_matches_world_pointer_hit_box() {
        // Arrange: cursor is 70 px above the monster's feet (outside the old
        // 36 px circle, inside the 64x108 PtInObj body box).
        let window = window_with_cursor(Vec2::new(420.0, 230.0));
        let mut world = xlqy_core::WorldSnapshot::default();
        world.entities.push(xlqy_core::Entity {
            id: "entity/npc/body".into(),
            kind: "enemy".into(),
            x: 1020,
            y: 1000,
            hp: 10,
            hp_max: 10,
            ..Default::default()
        });

        // Act
        let cursor = skill_cursor(
            Some(&window),
            (Vec2::new(1000.0, 1000.0), WorldView::default()),
            (&world, &Default::default()),
        );

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("entity/npc/body"));
    }
}
