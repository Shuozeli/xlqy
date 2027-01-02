//! A player's 3.0 record is read before the player enters the world, and
//! the game goes on while the database is slow.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use xlqy3_shared::models::PlayerState;

use crate::v3_service::V3RuntimeService;
use crate::world::{SharedWorld, World};

const NAME: &str = "存档测试";
const ACCOUNT: &str = "save-account";

struct SaveDirectory(PathBuf);

impl SaveDirectory {
    /// A save with the character and no 3.0 record yet.
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("xlqy-v3-record-{}", uuid::Uuid::new_v4()));
        let save = Self(path);
        crate::db::save_player(&save.url(), ACCOUNT, &hero()).unwrap();
        save
    }

    fn file(&self) -> PathBuf {
        self.0.join("save.sqlite3")
    }

    fn url(&self) -> String {
        format!("sqlite:{}", self.file().display())
    }

    /// A server that just started with this save.
    fn world(&self) -> SharedWorld {
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        let history = crate::db::load_tower_history(&self.url()).unwrap();
        world.v3 = V3RuntimeService::with_storage(history);
        let world = crate::world::share(world);
        world.save_to(&self.url());
        world
    }

    async fn login(&self, world: &SharedWorld) -> anyhow::Result<()> {
        super::v3::load_record(world, &self.url(), ACCOUNT, NAME).await
    }

    fn stored(&self) -> Option<String> {
        rusqlite::Connection::open(self.file())
            .unwrap()
            .query_row("SELECT v3 FROM characters", [], |row| row.get(0))
            .unwrap()
    }
}

impl Drop for SaveDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hero() -> PlayerState {
    PlayerState {
        name: NAME.into(),
        gold: 100,
        ..Default::default()
    }
}

/// Put `count` more 天兽令 into the 3.0 bag, as a reward does.
async fn reward(world: &SharedWorld, count: u64) {
    let v3 = &mut world.lease().await.v3;
    let record = v3.ensure_player_record(&hero());
    record.bag.add_item("天兽令", 0, count, false, vec![]);
    v3.unsaved.record(&v3.players[NAME]);
}

/// Play one session that ends with 7 天兽令 in the 3.0 bag.
async fn play_and_save(save: &SaveDirectory) {
    let world = save.world();
    save.login(&world).await.unwrap();
    reward(&world, 7).await;
    world.saves_written().await.unwrap();
}

#[tokio::test]
async fn the_record_is_back_after_a_restart() {
    // Arrange
    let save = SaveDirectory::new();
    play_and_save(&save).await;
    let world = save.world();

    // Act
    save.login(&world).await.unwrap();

    // Assert
    let v3 = &mut world.lease().await.v3;
    let count: u64 = v3
        .ensure_player_record(&hero())
        .bag
        .item_bag
        .iter()
        .filter(|i| i.name == "天兽令")
        .map(|i| i.quantity)
        .sum();
    assert_eq!(count, 7);
}

#[tokio::test]
async fn a_changed_record_is_saved_with_its_character() {
    // Arrange
    let save = SaveDirectory::new();
    let world = save.world();
    save.login(&world).await.unwrap();
    super::register_online_player(&world, ACCOUNT, &hero())
        .await
        .unwrap();

    // Act: gold and a 3.0 item change together; only the record is marked.
    {
        let world = &mut *world.lease().await;
        // As after the session's first turn.
        world.storage_revisions.insert(NAME.into(), 0);
        world.online.get_mut(NAME).unwrap().gold = 40;
        let record = world.v3.ensure_player_record(&hero());
        record.bag.add_item("天兽令", 0, 7, false, vec![]);
        world.v3.unsaved.record(&world.v3.players[NAME]);
    }
    world.saves_written().await.unwrap();

    // Assert
    let stored = crate::db::load_player(&save.url(), ACCOUNT, NAME).unwrap();
    assert_eq!(stored.unwrap().gold, 40);
    assert!(save.stored().unwrap().contains("天兽令"));
}

#[tokio::test]
async fn an_unreadable_record_refuses_the_login_and_is_not_overwritten() {
    // Arrange
    let save = SaveDirectory::new();
    play_and_save(&save).await;
    rusqlite::Connection::open(save.file())
        .unwrap()
        .execute("UPDATE characters SET v3 = 'damaged'", [])
        .unwrap();
    let world = save.world();

    // Act
    let login = save.login(&world).await;
    reward(&world, 1).await;
    world.saves_written().await.unwrap();

    // Assert
    assert!(login.is_err());
    assert_eq!(save.stored().as_deref(), Some("damaged"));
}

#[tokio::test]
async fn a_deleted_characters_record_is_forgotten() {
    // Arrange
    let save = SaveDirectory::new();
    let world = save.world();
    save.login(&world).await.unwrap();
    reward(&world, 7).await;

    // Act
    world.lease().await.v3.forget_player(NAME);

    // Assert
    let v3 = &mut world.lease().await.v3;
    assert!(!v3.knows(NAME));
    let count: u64 = v3
        .ensure_player_record(&hero())
        .bag
        .item_bag
        .iter()
        .filter(|i| i.name == "天兽令")
        .map(|i| i.quantity)
        .sum();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn the_game_goes_on_while_the_database_is_slow() {
    // Arrange: something else keeps the database locked.
    let save = SaveDirectory::new();
    play_and_save(&save).await;
    let world = save.world();
    save.login(&world).await.unwrap();
    let blocker = rusqlite::Connection::open(save.file()).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();

    // Act: save very often while nothing can be written.
    let mut longest_frame = Duration::ZERO;
    for _ in 0..1_000 {
        let frame = Instant::now();
        reward(&world, 1).await;
        longest_frame = longest_frame.max(frame.elapsed());
    }
    let mut written = tokio::spawn({
        let world = world.clone();
        async move { world.saves_written().await }
    });
    let waited = tokio::time::timeout(Duration::from_millis(100), &mut written)
        .await
        .is_err();
    blocker.execute_batch("COMMIT").unwrap();
    let written = tokio::time::timeout(Duration::from_secs(20), written).await;

    // Assert
    assert!(waited, "the saves must wait for the database");
    assert!(written.unwrap().unwrap().is_ok());
    assert!(save.stored().unwrap().contains("1007"));
    assert!(
        longest_frame < Duration::from_millis(500),
        "the game waited {longest_frame:?} for the database"
    );
}

#[tokio::test]
async fn who_is_on_the_map_sees_the_title_of_a_player_who_enters() {
    // Arrange
    const MAP: &str = "测试地图";
    let save = SaveDirectory::new();
    let world = save.world();
    save.login(&world).await.unwrap();
    let mut seen = {
        let world = &mut *world.lease().await;
        let mut titled = hero();
        world.v3.unlock_player_title(&mut titled, "old_friend", 1);
        let map = crate::world::MapInstance::new(MAP.into());
        let seen = map.observe();
        world.maps.insert(MAP.into(), map);
        seen
    };
    let stored = PlayerState {
        map: MAP.into(),
        ..hero()
    };

    // Act
    super::admit_character_session(
        &world,
        &save.url(),
        ACCOUNT,
        stored,
        0,
        Instant::now(),
        xlqy3_shared::models::ClientKind::Web,
    )
    .await
    .unwrap();

    // Assert
    let titles: Vec<_> = std::iter::from_fn(|| seen.try_recv().ok())
        .filter_map(|event| match event {
            xlqy3_shared::models::S2cMsg::NpcSpawned { npc } => Some(npc.active_title),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["仙侣故人"]);
}

#[tokio::test]
async fn a_first_title_is_worn_at_once_and_seen_by_the_map() {
    // Arrange
    const MAP: &str = "测试地图";
    let save = SaveDirectory::new();
    let world = save.world();
    save.login(&world).await.unwrap();
    let world = &mut *world.lease().await;
    let map = crate::world::MapInstance::new(MAP.into());
    let mut seen = map.observe();
    world.maps.insert(MAP.into(), map);
    let mut player = PlayerState {
        map: MAP.into(),
        ..hero()
    };

    // Act: the second title stays in the collection.
    let first = world.unlock_title(&mut player, "old_friend", 1);
    let second = world.unlock_title(&mut player, "starter_welcome", 2);

    // Assert
    assert!(first.is_some() && second.is_some());
    let titles: Vec<_> = std::iter::from_fn(|| seen.try_recv().ok())
        .filter_map(|event| match event {
            xlqy3_shared::models::S2cMsg::NpcChanged { npc } => Some(npc.active_title),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["仙侣故人"]);
}
