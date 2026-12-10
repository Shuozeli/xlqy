//! Release-mode regression through the ordinary typed inventory command path.
#![cfg(test)]

use super::*;
use crate::{item_commands::SOURCE_BIND_TOKEN, items::ItemCatalogue, world::World};
use std::path::Path;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};

fn fixture(bound: bool) -> (PlayerState, SharedWorld) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("source items");
    let mut player = PlayerState {
        name: "认主回归".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut target = items.new_slot("金鳞刀", 1).unwrap();
    target.bound = bound;
    player.inventory.bag[3] = Some(target);
    player.inventory.bag[9] = Some(items.new_slot(SOURCE_BIND_TOKEN, 2).unwrap());
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        passability::PassabilityMap::new(),
        Default::default(),
    );
    world.data_mut().items = items;
    (player, crate::world::share(world))
}

async fn bind(player: &mut PlayerState, world: &SharedWorld) -> Vec<S2cMsg> {
    let request = C2sMsg::ItemCommand {
        command: ItemCommand::Bind,
        container: ItemContainer::Bag,
        slot: 3,
        value: String::new(),
    };
    let request = decode_c2s(&encode_c2s(&request)).expect("typed binding request");
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    handle_msg_inner(
        request,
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
    .expect("ordinary binding handler");
    let messages = crate::session::outgoing::game_messages(&response);
    messages
}

#[tokio::test]
async fn binding_reply_contains_the_bound_item_and_consumed_token() {
    // Arrange
    let (mut player, world) = fixture(false);

    // Act
    let messages = bind(&mut player, &world).await;

    // Assert: a successful receipt alone cannot prove inventory consumption.
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemBind,
            result: ActionResultKind::Accepted,
            ..
        }
    )));
    let snapshots: Vec<_> = messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Inventory { inv, .. } => Some(inv),
            _ => None,
        })
        .collect();
    assert_eq!(snapshots.len(), 1);
    assert!(snapshots[0].bag[3].as_ref().unwrap().bound);
    assert_eq!(snapshots[0].bag[9].as_ref().unwrap().quantity, 1);
    assert_eq!(player.inventory.bag[9].as_ref().unwrap().quantity, 1);
}

#[tokio::test]
async fn already_bound_reply_rejects_without_consuming_another_token() {
    // Arrange
    let (mut player, world) = fixture(true);
    let before = serde_json::to_value(&player.inventory).unwrap();

    // Act
    let messages = bind(&mut player, &world).await;

    // Assert
    assert!(messages.iter().any(|message| matches!(message,
        S2cMsg::ActionResult { kind: ActionKind::ItemBind,
            result: ActionResultKind::Rejected, reason, .. } if reason == "already-bound")));
    assert!(!messages
        .iter()
        .any(|message| matches!(message, S2cMsg::Inventory { .. })));
    assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
}
