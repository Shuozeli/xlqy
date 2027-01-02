use super::super::near_refresh_traffic_tests::production_world;
use super::super::{decision_tick_in, World};
use crate::party::kept::KeptTeams;
use crate::storage_snapshot::SnapshotSink;
use xlqy3_shared::models::PlayerState;

const NOON_MS: u64 = 1_800_000_000_000;

struct Save {
    directory: std::path::PathBuf,
    url: String,
}

impl Save {
    fn new() -> Self {
        let id = uuid::Uuid::new_v4();
        let directory = std::env::temp_dir().join(format!("xlqy3-kept-teams-{id}"));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        Self { directory, url }
    }

    fn teams(&self) -> KeptTeams {
        crate::db::kept_teams::load(&self.url).unwrap()
    }
}

impl Drop for Save {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// A server on `save` at `now_ms`, with the teams of the last one.
fn server(save: &Save, now_ms: u64) -> World {
    let mut world = production_world(&[]);
    world.save_through(|rules| SnapshotSink::start(save.url.clone(), rules));
    set_clock(&mut world, now_ms);
    for name in ["甲", "乙"] {
        world.character_names.created(name);
    }
    world.bring_teams_back(save.teams());
    world
}

fn set_clock(world: &mut World, now_ms: u64) {
    world.set_simulation_clock(engine_clock::controlled_clock_start_paused(Some(now_ms)));
}

async fn written(world: &World) {
    let saves = world.snapshot_sink.as_ref().unwrap();
    saves.sink().flush().await.unwrap();
}

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        ..PlayerState::default()
    }
}

fn make_team(world: &mut World) {
    world.parties.create(&player("甲")).unwrap();
    world.parties.accept_invite("甲", &player("乙")).unwrap();
}

#[tokio::test]
async fn an_orderly_stop_hands_the_teams_to_the_next_server() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);

    // Act
    world.restarting = true;
    world.save_teams_for_the_next_server();
    written(&world).await;
    let next = server(&save, NOON_MS + 5_000);

    // Assert
    assert!(next.parties.is_absent("甲") && next.parties.is_absent("乙"));
}

#[tokio::test]
async fn after_a_crash_the_teams_of_the_last_second_are_there() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);

    // Act
    decision_tick_in(&mut world);
    written(&world).await;
    let next = server(&save, NOON_MS + 5_000);

    // Assert
    assert!(next.parties.is_absent("甲") && next.parties.is_absent("乙"));
}

#[tokio::test]
async fn teams_outlive_a_long_stop() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);
    world.save_teams_for_the_next_server();
    written(&world).await;

    // Act
    let next = server(&save, NOON_MS + 24 * 3_600_000);

    // Assert
    assert!(next.parties.is_absent("甲") && next.parties.is_absent("乙"));
}

#[tokio::test]
async fn how_long_a_team_was_empty_is_in_the_save() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);

    // Act
    world.parties.go_offline("甲").unwrap();
    world.parties.go_offline("乙").unwrap();
    decision_tick_in(&mut world);
    written(&world).await;

    // Assert
    assert_eq!(save.teams().teams[0].empty_since_ms, Some(NOON_MS));
}

#[tokio::test]
async fn a_team_that_is_no_more_does_not_come_back() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);
    decision_tick_in(&mut world);

    // Act
    world.parties.leave("甲").unwrap();
    world.parties.leave("乙").unwrap();
    decision_tick_in(&mut world);
    written(&world).await;

    // Assert
    assert!(save.teams().teams.is_empty());
}

#[tokio::test]
async fn while_everybody_leaves_for_a_restart_the_saved_teams_stay() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    make_team(&mut world);
    world.restarting = true;
    world.save_teams_for_the_next_server();

    // Act
    world.parties.leave("甲").unwrap();
    decision_tick_in(&mut world);
    written(&world).await;

    // Assert
    assert_eq!(save.teams().teams[0].members.len(), 2);
}

#[tokio::test]
async fn a_killed_boss_is_saved_with_what_its_killer_won() {
    // Arrange
    let save = Save::new();
    let mut world = server(&save, NOON_MS);
    world.tick_v3_world();
    let living = |save: &Save| {
        let kept = crate::db::kept_bosses::load(&save.url).unwrap();
        kept.bosses.iter().filter(|boss| boss.alive).count()
    };
    world.save_v3_changes();
    written(&world).await;
    let before = living(&save);
    let all = world.v3.bosses.values().filter(|boss| boss.alive).count();

    // Act
    let mut rng = rand::thread_rng();
    let items_cat = std::sync::Arc::clone(&world.data);
    world.v3.settle_live_world_boss_kill(
        "boss_wudang",
        "武当魔尊",
        &[("甲".to_owned(), 5)],
        &|_| None,
        &items_cat.items,
        NOON_MS + 1,
        &mut rng,
    );
    world.save_v3_changes();
    written(&world).await;

    // Assert
    assert_eq!((before, living(&save)), (all, all - 1));
}
