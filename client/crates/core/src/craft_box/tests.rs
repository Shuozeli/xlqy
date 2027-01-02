use crate::auto_enhance::AutoEnhanceUiEvent;
use crate::craft_box::{blocked_reason, max_pieces, CraftBoxUiEvent};
use crate::dispatch_with_world;
use crate::equipment_inlay::EquipmentInlayUiEvent;
use crate::equipment_workshop::{
    auto_enhance_blocked, dispatch_workshop, enhance_blocked, EquipmentWorkshopUiEvent,
};
use crate::event::{ServerAction, UiEvent};
use crate::model::{EquipSlot, Modal, SlotRef, UiModel, WindowId, BAG_SLOT_COUNT};
use crate::world::{
    CraftIngredientDef, CraftPhase, CraftRecipeDef, CraftResult, ItemInstance, SkillEntry,
    WorldSnapshot,
};

const MATERIAL_KIND: i64 = 10;

fn stack(slot: i64, name: &str, qty: i64) -> ItemInstance {
    ItemInstance {
        i: slot,
        name: name.into(),
        qty,
        equip_slot: MATERIAL_KIND,
        ..ItemInstance::default()
    }
}

fn gear(slot: i64, name: &str, kind: i64) -> ItemInstance {
    ItemInstance {
        i: slot,
        name: name.into(),
        qty: 1,
        equippable: true,
        equip_slot: kind,
        item_class: 1,
        ..ItemInstance::default()
    }
}

fn sword(slot: i64) -> ItemInstance {
    gear(slot, "虎影刀", 6)
}

fn recipe(action: u8, name: &str, needs: &[(&str, u16)]) -> CraftRecipeDef {
    CraftRecipeDef {
        action,
        recipe: name.into(),
        output_item_name: name.into(),
        output_quantity: 1,
        required_skill: "制药".into(),
        available: true,
        ingredients: needs
            .iter()
            .map(|(item, quantity)| CraftIngredientDef {
                item_name: (*item).into(),
                quantity: *quantity,
                available: true,
                ..CraftIngredientDef::default()
            })
            .collect(),
        ..CraftRecipeDef::default()
    }
}

/// A player at level 50 who knows 制药, with the 生活技能 window open.
fn scene(action: u8) -> (UiModel, WorldSnapshot) {
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    world.char.level = 50;
    world.skills.push(SkillEntry {
        name: "制药".into(),
        level: 3,
        ..SkillEntry::default()
    });
    dispatch_with_world(
        &mut model,
        UiEvent::OpenWindow(WindowId::LifeSkill),
        &mut world,
    );
    dispatch_with_world(
        &mut model,
        UiEvent::SelectCraftOperation(action),
        &mut world,
    );
    (model, world)
}

fn tap(
    model: &mut UiModel,
    world: &mut WorldSnapshot,
    event: CraftBoxUiEvent,
) -> Vec<ServerAction> {
    dispatch_with_world(model, UiEvent::CraftBox(event), world)
}

/// Do the moves as the server does: merge equal stacks, else swap.
fn serve(world: &mut WorldSnapshot, actions: &[ServerAction]) {
    fn list(world: &mut WorldSnapshot, slot: SlotRef) -> (&mut Vec<ItemInstance>, i64) {
        match slot {
            SlotRef::Bag(i) => (&mut world.bag, i64::from(i)),
            SlotRef::LifeSkill(i) => (&mut world.craft, i64::from(i)),
            SlotRef::Equip(worn) => (&mut world.equip, i64::from(worn.to_idx())),
            other => panic!("unexpected slot {other:?}"),
        }
    }
    fn take(world: &mut WorldSnapshot, slot: SlotRef) -> Option<ItemInstance> {
        let (items, i) = list(world, slot);
        let at = items.iter().position(|item| item.i == i)?;
        Some(items.remove(at))
    }
    for action in actions {
        let ServerAction::MoveItem { from, to } = action else {
            continue;
        };
        let mut item = take(world, *from).expect("an item to move");
        if let Some(mut there) = take(world, *to) {
            if there.stacks_with(&item) {
                item.qty += there.qty;
            } else {
                let (items, i) = list(world, *from);
                there.i = i;
                items.push(there);
            }
        }
        let (items, i) = list(world, *to);
        item.i = i;
        items.push(item);
    }
}

fn confirmed(model: &mut UiModel, world: &mut WorldSnapshot) -> Vec<ServerAction> {
    dispatch_with_world(model, UiEvent::ModalConfirm, world)
}

#[test]
fn each_item_operation_asks_and_then_sends_itself() {
    for action in [10, 11, 13, 16, 17, 18, 19, 20] {
        // Arrange
        let (mut model, mut world) = scene(action);
        world.bag.push(stack(5, "铁矿石", 1));
        let moves = tap(
            &mut model,
            &mut world,
            CraftBoxUiEvent::Put(SlotRef::Bag(5)),
        );
        serve(&mut world, &moves);
        world.craft[0].discard_guard = 37;

        // Act
        let before = tap(
            &mut model,
            &mut world,
            CraftBoxUiEvent::Start { quantity: 1 },
        );
        let sent = confirmed(&mut model, &mut world);

        // Assert
        assert!(before.is_empty(), "operation {action} asks first");
        if action == 20 {
            assert_eq!(
                sent,
                [ServerAction::Discard {
                    target: crate::DiscardTarget::Craft(0),
                    guard: 37
                }]
            );
            continue;
        }
        assert_eq!(
            sent,
            [ServerAction::Craft {
                action,
                recipe: String::new(),
                quantity: 1
            }],
        );
    }
}

#[test]
fn refine_asks_the_server_for_the_price() {
    // Arrange
    let (mut model, mut world) = scene(14);
    world.craft.push(sword(0));

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert_eq!(sent, [ServerAction::CraftPrompt { action: 14 }]);
}

#[test]
fn start_without_an_item_says_why() {
    // Arrange
    let (mut model, mut world) = scene(20);

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert!(sent.is_empty());
    assert_eq!(
        blocked_reason(&model, &world).as_deref(),
        Some("请先放入物品")
    );
    assert!(matches!(model.modal, Some(Modal::Notice { ref msg, .. }) if msg == "请先放入物品"));
}

#[test]
fn two_items_are_one_too_many_to_destroy() {
    // Arrange
    let (model, mut world) = scene(20);
    world.craft = vec![sword(0), sword(1)];

    // Act
    let reason = blocked_reason(&model, &world);

    // Assert
    assert_eq!(reason.as_deref(), Some("一次只能销毁一个物品"));
}

#[test]
fn inlay_opens_its_list_away_from_ouyezi_and_stays_open() {
    // Arrange
    let (mut model, mut world) = scene(12);
    world.craft.push(sword(0));

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert_eq!(
        sent,
        [ServerAction::EquipmentInlay(
            EquipmentInlayUiEvent::Open.request()
        )]
    );
    assert!(world.equipment_inlay.open);
}

#[test]
fn a_recipe_takes_the_stack_that_is_big_enough() {
    // Arrange: the first stack is too small and of another quality.
    let (mut model, mut world) = scene(9);
    world.craft_recipes = vec![recipe(9, "宝石", &[("碎片", 5)])].into();
    let mut better = stack(1, "碎片", 3);
    better.quality = 2;
    world.bag = vec![better, stack(4, "碎片", 8)];

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert_eq!(
        sent,
        [ServerAction::MoveItem {
            from: SlotRef::Bag(4),
            to: SlotRef::LifeSkill(0)
        }]
    );
    assert!(matches!(model.modal, Some(Modal::Confirm { .. })));
}

#[test]
fn small_equal_stacks_are_put_together() {
    // Arrange
    let (mut model, mut world) = scene(9);
    world.craft_recipes = vec![recipe(9, "宝石", &[("碎片", 5)])].into();
    world.bag = vec![stack(1, "碎片", 3), stack(4, "碎片", 3)];

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );
    serve(&mut world, &sent);

    // Assert
    assert_eq!(world.craft.len(), 1);
    assert_eq!(world.craft[0].qty, 6);
}

#[test]
fn what_the_player_put_in_is_used_before_the_bag() {
    // Arrange
    let (mut model, mut world) = scene(9);
    world.craft_recipes = vec![recipe(9, "宝石", &[("碎片", 2)])].into();
    let mut better = stack(0, "碎片", 2);
    better.quality = 4;
    world.craft = vec![better];
    world.bag = vec![stack(4, "碎片", 8)];

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert!(sent.is_empty());
    assert!(model.modal.is_some());
}

#[test]
fn a_missing_material_is_named_and_nothing_moves() {
    // Arrange
    let (mut model, mut world) = scene(9);
    world.craft_recipes = vec![recipe(9, "宝石", &[("碎片", 2), ("仙露", 3)])].into();
    world.bag = vec![stack(1, "碎片", 9), stack(2, "仙露", 1)];

    // Act
    let sent = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 1 },
    );

    // Assert
    assert!(sent.is_empty());
    assert!(world.craft.is_empty());
    assert_eq!(
        blocked_reason(&model, &world).as_deref(),
        Some("缺少材料：仙露（有 1，要 3）")
    );
}

#[test]
fn medicine_is_made_in_the_wanted_number() {
    // Arrange
    let (mut model, mut world) = scene(7);
    world.craft_recipes = vec![recipe(7, "止血散", &[("止血草", 2)])].into();
    world.bag = vec![stack(0, "止血草", 25)];

    // Act
    let moves = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 12 },
    );
    let sent = confirmed(&mut model, &mut world);

    // Assert
    assert_eq!(max_pieces(&world, &world.craft_recipes[0]), 12);
    assert_eq!(moves.len(), 1);
    assert_eq!(
        sent,
        [ServerAction::Craft {
            action: 7,
            recipe: "止血散".into(),
            quantity: 12
        }]
    );
}

#[test]
fn gear_is_made_one_at_a_time_whatever_number_is_asked() {
    // Arrange
    let (mut model, mut world) = scene(4);
    world.craft_recipes = vec![recipe(4, "虎影刀", &[("铁矿石", 1)])].into();
    world.bag = vec![stack(0, "铁矿石", 25)];

    // Act
    tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Start { quantity: 5 },
    );
    let sent = confirmed(&mut model, &mut world);

    // Assert
    assert_eq!(
        sent,
        [ServerAction::Craft {
            action: 4,
            recipe: "虎影刀".into(),
            quantity: 1
        }]
    );
}

#[test]
fn start_waits_for_the_running_batch() {
    // Arrange
    let (model, mut world) = scene(20);
    world.craft.push(sword(0));
    let result = |phase, remaining| {
        Some(CraftResult {
            phase,
            ok: true,
            remaining,
            ..CraftResult::default()
        })
    };

    for (craft_result, blocked) in [
        (result(CraftPhase::Pending, 1), true),
        (result(CraftPhase::Completed, 3), true),
        (result(CraftPhase::Completed, 0), false),
    ] {
        // Act
        world.craft_result = craft_result;
        let reason = blocked_reason(&model, &world);

        // Assert
        assert_eq!(reason.is_some(), blocked);
    }
}

#[test]
fn a_locked_bag_refuses_every_operation() {
    // Arrange
    let (model, mut world) = scene(20);
    world.craft.push(sword(0));
    world.item_locked = true;

    // Act
    let reason = blocked_reason(&model, &world);

    // Assert
    assert_eq!(reason.as_deref(), Some("物品已经加锁，无法使用生活技能。"));
}

#[test]
fn worn_gear_goes_back_on_and_the_rest_to_the_bag() {
    // Arrange: weapon and bag item go in, as for 修理.
    let (mut model, mut world) = scene(18);
    let worn = i64::from(EquipSlot::Weapon.to_idx());
    world.equip.push(sword(worn));
    world.bag.push(sword(3));
    for from in [SlotRef::Equip(EquipSlot::Weapon), SlotRef::Bag(3)] {
        let moves = tap(&mut model, &mut world, CraftBoxUiEvent::Put(from));
        serve(&mut world, &moves);
    }
    assert_eq!(world.craft.len(), 2);

    // Act
    let moves = tap(&mut model, &mut world, CraftBoxUiEvent::ReturnAll);
    serve(&mut world, &moves);

    // Assert
    assert!(world.craft.is_empty());
    assert_eq!(world.equip.len(), 1);
    assert_eq!(world.bag.len(), 1);
}

#[test]
fn a_bag_item_is_not_put_on_in_place_of_a_destroyed_one() {
    // Arrange: the worn weapon was destroyed, then a bag weapon is put in.
    let (mut model, mut world) = scene(20);
    world
        .equip
        .push(sword(i64::from(EquipSlot::Weapon.to_idx())));
    world.bag.push(sword(3));
    let moves = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Put(SlotRef::Equip(EquipSlot::Weapon)),
    );
    serve(&mut world, &moves);
    world.craft.clear();
    let moves = tap(
        &mut model,
        &mut world,
        CraftBoxUiEvent::Put(SlotRef::Bag(3)),
    );
    serve(&mut world, &moves);

    // Act
    let moves = tap(&mut model, &mut world, CraftBoxUiEvent::Take(0));

    // Assert
    assert_eq!(
        moves,
        [ServerAction::MoveItem {
            from: SlotRef::LifeSkill(0),
            to: SlotRef::Bag(3)
        }]
    );
}

#[test]
fn a_full_bag_keeps_the_item_in_the_box_and_says_so() {
    // Arrange
    let (mut model, mut world) = scene(20);
    world.bag = (0..BAG_SLOT_COUNT)
        .map(|slot| sword(i64::from(slot)))
        .collect();
    world.craft.push(sword(0));

    // Act
    let moves = tap(&mut model, &mut world, CraftBoxUiEvent::ReturnAll);

    // Assert
    assert!(moves.is_empty());
    assert!(matches!(model.modal, Some(Modal::Notice { ref msg, .. }) if msg.contains("背包满了")));
}

#[test]
fn closing_the_workshop_returns_gear_past_the_first_bag_page() {
    // Arrange: page one is full and the staged blade came from a taken slot.
    let (mut model, mut world) = scene(0);
    world.bag = (0..40).map(sword).collect();
    world.craft.push(sword(0));
    world.equipment_upgrade.open = true;
    world.equipment_workshop.staged_origin = Some(SlotRef::Bag(3));

    // Act
    let sent = dispatch_workshop(&mut model, EquipmentWorkshopUiEvent::Close, &mut world);

    // Assert
    assert!(sent.contains(&ServerAction::MoveItem {
        from: SlotRef::LifeSkill(0),
        to: SlotRef::Bag(40),
    }));
}

#[test]
fn enhancing_needs_ouyezi() {
    // Arrange
    let (_, mut world) = scene(0);
    world.craft.push(sword(0));

    // Act
    let reasons = [enhance_blocked(&world), auto_enhance_blocked(&world)];

    // Assert
    for reason in reasons {
        assert_eq!(reason.as_deref(), Some("只有在欧冶子那里才能强化"));
    }
}

#[test]
fn an_artifact_can_be_auto_enhanced_to_sixteen() {
    // Arrange
    let (mut model, mut world) = scene(0);
    let mut blade = sword(0);
    blade.item_class = 4;
    blade.enchant = 12;
    world.craft.push(blade);
    world.equipment_upgrade.open = true;

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::AutoEnhance(AutoEnhanceUiEvent::SetTarget(16)),
        &mut world,
    );

    // Assert
    assert_eq!(world.auto_enhance.target_star, 16);
}
