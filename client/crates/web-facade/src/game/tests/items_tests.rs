use xlqy_app::ClientCommand;
use xlqy_core::EquipSlot;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::ItemAction;
use crate::testing::{shop_list, task_panel};
use crate::GameEvent;

fn item(client: &mut WebClient, action: ItemAction) -> Vec<Vec<u8>> {
    game(client, GameEvent::Item(action));
    drain(client)
}

#[test]
fn bag_actions_send_the_shared_typed_commands() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = [
        item(&mut client, ItemAction::Use { bag_slot: 3 }),
        item(&mut client, ItemAction::Equip { bag_slot: 4 }),
        item(&mut client, ItemAction::Unequip { equip_slot: 7 }),
    ];

    // Assert
    assert_eq!(
        frames,
        [
            vec![xlqy_wire::encode_client_command(
                &ClientCommand::UseBagItem { bag_slot: 3 }
            )],
            vec![xlqy_wire::encode_client_command(&ClientCommand::Equip {
                bag_slot: 4
            })],
            vec![xlqy_wire::encode_client_command(&ClientCommand::Unequip {
                equip_slot: EquipSlot::from_idx(7).unwrap()
            })],
        ]
    );
}

#[test]
fn dropping_an_empty_slot_is_refused_locally() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = item(
        &mut client,
        ItemAction::Discard {
            bag_slot: 9,
            guard: 123,
            menu: false,
        },
    );

    // Assert
    assert!(frames.is_empty());
    assert_eq!(notices(&client), ["这一格没有物品"]);
}

#[test]
fn the_warehouse_needs_the_inn_panel() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let refused = item(&mut client, ItemAction::Deposit { bag_slot: 0 });
    client.on_message(&task_panel(p::TaskPanelKind::Store, "", "npc-9"));

    // Act
    let deposit = item(&mut client, ItemAction::Deposit { bag_slot: 0 });

    // Assert
    assert!(refused.is_empty());
    assert_eq!(notices(&client), ["请先到客栈找店小二打开仓库"]);
    assert_eq!(
        deposit,
        [xlqy_wire::encode_client_command(&ClientCommand::MoveItem {
            from_container: 1,
            from: 0,
            to_container: 7,
            to: 0,
        })]
    );
    assert!(
        crate::projection::project_app(&client)
            .play
            .unwrap()
            .warehouse_open
    );
}

#[test]
fn top_ten_panel_opens_ranking_and_requests_level_board() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&task_panel(p::TaskPanelKind::TopTen, "", "npc-1"));

    // Assert
    let out = drain(&mut client);
    assert_eq!(out.len(), 1);
    assert!(
        crate::projection::project_extras(&client)
            .unwrap()
            .ranking
            .open
    );
}

#[test]
fn a_shop_panel_requests_the_list_and_buys_by_row() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&task_panel(p::TaskPanelKind::Shop, "药店", "npc-1"));
    let open = drain(&mut client);
    client.on_message(&shop_list(&[("金创药", 50), ("回神丹", 80)]));

    // Act
    let buy = item(
        &mut client,
        ItemAction::Buy {
            index: 1,
            quantity: 2,
        },
    );

    // Assert
    assert_eq!(
        open,
        [xlqy_wire::encode_client_command(&ClientCommand::OpenShop {
            shop_id: "药店".into(),
            npc_id: "npc-1".into(),
        })]
    );
    assert_eq!(
        buy,
        [xlqy_wire::encode_client_command(&ClientCommand::BuyItem {
            shop_id: "药店".into(),
            npc_id: "npc-1".into(),
            item_name: "回神丹".into(),
            quantity: 2,
        })]
    );
    let shop = crate::projection::project_app(&client)
        .play
        .unwrap()
        .shop
        .unwrap();
    assert_eq!(shop.title, "药店老板的商店");
    assert_eq!(shop.rows[0].price, "50金");
}

#[test]
fn selling_without_a_shop_and_closing_the_panel_send_nothing() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&task_panel(p::TaskPanelKind::Store, "", "npc-9"));

    // Act
    let sell = item(
        &mut client,
        ItemAction::Sell {
            bag_slot: 0,
            quantity: 1,
        },
    );
    let close = item(&mut client, ItemAction::ClosePanel);

    // Assert
    assert!(sell.is_empty() && close.is_empty());
    assert_eq!(notices(&client), ["商店没有打开"]);
    assert!(
        !crate::projection::project_app(&client)
            .play
            .unwrap()
            .warehouse_open
    );
}
