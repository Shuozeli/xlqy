//! 移动 / 拆分 / 整理, 加点, 仓库金钱 and item detail text.

use xlqy_app::ClientCommand;
use xlqy_core::world::ItemInstance;
use xlqy_core::Stat;
use xlqy_wire::S2cKind;

use super::*;
use crate::game::ItemAction;
use crate::testing::task_panel;
use crate::GameEvent;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

fn item(client: &mut WebClient, action: ItemAction) -> Vec<Vec<u8>> {
    game(client, GameEvent::Item(action));
    drain(client)
}

fn sent(command: ClientCommand) -> Vec<Vec<u8>> {
    vec![xlqy_wire::encode_client_command(&command)]
}

fn bag(items: &[(i64, &str, i64)]) -> S2cKind {
    S2cKind::Inventory {
        patch: None,
        bag: items
            .iter()
            .map(|&(i, name, qty)| ItemInstance {
                i,
                name: name.into(),
                qty,
                ..Default::default()
            })
            .collect(),
        quick_items: Vec::new(),
        equip: Vec::new(),
        craft: Vec::new(),
        store: Vec::new(),
        sale: Vec::new(),
        cursor: None,
        gold: 1_000,
        store_gold: 300,
        item_gold: 0,
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: 0,
    }
}

#[test]
fn move_sends_the_source_bag_move() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = item(
        &mut client,
        ItemAction::Move {
            bag_slot: 2,
            to_slot: 9,
        },
    );

    // Assert
    assert_eq!(frames, sent(ClientCommand::MoveBagItem { from: 2, to: 9 }));
}

#[test]
fn split_goes_to_the_first_empty_bag_slot() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(bag(&[(0, "金创药", 10), (1, "铁剑", 1)]));

    // Act
    let frames = item(
        &mut client,
        ItemAction::Split {
            bag_slot: 0,
            quantity: 4,
        },
    );

    // Assert
    assert_eq!(
        frames,
        sent(ClientCommand::SplitItem {
            from_slot: 0,
            quantity: 4,
            to_slot: 2
        })
    );
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sSplitItem);
}

#[test]
fn split_of_the_whole_stack_is_refused() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(bag(&[(0, "金创药", 10)]));

    // Act
    let frames = item(
        &mut client,
        ItemAction::Split {
            bag_slot: 0,
            quantity: 10,
        },
    );

    // Assert
    assert!(frames.is_empty());
    assert_eq!(notices(&client), ["拆分数量应在 1 到 9 之间"]);
}

#[test]
fn sort_sends_sort_bag() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let frames = item(&mut client, ItemAction::Sort);

    // Assert
    assert_eq!(frames, sent(ClientCommand::SortBag));
}

#[test]
fn allocation_is_limited_to_the_available_points() {
    // Arrange
    // The test baseline has 5 潜能点.
    let mut client = in_world(&[], &[]);

    // Act
    let accepted = item(&mut client, ItemAction::Allocate { stat: 3, points: 2 });
    let refused = item(&mut client, ItemAction::Allocate { stat: 0, points: 9 });

    // Assert
    assert_eq!(
        accepted,
        sent(ClientCommand::AllocateStat {
            stat: Stat::Soul,
            points: 2
        })
    );
    assert!(refused.is_empty());
    assert_eq!(notices(&client), ["可分配点数为 5"]);
}

#[test]
fn warehouse_gold_needs_the_open_warehouse_and_refuses_excess() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.receive_frame(bag(&[]));
    let closed = item(
        &mut client,
        ItemAction::StoreGold {
            deposit: true,
            amount: 10,
        },
    );
    client.on_message(&task_panel(p::TaskPanelKind::Store, "", "inn-1"));

    // Act
    let excess = item(
        &mut client,
        ItemAction::StoreGold {
            deposit: false,
            amount: 301,
        },
    );
    assert!(excess.is_empty());
    let withdraw = item(
        &mut client,
        ItemAction::StoreGold {
            deposit: false,
            amount: 300,
        },
    );

    // Assert
    assert!(closed.is_empty());
    assert_eq!(
        withdraw,
        sent(ClientCommand::TransferStoreGold { amount: -300 })
    );
}

#[test]
fn bag_rows_carry_the_item_hint_text() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.receive_frame(bag(&[(0, "金创药", 10)]));

    // Assert
    let sheet = crate::projection::project_app(&client).sheet.unwrap();
    let detail = &sheet.bag[0].detail;
    assert!(detail.iter().any(|line| line == "数量 10"), "{detail:?}");
}

#[test]
fn drop_requires_the_servers_guard_and_echoes_it_exactly() {
    let mut client = in_world(&[], &[]);
    let drop = ItemAction::Discard {
        bag_slot: 3,
        guard: u64::MAX,
        menu: false,
    };
    let mut update = bag(&[(3, "馒头", 2)]);
    client.receive_frame(bag(&[(3, "馒头", 2)]));
    assert!(item(&mut client, drop.clone()).is_empty());
    if let S2cKind::Inventory { ref mut bag, .. } = update {
        bag[0].discard_guard = u64::MAX;
    }
    client.receive_frame(update);
    for menu in [false, true] {
        for guard in [0, u64::MAX - 1] {
            assert!(item(
                &mut client,
                ItemAction::Discard {
                    bag_slot: 3,
                    guard,
                    menu
                }
            )
            .is_empty());
        }
    }
    assert_eq!(
        item(
            &mut client,
            ItemAction::Discard {
                bag_slot: 3,
                guard: u64::MAX,
                menu: true
            }
        ),
        sent(ClientCommand::ItemCommand {
            command: 6,
            container: 0,
            slot: 3,
            value: String::new(),
            discard_guard: u64::MAX,
        })
    );
    assert_eq!(
        item(&mut client, drop),
        sent(ClientCommand::DropItem {
            bag_slot: 3,
            quantity: 2,
            discard_guard: u64::MAX,
        })
    );
}

#[test]
fn split_reaches_the_last_free_slot_and_rejects_a_full_bag() {
    let mut client = in_world(&[], &[]);
    let mut stacks = (0..999).map(|i| (i, "金创药", 10)).collect::<Vec<_>>();
    client.receive_frame(bag(&stacks));
    let split = || ItemAction::Split {
        bag_slot: 256,
        quantity: 4,
    };
    let frames = item(&mut client, split());
    assert_eq!(
        frames,
        sent(ClientCommand::SplitItem {
            from_slot: 256,
            quantity: 4,
            to_slot: 999
        })
    );
    stacks.push((999, "金创药", 4));
    client.receive_frame(bag(&stacks));
    assert!(item(&mut client, split()).is_empty());
}

#[test]
fn batch_withdrawal_uses_the_open_warehouse_and_a_single_frame() {
    let mut client = in_world(&[], &[]);
    client.receive_frame(bag(&[]));
    let picks = vec![(12, 3), (1999, u64::MAX)];
    let batch = ItemAction::StoreBatch {
        deposit: false,
        picks: picks.clone(),
    };
    assert!(item(&mut client, batch.clone()).is_empty());
    client.on_message(&task_panel(p::TaskPanelKind::Store, "", "inn-1"));
    assert_eq!(
        item(&mut client, batch),
        sent(ClientCommand::StoreBatch {
            deposit: false,
            picks
        })
    );
}
