//! What a session asks of storage (`World::ask_storage`) is used in a later
//! turn, when the answer comes back on the session's `storage` lane.

use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

use super::*;
use crate::world::{SessionVisibility, World};

fn world() -> World {
    World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    )
}

fn hero(name: &str, level: u8) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: "storage-request-trial".into(),
        level,
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn a_ranking_page_is_sent_when_its_storage_job_returns() {
    // Arrange: two stored characters and one of them online.
    let world: SharedWorld = crate::world::share(world());
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-storage-request-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let mut player = hero("排行请求者", 30);
    crate::db::save_player(&storage_url, "ranking-a", &player).unwrap();
    crate::db::save_player(&storage_url, "ranking-b", &hero("排行第一", 90)).unwrap();
    register_online_player(&world, "ranking-a", &player)
        .await
        .unwrap();
    let mut results = world
        .lease()
        .await
        .mailboxes
        .later
        .take_receiver(&player.name)
        .unwrap();
    let mut visibility = SessionVisibility::new(&player.name, &player.map, 0, 0, &[]);
    let mut out = Out::new();

    // Act
    handle_authenticated_msg(
        C2sMsg::TopTenRequest { category: 0 },
        "ranking-a",
        &mut 0,
        &mut player,
        &world,
        &storage_url,
        &mut out,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    let answer = results.recv().await.expect("storage answers");
    let page = later_step::take(
        answer,
        "ranking-a",
        &mut 0,
        &mut player,
        &world,
        &storage_url,
        &mut out,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();

    // Assert: nothing went out before the job returned; then the page did.
    let before = outgoing::game_messages(&out);
    assert!(!before
        .iter()
        .any(|message| matches!(message, S2cMsg::TopTen { .. })));
    let [S2cMsg::TopTen { category: 0, rows }] = page.as_slice() else {
        panic!("{page:?}");
    };
    assert!(
        rows.iter()
            .any(|row| format!("{row:?}").contains("排行第一")),
        "{rows:?}"
    );
    let _ = std::fs::remove_dir_all(&storage_dir);
}

/// A trade between 甲 and 乙 saved while another program holds the storage.
async fn trade_with_busy_storage() -> (
    std::path::PathBuf,
    String,
    SharedWorld,
    rusqlite::Connection,
) {
    let storage_dir = std::env::temp_dir().join(format!("xlqy3-answer-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let file = storage_dir.join("save.sqlite3");
    let storage_url = format!("sqlite://{}", file.display());
    crate::db::init_schema(&storage_url).unwrap();
    let shared: SharedWorld = crate::world::share(world());
    shared.save_to(&storage_url);
    for name in ["甲", "乙"] {
        let player = hero(name, 60);
        register_online_player(&shared, name, &player)
            .await
            .unwrap();
        shared.open().storage_revisions.insert(name.to_owned(), 1);
    }
    let other_program = rusqlite::Connection::open(&file).unwrap();
    other_program.execute_batch("BEGIN IMMEDIATE;").unwrap();
    {
        let mut world = shared.open();
        let mut rows = Vec::new();
        for (name, gold) in [("甲", 40), ("乙", 60)] {
            world.online.get_mut(name).unwrap().gold = gold;
            rows.extend(world.changed_rows(name));
        }
        assert_eq!(rows.len(), 2);
        world.save_together(rows);
    }
    (storage_dir, storage_url, shared, other_program)
}

#[tokio::test]
async fn both_sides_of_a_trade_hear_of_it_only_once_it_is_in_storage() {
    // Arrange
    let (storage_dir, storage_url, shared, other_program) = trade_with_busy_storage().await;
    let both = async {
        shared.answer_may_go("甲").await;
        shared.answer_may_go("乙").await;
    };
    let mut both = std::pin::pin!(both);

    // Act
    let while_busy =
        tokio::time::timeout(std::time::Duration::from_millis(200), both.as_mut()).await;
    let game_goes_on = shared.open().online.len();
    other_program.execute_batch("ROLLBACK;").unwrap();
    both.await;

    // Assert
    assert!(while_busy.is_err(), "nobody hears of an unsaved trade");
    assert_eq!(game_goes_on, 2, "the world is free meanwhile");
    let gold = ["甲", "乙"].map(|name| {
        crate::db::load_player(&storage_url, name, name)
            .unwrap()
            .map(|player| player.gold)
    });
    assert_eq!(gold, [Some(40), Some(60)]);
    let _ = std::fs::remove_dir_all(&storage_dir);
}

#[tokio::test]
async fn a_player_who_shared_no_change_never_waits_for_storage() {
    // Arrange
    let (storage_dir, _, shared, other_program) = trade_with_busy_storage().await;

    // Act
    let answer = shared.answer_may_go("丙");
    let at_once = tokio::time::timeout(std::time::Duration::ZERO, answer).await;

    // Assert
    assert!(at_once.is_ok());
    other_program.execute_batch("ROLLBACK;").unwrap();
    shared.saves_written().await.unwrap();
    let _ = std::fs::remove_dir_all(&storage_dir);
}
