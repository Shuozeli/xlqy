//! 删除角色 in the character lobby (source CharSelect.cpp:296-311,
//! GameServer GameMain.cpp:1575-1606, ChatMain.cpp:382-409).

use super::character_name_tests::{create, creation_world, SqliteSave};
use super::*;

async fn delete(world: &SharedWorld, url: &str, account: &str, name: &str) -> S2cMsg {
    handle_authenticated_lobby(
        world,
        url,
        account,
        xlqy3_shared::models::C2sMsg::DeleteChar { name: name.into() },
    )
    .await
    .expect("delete request handled")
    .replies
    .into_iter()
    .next()
    .expect("delete reply")
}

fn refusal(reply: &S2cMsg) -> Option<&str> {
    match reply {
        S2cMsg::DeleteCharResult {
            ok: false, reason, ..
        } => Some(reason),
        _ => None,
    }
}

async fn account_with_character(save: &SqliteSave, account: &str, name: &str) -> SharedWorld {
    assert!(db::verify_account(&save.url, account, "pw").unwrap());
    let world = creation_world();
    assert!(matches!(
        create(&world, &save.url, account, name).await,
        S2cMsg::CreateCharResult { ok: true, .. }
    ));
    world
}

fn edit_record(url: &str, account: &str, name: &str, edit: impl FnOnce(&mut PlayerState)) {
    let mut loaded = db::load_player_record(url, account, name).unwrap().unwrap();
    edit(&mut loaded.player);
    db::save_player_if_revision(url, account, loaded.revision, &loaded.player).unwrap();
}

#[tokio::test]
async fn deleting_an_offline_character_removes_it_from_the_lobby_list() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "delete-account", "旧角色").await;

    // Act
    let reply = delete(&world, &save.url, "delete-account", "旧角色").await;

    // Assert
    assert!(matches!(
        reply,
        S2cMsg::DeleteCharResult { ok: true, ref name, .. } if name == "旧角色"
    ));
    assert!(db::list_chars(&save.url, "delete-account")
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn a_deleted_name_stays_reserved_for_new_characters() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "delete-account", "旧角色").await;
    delete(&world, &save.url, "delete-account", "旧角色").await;

    // Act
    let recreated = create(&world, &save.url, "delete-account", "旧角色").await;

    // Assert
    assert!(matches!(
        recreated,
        S2cMsg::CreateCharResult { ok: false, ref reason, .. } if reason == "角色名称已经存在"
    ));
}

#[tokio::test]
async fn another_accounts_character_cannot_be_deleted() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "owner-account", "旧角色").await;
    assert!(db::verify_account(&save.url, "other-account", "pw").unwrap());

    // Act
    let reply = delete(&world, &save.url, "other-account", "旧角色").await;

    // Assert
    assert_eq!(refusal(&reply), Some("角色名不存在"));
    assert_eq!(db::list_chars(&save.url, "owner-account").unwrap().len(), 1);
}

#[tokio::test]
async fn a_character_in_a_guild_must_leave_it_first() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "delete-account", "帮众").await;
    edit_record(&save.url, "delete-account", "帮众", |player| {
        player.relations.guild_name = "青云帮".into();
    });

    // Act
    let reply = delete(&world, &save.url, "delete-account", "帮众").await;

    // Assert
    assert_eq!(refusal(&reply), Some("请先退出帮派再删除角色"));
    assert_eq!(
        db::list_chars(&save.url, "delete-account").unwrap().len(),
        1
    );
}

#[tokio::test]
async fn a_married_character_must_divorce_first() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "delete-account", "新郎").await;
    edit_record(&save.url, "delete-account", "新郎", |player| {
        player.relations.married = true;
        player.relations.partner = "新娘".into();
    });

    // Act
    let reply = delete(&world, &save.url, "delete-account", "新郎").await;

    // Assert
    assert_eq!(refusal(&reply), Some("请先解除婚姻再删除角色"));
}

#[tokio::test]
async fn a_character_in_offline_trust_cannot_be_deleted() {
    // Arrange
    let save = SqliteSave::new();
    let world = account_with_character(&save, "delete-account", "托管者").await;
    let (command_tx, _commands) = tokio::sync::mpsc::unbounded_channel();
    world.lease().await.owners.parked.insert(
        "托管者".into(),
        engine_session::online::Parked {
            account: "delete-account".into(),
            state: crate::world::ManagedCharacterHandle {
                actor_token: "trust-actor".into(),
                claim_token: None,
                command_tx,
                detached_until: None,
            },
        },
    );

    // Act
    let reply = delete(&world, &save.url, "delete-account", "托管者").await;

    // Assert
    assert_eq!(refusal(&reply), Some("角色正在离线托管，不能删除"));
}
