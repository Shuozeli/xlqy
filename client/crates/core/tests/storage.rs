mod common;

use common::sim;
use xlqy_core::ItemInstance;
use xlqy_core::{Modal, ModalOwner, ServerAction, SlotRef, StoreGoldDirection, UiEvent};

fn stored_item(index: i64, name: &str, quantity: i64) -> ItemInstance {
    ItemInstance {
        definition_id: format!("item/test/{name}"),
        i: index,
        name: name.into(),
        qty: quantity,
        ..Default::default()
    }
}

#[test]
fn storage_projects_all_source_slots_and_moves_items_through_typed_containers() {
    let mut simulation = sim();
    simulation.backend.world.store = vec![stored_item(12, "仓库药草", 8)];
    simulation.backend.world.store_gold = 4_000;
    simulation.dispatch("open:Storage");

    let storage = simulation.view().storage.expect("storage view");
    assert_eq!(storage.slots.len(), 64);
    assert_eq!(storage.slots[12].item.as_ref().unwrap().name, "仓库药草");
    assert_eq!(storage.store_gold, 4_000);

    simulation.dispatch("slotclick:Storage:12");
    simulation.dispatch("slotclick:Bag:20");
    assert_eq!(simulation.verbs_sent(), vec!["move-item"]);
    assert_eq!(
        simulation.actions_sent(),
        &[ServerAction::MoveItem {
            from: SlotRef::Storage(12),
            to: SlotRef::Bag(20),
        }]
    );
    assert_eq!(
        simulation.view().inventory,
        None,
        "moving an item must not implicitly open inventory"
    );
    assert!(simulation.backend.world.store.is_empty());
    assert_eq!(
        simulation
            .backend
            .world
            .bag
            .iter()
            .find(|item| item.i == 20)
            .unwrap()
            .name,
        "仓库药草"
    );
}

#[test]
fn store_gold_prompts_clamp_deposit_and_withdraw_to_authoritative_balances() {
    let mut simulation = sim();
    simulation.backend.world.char.gold = 1_000;
    simulation.backend.world.store_gold = 250;

    simulation.dispatch_event(UiEvent::StoreGoldInputRequested {
        direction: StoreGoldDirection::Deposit,
        available: 1_000,
    });
    assert!(matches!(
        simulation.model.modal,
        Some(Modal::StoreGoldInput {
            owner: ModalOwner::Storage,
            direction: StoreGoldDirection::Deposit,
            available: 1_000,
            ..
        })
    ));
    simulation.dispatch_event(UiEvent::ModalInput("9999".into()));
    assert_eq!(simulation.backend.world.char.gold, 0);
    assert_eq!(simulation.backend.world.store_gold, 1_250);
    assert_eq!(
        simulation.actions_sent().last(),
        Some(&ServerAction::TransferStoreGold { amount: 1_000 })
    );

    simulation.dispatch_event(UiEvent::StoreGoldInputRequested {
        direction: StoreGoldDirection::Withdraw,
        available: 1_250,
    });
    simulation.dispatch_event(UiEvent::ModalInput("9999".into()));
    assert_eq!(simulation.backend.world.char.gold, 1_250);
    assert_eq!(simulation.backend.world.store_gold, 0);
    assert_eq!(
        simulation.actions_sent().last(),
        Some(&ServerAction::TransferStoreGold { amount: -1_250 })
    );
}

#[test]
fn invalid_or_cancelled_store_gold_input_never_emits_a_transfer() {
    let mut simulation = sim();
    simulation.dispatch_event(UiEvent::StoreGoldInputRequested {
        direction: StoreGoldDirection::Deposit,
        available: 100,
    });
    simulation.dispatch_event(UiEvent::ModalInput("abc".into()));
    assert!(simulation.actions_sent().is_empty());
    assert!(matches!(
        simulation.model.modal,
        Some(Modal::StoreGoldInput { .. })
    ));
    simulation.dispatch_event(UiEvent::ModalCancel);
    assert!(simulation.model.modal.is_none());
    assert!(simulation.actions_sent().is_empty());
}
