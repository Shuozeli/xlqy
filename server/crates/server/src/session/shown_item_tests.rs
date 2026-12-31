use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::models::S2cMsg;

use super::*;
use crate::dungeon::tests as fixture;

const NAME: &str = "甲";

/// A character with a stack of 兽魂石 on the first place of the bag.
fn speaker() -> (World, PlayerState) {
    let mut world = fixture::world();
    let _inbox = fixture::join(&mut world, NAME, "杭州城");
    let mut player = world.online[NAME].clone();
    player.inventory.bag[0] = Some(ItemSlot {
        name: "兽魂石".into(),
        quantity: 4,
        sale_price: 99,
        ..ItemSlot::default()
    });
    (world, player)
}

#[test]
fn what_lies_at_the_named_place_is_shown_without_a_price() {
    // Arrange
    let (mut world, player) = speaker();

    // Act
    let item = find(&mut world, &player, "bag:0", "看看[兽魂石]", 0).expect("shown");

    // Assert
    assert_eq!((item.name.as_str(), item.quantity, item.sale_price), ("兽魂石", 4, 0));
}

#[test]
fn a_line_that_names_something_else_shows_nothing() {
    // Arrange
    let (mut world, player) = speaker();

    // Act
    let shown = find(&mut world, &player, "bag:0", "看看[神器]", 0);

    // Assert
    assert_eq!(shown, None);
}

#[test]
fn a_place_that_is_empty_or_unknown_shows_nothing() {
    // Arrange
    let (mut world, player) = speaker();

    for place in ["", "bag:1", "bag:99999", "equip:0", "store:0", "piece:7", "bag:x"] {
        // Act
        let shown = find(&mut world, &player, place, "[兽魂石]", 0);

        // Assert
        assert_eq!(shown, None, "{place}");
    }
}

#[test]
fn the_shown_item_reaches_the_reader_over_the_wire() {
    // Arrange
    let (mut world, player) = speaker();
    let item = find(&mut world, &player, "bag:0", "[兽魂石]", 0).expect("shown");
    let sent = S2cMsg::ChatShown {
        channel: 0,
        from: NAME.into(),
        to: String::new(),
        text: "[兽魂石]".into(),
        item: Box::new(item),
    };

    // Act
    let read = decode_s2c(&encode_s2c(&sent)).expect("a chat line");

    // Assert
    let S2cMsg::ChatShown { from, text, item, .. } = read else {
        panic!("the item was lost");
    };
    assert_eq!((from.as_str(), text.as_str()), (NAME, "[兽魂石]"));
    assert_eq!((item.name.as_str(), item.quantity), ("兽魂石", 4));
}
