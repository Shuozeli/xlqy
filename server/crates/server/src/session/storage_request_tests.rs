//! A storage job a session submits (`World::storage_writer`) answers the
//! client when its result comes back on the session's `storage` lane.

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
        location: xlqy3_shared::models::PlayerLocation {
            map: "storage-request-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: level,
            ..Default::default()
        },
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
        .storage
        .take_receiver(&player.name)
        .unwrap();
    let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 0, 0, &[]);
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
    let result = results.recv().await.expect("storage result");
    let page = storage_result_messages(&player, &world, result)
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
