use super::frame_urls;
use crate::ui::Entity;
use xlqy_core::{Sprite, SpriteAction};

fn mantis(id: &str, base: &str, x: i64) -> Entity {
    Entity {
        id: id.into(),
        kind: "enemy".into(),
        hp: 84,
        state: 1,
        x,
        sprite: Some(Sprite {
            frame_base: format!("sprite/enemies/{base}stand"),
            fw: 240.0,
            fh: 180.0,
            frames: 10,
            dirs: 8,
            frame_ms: 160,
            actions: ["跑步", "攻击", "死亡"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| SpriteAction {
                    name: name.into(),
                    frame_base: format!("sprite/enemies/{base}a{i}"),
                    frames: 10,
                    dirs: 8,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Package frame keys carry the action in the source frame base (`{base}a{i}`).
fn is_action(url: &str, action: &str) -> bool {
    let index = ["跑步", "攻击", "死亡"]
        .iter()
        .position(|name| *name == action)
        .unwrap();
    url.contains(&format!("a{index}/"))
}

#[test]
fn idle_source_actor_prepares_four_complete_clips_in_all_directions() {
    // Arrange
    let actor = mantis("one", "033", 10);
    // Act
    let urls = frame_urls(&[actor], (0.0, 0.0), &[], 0.0);
    // Assert
    assert_eq!(urls.len(), 320);
    assert_eq!(urls.iter().filter(|url| is_action(url, "跑步")).count(), 80);
    assert_eq!(urls.iter().filter(|url| is_action(url, "攻击")).count(), 80);
    assert!(urls.iter().any(|url| url.contains("a2/7/9/")));
}

#[test]
fn source_320x240_actor_prepares_attack_before_first_combat_transition() {
    // Arrange: the real 玄灵兽 descriptor, not the smaller mantis fixture.
    let mut actor = mantis("one", "xuanling", 10);
    actor.sprite.as_mut().unwrap().fw = 320.0;
    actor.sprite.as_mut().unwrap().fh = 240.0;
    // Act
    let urls = frame_urls(&[actor], (0.0, 0.0), &[], 0.0);
    // Assert
    assert_eq!(urls.len(), 320);
    assert_eq!(urls.iter().filter(|u| is_action(u, "攻击")).count(), 80);
    assert_eq!(urls.iter().filter(|u| is_action(u, "死亡")).count(), 80);
}

#[test]
fn pet_and_enemy_keep_all_source_actions_when_nearest_order_changes() {
    // Arrange: actual tiger + trial-beast geometry from the failing browser trace.
    let mut pet = mantis("pet", "tiger", 10);
    pet.kind = "pet".into();
    let enemy = mantis("enemy", "xuanling", 200);
    let mut actors = [pet, enemy];
    for actor in &mut actors {
        let sprite = actor.sprite.as_mut().unwrap();
        sprite.fw = 320.0;
        sprite.fh = 240.0;
    }
    // Act: move the owner past the actors without changing either descriptor.
    let first = frame_urls(&actors, (0.0, 0.0), &[], 0.0);
    let second = frame_urls(&actors, (250.0, 0.0), &[], 0.0);
    // Assert: full direction groups for both identities, not just standing icons.
    assert_eq!(first.len(), 640);
    assert_eq!(second.len(), 640);
    assert!(first.iter().all(|url| second.contains(url)));
    for base in ["tiger", "xuanling"] {
        for action in ["跑步", "攻击", "死亡"] {
            assert_eq!(
                first
                    .iter()
                    .filter(|url| url.contains(base) && is_action(url, action))
                    .count(),
                80
            );
        }
    }
}

#[test]
fn shared_visual_aliases_do_not_multiply_image_leases() {
    // Arrange
    let actors = [mantis("one", "033", 10), mantis("two", "033", 20)];
    // Act
    let urls = frame_urls(&actors, (0.0, 0.0), &[], 0.0);
    // Assert
    assert_eq!(urls.len(), 320);
}

#[test]
fn death_keeps_the_prepared_death_clip_until_the_corpse_leaves() {
    // Arrange
    let mut actor = mantis("one", "033", 10);
    let alive = frame_urls(&[actor.clone()], (0.0, 0.0), &[], 0.0);
    actor.hp = 0;
    actor.state = 8;
    // Act
    let dead = frame_urls(&[actor], (0.0, 0.0), &[], 0.0);
    // Assert
    assert_eq!(dead.len(), 80);
    assert!(dead
        .iter()
        .all(|url| is_action(url, "死亡") && alive.contains(url)));
}

#[test]
fn nearest_actor_wins_bounded_pixel_budget_without_partial_clips() {
    // Arrange
    let actors = [
        mantis("furthest", "furthest", 2000),
        mantis("far", "far", 1000),
        mantis("middle", "middle", 100),
        mantis("near", "near", 10),
    ];
    // Act
    let urls = frame_urls(&actors, (0.0, 0.0), &[], 0.0);
    // Assert
    assert_eq!(urls.len(), 960);
    for (base, count) in [
        ("near", 320),
        ("middle", 320),
        ("far", 320),
        ("furthest", 0),
    ] {
        let expected = format!("xlqy://generated/sprite/enemies/{base}");
        assert_eq!(
            urls.iter().filter(|u| u.starts_with(&expected)).count(),
            count
        );
    }
    assert!(urls.len() * 240 * 180 <= 48 * 1024 * 1024);
    assert!(urls.len() <= 1024);
}

#[test]
fn large_actor_pool_stops_at_pixel_budget_even_below_image_limit() {
    // Arrange
    let mut actors = [
        mantis("near", "near", 10),
        mantis("middle", "middle", 100),
        mantis("far", "far", 1000),
    ];
    for actor in &mut actors {
        let sprite = actor.sprite.as_mut().unwrap();
        sprite.fw = 320.0;
        sprite.fh = 240.0;
    }
    // Act
    let urls = frame_urls(&actors, (0.0, 0.0), &[], 0.0);
    // Assert: no partial far clip and no silent budget growth for a third actor.
    assert_eq!(urls.len(), 640);
    assert!(urls.len() * 320 * 240 <= 48 * 1024 * 1024);
    assert!(!urls.iter().any(|url| url.contains("/enemies/far")));
}

#[test]
fn no_speculative_requests_for_dead_friendly_or_malformed_actors() {
    for mutation in 0..4 {
        // Arrange
        let mut actor = mantis("one", "033", 10);
        match mutation {
            0 => actor.hp = 0,
            1 => actor.kind = "npc".into(),
            2 => actor.sprite.as_mut().unwrap().fw = f32::NAN,
            _ => actor.sprite.as_mut().unwrap().fw = 100_000.0,
        }
        // Act
        let urls = frame_urls(&[actor], (0.0, 0.0), &[], 0.0);
        // Assert
        assert!(urls.is_empty());
    }
}

#[test]
fn the_fifty_percent_view_prewarms_actors_across_the_whole_clamped_view() {
    // Arrange: a hero at x=100 by the map's west edge sees x 0..1600 at 50%,
    // so the view (and the prefetch) is centred on the camera at x=800.
    let view = crate::movement_sync::WorldView::for_map(0.5, 8_000.0, 6_000.0);
    let camera = view.camera_center(bevy::prelude::Vec2::new(100.0, 600.0), 8_000.0, 6_000.0);
    let origin = super::ViewOrigin::around(camera, view);
    let mut far_inside = mantis("far-inside", "033", 1_590);
    let mut outside = mantis("outside", "033", 1_610);
    far_inside.y = 600;
    outside.y = 600;

    // Act
    let seen = [origin.sees(&far_inside), origin.sees(&outside)];

    // Assert
    assert_eq!(camera.x, 800.0);
    assert_eq!(seen, [true, false]);
}
