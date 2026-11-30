use super::super::{PassabilityMap, MAP_OBST};
use rand::{rngs::mock::StepRng, rngs::SmallRng, Rng, SeedableRng};
use std::path::Path;

#[test]
fn assistant_sample_is_not_a_passable_npc_spawn_and_does_not_retry_or_snap() {
    // Arrange: every cell is blocked and inside the city.
    let mut maps = PassabilityMap::new();
    maps.insert_test_map_with_city(
        "city",
        16,
        32,
        vec![MAP_OBST; 16 * 32],
        [[0, 0], [1024, 0], [1024, 1024], [0, 1024]],
    );
    let mut rng = StepRng::new(0, 0);
    // Act
    let result = maps.sample_assistant_destination("city", &mut rng);
    // Assert: a spawn sampler would loop/fail; assistant returns its first raw point.
    assert_eq!(result, Some((100, 100)));
    assert!(maps.source_city_contains("city", 100, 100));
    assert!(!maps.is_passable("city", 100, 100, false));
}

#[test]
fn exactly_one_x_and_y_draw_use_original_inclusive_bounds() {
    // Arrange
    let mut maps = PassabilityMap::new();
    maps.insert_test_map("map", 20, 40, vec![0; 800]);
    let mut actual_rng = rand::rngs::StdRng::seed_from_u64(713);
    let mut expected_rng = actual_rng.clone();
    let expected = (
        expected_rng.gen_range(100u32..=1280),
        expected_rng.gen_range(100u32..=1280),
    );
    // Act
    let actual = maps.sample_assistant_destination("map", &mut actual_rng);
    // Assert: following random draw proves no extra direction draw or resampling.
    assert_eq!(actual, Some((expected.0 as u16, expected.1 as u16)));
    assert_eq!(actual_rng.gen::<u64>(), expected_rng.gen::<u64>());
}

#[test]
fn source_random_clamps_small_map_maximum_to_minimum() {
    // Arrange
    let mut maps = PassabilityMap::new();
    maps.insert_test_map("tiny", 1, 1, vec![0]);
    let mut rng = StepRng::new(0, 0);
    // Act
    let actual = maps.sample_assistant_destination("tiny", &mut rng);
    // Assert
    assert_eq!(actual, Some((100, 100)));
}

#[test]
fn unknown_map_does_not_invent_a_playable_destination() {
    // Arrange
    let maps = PassabilityMap::new();
    let mut rng = rand::rngs::StdRng::seed_from_u64(713);
    let mut untouched = rng.clone();
    // Act
    let actual = maps.sample_assistant_destination("absent", &mut rng);
    // Assert
    assert_eq!(actual, None);
    assert_eq!(rng.gen::<u64>(), untouched.gen::<u64>());
}

#[test]
fn browser_fixture_seed_rejects_hangzhou_city_then_accepts_non_city() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let maps = PassabilityMap::load(&data);
    let mut city_rng = SmallRng::seed_from_u64(0);
    let mut non_city_rng = SmallRng::seed_from_u64(1);

    // Act
    let city = maps
        .sample_assistant_destination("杭州城", &mut city_rng)
        .unwrap();
    let non_city = maps
        .sample_assistant_destination("杭州城", &mut non_city_rng)
        .unwrap();
    let path = maps
        .find_source_path("杭州城", 17_952, 7_216, non_city.0, non_city.1, false)
        .expect("checked-in non-city destination must remain reachable");

    // Assert: the production debug seed increments once per fresh RandomMove.
    // These exact source-space points make the browser proof deterministic.
    assert_eq!(city, (12_652, 8_488));
    assert!(maps.source_city_contains("杭州城", city.0, city.1));
    assert_eq!(non_city, (9_734, 18_406));
    assert!(!maps.source_city_contains("杭州城", non_city.0, non_city.1));
    // KmMapPath caps one source plan at 1,000 steps, so the first ordinary
    // DoRun plan ends at this real intermediate checkpoint toward the raw point.
    assert_eq!(path.effective_end, (17_952, 12_976));
    assert!(!path.waypoints.is_empty());
}
