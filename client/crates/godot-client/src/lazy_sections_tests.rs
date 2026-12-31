use super::*;

fn world() -> ui::WorldSnapshot {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "我".into();
    world.char.map = "杭州城".into();
    world.char.level = 10;
    world
}

fn update(
    cache: &mut SectionCache,
    world: &ui::WorldSnapshot,
    now_ms: u64,
    build: LazyBuild,
) -> Map<String, Value> {
    let model = ui::UiModel::default();
    update_snapshot(
        cache,
        now_ms + 1,
        true,
        now_ms,
        1,
        1,
        (0, 0, 0, false, 0, false, 0),
        "",
        ConnStatus::Live,
        &xlqy_app::SessionState::default(),
        world,
        &model,
        &Walker::default(),
        &MapGrid::default(),
        None,
        &Default::default(),
        &Default::default(),
        now_ms as f64 / 1_000.0,
        &crate::mobile_commands_impl::MobileRuntimeState::default(),
        build,
    )
}

fn named(delta: &Map<String, Value>) -> Vec<&str> {
    let names = delta.get("lazy").and_then(Value::as_array);
    names
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn a_window_section_is_named_but_not_built() {
    // Arrange
    let mut cache = SectionCache::default();
    // Act
    let delta = update(&mut cache, &world(), 0, LazyBuild::None);
    // Assert
    assert_eq!(named(&delta).len(), LAZY_SECTIONS.len());
    assert!(LAZY_SECTIONS.iter().all(|name| !delta.contains_key(*name)));
    assert!(LAZY_SECTIONS
        .iter()
        .all(|name| !cache.full_map().contains_key(*name)));
}

#[test]
fn asking_for_a_section_builds_that_one() {
    // Arrange
    let mut cache = SectionCache::default();
    update(&mut cache, &world(), 0, LazyBuild::None);
    // Act
    update(&mut cache, &world(), 1, LazyBuild::Only("character"));
    // Assert
    assert!(cache.full_map()["character"].is_object());
    assert!(!cache.full_map().contains_key("bag"));
}

#[test]
fn a_changed_section_is_stale_until_asked_for_again() {
    // Arrange
    let mut cache = SectionCache::default();
    update(&mut cache, &world(), 0, LazyBuild::All);
    let mut grown = world();
    grown.char.level = 11;
    // Act
    let delta = update(&mut cache, &grown, 1, LazyBuild::None);
    // Assert
    assert!(named(&delta).contains(&"character"));
    assert!(!cache.full_map().contains_key("character"));
    let for_ui = cache.full_for_ui();
    assert!(named(&for_ui).contains(&"character"));
}

#[test]
fn the_minimap_sends_its_places_once() {
    // Arrange
    let mut cache = SectionCache::default();
    let first = update(&mut cache, &world(), 0, LazyBuild::None);
    let mut moved = world();
    moved.char.x += 400;
    // Act
    let second = update(&mut cache, &moved, 300, LazyBuild::None);
    // Assert
    assert!(first["minimap"]["npcs"].is_array());
    assert_eq!(second["minimap"]["heroX"], 400.0);
    assert!(second["minimap"].get("npcs").is_none());
    assert!(cache.full_map()["minimap"]["npcs"].is_array());
    assert_eq!(cache.full_map()["minimap"]["heroX"], 400.0);
}

#[test]
fn nothing_new_sends_nothing() {
    // Arrange
    let mut cache = SectionCache::default();
    update(&mut cache, &world(), 0, LazyBuild::None);
    // Act
    let delta = update(&mut cache, &world(), 300, LazyBuild::None);
    // Assert: rev, inGame, conn, reconnectMsg.
    assert_eq!(delta.len(), 4, "{delta:?}");
}
