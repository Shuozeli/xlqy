//! 光标容器机制：取消放回 + 点回源格释放。（换位/交换的持久化见 movebag.rs）
mod common;
use common::{sim, world};
use xlqy_core::{reduce, slot_occupant, ItemInstance, ItemRef, SlotRef, UiEvent};

#[test]
fn cancel_returns_item_to_source() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:1"); // 拿起 暗龙冠
    assert_eq!(s.view().cursor.unwrap().name, "暗龙冠");
    assert!(
        s.view().inventory.unwrap().bag[1].item.is_none(),
        "拿起时源格空"
    );

    s.dispatch("cancel");
    assert!(s.view().cursor.is_none(), "取消 → 光标空");
    assert_eq!(
        s.view().inventory.unwrap().bag[1]
            .item
            .as_ref()
            .unwrap()
            .name,
        "暗龙冠",
        "物品回到源格"
    );
    assert!(s.actions_sent().is_empty(), "全程不发服务器");
}

#[test]
fn drop_back_on_source_releases() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:1"); // 拿起
    s.dispatch("slotclick:Bag:1"); // 又点回源格 → 放下
    assert!(s.view().cursor.is_none(), "点回源格 → 释放");
    assert_eq!(
        s.view().inventory.unwrap().bag[1]
            .item
            .as_ref()
            .unwrap()
            .name,
        "暗龙冠"
    );
    assert!(s.actions_sent().is_empty());
}

#[test]
fn authoritative_server_cursor_can_be_dropped_into_the_bag() {
    let mut s = sim();
    let item = ItemRef {
        name: "止血散".into(),
        qty: 1,
        ..Default::default()
    };
    assert!(reduce(&mut s.model, UiEvent::SyncServerCursor(Some(item.clone())),).is_empty());
    assert_eq!(s.model.carried.as_ref().unwrap().source, SlotRef::Cursor);

    let actions = reduce(
        &mut s.model,
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(10),
            occupant: None,
        },
    );
    assert!(matches!(
        actions.as_slice(),
        [xlqy_core::ServerAction::Act { verb, idx: 10, .. }]
            if verb == "movefromcursor"
    ));
    assert!(s.model.carried.is_none());
}

#[test]
fn authoritative_cursor_is_singleton_regardless_of_item_source_index() {
    let mut world = world();
    world.cursor = Some(ItemInstance {
        i: 17,
        name: "止血散".into(),
        qty: 1,
        ..Default::default()
    });

    let item = slot_occupant(&world, SlotRef::Cursor).expect("singleton cursor item");
    assert_eq!(item.name, "止血散");
    assert_eq!(item.server_idx, 0);
}

#[test]
fn ground_click_while_carrying_a_bag_item_asks_to_destroy_it() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    model.carried = Some(xlqy_core::Carried {
        source: xlqy_core::SlotRef::Bag(4),
        item: ItemRef {
            id: 71,
            name: "馒头".into(),
            qty: 3,
            ..Default::default()
        },
    });

    // Act
    let actions = xlqy_core::reduce(&mut model, xlqy_core::UiEvent::GroundClickWhileCarrying);

    // Assert
    assert!(actions.is_empty());
    assert!(model.carried.is_some());
    assert!(matches!(
        &model.modal,
        Some(xlqy_core::Modal::Confirm { msg, on_ok: xlqy_core::ServerAction::Discard { guard: 71, .. }, .. })
            if msg.contains("丢弃「馒头」×3") && msg.contains("不会落地")
    ));
}

#[test]
fn confirming_the_destroy_sends_drop_and_empties_the_cursor() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    model.carried = Some(xlqy_core::Carried {
        source: xlqy_core::SlotRef::Bag(4),
        item: xlqy_core::ItemRef {
            id: 71,
            name: "馒头".into(),
            qty: 3,
            ..Default::default()
        },
    });
    xlqy_core::reduce(&mut model, xlqy_core::UiEvent::GroundClickWhileCarrying);

    // Act
    let actions = xlqy_core::reduce(&mut model, xlqy_core::UiEvent::ModalConfirm);

    // Assert
    assert_eq!(
        actions,
        vec![xlqy_core::ServerAction::Discard {
            target: xlqy_core::DiscardTarget::Drop {
                slot: 4,
                quantity: 3
            },
            guard: 71,
        }]
    );
    assert!(model.carried.is_none());
}

#[test]
fn dropping_the_last_bag_stack_requires_confirmation_and_rejects_a_changed_quantity() {
    use xlqy_core::{reduce_with_world, Modal, UiModel, WorldSnapshot};
    let mut world = WorldSnapshot::default();
    world.bag.push(ItemInstance {
        i: 199,
        name: "止血散".into(),
        qty: 8,
        discard_guard: 71,
        ..Default::default()
    });
    let mut model = UiModel::default();
    let drop = UiEvent::DropSlot(SlotRef::Bag(199));
    assert!(reduce_with_world(&mut model, drop, &world).is_empty());
    assert!(matches!(&model.modal, Some(Modal::Confirm { msg, .. }) if msg.contains("止血散」×8")));
    world.bag[0].qty = 9;
    world.bag[0].discard_guard = 72;
    assert!(reduce_with_world(&mut model, UiEvent::ModalConfirm, &world).is_empty());
    assert!(matches!(&model.modal, Some(Modal::Notice { msg, .. }) if msg.contains("物品已变化")));
}

#[test]
fn ground_click_while_holding_a_skill_drops_the_skill() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    model.picked_skill = Some("dao/jian".into());

    // Act
    let actions = xlqy_core::reduce(&mut model, xlqy_core::UiEvent::GroundClickWhileCarrying);

    // Assert
    assert!(actions.is_empty());
    assert!(model.picked_skill.is_none());
    assert!(model.modal.is_none());
}
