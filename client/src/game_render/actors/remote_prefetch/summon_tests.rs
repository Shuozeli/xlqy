use xlqy_core::{Entity, Sprite, SpriteAction};

/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(
    entities: &[Entity],
    origin: (f32, f32),
    summons: &[&Sprite],
    seconds: f64,
) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(entities, origin, summons, seconds))
}

/// Package sheet IDs are ASCII alphanumeric; actions get a stable suffix.
fn sheet_id(id: &str, action: &str) -> String {
    let stem: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    let suffix = match action {
        "跑步" => "run",
        "攻击" => "attack",
        "死亡" => "death",
        _ => "stand",
    };
    format!("{stem}{suffix}")
}

fn sprite(id: &str) -> Sprite {
    Sprite {
        frame_base: format!("sprite/summons/{}", sheet_id(id, "站立")),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        actions: ["跑步", "攻击", "死亡"]
            .into_iter()
            .map(|name| SpriteAction {
                name: name.into(),
                frame_base: format!("sprite/summons/{}", sheet_id(id, name)),
                frames: 10,
                dirs: 8,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn absent_summon_prepares_all_four_actions_in_all_directions() {
    // Arrange: login catalogue, no actual world entity yet.
    let planned = sprite("source-summon");
    // Act
    let urls = frame_urls(&[], (0.0, 0.0), &[&planned], 0.0);
    // Assert
    assert_eq!(urls.len(), 320);
    for action in ["站立", "跑步", "攻击", "死亡"] {
        let base = format!("sprite/summons/{}?", sheet_id("source-summon", action));
        for direction in 0..8 {
            assert_eq!(
                urls.iter()
                    .filter(|url| url.contains(&base) && url.contains(&format!("d={direction}&")))
                    .count(),
                10
            );
        }
    }
}

#[test]
fn corpse_phase_keeps_living_clips_without_duplicating_entity_urls() {
    for (kind, hp, state) in [("summon", 652, 1), ("summon", 0, 8), ("corpse", 0, 8)] {
        // Arrange
        let planned = sprite("source-summon");
        let actor = Entity {
            id: "actual-summon".into(),
            kind: kind.into(),
            hp,
            state,
            sprite: Some(planned.clone()),
            direction: 3,
            ..Default::default()
        };
        // Act
        let urls = frame_urls(&[actor], (0.0, 0.0), &[&planned, &planned], 0.0);
        // Assert: retained URLs equal the complete absent-summon warm set.
        let unique: std::collections::HashSet<_> = urls.iter().collect();
        assert_eq!(unique.len(), 320);
        assert_eq!(urls.len(), 320);
        assert!(frame_urls(&[], (0.0, 0.0), &[&planned], 0.0)
            .iter()
            .all(|url| unique.contains(url)));
    }
}

#[test]
fn speculative_summon_cannot_starve_visible_current_direction_clips() {
    // Arrange: crowded screen, plus ten distinct bound summon descriptors.
    let actors: Vec<_> = (0..10)
        .map(|i| Entity {
            id: format!("actor{i}"),
            kind: "enemy".into(),
            hp: 100,
            direction: 3,
            x: i * 20,
            sprite: Some(sprite(&format!("actor{i}"))),
            ..Default::default()
        })
        .collect();
    let planned: Vec<_> = (0..10).map(|i| sprite(&format!("planned{i}"))).collect();
    // Act
    let urls = frame_urls(
        &actors,
        (0.0, 0.0),
        &planned.iter().collect::<Vec<_>>(),
        0.0,
    );
    // Assert
    for i in 0..10 {
        assert_eq!(
            urls.iter()
                .filter(
                    |url| url.contains(&format!("sprite/summons/actor{i}")) && url.contains("d=3&")
                )
                .count(),
            40
        );
    }
    assert!(urls.len() <= 1024);
    assert!(urls.len() * 320 * 240 <= 48 * 1024 * 1024);
}
