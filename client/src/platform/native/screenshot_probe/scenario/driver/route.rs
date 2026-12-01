use std::time::Instant;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::super::{Scenario, WalkClick};
use crate::screen_ui::ScreenInputCapture;

const OFFSETS: [(f32, f32); 12] = [
    (64.0, 0.0),
    (-64.0, 0.0),
    (0.0, 32.0),
    (0.0, -32.0),
    (128.0, 0.0),
    (-128.0, 0.0),
    (0.0, 64.0),
    (0.0, -64.0),
    (64.0, 32.0),
    (-64.0, 32.0),
    (64.0, -32.0),
    (-64.0, -32.0),
];

pub(super) fn start_next(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let window = windows
        .single(world)
        .map_err(|_| "native E2E has no primary window for ground click")?;
    let snapshot = crate::FBS_WORLD
        .lock()
        .map_err(|_| "native E2E world snapshot lock was poisoned")?
        .clone()
        .ok_or("native E2E has no world snapshot for ground click")?;
    let walker = world.resource::<crate::Walker>();
    let (next_attempt, click) = choose_click(
        world.resource::<crate::MapGrid>(),
        walker,
        &snapshot,
        world.resource::<ScreenInputCapture>(),
        window,
        scenario.route_attempt,
    )
    .ok_or("native E2E has no unobstructed ground click on passable terrain")?;
    scenario.route_attempt = next_attempt;
    scenario.route_started_at = Instant::now();
    scenario.pending_click = Some(click);
    scenario.input_sent = false;
    eprintln!(
        "native E2E ground-click attempt {} to {:.0},{:.0}",
        scenario.route_attempt, click.destination.x, click.destination.y
    );
    Ok(())
}

fn choose_click(
    grid: &crate::MapGrid,
    walker: &crate::Walker,
    snapshot: &crate::ui::WorldSnapshot,
    capture: &ScreenInputCapture,
    window: &Window,
    attempted: usize,
) -> Option<(usize, WalkClick)> {
    // 画面缩放: world offsets are drawn at the plane scale times the zoom.
    let plane_scale = crate::game_ui::root::logical_scale(window.width(), window.height());
    let scale = walker.view.world_scale(plane_scale);
    OFFSETS
        .iter()
        .copied()
        .skip(attempted)
        .enumerate()
        .find_map(|(index, (dx, dy))| {
            let destination = walker.pos + Vec2::new(dx, dy);
            let cursor =
                Vec2::new(window.width() * 0.5, window.height() * 0.5) + Vec2::new(dx, dy) * scale;
            let clear_ground = snapshot.entities.iter().all(|entity| {
                Vec2::new(entity.x as f32, entity.y as f32).distance(destination) > 36.0
            });
            (destination.x >= 0.0
                && destination.y >= 0.0
                && destination.x < grid.world_w
                && destination.y < grid.world_h
                && !grid.is_blocked(destination.x, destination.y)
                && clear_ground
                && !capture.contains_point(cursor.x, cursor.y)
                && walker
                    .last_navigation_request
                    .is_none_or(|prior| prior.distance(destination) > 1.0))
            .then_some((
                attempted + index + 1,
                WalkClick {
                    cursor,
                    destination,
                },
            ))
        })
}

/// Assert that the production pointer system, not the scenario driver, asked
/// the walker to navigate to the cursor-derived ground point.
pub(super) fn verify_injected(world: &mut World, scenario: &mut Scenario) -> Result<bool, String> {
    let Some(click) = scenario.pending_click else {
        return Ok(true);
    };
    if !scenario.input_sent {
        return Ok(false);
    }
    let actual = world.resource::<crate::Walker>().last_navigation_request;
    if !actual.is_some_and(|point| point.distance(click.destination) <= 1.0) {
        return Err(format!(
            "native E2E synthetic ground click did not reach production pointer navigation: wanted {:.1},{:.1}, got {actual:?}",
            click.destination.x, click.destination.y
        ));
    }
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    scenario.pending_click = None;
    scenario.input_sent = false;
    eprintln!("native E2E production pointer navigation confirmed");
    Ok(true)
}

pub(super) fn has_confirmed_finish(world: &World, scenario: &Scenario) -> bool {
    let Some(start) = scenario.start.as_ref() else {
        return false;
    };
    let walker = world.resource::<crate::Walker>();
    let initial = Vec2::new(f32::from(start.x), f32::from(start.y));
    walker.last_server.distance(initial) >= 8.0
        && walker.last_server.distance(walker.pos) <= 3.0
        && !walker.run_active
        && !walker.path_waiting
        && walker.target.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui;
    use bevy_egui::egui;

    #[test]
    fn route_attempts_start_with_nearby_cardinal_targets() {
        // Arrange
        let offsets = OFFSETS;

        // Act
        let first = offsets[0];
        let second = offsets[1];

        // Assert
        assert_eq!(first, (64.0, 0.0));
        assert_eq!(second, (-64.0, 0.0));
        assert!(offsets.iter().all(|(x, y)| x.abs() + y.abs() <= 128.0));
    }

    #[test]
    fn ground_click_plan_uses_the_real_window_transform_and_avoids_actors_and_hud() {
        // Arrange
        let grid = crate::MapGrid {
            world_w: 2_000.0,
            world_h: 2_000.0,
            ..Default::default()
        };
        let walker = crate::Walker::from(xlqy_movement::Walker {
            pos: Vec2::new(1_000.0, 1_000.0),
            ..Default::default()
        });
        let window = Window {
            resolution: (800, 600).into(),
            ..Default::default()
        };
        let snapshot = ui::WorldSnapshot {
            entities: vec![ui::Entity {
                id: "npc-at-first-offset".into(),
                x: 1_064,
                y: 1_000,
                ..Default::default()
            }],
            ..Default::default()
        };
        let capture = ScreenInputCapture {
            pointer_rects: vec![egui::Rect::from_min_size(
                egui::pos2(320.0, 290.0),
                egui::vec2(30.0, 20.0),
            )],
            ..Default::default()
        };

        // Act: first offset hits an NPC; second is captured by HUD; third is ground.
        let (attempt, click) =
            choose_click(&grid, &walker, &snapshot, &capture, &window, 0).unwrap();

        // Assert
        assert_eq!(attempt, 3);
        assert_eq!(click.destination, Vec2::new(1_000.0, 1_032.0));
        assert_eq!(click.cursor, Vec2::new(400.0, 332.0));
    }
}
