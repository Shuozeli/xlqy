use std::time::{Duration, Instant};

use super::super::near_refresh_traffic_tests::production_world;
use super::super::{decision_tick_in, elite_tide, World, PUBLIC_MAP_IDLE_EVICT_SECS};
use xlqy3_shared::models::{EntityKind, EntityState, NpcInstance, NpcTemplate};

const TIDE_MAP: &str = "桐柏山";
const TEN_MINUTES: u32 = 600;

/// The world with one map, just entered by its first player.
struct Fixture {
    world: World,
    map: &'static str,
    now_ms: u64,
}

impl Fixture {
    fn new(map: &'static str) -> Self {
        Self::at(map, tide_window(false))
    }

    fn at(map: &'static str, now_ms: u64) -> Self {
        let mut world = production_world(&[map]);
        let shell = world.maps.get_mut(map).unwrap();
        shell.set_npcs(Vec::new());
        shell.populated = false;
        let mut fixture = Self { world, map, now_ms };
        fixture.wait(0);
        fixture.enter();
        fixture
    }

    fn enter(&mut self) {
        assert!(self.world.ensure_map_populated(self.map));
    }

    /// The last player leaves; the map unloads when it was idle long enough.
    fn leave_until_unloaded(&mut self) {
        let start = Instant::now();
        self.world.evict_idle_public_maps(start);
        self.wait(PUBLIC_MAP_IDLE_EVICT_SECS as u32);
        let idle = Duration::from_secs(PUBLIC_MAP_IDLE_EVICT_SECS);
        assert_eq!(self.world.evict_idle_public_maps(start + idle), 1);
        assert!(!self.world.maps[self.map].populated);
    }

    /// Whole ten seconds of the world's own one-second passes.
    fn wait(&mut self, secs: u32) {
        for _ in 0..secs / 10 {
            self.now_ms += 10_000;
            self.set_clock();
            for _ in 0..10 {
                decision_tick_in(&mut self.world);
            }
        }
        self.set_clock();
    }

    fn set_clock(&mut self) {
        let clock = engine_clock::controlled_clock_start_paused(Some(self.now_ms));
        self.world.set_simulation_clock(clock);
    }

    /// Kills the first monster that `is` names, the way a lethal hit does.
    fn kill(&mut self, is: impl Fn(&NpcTemplate) -> bool) -> String {
        let npcs = &mut self.world.maps.get_mut(self.map).unwrap().npcs;
        let npc = npcs
            .iter_mut()
            .find(|npc| npc.is_alive() && is(&npc.template))
            .unwrap();
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = npc.template.respawn_secs;
        npc.spawn_id.clone()
    }

    fn all(&self, spawn_id: &str) -> Vec<&NpcInstance> {
        let npcs = &self.world.maps[self.map].npcs;
        npcs.iter().filter(|npc| npc.spawn_id == spawn_id).collect()
    }

    /// Whether the one monster of this place is dead.
    fn is_dead(&self, spawn_id: &str) -> bool {
        let found = self.all(spawn_id);
        assert_eq!(found.len(), 1, "{spawn_id} is on its map once");
        found[0].state == EntityState::Dead
    }

    fn spawn_ids(&self) -> Vec<String> {
        let npcs = &self.world.maps[self.map].npcs;
        let mut ids: Vec<_> = npcs.iter().map(|npc| npc.spawn_id.clone()).collect();
        ids.sort();
        ids
    }
}

/// A moment at which the tide of [`TIDE_MAP`] begins, or another map's does.
fn tide_window(on_map: bool) -> u64 {
    let mut starts = (20_000..21_000).map(|index| index * 90 * 60_000);
    let on = |start: &u64| elite_tide::current(*start).is_map_active(TIDE_MAP) == on_map;
    starts.find(on).unwrap()
}

/// 泰山's own boss: it rests three hours.
fn is_boss_of_tai_shan(template: &NpcTemplate) -> bool {
    template.name == "邪眼山神"
}

#[test]
fn a_dead_boss_does_not_come_back_with_its_map() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let boss = fixture.kill(is_boss_of_tai_shan);
    fixture.leave_until_unloaded();
    fixture.wait(TEN_MINUTES);

    // Act
    fixture.enter();

    // Assert: 5 and 10 of its 180 minutes are over.
    assert!(fixture.is_dead(&boss));
    assert_eq!(fixture.all(&boss)[0].relive_timer, 165 * 60);
}

#[test]
fn a_boss_stands_again_on_time_after_its_map_was_unloaded() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let boss = fixture.kill(is_boss_of_tai_shan);
    fixture.leave_until_unloaded();
    fixture.enter();

    // Act
    fixture.wait(175 * 60 - 10);
    let before = fixture.is_dead(&boss);
    fixture.wait(10);

    // Assert
    assert!(before);
    assert!(!fixture.is_dead(&boss));
    assert_eq!(
        fixture.all(&boss)[0].hp,
        fixture.all(&boss)[0].template.life_max
    );
}

#[test]
fn a_boss_that_rested_long_enough_awaits_the_next_visitor() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let everything = fixture.spawn_ids();
    let boss = fixture.kill(is_boss_of_tai_shan);
    fixture.leave_until_unloaded();
    fixture.wait(175 * 60);

    // Act
    let left_in_memory = fixture.world.maps["泰山"].npcs.len();
    fixture.enter();

    // Assert
    assert_eq!(left_in_memory, 0);
    assert!(!fixture.is_dead(&boss));
    assert_eq!(fixture.spawn_ids(), everything);
}

#[test]
fn coming_and_going_changes_neither_the_clock_nor_the_monsters() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let everything = fixture.spawn_ids();
    let boss = fixture.kill(is_boss_of_tai_shan);

    for visit in 1..=5 {
        // Act
        fixture.leave_until_unloaded();
        fixture.wait(TEN_MINUTES);
        fixture.enter();

        // Assert
        assert!(fixture.is_dead(&boss), "visit {visit}");
        assert_eq!(fixture.all(&boss)[0].relive_timer, (180 - 15 * visit) * 60);
        assert_eq!(fixture.spawn_ids(), everything);
    }
}

#[test]
fn the_living_and_the_ordinary_stand_there_for_the_next_visitor() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let boss = fixture.kill(is_boss_of_tai_shan);
    let ordinary = fixture
        .kill(|template| template.entity_kind == EntityKind::Enemy && template.respawn_secs == 60);
    fixture.leave_until_unloaded();

    // Act
    fixture.enter();

    // Assert
    assert!(!fixture.is_dead(&ordinary));
    let npcs = &fixture.world.maps["泰山"].npcs;
    let dead = npcs.iter().filter(|npc| npc.state == EntityState::Dead);
    assert_eq!(dead.map(|npc| &npc.spawn_id).collect::<Vec<_>>(), [&boss]);
}

#[test]
fn elites_and_opened_chests_stay_as_they_were_left() {
    // Arrange
    let mut fixture = Fixture::new("杭州城");
    let green = fixture.kill(|template| template.source_class == 1);
    let blue = fixture.kill(|template| template.source_class == 2);
    let map = fixture.world.maps.get_mut("杭州城").unwrap();
    let chest = map
        .npcs
        .iter_mut()
        .find(|npc| npc.template.name == "一级宝箱")
        .unwrap();
    chest.state = EntityState::Dead;
    chest.relive_timer = chest.template.respawn_secs;
    let chest = chest.spawn_id.clone();

    // Act
    fixture.leave_until_unloaded();
    fixture.enter();

    // Assert
    assert_eq!(
        [&green, &blue, &chest].map(|id| fixture.is_dead(id)),
        [true; 3]
    );
}

#[test]
fn a_dead_boss_does_not_hold_its_whole_map_in_memory() {
    // Arrange: a boss with a picture of the BOSS folder rests twelve hours.
    let mut fixture = Fixture::new(TIDE_MAP);
    let boss = fixture.kill(|template| template.chr_file.contains("BOSS"));

    // Act
    fixture.leave_until_unloaded();

    // Assert
    assert_eq!(fixture.spawn_ids(), [boss.clone()]);
    fixture.enter();
    assert!(fixture.is_dead(&boss));
}

/// Minutes until a green elite, killed at `start`, stands again while nobody
/// is on its map.
fn minutes_dead_alone(start: u64) -> u64 {
    let mut fixture = Fixture::at(TIDE_MAP, start);
    let elite = fixture.kill(|template| template.source_class == 1);
    fixture.leave_until_unloaded();
    let dead = |npc: &&NpcInstance| npc.state == EntityState::Dead;
    while fixture.all(&elite).iter().any(dead) {
        fixture.wait(10);
    }
    (fixture.now_ms - start) / 60_000
}

#[test]
fn the_tide_hastens_an_elite_on_an_unloaded_map_too() {
    // Act
    let minutes = [true, false].map(|tide| minutes_dead_alone(tide_window(tide)));

    // Assert: the same as with players on the map.
    assert_eq!(minutes, [48, 60]);
}

#[test]
fn an_event_that_loads_the_map_anew_wakes_its_dead() {
    // Arrange
    let mut fixture = Fixture::new("泰山");
    let boss = fixture.kill(is_boss_of_tai_shan);
    fixture.leave_until_unloaded();

    // Act: what a script's `LoadNpc` does.
    let data = std::sync::Arc::clone(&fixture.world.data);
    let fresh = data.source_map_npcs.instantiate_map(
        "泰山",
        &data.npc_templates,
        &data.passability,
        true,
        &mut rand::thread_rng(),
    );
    let fresh = vec![("泰山".to_string(), fresh.unwrap())];
    fixture.world.replace_source_map_npcs(fresh).unwrap();
    fixture.enter();

    // Assert
    assert!(!fixture.is_dead(&boss));
}

#[test]
fn a_dead_world_boss_waits_for_its_own_clock() {
    // Arrange
    let mut fixture = Fixture::new("洞庭湖");
    fixture.world.tick_v3_world();
    let id = fixture.kill(|template| template.name == "洞庭蛟龙");
    let bosses = fixture.world.v3.bosses.values_mut();
    bosses.for_each(|boss| boss.alive = false);
    fixture.leave_until_unloaded();
    fixture.enter();
    let early = fixture.all(&id).len();

    // Act
    let bosses = fixture.world.v3.bosses.values_mut();
    bosses.for_each(|boss| boss.alive = true);
    fixture.world.sync_v3_world_bosses_on_map("洞庭湖");

    // Assert
    assert_eq!(early, 0);
    assert!(!fixture.is_dead(&id));
}
