//! Chinese character names survive create -> select -> network snapshot.
//!
//! The source client limits the name to 14 GBK bytes (CharCreate.cpp:100,
//! 189-197; 7 hanzi) and the server to 16 (GameMain.cpp:1449). Names are stored
//! as UTF-8 and only measured in GBK.

use super::*;
use crate::world::{player_view, MapInstance, World};
use std::{path::Path, sync::Arc};
use tokio::sync::Mutex;
use xlqy3_shared::encode::{decode_s2c, encode_s2c};

pub(super) struct SqliteSave {
    directory: std::path::PathBuf,
    pub(super) url: String,
}

impl SqliteSave {
    pub(super) fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "xlqy3-character-name-test-{}",
            uuid::Uuid::new_v4()
        ));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        Self { directory, url }
    }
}

impl Drop for SqliteSave {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

pub(super) fn creation_world() -> SharedWorld {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("skills");
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().task_ir = Some(task_ir);
    world.data_mut().task_objectives = task_objectives;
    world.maps.insert(
        db::SOURCE_CREATION_MAP_ID.into(),
        MapInstance::new(db::SOURCE_CREATION_MAP_ID.into()),
    );
    Arc::new(Mutex::new(world))
}

pub(super) async fn create(world: &SharedWorld, url: &str, account: &str, name: &str) -> S2cMsg {
    let result = create_authenticated_character(world, url, account, name.into(), 1, 0, 2)
        .await
        .expect("create request handled");
    result.replies.into_iter().next().expect("create reply")
}

#[tokio::test]
async fn chinese_name_round_trips_through_create_select_and_snapshot() {
    // Arrange
    let save = SqliteSave::new();
    let account = "chinese-name-account";
    assert!(db::verify_account(&save.url, account, "pw").unwrap());
    let world = creation_world();
    let name = "云游侠";

    // Act
    let created = create(&world, &save.url, account, name).await;
    let listed = decode_s2c(&encode_s2c(&S2cMsg::LoginOk {
        chars: db::list_chars(&save.url, account).unwrap(),
    }))
    .unwrap();
    let selected = handle_authenticated_lobby(
        &world,
        &save.url,
        account,
        xlqy3_shared::models::C2sMsg::SelectChar { name: name.into() },
    )
    .await
    .unwrap()
    .selected
    .expect("selected character");
    let snapshot = {
        let world = world.lock().await;
        decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned {
            npc: player_view(&selected.player, &world.data.skills),
        }))
        .unwrap()
    };

    // Assert
    assert!(matches!(
        created,
        S2cMsg::CreateCharResult { ok: true, character: Some(ref brief), .. } if brief.name == name
    ));
    assert!(matches!(
        listed,
        S2cMsg::LoginOk { ref chars } if chars.iter().any(|brief| brief.name == name)
    ));
    assert_eq!(selected.player.name, name);
    assert!(matches!(snapshot, S2cMsg::NpcSpawned { ref npc } if npc.name == name));
}

#[tokio::test]
async fn eight_hanzi_name_meets_the_sixteen_byte_server_limit() {
    // Arrange
    let save = SqliteSave::new();
    let account = "eight-hanzi-account";
    assert!(db::verify_account(&save.url, account, "pw").unwrap());
    let world = creation_world();

    // Act
    let created = create(&world, &save.url, account, "仙侣奇缘少年英雄").await;

    // Assert
    assert!(matches!(created, S2cMsg::CreateCharResult { ok: true, .. }));
}

#[test]
fn name_length_and_class_errors_use_source_lobby_messages() {
    // Arrange
    let names = ["侠", "a", "仙侣奇缘少年英雄豪", "云★侠", "云_侠", "Ab12云"];

    // Act
    let errors: Vec<_> = names
        .iter()
        .map(|name| source_character_creation_name_error(name))
        .collect();

    // Assert
    assert_eq!(
        errors,
        vec![
            None,
            Some("角色名称最少1个汉字或2个字母".into()),
            Some("角色名称最多8个汉字或16个字母".into()),
            Some("角色名称不合法".into()),
            Some("角色名称不合法".into()),
            None,
        ]
    );
}

#[tokio::test]
async fn symbol_name_is_refused_with_a_reply_instead_of_an_error() {
    // Arrange
    let save = SqliteSave::new();
    let account = "symbol-name-account";
    assert!(db::verify_account(&save.url, account, "pw").unwrap());
    let world = creation_world();

    // Act
    let created = create(&world, &save.url, account, "云★侠").await;

    // Assert
    assert!(matches!(
        created,
        S2cMsg::CreateCharResult { ok: false, ref reason, .. } if reason == "角色名称不合法"
    ));
}
