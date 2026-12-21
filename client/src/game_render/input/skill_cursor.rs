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
    camera + view.clamped_screen_offset_to_world(scale, screen, view.plane_half())
}

/// The cursor a quick-skill cast aims with; empty when the cursor is unknown.
/// Uses `object_selection::hover_target_for_world` so F1-F10 and right-click
/// share the exact same `SelectObject` (`PtInObj` body box + source priority).
pub fn skill_cursor(
    window: Option<&Window>,
    camera: (Vec2, WorldView),
    world: &xlqy_core::WorldSnapshot,
) -> SkillCursor {
    let Some((window, cursor)) =
        window.and_then(|window| Some((window, window.cursor_position()?)))
    else {
        return SkillCursor::default();
    };
    let point = cursor_world_point(window, cursor, camera);
    let scale = logical_scale(window.width(), window.height());
    let screen = Vec2::new(
        cursor.x - window.width() * 0.5,
        cursor.y - window.height() * 0.5,
    );
    let plane = screen / scale + Vec2::new(400.0, 300.0);
    let unzoomed = camera.1.plane_to_unzoomed(plane);
    let hovered_id = crate::object_selection::hover_target_for_world(
        world,
        camera.0,
        unzoomed.x,
        unzoomed.y,
    )
    .map(|entity| entity.id.clone());
    let coordinate = |value: f32| value.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    SkillCursor {
        hovered_id,
        locked_target_id: None,
        point: Some((coordinate(point.x), coordinate(point.y))),
    }
}

/// Touch HUD skill-bar aim: when a tap lands on a HUD button (inside
/// `ScreenInputCapture`) or no world touch cursor is active, aim at the
/// locked/nearest hostile in range (`xlqy_movement::auto_target`), else self.
pub fn mobile_skill_cursor(
    window: Option<&Window>,
    capture: Option<&crate::screen_ui::ScreenInputCapture>,
    camera: (Vec2, WorldView),
    hero_pos: Vec2,
    locked_target_id: Option<&str>,
    world: &xlqy_core::WorldSnapshot,
) -> SkillCursor {
    if let Some((win, cursor)) = window.and_then(|w| Some((w, w.cursor_position()?))) {
        let captured = capture.is_some_and(|cap| cap.contains_point(cursor.x, cursor.y));
        if !captured {
            let mut resolved = skill_cursor(Some(win), camera, world);
            resolved.locked_target_id = locked_target_id.map(str::to_owned);
            return resolved;
        }
    }
    if let Some(target) = xlqy_movement::auto_target(world, locked_target_id, hero_pos).entity() {
        let coordinate = |value: i64| value.clamp(0, i64::from(u16::MAX)) as u16;
        SkillCursor {
            hovered_id: Some(target.id.clone()),
            locked_target_id: locked_target_id.map(str::to_owned),
            point: Some((coordinate(target.x), coordinate(target.y))),
        }
    } else {
        SkillCursor {
            locked_target_id: locked_target_id.map(str::to_owned),
            ..SkillCursor::default()
        }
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
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), &world);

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
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), view), &world);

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
        let inside = skill_cursor(Some(&window_with_cursor(Vec2::new(500.0, 200.0))), camera, &world);
        let corner = skill_cursor(Some(&window_with_cursor(Vec2::new(0.0, 0.0))), camera, &world);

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
        let cursor = skill_cursor(Some(&window), (Vec2::new(1000.0, 2000.0), WorldView::default()), &world);

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("entity/npc/1"));
    }

    #[test]
    fn no_window_cursor_leaves_the_aim_unknown() {
        // Arrange
        let world = xlqy_core::WorldSnapshot::default();

        // Act
        let cursor = skill_cursor(None, (Vec2::ZERO, WorldView::default()), &world);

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
            &world,
        );

        // Assert
        assert_eq!(cursor.hovered_id.as_deref(), Some("entity/npc/body"));
    }
}
