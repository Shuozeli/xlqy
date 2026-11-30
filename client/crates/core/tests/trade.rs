use xlqy_core::{
    build_view, reduce, ItemInstance, ItemRef, Modal, ModalOwner, ServerAction, SlotRef, TradeAct,
    TradeIntent, UiEvent, UiModel, WindowId, WorldSnapshot,
};

fn offered_item(name: &str, slot: i64) -> ItemInstance {
    ItemInstance {
        i: slot,
        name: name.into(),
        qty: 1,
        ..Default::default()
    }
}

#[test]
fn bag_and_trade_cursor_moves_emit_structured_slot_intents() {
    let item = ItemRef {
        name: "金鳞刀".into(),
        qty: 1,
        server_idx: 9,
        ..Default::default()
    };
    let mut model = UiModel::default();
    assert!(reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(9),
            occupant: Some(item.clone()),
        },
    )
    .is_empty());
    assert_eq!(
        reduce(
            &mut model,
            UiEvent::SlotClicked {
                slot: SlotRef::Trade(7),
                occupant: None,
            },
        ),
        vec![ServerAction::Trade(TradeIntent::AddItem {
            bag_slot: 9,
            offer_slot: 7,
        })]
    );

    assert!(reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::Trade(7),
            occupant: Some(ItemRef {
                server_idx: 7,
                ..item
            }),
        },
    )
    .is_empty());
    assert_eq!(
        reduce(
            &mut model,
            UiEvent::SlotClicked {
                slot: SlotRef::Bag(10),
                occupant: None,
            },
        ),
        vec![ServerAction::Trade(TradeIntent::RemoveItem {
            offer_slot: 7,
        })]
    );
}

#[test]
fn trade_gold_modal_resolves_to_typed_gold_and_cancel_is_local() {
    let mut model = UiModel::default();
    assert!(reduce(&mut model, UiEvent::TradeGoldInputRequested).is_empty());
    assert!(matches!(
        model.modal,
        Some(Modal::TradeGoldInput {
            owner: ModalOwner::Trade,
            ..
        })
    ));
    assert_eq!(
        reduce(&mut model, UiEvent::ModalInput("250".into())),
        vec![ServerAction::Trade(TradeIntent::SetGold { gold: 250 })]
    );

    reduce(&mut model, UiEvent::TradeGoldInputRequested);
    assert!(reduce(&mut model, UiEvent::ModalCancel).is_empty());
    assert!(model.modal.is_none());

    reduce(&mut model, UiEvent::TradeGoldInputRequested);
    assert!(reduce(&mut model, UiEvent::ModalInput("not-gold".into())).is_empty());
}

#[test]
fn trade_lock_toggle_and_sparse_slots_preserve_source_identity() {
    let mut model = UiModel::default();
    assert_eq!(
        reduce(&mut model, UiEvent::TradeAction(TradeAct::Lock)),
        vec![ServerAction::Trade(TradeIntent::Lock)]
    );
    assert_eq!(
        reduce(&mut model, UiEvent::TradeAction(TradeAct::Unlock)),
        vec![ServerAction::Trade(TradeIntent::Unlock)]
    );

    let mut world = WorldSnapshot::default();
    world.trade.mine.items.push(offered_item("七号报价", 7));
    world.trade.theirs.items.push(offered_item("二号报价", 2));
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Trade));
    let trade = build_view(&model, &world).trade.unwrap();
    assert_eq!(trade.mine.items.len(), 24);
    assert!(trade.mine.items[0].is_none());
    assert_eq!(trade.mine.items[7].as_ref().unwrap().name, "七号报价");
    assert_eq!(trade.theirs.items[2].as_ref().unwrap().name, "二号报价");
}

#[test]
fn closing_the_trade_window_cancels_the_trade() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Trade),
    );

    // Act
    let actions = xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::CloseWindow(xlqy_core::WindowId::Trade),
    );

    // Assert
    assert_eq!(
        actions,
        vec![xlqy_core::ServerAction::Trade(
            xlqy_core::TradeIntent::Cancel
        )]
    );
}

#[test]
fn opening_a_left_dock_window_over_trade_cancels_the_trade() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Trade),
    );

    // Act
    let actions = xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Character),
    );

    // Assert
    assert!(actions.contains(&xlqy_core::ServerAction::Trade(
        xlqy_core::TradeIntent::Cancel
    )));
}
