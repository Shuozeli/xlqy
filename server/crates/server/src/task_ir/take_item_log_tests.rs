//! 日志: items a quest/NPC script takes (`TakeItem`) are logged once as 物品.
#![cfg(test)]

use super::*;
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogKind};

fn take_item(name: &str, quantity: i64) -> IrInstruction {
    serde_json::from_value(serde_json::json!({
        "op": "host_call",
        "source_line": 1,
        "raw": format!("TakeItem(\"{name}\",{quantity})"),
        "host_name": "TakeItem",
        "arguments": [
            {"kind": "string", "raw": name, "value": name},
            {"kind": "integer", "raw": quantity.to_string(), "value": quantity},
        ],
    }))
    .expect("TakeItem fixture")
}

fn carrying(name: &str, quantity: u16) -> PlayerState {
    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(ItemSlot {
        name: name.into(),
        quantity,
        ..ItemSlot::default()
    });
    player
}

#[test]
fn take_item_logs_the_handed_over_bag_items_once() {
    // Arrange
    let mut player = carrying("狼皮", 5);
    let mut variables = SourceVarList::default();
    let mut host = PlayerTaskHost::new(&mut player);

    // Act
    host.invoke(&take_item("狼皮", 3), &mut variables)
        .expect("TakeItem");

    // Assert
    let entries: Vec<_> = player.event_log.entries().collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].cat, PlayerLogCategory::Item);
    assert_eq!(entries[0].kind, PlayerLogKind::ItemLost);
    assert_eq!(entries[0].text(), "交出了狼皮×3");
    assert_eq!(
        player.inventory.bag[0].as_ref().map(|item| item.quantity),
        Some(2)
    );
}

#[test]
fn take_item_without_the_item_logs_nothing() {
    // Arrange
    let mut player = carrying("狼皮", 1);
    let mut variables = SourceVarList::default();
    let mut host = PlayerTaskHost::new(&mut player);

    // Act
    host.invoke(&take_item("狼皮", 2), &mut variables)
        .expect("TakeItem");

    // Assert
    assert!(player.event_log.is_empty());
    assert_eq!(
        player.inventory.bag[0].as_ref().map(|item| item.quantity),
        Some(1)
    );
}
