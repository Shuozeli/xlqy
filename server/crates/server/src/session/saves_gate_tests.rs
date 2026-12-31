//! What players see once a save has failed.

use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

use super::*;
use crate::world::World;

/// A world with 甲 online, whose storage cannot be opened.
async fn broken_storage() -> SharedWorld {
    let world = crate::world::share(World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    ));
    world.save_to("sqlite:relative/save.sqlite3");
    let hero = PlayerState {
        name: "甲".into(),
        ..PlayerState::default()
    };
    register_online_player(&world, "甲", &hero).await.unwrap();
    world.open().storage_revisions.insert("甲".into(), 1);
    world
}

/// 甲 trades; the save of it fails.
async fn trade(world: &SharedWorld) -> bool {
    {
        let mut world = world.open();
        let rows = world.changed_rows("甲").into_iter().collect::<Vec<_>>();
        assert_eq!(rows.len(), 1);
        world.save_together(rows);
    }
    world.answer_may_go("甲").await
}

fn login() -> C2sMsg {
    C2sMsg::Login {
        account: "account-a".into(),
        password: "secret-1".into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: Default::default(),
        locale: Default::default(),
    }
}

#[tokio::test]
async fn a_player_is_not_told_of_a_trade_that_was_not_saved() {
    // Arrange
    let world = broken_storage().await;

    // Act
    let told = trade(&world).await;

    // Assert
    assert!(!told);
    assert!(world.open().saving_has_failed());
}

#[tokio::test]
async fn nobody_comes_in_once_a_save_has_failed() {
    // Arrange
    let world = broken_storage().await;
    trade(&world).await;

    // Act
    let login = login_step(login(), &world, "sqlite:relative/save.sqlite3").await;
    let select = C2sMsg::SelectChar { name: "乙".into() };
    let lobby =
        handle_authenticated_lobby(&world, "sqlite:relative/save.sqlite3", "account-a", select);
    let lobby = lobby.await.unwrap();

    // Assert
    assert!(matches!(
        login.unwrap(),
        LoginStep::Refused(S2cMsg::LoginFail { reason }) if reason.contains("存盘出错")
    ));
    assert!(lobby.selected.is_none());
    assert!(matches!(
        lobby.replies.as_slice(),
        [S2cMsg::SelectCharFail { reason }] if reason.contains("存盘出错")
    ));
}
