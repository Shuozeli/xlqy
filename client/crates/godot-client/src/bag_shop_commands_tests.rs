//! What the taps of the bag, warehouse, shop and skill sheets lead to: each
//! test plays the verb a `.gd` script sends through the shared reducer and
//! reads the questions it opens and the actions that would leave the phone.

use super::*;
use crate::ui::{
    ItemDef, ItemInstance, ItemKind, Modal, ServerAction, ShopEntry, ShopKind, ShopSnap, SlotRef,
    UiModel, WorldSnapshot,
};

fn act(verb: &str, arg: &str, idx: u64) -> ServerAction {
    ServerAction::Act {
        verb: verb.into(),
        arg: arg.into(),
        idx,
    }
}

fn definition(id: &str, kind: ItemKind) -> ItemDef {
    ItemDef {
        definition_id: id.into(),
        name: id.into(),
        kind,
        ..Default::default()
    }
}

/// Source kind of food, which stacks.
const FOOD_KIND: i64 = 11;

fn item(slot: i64, id: &str, qty: i64) -> ItemInstance {
    ItemInstance {
        i: slot,
        definition_id: id.into(),
        name: id.into(),
        qty,
        equip_slot: if id == "药" { FOOD_KIND } else { 0 },
        ..Default::default()
    }
}

fn entry(id: &str, available: bool) -> ShopEntry {
    ShopEntry {
        item_id: id.into(),
        item_name: id.into(),
        unit_price: 10,
        available,
        ..Default::default()
    }
}

/// A hero with a few goods, standing at a shop of `kind`.
fn world(kind: ShopKind) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.item_defs = vec![
        definition("药", ItemKind::Food),
        definition("刀", ItemKind::Weapon),
        definition("虎", ItemKind::Pet),
    ]
    .into();
    world.shop = Some(ShopSnap {
        shop_id: "shop".into(),
        kind,
        npc_id: "npc".into(),
        items: vec![entry("药", true), entry("刀", true), entry("药", false)],
        ..Default::default()
    });
    world
}

/// Runs one tap. The second value counts commands built in the bridge itself,
/// past the shared checks and questions.
fn tap(
    model: &mut UiModel,
    world: &WorldSnapshot,
    (verb, arg, a, b): (&str, &str, i32, i32),
) -> (Vec<ServerAction>, usize) {
    let mut actions = Actions::default();
    let mut events = Vec::new();
    execute_commands(
        vec![MobileCmd {
            verb: verb.into(),
            arg: arg.into(),
            a,
            b,
        }],
        &mut MobileRuntimeState::default(),
        true,
        0.0,
        &mut Vec::new(),
        world,
        model,
        &mut Walker::default(),
        &MapGrid::default(),
        &mut actions,
        &mut events,
        &mut Default::default(),
    );
    let mut world = world.clone();
    let sent = events
        .into_iter()
        .flat_map(|event| ui::dispatch_with_world(model, event, &mut world))
        .collect();
    (sent, actions.0.len())
}

const NOTHING: (Vec<ServerAction>, usize) = (Vec::new(), 0);

fn notice(model: &UiModel) -> &str {
    match model.modal.as_ref() {
        Some(Modal::Notice { msg, .. }) => msg,
        _ => panic!("no notice"),
    }
}

fn answer(model: &mut UiModel, world: &WorldSnapshot, text: &str) -> Vec<ServerAction> {
    tap(model, world, ("modal_input", text, 0, 0)).0
}

// ── Purchases ────────────────────────────────────────────────────────────

#[test]
fn stacked_goods_ask_for_a_quantity_before_anything_is_bought() {
    for kind in [ShopKind::Normal, ShopKind::Cash] {
        // Arrange
        let (mut model, world) = (UiModel::default(), world(kind));
        // Act
        let sent = tap(&mut model, &world, ("shop_buy", "", 0, 1));
        // Assert
        assert_eq!(sent, NOTHING);
        assert!(matches!(model.modal, Some(Modal::ShopQuantityInput { .. })));
    }
}

#[test]
fn the_typed_quantity_is_bought() {
    // Arrange
    let (mut model, world) = (UiModel::default(), world(ShopKind::Cash));
    tap(&mut model, &world, ("shop_buy", "", 0, 1));
    // Act
    let sent = answer(&mut model, &world, "37");
    // Assert
    assert!(
        matches!(&sent[..], [ServerAction::BuyItem { quantity: 37, item_name, .. }] if item_name == "药"),
        "{sent:?}"
    );
}

#[test]
fn a_single_piece_is_bought_after_the_question() {
    // Arrange
    let (mut model, world) = (UiModel::default(), world(ShopKind::Normal));
    // Act
    let asked = tap(&mut model, &world, ("shop_buy", "", 1, 5));
    let sent = tap(&mut model, &world, ("modal_confirm", "", 0, 0)).0;
    // Assert
    assert_eq!(asked, NOTHING);
    assert!(
        matches!(sent[..], [ServerAction::BuyItem { quantity: 1, .. }]),
        "{sent:?}"
    );
}

#[test]
fn goods_that_cannot_be_bought_say_so() {
    // Arrange
    let (mut model, world) = (UiModel::default(), world(ShopKind::Normal));
    // Act
    let sent = tap(&mut model, &world, ("shop_buy", "", 2, 1));
    // Assert
    assert_eq!(sent, NOTHING);
    assert_eq!(notice(&model), "这件商品现在不能购买");
}

// ── Selling and services ─────────────────────────────────────────────────

#[test]
fn a_whole_stack_is_sold_after_the_question_when_the_player_wants_it() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    model.system_options[ui::SystemOption::ConfirmItemSale.index()] = true;
    world.bag = vec![item(3, "药", 1_500)];
    // Act
    let asked = tap(&mut model, &world, ("shop_sell", "", 3, 0));
    let sent = tap(&mut model, &world, ("modal_confirm", "", 0, 0)).0;
    // Assert
    assert_eq!(asked, NOTHING);
    assert!(
        matches!(
            sent[..],
            [ServerAction::SellItem {
                bag_slot: 3,
                quantity: 1_500,
                ..
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_part_of_a_stack_is_split_off_and_sold_as_a_whole_stack() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(0, "药", 4)];
    // Act
    let sent = tap(&mut model, &world, ("shop_sell", "", 0, 1)).0;
    // Assert: the split lands in the first free slot, which is what is sold.
    assert_eq!(sent[0], act("itemsplit", "1", 0));
    assert!(
        matches!(
            sent[1..],
            [ServerAction::SellItem {
                bag_slot: 1,
                quantity: 1,
                ..
            }]
        ),
        "{sent:?}"
    );
    assert!(model.modal.is_none());
}

#[test]
fn a_bound_stack_is_refused_before_anything_is_split() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![ItemInstance {
        bound: true,
        ..item(0, "药", 4)
    }];
    // Act
    let sent = tap(&mut model, &world, ("shop_sell", "", 0, 1));
    // Assert
    assert_eq!(sent, NOTHING);
}

#[test]
fn a_sale_never_asks_for_more_than_the_stack() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(3, "药", 4)];
    // Act
    let sent = tap(&mut model, &world, ("shop_sell", "", 3, 99)).0;
    // Assert
    assert!(
        matches!(sent[..], [ServerAction::SellItem { quantity: 4, .. }]),
        "{sent:?}"
    );
}

#[test]
fn the_bag_sells_to_the_open_shop() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(3, "药", 4)];
    // Act
    let sent = tap(&mut model, &world, ("sell_bag", "", 3, 0)).0;
    // Assert
    assert!(
        matches!(
            sent[..],
            [ServerAction::SellItem {
                bag_slot: 3,
                quantity: 4,
                ..
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn the_bag_says_why_it_cannot_sell_without_a_shop() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    (world.shop, world.bag) = (None, vec![item(3, "药", 4)]);
    // Act
    let sent = tap(&mut model, &world, ("sell_bag", "", 3, 0));
    // Assert
    assert_eq!(sent, NOTHING);
    assert_eq!(notice(&model), "商店买卖时才可出售");
}

// ── Item menu ────────────────────────────────────────────────────────────

#[test]
fn binding_asks_before_the_talisman_is_used_up() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(7, "刀", 1)];
    // Act
    let asked = tap(&mut model, &world, ("bind_item", "", 7, 0));
    let question = model.modal.clone();
    let sent = tap(&mut model, &world, ("modal_confirm", "", 0, 0)).0;
    // Assert
    assert_eq!(asked, NOTHING);
    assert!(matches!(question, Some(Modal::Confirm { .. })));
    assert_eq!(sent, [act("itembind", "", 7)]);
}

#[test]
fn a_split_asks_how_many() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(5, "药", 5)];
    // Act
    let asked = tap(&mut model, &world, ("split_bag", "", 5, 1));
    let sent = answer(&mut model, &world, "3");
    // Assert
    assert_eq!(asked, NOTHING);
    assert_eq!(sent, [act("itemsplit", "3", 5)]);
}

#[test]
fn a_split_with_a_full_bag_says_so() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = (0..i64::from(ui::BAG_SLOT_COUNT))
        .map(|i| item(i, "药", 5))
        .collect();
    // Act
    let sent = tap(&mut model, &world, ("split_bag", "", 5, 1));
    // Assert
    assert_eq!(sent, NOTHING);
    assert_eq!(notice(&model), "背包已满");
}

#[test]
fn an_unbound_pet_is_not_renamed_and_the_reason_is_shown() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(2, "虎", 1)];
    // Act
    let sent = tap(&mut model, &world, ("pet_rename", "", 2, 0));
    // Assert
    assert_eq!(sent, NOTHING);
    assert_eq!(notice(&model), "宠物认主之后才可以命名。");
}

#[test]
fn a_bound_pet_gets_the_typed_name() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![ItemInstance {
        bound: true,
        ..item(2, "虎", 1)
    }];
    // Act
    tap(&mut model, &world, ("pet_rename", "", 2, 0));
    let sent = answer(&mut model, &world, "小白");
    // Assert
    assert_eq!(sent, [act("itemrenamepet", "小白", 2)]);
}

#[test]
fn locking_asks_for_the_password_twice() {
    // Arrange
    let (mut model, world) = (UiModel::default(), world(ShopKind::Normal));
    tap(&mut model, &world, ("toggle_bag_lock", "", 0, 0));
    // Act
    let first = answer(&mut model, &world, "1234");
    let wrong = answer(&mut model, &world, "1243");
    // Assert
    assert_eq!((first, wrong), (vec![], vec![]));
    assert_eq!(notice(&model), "两次输入的密码不一致！");
}

#[test]
fn a_locked_bag_is_unlocked_with_one_password() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.item_locked = true;
    tap(&mut model, &world, ("toggle_bag_lock", "", 0, 0));
    // Act
    let sent = answer(&mut model, &world, "1234");
    // Assert
    assert_eq!(sent, [act("itemunlock", "1234", 0)]);
}

// ── Moving items ─────────────────────────────────────────────────────────

#[test]
fn an_item_goes_to_the_chosen_slot() {
    use SlotRef::{Bag, QuickItem, Storage};
    // Arrange
    let mut world = world(ShopKind::Normal);
    world.bag = vec![item(1, "药", 4), item(2, "刀", 1)];
    world.store = vec![item(5, "药", 6)];
    world.quick_items = vec![item(0, "药", 2), item(1, "药", 3)];
    for (route, from, to, expected) in [
        ("bag>bag", 1, 2, act("movebag", "1", 2)),
        (
            "bag>store",
            1,
            5,
            ServerAction::MoveItem {
                from: Bag(1),
                to: Storage(5),
            },
        ),
        (
            "store>bag",
            5,
            2,
            ServerAction::MoveItem {
                from: Storage(5),
                to: Bag(2),
            },
        ),
        (
            "store>store",
            5,
            63,
            ServerAction::MoveItem {
                from: Storage(5),
                to: Storage(63),
            },
        ),
        (
            "quick>quick",
            0,
            1,
            ServerAction::MoveItem {
                from: QuickItem(0),
                to: QuickItem(1),
            },
        ),
        (
            "quick>bag",
            0,
            9,
            ServerAction::MoveItem {
                from: QuickItem(0),
                to: Bag(9),
            },
        ),
    ] {
        // Act
        let (sent, _) = tap(
            &mut UiModel::default(),
            &world,
            ("move_item", route, from, to),
        );
        // Assert
        assert_eq!(sent, [expected], "{route}");
    }
}

#[test]
fn an_empty_or_unknown_slot_moves_nothing() {
    // Arrange
    let mut world = world(ShopKind::Normal);
    world.bag = vec![item(1, "药", 4)];
    for (route, from, to) in [
        ("bag>bag", 8, 2),
        ("bag>bag", 1, 1),
        ("bag>bag", 1, 1000),
        ("bag>craft", 1, 0),
    ] {
        let mut model = UiModel::default();
        // Act
        let sent = tap(&mut model, &world, ("move_item", route, from, to));
        // Assert
        assert_eq!(sent, NOTHING, "{route} {from} {to}");
        assert!(model.carried.is_none());
    }
}

#[test]
fn storing_joins_a_stack_of_the_same_goods_first() {
    // Arrange: the bound stack in slot 1 and the full one in slot 2 do not fit.
    let mut world = world(ShopKind::Normal);
    world.bag = vec![item(1, "药", 4)];
    world.store = vec![
        ItemInstance {
            bound: true,
            ..item(1, "药", 6)
        },
        item(2, "药", 9_998),
        item(7, "药", 6),
    ];
    // Act
    let (sent, _) = tap(&mut UiModel::default(), &world, ("to_storage", "", 1, 0));
    // Assert
    let (from, to) = (SlotRef::Bag(1), SlotRef::Storage(7));
    assert_eq!(sent, [ServerAction::MoveItem { from, to }]);
}

#[test]
fn storing_gear_takes_the_first_free_slot() {
    // Arrange
    let mut world = world(ShopKind::Normal);
    world.bag = vec![item(1, "刀", 1)];
    world.store = vec![item(0, "刀", 1)];
    // Act
    let (sent, _) = tap(&mut UiModel::default(), &world, ("to_storage", "", 1, 0));
    // Assert
    let (from, to) = (SlotRef::Bag(1), SlotRef::Storage(1));
    assert_eq!(sent, [ServerAction::MoveItem { from, to }]);
}

#[test]
fn a_full_warehouse_or_bag_says_so() {
    // Arrange
    let mut world = world(ShopKind::Normal);
    world.bag = (0..i64::from(ui::BAG_SLOT_COUNT))
        .map(|i| item(i, "刀", 1))
        .collect();
    world.store = (0..2000).map(|i| item(i, "刀", 1)).collect();
    world.quick_items = vec![item(3, "药", 5)];
    for (verb, slot, reason) in [
        ("to_storage", 1, "仓库已满"),
        ("from_storage", 1, "背包已满"),
        ("unbind_quick_item", 3, "背包已满"),
    ] {
        let mut model = UiModel::default();
        // Act
        let sent = tap(&mut model, &world, (verb, "", slot, 0));
        // Assert
        assert_eq!(sent, NOTHING, "{verb}");
        assert_eq!(notice(&model), reason, "{verb}");
    }
}

// ── Character ────────────────────────────────────────────────────────────

#[test]
fn stat_points_are_staged_only_while_there_are_some() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.char.base_pts = 7;
    // Act
    tap(&mut model, &world, ("alloc_stat", "Str", 5, 0));
    tap(&mut model, &world, ("alloc_stat", "Cel", 5, 0));
    // Assert
    assert_eq!(model.pending_alloc, [5, 2, 0, 0]);
}

fn skilled(levels: &[(&str, i64)]) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    let definitions = levels.iter().map(|(id, _)| ui::SkillDef {
        skill_id: (*id).into(),
        name: (*id).into(),
        ..Default::default()
    });
    world.skill_defs = definitions.collect::<Vec<_>>().into();
    for (id, level) in levels {
        world.skills.push(ui::SkillEntry {
            skill_id: (*id).into(),
            name: (*id).into(),
            level: *level,
            ..Default::default()
        });
    }
    world
}

#[test]
fn a_skill_without_a_level_stays_off_the_quick_bar() {
    // Arrange
    let (mut model, world) = (UiModel::default(), skilled(&[("火", 0)]));
    // Act
    let sent = tap(&mut model, &world, ("bind_skill", "火", 4, 0));
    // Assert
    assert_eq!(sent, NOTHING);
    assert_eq!(notice(&model), "加点后才能放到快捷栏");
}

#[test]
fn two_quick_skills_change_places() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), skilled(&[("火", 1), ("冰", 1)]));
    world.quick_skill_ids[2] = "火".into();
    world.quick_skill_ids[5] = "冰".into();
    // Act
    let (sent, _) = tap(&mut model, &world, ("bind_skill", "火", 5, 0));
    // Assert
    assert_eq!(
        sent,
        [act("assignskill", "火", 5), act("assignskill", "冰", 2),]
    );
    assert!(model.picked_skill.is_none());
}

#[test]
fn the_last_bag_page_can_sell_and_move_without_addressing_a_low_slot() {
    let (mut model, mut world) = (UiModel::default(), world(ShopKind::Normal));
    world.bag = vec![item(231, "药", 1), item(999, "药", 4)];
    let sold = tap(&mut model, &world, ("sell_bag", "", 999, 0)).0;
    assert!(matches!(
        sold[..],
        [ServerAction::SellItem {
            bag_slot: 999,
            quantity: 4,
            ..
        }]
    ));
    let moved = tap(&mut model, &world, ("move_item", "bag>bag", 999, 256)).0;
    assert_eq!(moved, [act("movebag", "999", 256)]);
}

#[test]
fn storage_batch_keeps_unsigned_guards_and_needs_the_open_sheet() {
    let (mut model, world) = (UiModel::default(), world(ShopKind::Normal));
    let cmd = ("storage_batch", "0:45,1999:18446744073709551615", 0, 0);
    assert!(tap(&mut model, &world, cmd).0.is_empty());
    ui::reduce(&mut model, ui::UiEvent::OpenWindow(ui::WindowId::Storage));
    let sent = tap(&mut model, &world, cmd).0;
    assert_eq!(
        sent,
        [ServerAction::StoreBatch {
            deposit: false,
            picks: vec![(0, 45), (1999, u64::MAX)]
        }]
    );
    assert!(tap(&mut model, &world, ("storage_batch", "1:5,2:", 1, 0))
        .0
        .is_empty());
}
