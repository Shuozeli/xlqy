use bevy::prelude::Vec2;

use super::draw::{all_paths, glyph_path, DIGIT_SIZE, LABEL_SIZE};
use super::model::*;

fn floater(value: i64, label: bool) -> Floater {
    Floater {
        value,
        kind: ACTOR_DAMAGE,
        label,
        critical: false,
        origin: Vec2::new(100.0, 200.0),
        age: 0.0,
    }
}

#[test]
fn first_sighting_of_an_actor_shows_no_number() {
    // Arrange
    let mut state = HurtState::default();

    // Act
    state.observe_life("entity/npc/1", 100, Owner::Monster, Vec2::ZERO, None);

    // Assert
    assert!(state.floaters.is_empty());
}

#[test]
fn monster_life_drop_shows_the_lost_amount_in_digit_set_four() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("entity/npc/1", 100, Owner::Monster, Vec2::ZERO, None);

    // Act
    state.observe_life(
        "entity/npc/1",
        63,
        Owner::Monster,
        Vec2::new(5.0, 6.0),
        None,
    );

    // Assert
    let number = &state.floaters[0];
    assert_eq!(
        (number.value, number.kind, number.label),
        (37, ACTOR_DAMAGE, false)
    );
    assert_eq!(number.origin.y, 6.0);
}

#[test]
fn x_is_offset_by_zero_to_fifteen_pixels() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("a", 1_000, Owner::Monster, Vec2::ZERO, None);

    // Act
    for life in (0..64).rev() {
        state.observe_life(
            "a",
            life * 10 + 5,
            Owner::Monster,
            Vec2::new(50.0, 0.0),
            None,
        );
    }

    // Assert
    let offsets: std::collections::BTreeSet<i32> = state
        .floaters
        .iter()
        .map(|number| (number.origin.x - 50.0) as i32)
        .collect();
    assert!(offsets.iter().all(|offset| (0..=15).contains(offset)));
    assert!(offsets.len() > 4, "{offsets:?}");
}

#[test]
fn digit_set_follows_the_receive_handlers() {
    // Arrange
    let cases = [
        (Owner::Local, 20, false),
        (Owner::Local, 1, false),
        (Owner::Actor, 20, false),
        (Owner::Actor, 1, false),
        (Owner::Monster, 20, false),
        (Owner::Monster, 1, false),
        (Owner::Monster, 1, true),
    ];

    // Act
    let kinds = cases.map(|(owner, lost, killed)| damage_kind(owner, lost, killed));

    // Assert
    assert_eq!(
        kinds,
        [
            LOCAL_DAMAGE,
            ONE_POINT,
            ACTOR_DAMAGE,
            ONE_POINT,
            ACTOR_DAMAGE,
            ONE_POINT,
            ACTOR_DAMAGE
        ]
    );
}

#[test]
fn killing_blow_shows_only_the_life_that_was_left() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("entity/npc/1", 20, Owner::Monster, Vec2::ZERO, None);

    // Act
    state.observe_life("entity/npc/1", 0, Owner::Monster, Vec2::ZERO, None);

    // Assert
    assert_eq!(
        (state.floaters[0].value, state.floaters[0].kind),
        (20, ACTOR_DAMAGE)
    );
}

#[test]
fn healing_shows_no_damage_number() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("player.local", 50, Owner::Local, Vec2::ZERO, None);

    // Act
    state.observe_life("player.local", 80, Owner::Local, Vec2::ZERO, None);

    // Assert
    assert!(state.floaters.is_empty());
}

#[test]
fn experience_gain_of_ten_adds_a_labelled_set_three_number() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_exp(100, Vec2::ZERO);
    state.observe_exp(109, Vec2::ZERO);

    // Act
    state.observe_exp(119, Vec2::new(10.0, 20.0));

    // Assert
    assert_eq!(state.floaters.len(), 1);
    let number = &state.floaters[0];
    assert_eq!(
        (number.value, number.kind, number.label),
        (10, EXPERIENCE, true)
    );
}

#[test]
fn digits_are_ten_pixels_apart_and_centred_seven_pixels_left() {
    // Arrange
    let number = floater(375, false);

    // Act
    let glyphs = layout(&number, 4.0);

    // Assert: W = 30, X = 100 - 15 - 7, Y = 200 - 4.
    let placed: Vec<(Option<u8>, f32, f32)> = glyphs
        .iter()
        .map(|glyph| (glyph.frame, glyph.top_left.x, glyph.top_left.y))
        .collect();
    assert_eq!(
        placed,
        vec![
            (Some(3), 78.0, 196.0),
            (Some(7), 88.0, 196.0),
            (Some(5), 98.0, 196.0)
        ]
    );
}

#[test]
fn experience_label_follows_the_digits_lower_down() {
    // Arrange
    let number = floater(12, true);

    // Act
    let glyphs = layout(&number, 0.0);

    // Assert: W = 20, X = 100 - 10 - 7 - 10, Y = 200 + 80.
    assert_eq!(glyphs[0].top_left, Vec2::new(73.0, 280.0));
    assert_eq!(glyphs[1].top_left, Vec2::new(83.0, 280.0));
    assert_eq!(
        (glyphs[2].frame, glyphs[2].top_left),
        (None, Vec2::new(93.0, 278.0))
    );
}

#[test]
fn number_rises_fully_opaque_then_fades_out_over_thirty_two_steps() {
    // Arrange / Act
    let start = motion(0.0);
    let risen = motion(16.0 * 0.04);
    let fading = motion(30.0 * 0.04);
    let gone = motion(LIFETIME_SECONDS);

    // Assert
    assert_eq!(start, (0.0, 1.0));
    assert_eq!(risen, (16.0, 31.0 / 32.0));
    assert!(fading.1 < risen.1);
    assert_eq!(gone.1, 0.0);
}

#[test]
fn faded_numbers_are_deleted() {
    // Arrange
    let mut state = HurtState::default();
    state.floaters.push(floater(5, false));

    // Act
    state.advance(LIFETIME_SECONDS);

    // Assert
    assert!(state.floaters.is_empty());
}

#[test]
fn glyphs_use_the_exported_digit_set_and_label_images() {
    // Arrange
    let digit = Glyph {
        kind: ONE_POINT,
        frame: Some(1),
        top_left: Vec2::ZERO,
    };
    let label = Glyph {
        frame: None,
        ..digit
    };

    // Act
    let paths = [glyph_path(&digit), glyph_path(&label)];

    // Assert
    assert_eq!(
        paths,
        [
            "assets/ui/hurt-numbers/digits-2_f001.png".to_owned(),
            "assets/ui/hurt-numbers/exp-label_f000.png".to_owned(),
        ]
    );
}

#[test]
fn every_glyph_image_is_exported_with_its_declared_size() {
    // Arrange
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("assets/ui/hurt-numbers/manifest.json")).unwrap(),
    )
    .unwrap();

    // Act
    let declared: Vec<(String, f32, f32, usize)> = manifest["images"]
        .as_array()
        .unwrap()
        .iter()
        .map(|image| {
            (
                image["id"].as_str().unwrap().to_owned(),
                image["width"].as_f64().unwrap() as f32,
                image["height"].as_f64().unwrap() as f32,
                image["frames"].as_array().unwrap().len(),
            )
        })
        .collect();

    // Assert
    assert_eq!(manifest["schema_version"], 1);
    for (id, width, height, frames) in &declared {
        let (size, count) = if id == "exp-label" {
            (LABEL_SIZE, 1)
        } else {
            (DIGIT_SIZE, 10)
        };
        assert_eq!((Vec2::new(*width, *height), *frames), (size, count), "{id}");
    }
    assert_eq!(declared.len(), 5);
    let paths = all_paths();
    assert_eq!(paths.len(), 41);
    for path in paths {
        assert!(root.join(&path).is_file(), "{path}");
    }
}

#[test]
fn killing_blow_uses_the_server_life_before_death() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("entity/npc/1", 20, Owner::Monster, Vec2::ZERO, None);

    // Act
    state.observe_life("entity/npc/1", 0, Owner::Monster, Vec2::ZERO, Some(23));

    // Assert
    assert_eq!(
        (
            state.floaters[0].value,
            state.floaters[0].kind,
            state.floaters[0].critical
        ),
        (23, ACTOR_DAMAGE, false)
    );
}

#[test]
fn critical_hit_marks_only_the_matching_life_drop_and_expires_if_unused() {
    // Arrange
    let mut state = HurtState::default();
    state.observe_life("entity/npc/1", 500, Owner::Monster, Vec2::ZERO, None);
    state.observe_life("entity/npc/2", 500, Owner::Monster, Vec2::ZERO, None);

    // Act: mark npc/1 critical and drop its HP; subsequent hit is non-crit.
    state.mark_critical("entity/npc/1");
    state.observe_life("entity/npc/1", 300, Owner::Monster, Vec2::ZERO, None);
    state.observe_life("entity/npc/1", 200, Owner::Monster, Vec2::ZERO, None);

    // Unconsumed mark on npc/2 expires cleanly after TTL.
    state.mark_critical("entity/npc/2");
    state.advance(0.6);
    state.observe_life("entity/npc/2", 400, Owner::Monster, Vec2::ZERO, None);

    // Assert
    assert_eq!(state.floaters.len(), 3);
    assert!(state.floaters[0].critical);
    assert_eq!(state.floaters[0].value, 200);
    assert!(!state.floaters[1].critical);
    assert!(!state.floaters[2].critical);
}
