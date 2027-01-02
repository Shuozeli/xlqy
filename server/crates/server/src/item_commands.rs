//! Authoritative inventory-panel commands from the selected Windows build.
//!
//! The original client expresses these as string commands (`装备认主`,
//! `命名宠物`, `装备加锁`, `装备解锁`).  Keeping the behavior here makes the
//! web client a presentation layer: item identity, binding-token consumption,
//! pet validation, and lock-password checks all remain server-owned.

use xlqy3_shared::models::{ItemContainer, PlayerState, S2cMsg, SkillPresentationKind};

use crate::items::ItemCatalogue;

pub const SOURCE_BIND_TOKEN: &str = "认主符";
pub const SOURCE_PET_KIND: u8 = 8;
pub const SOURCE_PET_NAME_MAX_CHARS: usize = 10;
pub const SOURCE_LOCK_PASSWORD_MAX_CHARS: usize = 16;

fn valid_text(value: &str, max_chars: usize) -> bool {
    !value.is_empty()
        && value.chars().count() <= max_chars
        && !value
            .chars()
            .any(|character| character == '\0' || character.is_control())
}

fn consume_one_named_bag_item(player: &mut PlayerState, name: &str) -> bool {
    player.inventory.normalize_source_item_order();
    let Some(index) = player
        .inventory
        .source_ordered_bag_indices()
        .into_iter()
        .find(|index| {
            player.inventory.bag[*index]
                .as_ref()
                .is_some_and(|item| item.name == name && item.quantity >= 1)
        })
    else {
        return false;
    };
    let entry = &mut player.inventory.bag[index];
    let item = entry.as_mut().expect("located bag item");
    item.quantity -= 1;
    if item.quantity == 0 {
        let source_instance_id = item.source_instance_id;
        *entry = None;
        player
            .inventory
            .note_source_item_removed(source_instance_id);
    }
    true
}

/// Selected-server `MasterItem`: only a carried item can be bound and the
/// token is consumed after the target mutation (the source explicitly relies
/// on that ordering when the selected item itself is a binding token).
pub fn bind_item(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    container: ItemContainer,
    slot: u16,
) -> Result<String, &'static str> {
    if container != ItemContainer::Bag {
        return Err("bag-item-required");
    }
    let index = usize::from(slot);
    let item = player
        .inventory
        .bag
        .get(index)
        .ok_or("invalid-source-slot")?
        .as_ref()
        .ok_or("empty-source-slot")?;
    let definition = catalogue
        .validate_slot(item)
        .map_err(|_| "invalid-source-item")?;
    if item.bound {
        return Err("already-bound");
    }
    if !player.inventory.bag.iter().any(|entry| {
        entry
            .as_ref()
            .is_some_and(|candidate| candidate.name == SOURCE_BIND_TOKEN && candidate.quantity >= 1)
    }) {
        return Err("binding-token-missing");
    }

    let item_name = item.name.clone();
    let durability_max = definition.stats.durability_max;
    let item = player.inventory.bag[index]
        .as_mut()
        .expect("validated bag item");
    item.bound = true;
    let score = if item.kind >= 11 {
        0
    } else {
        item.item_class * 5 + item.quality
    };
    let mut wear_max = durability_max.saturating_add(score.saturating_mul(durability_max) / 10);
    wear_max = wear_max.saturating_add(wear_max / 10);
    item.wear_max = wear_max;
    item.wear = item.wear.min(wear_max);
    // The mutation must run in release builds too. The preflight above has
    // already established that a carried token exists, including self-binding.
    let consumed = consume_one_named_bag_item(player, SOURCE_BIND_TOKEN);
    debug_assert!(consumed, "validated binding token must be consumed");
    Ok(item_name)
}

/// Original `Equip.cpp:813`: `GpSpc->AddEffect("\效果\任务\004.txt")` on
/// successful equipment bind.
pub fn bind_effect_message(player: &PlayerState, slot: u16) -> S2cMsg {
    let cast_id = format!("item-bind/{}/{slot}", player.name);
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        geometry_seed: cast_id.clone(),
        cast_id,
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: String::new(),
        skill_id: xlqy3_shared::tr!("效果/任务/004").to_owned(),
        level: 1,
        actor_x: player.x,
        actor_y: player.y,
        target_x: player.x,
        target_y: player.y,
        direction: 0,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: player.map.clone(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

/// Selected-server `SpcSetPetName`, addressed by the authoritative bag slot
/// instead of trusting the client's opaque legacy item-instance name.
pub fn rename_pet(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    container: ItemContainer,
    slot: u16,
    pet_name: &str,
) -> Result<String, &'static str> {
    if container != ItemContainer::Bag {
        return Err("bag-item-required");
    }
    if !valid_text(pet_name, SOURCE_PET_NAME_MAX_CHARS) {
        return Err("invalid-pet-name");
    }
    let item = player
        .inventory
        .bag
        .get_mut(usize::from(slot))
        .ok_or("invalid-source-slot")?
        .as_mut()
        .ok_or("empty-source-slot")?;
    catalogue
        .validate_slot(item)
        .map_err(|_| "invalid-source-item")?;
    if item.kind != SOURCE_PET_KIND {
        return Err("pet-item-required");
    }
    if !item.bound {
        return Err("bound-pet-required");
    }
    item.pet_name = pet_name.to_string();
    Ok(item.name.clone())
}

/// Selected-server `FreePetItem` deletes the cursor-held (`m_PickItem`) pet.
/// The typed web gesture may address the authoritative bag slot directly
/// because it does not maintain the Windows client's pre-confirmation cursor
/// move. Both paths deliberately ignore the item lock and bond flag.
pub fn release_pet(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    container: ItemContainer,
    slot: u16,
) -> Result<String, &'static str> {
    let item = match container {
        ItemContainer::Cursor if slot == 0 => player.inventory.cursor.as_ref(),
        ItemContainer::Bag => player
            .inventory
            .bag
            .get(usize::from(slot))
            .ok_or("invalid-source-slot")?
            .as_ref(),
        _ => return Err("carried-pet-required"),
    }
    .ok_or("empty-source-slot")?;
    catalogue
        .validate_slot(item)
        .map_err(|_| "invalid-source-item")?;
    if item.kind != SOURCE_PET_KIND {
        return Err("pet-item-required");
    }
    let item_name = item.name.clone();
    let source_instance_id = item.source_instance_id;
    match container {
        ItemContainer::Cursor => player.inventory.cursor = None,
        ItemContainer::Bag => player.inventory.bag[usize::from(slot)] = None,
        _ => unreachable!(),
    }
    player
        .inventory
        .note_source_item_removed(source_instance_id);
    Ok(item_name)
}

/// Source lock passwords remain durable while unlock only clears the runtime
/// bit. `restore_player_for_session` therefore re-enables a password-backed
/// lock on reconnect, matching the selected server's task-variable behavior.
pub fn set_lock(player: &mut PlayerState, lock: bool, password: &str) -> Result<(), &'static str> {
    if !valid_text(password, SOURCE_LOCK_PASSWORD_MAX_CHARS) {
        return Err("invalid-lock-password");
    }
    if lock {
        if player.item_lock {
            return Err("item-already-locked");
        }
        player.item_lock_password = password.to_string();
        player.item_lock = true;
        return Ok(());
    }
    if !player.item_lock {
        return Err("item-not-locked");
    }
    if player.item_lock_password != password {
        return Err("invalid-lock-password");
    }
    player.item_lock = false;
    Ok(())
}

/// Source `RecvLockItem` with an empty password (GameMain.cpp:11486-11494):
/// erase the durable password so the lock never returns at login, and reply
/// `装备锁定已经永久解除`. The client only offers 加锁 while unlocked
/// (Equip.cpp OnLockClick), so a still-active lock is refused here instead of
/// being cleared without its password.
pub fn remove_lock_permanently(player: &mut PlayerState) -> Result<(), &'static str> {
    if player.item_lock {
        return Err("item-already-locked");
    }
    player.item_lock = false;
    player.item_lock_password.clear();
    Ok(())
}

/// Item-menu 销毁 (ItemMenu.cpp:110-122 → `销毁物品`, GameMain.cpp:
/// 14143-14163). Unlike the cursor drop (`inventory::discard_item`), task,
/// 法器-and-higher and undroppable items can be destroyed; only the lock and
/// an unexpired 认主 or 藏珍阁 item refuse. Removes the whole stack.
pub fn destroy_from_menu(
    guard: u64,
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    container: ItemContainer,
    slot: u16,
    today: i32,
) -> Result<(String, u16), &'static str> {
    if container != ItemContainer::Bag {
        return Err("bag-item-required");
    }
    if player.item_lock {
        return Err("menu-destroy-item-lock");
    }
    let item = player
        .inventory
        .bag
        .get(usize::from(slot))
        .ok_or("invalid-source-slot")?
        .as_ref()
        .ok_or("empty-source-slot")?;
    catalogue
        .validate_slot(item)
        .map_err(|_| "invalid-source-item")?;
    if guard == 0 {
        return Err(crate::inventory::missing_discard_guard());
    }
    if item.discard_guard() != guard {
        return Err("stale-discard");
    }
    if item.bound && !crate::inventory::is_expired(item, today) {
        return Err("menu-destroy-bound-item");
    }
    if item.cash_shop && !crate::inventory::is_expired(item, today) {
        return Err("cash-shop-item-not-expired");
    }
    player.inventory.normalize_source_item_order();
    let removed = player.inventory.bag[usize::from(slot)]
        .take()
        .expect("located bag item");
    player
        .inventory
        .note_source_item_removed(removed.source_instance_id);
    Ok((removed.name, removed.quantity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../data")
                .as_path(),
        )
        .expect("source item catalogue")
    }

    #[test]
    fn binding_consumes_one_source_token_after_binding_the_target() {
        // Arrange
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        player.inventory.bag[3] = Some(catalogue.new_slot("金鳞刀", 1).unwrap());
        player.inventory.bag[9] = Some(catalogue.new_slot(SOURCE_BIND_TOKEN, 2).unwrap());

        // Act
        let result = bind_item(&mut player, &catalogue, ItemContainer::Bag, 3);

        // Assert
        assert_eq!(result, Ok("金鳞刀".into()));
        assert!(player.inventory.bag[3].as_ref().unwrap().bound);
        assert_eq!(player.inventory.bag[9].as_ref().unwrap().quantity, 1);
    }

    #[test]
    fn binding_the_last_token_to_itself_removes_the_consumed_instance() {
        // Arrange: MasterItem explicitly binds before consuming, so selecting
        // the token itself must not leave a bound zero-quantity item behind.
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut token = catalogue.new_slot(SOURCE_BIND_TOKEN, 1).unwrap();
        token.source_instance_id = 77;
        player.inventory.bag[9] = Some(token);
        player.inventory.normalize_source_item_order();

        // Act
        let result = bind_item(&mut player, &catalogue, ItemContainer::Bag, 9);

        // Assert
        assert_eq!(result, Ok(SOURCE_BIND_TOKEN.into()));
        assert!(player.inventory.bag[9].is_none());
        assert!(player.inventory.source_ordered_bag_indices().is_empty());
    }

    #[test]
    fn binding_an_already_bound_item_preserves_the_token_and_inventory() {
        // Arrange
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut target = catalogue.new_slot("金鳞刀", 1).unwrap();
        target.bound = true;
        player.inventory.bag[3] = Some(target);
        player.inventory.bag[9] = Some(catalogue.new_slot(SOURCE_BIND_TOKEN, 2).unwrap());
        let before = serde_json::to_value(&player.inventory).unwrap();

        // Act
        let result = bind_item(&mut player, &catalogue, ItemContainer::Bag, 3);

        // Assert
        assert_eq!(result, Err("already-bound"));
        assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    }

    #[test]
    fn binding_without_a_token_leaves_the_target_unchanged() {
        // Arrange
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        player.inventory.bag[3] = Some(catalogue.new_slot("金鳞刀", 1).unwrap());
        let before = serde_json::to_value(&player.inventory).unwrap();

        // Act
        let result = bind_item(&mut player, &catalogue, ItemContainer::Bag, 3);

        // Assert
        assert_eq!(result, Err("binding-token-missing"));
        assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    }

    #[test]
    fn naming_requires_a_bound_pet_and_source_input_length() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let pet_definition = catalogue
            .definitions()
            .find(|definition| definition.kind.source_id == SOURCE_PET_KIND)
            .expect("pet definition");
        player.inventory.bag[4] = Some(catalogue.new_slot(&pet_definition.name, 1).unwrap());

        assert_eq!(
            rename_pet(&mut player, &catalogue, ItemContainer::Bag, 4, "小灵"),
            Err("bound-pet-required")
        );
        player.inventory.bag[4].as_mut().unwrap().bound = true;
        assert!(rename_pet(&mut player, &catalogue, ItemContainer::Bag, 4, "小灵").is_ok());
        assert_eq!(player.inventory.bag[4].as_ref().unwrap().pet_name, "小灵");
        assert_eq!(
            rename_pet(
                &mut player,
                &catalogue,
                ItemContainer::Bag,
                4,
                "一二三四五六七八九十甲"
            ),
            Err("invalid-pet-name")
        );
    }

    #[test]
    fn releasing_requires_and_deletes_the_exact_cursor_pet() {
        let catalogue = catalogue();
        let pet_definition = catalogue
            .definitions()
            .find(|definition| definition.kind.source_id == SOURCE_PET_KIND)
            .expect("pet definition");
        let mut player = PlayerState::default();
        let mut pet = catalogue.new_slot(&pet_definition.name, 1).unwrap();
        pet.source_instance_id = 77;
        pet.bound = true;
        player.inventory.cursor = Some(pet);

        assert_eq!(
            release_pet(&mut player, &catalogue, ItemContainer::Equip, 9),
            Err("carried-pet-required")
        );
        assert_eq!(
            release_pet(&mut player, &catalogue, ItemContainer::Cursor, 0),
            Ok(pet_definition.name.clone())
        );
        assert!(player.inventory.cursor.is_none());
    }

    #[test]
    fn lock_password_is_durable_but_unlock_only_clears_runtime_bit() {
        let mut player = PlayerState::default();
        assert_eq!(set_lock(&mut player, true, "secret"), Ok(()));
        assert!(player.item_lock);
        assert_eq!(player.item_lock_password, "secret");
        assert_eq!(
            set_lock(&mut player, false, "wrong"),
            Err("invalid-lock-password")
        );
        assert!(player.item_lock);
        assert_eq!(set_lock(&mut player, false, "secret"), Ok(()));
        assert!(!player.item_lock);
        assert_eq!(player.item_lock_password, "secret");
    }

    #[test]
    fn locking_with_an_empty_password_removes_the_lock_permanently() {
        // Arrange: a password lock that was unlocked for this session.
        let mut player = PlayerState::default();
        set_lock(&mut player, true, "secret").unwrap();
        set_lock(&mut player, false, "secret").unwrap();

        // Act
        let result = remove_lock_permanently(&mut player);

        // Assert (RecvLockItem: the durable password is erased)
        assert_eq!(result, Ok(()));
        assert!(!player.item_lock);
        assert!(player.item_lock_password.is_empty());
    }

    #[test]
    fn an_active_lock_cannot_be_removed_without_its_password() {
        // Arrange
        let mut player = PlayerState::default();
        set_lock(&mut player, true, "secret").unwrap();

        // Act
        let result = remove_lock_permanently(&mut player);

        // Assert
        assert_eq!(result, Err("item-already-locked"));
        assert!(player.item_lock);
        assert_eq!(player.item_lock_password, "secret");
    }

    #[test]
    fn menu_destroy_requires_the_confirmed_stack_even_for_an_identical_replacement() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut item = catalogue.new_slot("小还丹", 2).unwrap();
        item.source_instance_id = 17;
        let original = item.discard_guard();
        item.quantity = 3;
        let changed = item.discard_guard();
        item.quantity = 2;
        item.source_instance_id = 18;
        player.inventory.bag[999] = Some(item.clone());
        for guard in [0, original, changed] {
            assert!(
                destroy_from_menu(guard, &mut player, &catalogue, ItemContainer::Bag, 999, 0)
                    .is_err()
            );
            assert_eq!(player.inventory.bag[999].as_ref(), Some(&item));
        }
        assert_eq!(
            destroy_from_menu(
                item.discard_guard(),
                &mut player,
                &catalogue,
                ItemContainer::Bag,
                999,
                0
            ),
            Ok(("小还丹".to_string(), 2))
        );
    }

    #[test]
    fn menu_destroy_removes_task_and_class_items_that_cannot_be_dropped() {
        // Arrange (ITEM-08): an undroppable item and a 法器 equipment.
        let catalogue = catalogue();
        let undroppable = catalogue
            .definitions()
            .find(|definition| !definition.behavior.can_drop)
            .expect("an undroppable source item")
            .name
            .clone();
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(catalogue.new_slot(&undroppable, 1).unwrap());
        let mut class_item = catalogue.new_slot("金鳞刀", 1).unwrap();
        class_item.item_class = 1;
        player.inventory.bag[1] = Some(class_item);

        // Act
        let first = destroy_from_menu(
            player.inventory.bag[0].as_ref().unwrap().discard_guard(),
            &mut player,
            &catalogue,
            ItemContainer::Bag,
            0,
            0,
        );
        let second = destroy_from_menu(
            player.inventory.bag[1].as_ref().unwrap().discard_guard(),
            &mut player,
            &catalogue,
            ItemContainer::Bag,
            1,
            0,
        );

        // Assert
        assert_eq!(first, Ok((undroppable, 1)));
        assert_eq!(second, Ok(("金鳞刀".to_string(), 1)));
        assert!(player.inventory.bag[0].is_none() && player.inventory.bag[1].is_none());
    }

    #[test]
    fn menu_destroy_refuses_locked_and_bound_items_with_the_menu_reasons() {
        // Arrange
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut bound = catalogue.new_slot("金鳞刀", 1).unwrap();
        bound.bound = true;
        player.inventory.bag[0] = Some(bound);
        let mut locked = player.clone();
        locked.item_lock = true;

        // Act
        let bound_result = destroy_from_menu(
            player.inventory.bag[0].as_ref().unwrap().discard_guard(),
            &mut player,
            &catalogue,
            ItemContainer::Bag,
            0,
            0,
        );
        let locked_result = destroy_from_menu(
            locked.inventory.bag[0].as_ref().unwrap().discard_guard(),
            &mut locked,
            &catalogue,
            ItemContainer::Bag,
            0,
            0,
        );

        // Assert
        assert_eq!(bound_result, Err("menu-destroy-bound-item"));
        assert_eq!(locked_result, Err("menu-destroy-item-lock"));
        assert!(player.inventory.bag[0].is_some());
    }

    #[test]
    fn bind_effect_message_emits_source_task_004_actor_effect() {
        let mut player = PlayerState::default();
        player.name = "hero".into();
        player.map = "武夷山".into();
        player.x = 320;
        player.y = 240;

        let msg = bind_effect_message(&player, 7);
        match msg {
            S2cMsg::SkillPresentation {
                kind,
                cast_id,
                actor_id,
                skill_id,
                actor_x,
                actor_y,
                map_id,
                ..
            } => {
                assert_eq!(kind, SkillPresentationKind::ActorEffect);
                assert_eq!(cast_id, "item-bind/hero/7");
                assert_eq!(actor_id, "entity/player/hero");
                assert_eq!(skill_id, "效果/任务/004");
                assert_eq!((actor_x, actor_y), (320, 240));
                assert_eq!(map_id, "武夷山");
            }
            other => panic!("expected SkillPresentation, got {other:?}"),
        }
    }
}
