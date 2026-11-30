use super::sheet_urls;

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
use crate::ui::Entity;
use xlqy_core::{Sprite, SpriteAction};

fn actor(id: &str, x: i64, large: bool) -> Entity {
    let (cell_width, cell_height, frames): (u32, u32, u32) =
        if large { (320, 240, 10) } else { (240, 180, 9) };
    Entity {
        id: id.into(),
        kind: if large { "pet" } else { "enemy" }.into(),
        hp: 21000,
        hp_max: 21000,
        state: 1,
        x,
        direction: 3,
        sprite: Some(Sprite {
            frame_base: format!("sprite/enemies/{}", sheet_id(id, "站立")),
            fw: if large { 320.0 } else { 240.0 },
            fh: if large { 240.0 } else { 180.0 },
            frames: i64::from(frames),
            dirs: 8,
            frame_ms: 160,
            sheet_width: cell_width * frames,
            sheet_height: cell_height * 8,
            cell_width,
            cell_height,
            actions: ["跑步", "攻击", "死亡"]
                .into_iter()
                .map(|name| SpriteAction {
                    name: name.into(),
                    frame_base: format!("sprite/enemies/{}", sheet_id(id, name)),
                    frames: i64::from(frames),
                    frame_ms: 80,
                    dirs: 8,
                    sheet_width: cell_width * frames,
                    sheet_height: cell_height * 8,
                    cell_width,
                    cell_height,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn pet_summon_and_hedgehog_keep_every_visible_attack_direction_in_budget() {
    // Arrange: source geometry and proximity from the eight failed browser rows.
    let mut summon = actor("summon", 90, true);
    summon.kind = "summon".into();
    let actors = [
        actor("pet", 80, true),
        summon,
        actor("hedgehog", 160, false),
    ];
    // Act
    let urls = frame_urls(&actors, (0.0, 0.0), &[], 0.0);
    // Assert: the enemy may turn before its first attack, not only face d3.
    for id in ["pet", "summon", "hedgehog"] {
        let frames = if id == "hedgehog" { 9 } else { 10 };
        assert_eq!(
            urls.iter()
                .filter(|u| u.contains(&format!("sprite/enemies/{id}attack?")))
                .count(),
            frames * 8
        );
        assert!(urls
            .iter()
            .any(|u| u.contains(&format!("sprite/enemies/{id}death?")) && u.contains("d=3&f=0&")));
    }
    let pixels: usize = urls
        .iter()
        .map(|u| {
            if u.contains("hedgehog") {
                240 * 180
            } else {
                320 * 240
            }
        })
        .sum();
    assert!(pixels <= 48 * 1024 * 1024);
    assert!(urls.len() <= 1024);
}

#[test]
fn every_visible_actor_gets_current_direction_before_one_actor_takes_all_clips() {
    // Arrange: ten unique large actors cannot all have 320-frame full sets.
    let actors: Vec<_> = (0..10)
        .map(|i| actor(&format!("actor{i}"), i * 20, true))
        .collect();
    // Act
    let urls = frame_urls(&actors, (0.0, 0.0), &[], 0.0);

    // Assert: admit whole current-direction clips for each, never just a frame.
    for i in 0..10 {
        assert_eq!(
            urls.iter()
                .filter(|u| u.contains(&format!("sprite/enemies/actor{i}")) && u.contains("d=3&"))
                .count(),
            40
        );
    }
    assert!(urls.len() * 320 * 240 <= 48 * 1024 * 1024);
}

#[test]
fn active_enemy_current_frame_precedes_an_idle_pet_request_queue() {
    // Arrange
    let mut pet = actor("pet", 10, true);
    pet.kind = "pet".into();
    let mut enemy = actor("enemy", 20, true);
    enemy.state = 2;

    // Act: 560 ms selects frame 7 of the 80 ms run clip.
    let urls = frame_urls(&[pet, enemy], (0.0, 0.0), &[], 0.56);

    // Assert
    assert!(urls[0].contains("sprite/enemies/enemyrun?"));
    assert!(urls[0].contains("d=3&f=7&"));
    assert!(urls[..10]
        .iter()
        .all(|url| url.contains("sprite/enemies/enemyrun?")));
}

#[test]
fn enemy_run_sheet_prewarms_before_idle_pet_atlases() {
    // Arrange
    let mut pet = actor("pet", 10, true);
    pet.kind = "pet".into();
    pet.sprite.as_mut().unwrap().actions[0].frame_base = "sprite/pets/petrun123".into();
    let mut enemy = actor("enemy", 20, true);
    enemy.kind = "enemy".into();
    enemy.sprite.as_mut().unwrap().actions[0].frame_base = "sprite/enemies/enemyrun123".into();

    // Act
    let urls = sheet_urls(&[pet, enemy], (0.0, 0.0));

    // Assert
    assert!(urls
        .first()
        .expect("typed eligible enemy run sheet must lead the prewarm queue")
        .ends_with("sheet/enemies/enemyrun123.png"));
    assert!(urls.iter().any(|url| url.ends_with("sheet/pets/petrun123.png")));
}

#[test]
fn prefetch_does_not_deduplicate_same_stem_enemy_and_pet_from_different_sources() {
    // Arrange: these two production source categories may reuse a sheet stem.
    let id = "00baff85d5a8acab5b70";
    let mut enemy = actor("enemy", 10, true);
    enemy.kind = "enemy".into();
    let enemy_sprite = enemy.sprite.as_mut().unwrap();
    enemy_sprite.frame_base = format!("sprite/enemies/{id}");
    enemy_sprite.actions[0].frame_base = format!("sprite/enemies/{id}");
    let mut pet = actor("pet", 20, true);
    pet.kind = "pet".into();
    let pet_sprite = pet.sprite.as_mut().unwrap();
    pet_sprite.frame_base = format!("sprite/pets/{id}");
    pet_sprite.actions[0].frame_base = format!("sprite/pets/{id}");

    // Act
    let urls = sheet_urls(&[enemy, pet], (0.0, 0.0));

    // Assert
    assert_eq!(urls.len(), 2);
    assert!(urls
        .iter()
        .any(|url| url.ends_with("sheet/enemies/00baff85d5a8acab5b70.png")));
    assert!(urls
        .iter()
        .any(|url| url.ends_with("sheet/pets/00baff85d5a8acab5b70.png")));
}

#[test]
fn idle_pet_does_not_retain_inactive_attack_or_death_atlases() {
    // Arrange: a normally equipped starter pet is the only eligible remote actor.
    let mut pet = actor("starterpet", 10, true);
    pet.kind = "pet".into();
    let sprite = pet.sprite.as_mut().unwrap();
    sprite.frame_base = "sprite/pets/petstand123".into();
    sprite.actions[0].frame_base = "sprite/pets/petrun123".into();
    sprite.actions[1].frame_base = "sprite/pets/petattack123".into();
    sprite.actions[2].frame_base = "sprite/pets/petdeath123".into();

    // Act
    let urls = sheet_urls(&[pet], (0.0, 0.0));

    // Assert: idle and likely-next run are warm; frame fallback owns cold combat poses.
    assert_eq!(urls.len(), 2);
    assert!(urls
        .iter()
        .any(|url| url.ends_with("sheet/pets/petstand123.png")));
    assert!(urls.iter().any(|url| url.ends_with("sheet/pets/petrun123.png")));
    assert!(!urls
        .iter()
        .any(|url| url.ends_with("sheet/pets/petattack123.png")));
    assert!(!urls
        .iter()
        .any(|url| url.ends_with("sheet/pets/petdeath123.png")));
}

#[test]
fn active_attack_atlas_leads_without_speculative_death_atlas() {
    // Arrange
    let mut enemy = actor("attackingenemy", 20, true);
    enemy.kind = "enemy".into();
    enemy.state = 7;
    let sprite = enemy.sprite.as_mut().unwrap();
    sprite.frame_base = "sprite/enemies/enemystand123".into();
    sprite.actions[0].frame_base = "sprite/enemies/enemyrun123".into();
    sprite.actions[1].frame_base = "sprite/enemies/enemyattack123".into();
    sprite.actions[2].frame_base = "sprite/enemies/enemydeath123".into();

    // Act
    let urls = sheet_urls(&[enemy], (0.0, 0.0));

    // Assert
    assert!(urls
        .first()
        .expect("active attack sheet")
        .ends_with("sheet/enemies/enemyattack123.png"));
    assert!(!urls
        .iter()
        .any(|url| url.ends_with("sheet/enemies/enemydeath123.png")));
}

#[test]
fn low_health_enemy_prewarms_death_atlas_before_idle_transitions() {
    // Arrange: the deterministic Animal070 browser fixture reaches this exact
    // near-death state before its final hit. The source death clip advances
    // every 80 ms, faster than a cold atlas can always fetch and decode.
    let mut enemy = actor("neardeathenemy", 20, true);
    enemy.kind = "enemy".into();
    enemy.hp = 1;
    enemy.hp_max = 242;
    let sprite = enemy.sprite.as_mut().unwrap();
    sprite.frame_base = "sprite/enemies/enemystand123".into();
    sprite.actions[0].frame_base = "sprite/enemies/enemyrun123".into();
    sprite.actions[1].frame_base = "sprite/enemies/enemyattack123".into();
    sprite.actions[2].frame_base = "sprite/enemies/enemydeath123".into();

    // Act
    let urls = sheet_urls(&[enemy], (0.0, 0.0));

    // Assert: death is first because an idle one-hit enemy can transition
    // directly to it; ordinary idle/run atlases remain prepared afterwards.
    assert!(urls
        .first()
        .expect("near-death enemy must have a prewarm plan")
        .ends_with("sheet/enemies/enemydeath123.png"));
    assert!(urls
        .iter()
        .any(|url| url.ends_with("sheet/enemies/enemyrun123.png")));
    assert!(urls
        .iter()
        .any(|url| url.ends_with("sheet/enemies/enemystand123.png")));
}

#[test]
fn low_health_pet_does_not_retain_speculative_death_atlas() {
    // Arrange: companion HP does not predict an imminent server-authored death
    // transition in the enemy combat lane and must not expand steady-state RAM.
    let mut pet = actor("near-death-pet", 20, true);
    pet.kind = "pet".into();
    pet.hp = 1;
    pet.hp_max = 242;
    pet.sprite.as_mut().unwrap().actions[2].frame_base = "sprite/pets/petdeath123".into();

    // Act
    let urls = sheet_urls(&[pet], (0.0, 0.0));

    // Assert
    assert!(!urls
        .iter()
        .any(|url| url.ends_with("sheet/pets/petdeath123.png")));
}

#[test]
fn oversized_eighty_frame_enemy_prepares_the_complete_active_clip() {
    // Arrange: exact geometry of the source trial formations. Their
    // 25,600-pixel-wide atlas cannot be uploaded directly, so the compatibility
    // frame path is the only way to avoid a cold-action rendering gap.
    let mut enemy = actor("trial-formation", 20, true);
    enemy.kind = "enemy".into();
    enemy.state = 13;
    let sprite = enemy.sprite.as_mut().unwrap();
    sprite.dirs = 1;
    sprite.frames = 80;
    sprite.sheet_width = 25_600;
    sprite.sheet_height = 240;
    for action in &mut sprite.actions {
        action.dirs = 1;
        action.frames = 80;
        action.sheet_width = 25_600;
        action.sheet_height = 240;
    }

    // Act: 3,280 ms selects attack frame 41, matching the browser failure.
    let urls = frame_urls(&[enemy], (0.0, 0.0), &[], 3.28);

    // Assert: the projected frame leads a complete, bounded attack clip.
    let attack = urls
        .iter()
        .filter(|url| url.contains("sprite/enemies/trialformationattack?"))
        .collect::<Vec<_>>();
    assert_eq!(attack.len(), 80);
    assert!(attack[0].contains("d=0&f=41&"));
    assert!(attack.iter().any(|url| url.contains("d=0&f=0&")));
    assert!(urls.len() <= 1024);
    assert!(urls.len() * 320 * 240 <= 48 * 1024 * 1024);
}
