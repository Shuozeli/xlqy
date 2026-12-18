//! Source client pre-checks and prompt texts: item menu 命名/认主/拆分
//! (ITEM-16), stall purchase (SHOP-19), warehouse/stall prompts (SHOP-11/13),
//! chat channel refusals (CHAT-05/CHAR-16) and notices kept in the system
//! log (CHAT-08).
use xlqy_core::world::ItemDef;
use xlqy_core::{
    chat_channel, dispatch_with_world, reduce, reduce_with_world, ChatChannel, ItemInstance,
    ItemKind, ItemRef, Modal, ServerAction, SlotRef, StoreGoldDirection, UiEvent, UiModel,
    WorldSnapshot,
};

fn world_with(kind: ItemKind, bound: bool) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.char.level = 30;
    world.bag.push(ItemInstance {
        i: 3,
        definition_id: "item-测试".into(),
        name: "测试".into(),
        qty: 5,
        bound,
        ..Default::default()
    });
    world.item_defs = std::sync::Arc::new(vec![ItemDef {
        definition_id: "item-测试".into(),
        name: "测试".into(),
        kind,
        ..Default::default()
    }]);
    world
}

fn open_menu(model: &mut UiModel, qty: u32) {
    reduce(
        model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Bag(3),
            occupant: ItemRef {
                name: "测试".into(),
                qty,
                server_idx: 3,
                ..Default::default()
            },
            anchor_x: 0,
            anchor_y: 0,
        },
    );
}

fn notice(model: &UiModel) -> Option<&str> {
    match model.modal.as_ref() {
        Some(Modal::Notice { msg, .. }) => Some(msg),
        _ => None,
    }
}

fn prompt(model: &UiModel) -> Option<&str> {
    match model.modal.as_ref() {
        Some(Modal::Input { prompt, .. })
        | Some(Modal::StoreGoldInput { prompt, .. })
        | Some(Modal::VendingPriceInput { prompt, .. }) => Some(prompt),
        Some(Modal::Confirm { msg, .. }) => Some(msg),
        _ => None,
    }
}

#[test]
fn naming_a_non_pet_is_refused_before_the_prompt() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Weapon, true);
    open_menu(&mut model, 1);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ActivateItemMenu(2), &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("只有宠物才可以命名。"));
}

#[test]
fn naming_an_unbound_pet_is_refused_before_the_prompt() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Pet, false);
    open_menu(&mut model, 1);

    // Act
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(2), &world);

    // Assert
    assert_eq!(notice(&model), Some("宠物认主之后才可以命名。"));
}

#[test]
fn naming_a_bound_pet_prompts_with_the_source_text() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Pet, true);
    open_menu(&mut model, 1);

    // Act
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(2), &world);

    // Assert
    assert_eq!(prompt(&model), Some("输入宠物名称："));
}

#[test]
fn binding_confirms_with_the_source_text() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Weapon, false);
    open_menu(&mut model, 1);

    // Act
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(3), &world);

    // Assert
    assert_eq!(prompt(&model), Some("确定对这件物品进行滴血认主吗？"));
}

#[test]
fn confirming_the_bind_of_a_bound_item_sends_nothing_and_shows_the_source_notice() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Weapon, true);
    open_menu(&mut model, 1);
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(3), &world);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ModalConfirm, &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("此物品已经认主。"));
}

#[test]
fn splitting_prompts_with_the_source_text() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with(ItemKind::Material, false);
    open_menu(&mut model, 5);

    // Act
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(4), &world);

    // Assert
    assert_eq!(prompt(&model), Some("输入拆分数量："));
}

fn buy(available: u16, unit_price: u64) -> UiEvent {
    UiEvent::VendingBuyRequested {
        seller_id: "entity/player/摊主".into(),
        slot: 0,
        available,
        expected_unit_price: unit_price,
    }
}

#[test]
fn stall_purchase_below_level_ten_is_refused() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with(ItemKind::Material, false);
    world.char.level = 9;

    // Act
    let actions = reduce_with_world(&mut model, buy(1, 10), &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("十级以下不能摆摊交易"));
}

#[test]
fn confirming_a_stall_purchase_without_enough_gold_sends_nothing() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with(ItemKind::Material, false);
    world.char.gold = 99;
    reduce_with_world(&mut model, buy(1, 100), &world);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ModalConfirm, &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("你没有足够的仙币购买这件物品"));
}

#[test]
fn a_stall_quantity_beyond_the_gold_is_refused_after_the_quantity_box() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with(ItemKind::Material, false);
    world.char.gold = 250;
    reduce_with_world(&mut model, buy(5, 100), &world);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ModalInput("3".into()), &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("你没有足够的仙币购买这件物品"));
}

#[test]
fn an_affordable_stall_purchase_is_sent() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with(ItemKind::Material, false);
    world.char.gold = 300;
    reduce_with_world(&mut model, buy(5, 100), &world);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ModalInput("3".into()), &world);

    // Assert
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::BuyVendingItem { quantity: 3, .. }]
    ));
}

#[test]
fn warehouse_gold_prompts_use_the_source_text_and_v3_u64_digits() {
    // Arrange
    let mut model = UiModel::default();
    reduce(
        &mut model,
        UiEvent::StoreGoldInputRequested {
            direction: StoreGoldDirection::Withdraw,
            available: 1_000,
        },
    );

    // Act: XLQY 3.0 allows multi-亿 u64 inputs (up to 18 digits).
    reduce(&mut model, UiEvent::ModalDraftChanged("1234567890".into()));

    // Assert
    assert_eq!(prompt(&model), Some("输入取钱数量："));
    assert_eq!(model.modal_draft, "1234567890");
}

#[test]
fn stall_price_prompt_uses_the_source_text() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::VendingPriceInputRequested { slot: 0 });

    // Assert
    assert_eq!(prompt(&model), Some("摆摊标价（单价）："));
}

fn chat_world(level: i64) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.char.level = level;
    world
}

fn submit_on(channel: ChatChannel, world: &WorldSnapshot) -> (Vec<ServerAction>, UiModel) {
    let mut model = UiModel::default();
    model.chat_channel = channel;
    let actions = reduce_with_world(&mut model, UiEvent::ChatSubmit("大家好".into()), world);
    (actions, model)
}

#[test]
fn channel_refusals_use_the_source_client_texts() {
    // Arrange
    let low = chat_world(9);
    let cases = [
        (ChatChannel::World, "20级以下不能使用世界频道发言"),
        (ChatChannel::Map, "10级以下不能使用区域频道发言"),
        (ChatChannel::Team, "您还没有组队"),
        (ChatChannel::Guild, "您还没有帮派"),
        (ChatChannel::Private, "没有私聊对象"),
    ];

    // Act
    let refused = cases.map(|(channel, _)| {
        let (actions, model) = submit_on(channel, &low);
        (actions.is_empty(), model.chat_notice, model.chat_draft)
    });

    // Assert
    for ((_, text), (empty, notice, draft)) in cases.iter().zip(refused) {
        assert!(empty, "{text}");
        assert_eq!(notice.as_deref(), Some(*text));
        assert!(draft.is_empty());
    }
}

#[test]
fn a_level_twenty_character_may_use_the_world_channel() {
    // Arrange
    let world = chat_world(20);

    // Act
    let (actions, _) = submit_on(ChatChannel::World, &world);

    // Assert
    assert_eq!(actions.len(), 1);
}

#[test]
fn the_repeat_check_precedes_the_level_check() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_channel = ChatChannel::World;
    model.clock_ms = 10_000;
    reduce_with_world(
        &mut model,
        UiEvent::ChatSubmit("出售装备".into()),
        &chat_world(30),
    );
    model.clock_ms = 20_000;

    // Act
    reduce_with_world(
        &mut model,
        UiEvent::ChatSubmit("出售装备".into()),
        &chat_world(5),
    );

    // Assert
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("请不要在短时间内说相同的话")
    );
}

#[test]
fn local_notices_become_system_log_lines() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = chat_world(30);

    // Act
    dispatch_with_world(&mut model, UiEvent::ChatChannelFilter(4), &mut world);
    dispatch_with_world(&mut model, UiEvent::ChatChannelFilter(4), &mut world);

    // Assert
    let lines: Vec<_> = world
        .chat_log
        .iter()
        .filter(|line| line.channel == chat_channel::SYSTEM)
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(lines, ["你关闭了派聊", "你打开了派聊"]);
    assert!(model.chat_notice.is_none());
}
