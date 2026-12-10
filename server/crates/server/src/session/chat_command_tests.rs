//! Unknown `/…` chat lines are commands, never chat. The source client
//! parsed its own commands and every receiving ChatLog dropped the rest
//! (GameClient Status.cpp:600-609, ChatLog.cpp:309-313), so a mistyped
//! command must neither be relayed nor charged the world-chat fee.

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::models::C2sMsg;

const MAP: &str = "chat-command-trial";

async fn say(player: &mut PlayerState, world: &SharedWorld, text: &str) -> Vec<u8> {
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    handle_msg_inner(
        C2sMsg::Chat {
            channel: xlqy3_shared::chat_channel::WORLD,
            text: text.into(),
            to: String::new(),
        },
        CommandOrigin::Client,
        player,
        world,
        &mut response,
        &mut None,
        &mut visibility,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &HashMap::new(),
        &HashSet::new(),
        &mut Vec::new(),
    )
    .await
    .expect("chat handler");
    crate::session::outgoing::wire_bytes(&response)
}

#[tokio::test]
async fn an_unknown_slash_command_is_neither_relayed_nor_charged() {
    // Arrange
    let mut speaker = PlayerState {
        name: "说话人".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let (listener_tx, mut listener_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world.online.insert(speaker.name.clone(), speaker.clone());
    world.mailboxes.messages.attach("听众".into(), listener_tx);
    let world = crate::world::share(world);

    // Act
    let response = say(&mut speaker, &world, "/解散帮派").await;

    // Assert
    assert!(response.is_empty());
    assert_eq!(speaker.wallet.gold, 1_000);
    assert!(listener_rx.try_recv().is_err());
}

#[test]
fn only_lines_that_start_with_a_slash_are_commands() {
    // Arrange / Act / Assert
    assert!(is_unknown_chat_command("/删除好友"));
    assert!(!is_unknown_chat_command("你好 /删除好友"));
    assert!(!is_unknown_chat_command("你好"));
}
