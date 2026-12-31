//! The session hands 3.0's rewards on into the ordinary bag.

use super::*;
use crate::dungeon::tests as fixture;

const NAME: &str = "甲";

#[tokio::test]
async fn a_reward_reaches_the_bag_and_the_player_is_told_once() {
    // Arrange
    let mut world = fixture::world();
    world.data_mut().items = crate::items::ItemCatalogue::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .expect("items");
    let _inbox = fixture::join(&mut world, NAME, "杭州城");
    let mut player = world.online[NAME].clone();
    let record = world.v3.ensure_player_record(&player);
    record.bag.add_item("兽魂石", 0, 4, false, vec![]);
    let world = crate::world::share(world);

    // Act
    let mut told = Vec::new();
    for _ in 0..2 {
        let mut out = Out::new();
        let work = v3::take_items(&mut player, &world, &mut out, false);
        world_job::turn::in_one_go("3.0's rewards", work).await;
        let messages = crate::session::outgoing::game_messages(&out);
        let bags = messages
            .iter()
            .filter(|message| matches!(message, S2cMsg::Inventory { .. }));
        told.push(bags.count());
    }

    // Assert
    assert_eq!(told, [1, 0]);
    let bag = |player: &PlayerState| {
        let mut items = player.inventory.bag.iter().flatten();
        items.find(|item| item.name == "兽魂石").map(|i| i.quantity)
    };
    assert_eq!(bag(&player), Some(4));
    assert_eq!(bag(&world.lease().await.online[NAME]), Some(4));
}
