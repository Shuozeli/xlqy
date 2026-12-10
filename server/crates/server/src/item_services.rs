//! Source normal-shop identify and repair operations.

use crate::{equipment, items::ItemCatalogue, shop::pk_buy_item_cost};
use xlqy3_shared::models::{ItemContainer, ItemService, ItemSlot, PlayerState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOutcome {
    pub changed: u16,
    pub spent: u64,
    pub item_name: String,
    pub equipment_changed: bool,
}

fn definition_price(items: &ItemCatalogue, item: &ItemSlot) -> Result<i32, &'static str> {
    items
        .definition(&item.name)
        .map(|definition| definition.economy.base_price)
        .ok_or("unknown-source-item")
}

fn identify_cost(
    items: &ItemCatalogue,
    item: &ItemSlot,
    all_items: bool,
    honor: i32,
) -> Result<u64, &'static str> {
    let divisor = if all_items { 2 } else { 4 };
    let base = definition_price(items, item)?.max(0) / divisor;
    let class = u32::try_from(item.item_class).map_err(|_| "invalid-item-class")?;
    let shifted = base.checked_shl(class).ok_or("price-overflow")?;
    u64::try_from(shifted)
        .ok()
        .and_then(|value| value.checked_mul(u64::from(pk_buy_item_cost(honor))))
        .ok_or("price-overflow")
}

fn repair_cost(items: &ItemCatalogue, item: &ItemSlot, honor: i32) -> Result<u64, &'static str> {
    if item.wear_max <= 0 || item.wear >= item.wear_max {
        return Ok(0);
    }
    let base_price = i64::from(definition_price(items, item)?.max(0));
    let missing = i64::from(item.wear_max.saturating_sub(item.wear));
    let mut cost =
        base_price.checked_mul(missing).ok_or("price-overflow")? / i64::from(item.wear_max);
    cost = cost
        .checked_add(
            cost.checked_mul(i64::from(item.item_class.max(0)))
                .ok_or("price-overflow")?
                / 2,
        )
        .ok_or("price-overflow")?;
    u64::try_from(cost)
        .ok()
        .and_then(|value| value.checked_mul(u64::from(pk_buy_item_cost(honor))))
        .ok_or("price-overflow")
}

fn identify_one(
    item: &mut ItemSlot,
    gold: &mut u64,
    items: &ItemCatalogue,
    all_items: bool,
    honor: i32,
) -> Result<Option<u64>, &'static str> {
    if item.identified {
        return Ok(None);
    }
    let cost = identify_cost(items, item, all_items, honor)?;
    if *gold < cost {
        return Err("insufficient-gold");
    }
    *gold -= cost;
    item.identified = true;
    Ok(Some(cost))
}

fn repair_one(
    item: &mut ItemSlot,
    gold: &mut u64,
    items: &ItemCatalogue,
    honor: i32,
) -> Result<Option<u64>, &'static str> {
    if item.wear_max <= 0 || item.wear >= item.wear_max {
        return Ok(None);
    }
    let cost = repair_cost(items, item, honor)?;
    if *gold < cost {
        return Err("insufficient-gold");
    }
    *gold -= cost;
    item.wear = item.wear_max;
    Ok(Some(cost))
}

pub fn apply(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    service: ItemService,
    container: ItemContainer,
    slot: u8,
    all_items: bool,
    today: i32,
) -> Result<ServiceOutcome, &'static str> {
    // CheckUpItem / RepairItem (GameMain.cpp:13044-13147) never read
    // m_OnSale: a vending player may still identify and repair.
    if player.actor.dead {
        return Err("invalid-state");
    }
    if service == ItemService::Unspecified {
        return Err("invalid-item-service");
    }
    let mut outcome = ServiceOutcome {
        changed: 0,
        spent: 0,
        item_name: String::new(),
        equipment_changed: false,
    };
    let honor = player.standing.honor;
    if all_items {
        if service == ItemService::Repair {
            for item in player.inventory.equip.iter_mut().flatten() {
                let was_broken = item.wear == 0;
                // RepairAllItem sets NewState before checking affordability,
                // so even an unrepaired zero-wear equipped item requests the
                // source state rebuild/publication.
                outcome.equipment_changed |= was_broken && item.wear < item.wear_max;
                match repair_one(item, &mut player.wallet.gold, items, honor) {
                    Ok(Some(cost)) => {
                        outcome.changed += 1;
                        outcome.spent += cost;
                    }
                    Ok(None) | Err("insufficient-gold") => {}
                    Err(error) => return Err(error),
                }
            }
        }
        for item in player.inventory.bag.iter_mut().flatten() {
            let result = match service {
                ItemService::Identify => {
                    identify_one(item, &mut player.wallet.gold, items, true, honor)
                }
                ItemService::Repair => repair_one(item, &mut player.wallet.gold, items, honor),
                ItemService::Unspecified => unreachable!(),
            };
            match result {
                Ok(Some(cost)) => {
                    outcome.changed += 1;
                    outcome.spent += cost;
                }
                Ok(None) | Err("insufficient-gold") => {}
                Err(error) => return Err(error),
            }
        }
    } else {
        if service == ItemService::Identify && container != ItemContainer::Bag {
            return Err("identify-requires-bag-item");
        }
        let item = match container {
            ItemContainer::Bag => player.inventory.bag.get_mut(usize::from(slot)),
            ItemContainer::Equip if service == ItemService::Repair => {
                player.inventory.equip.get_mut(usize::from(slot))
            }
            _ => return Err("invalid-item-service-container"),
        }
        .and_then(Option::as_mut)
        .ok_or("empty-item-slot")?;
        outcome.item_name = item.name.clone();
        let was_broken = container == ItemContainer::Equip && item.wear == 0;
        let changed =
            match service {
                ItemService::Identify => {
                    identify_one(item, &mut player.wallet.gold, items, false, honor)
                }
                // RepairItem says nothing when the gold is short (GameMain.cpp:
                // 13114 / 13138), unlike CheckUpItem's 金钱不足 (13064).
                ItemService::Repair => repair_one(item, &mut player.wallet.gold, items, honor)
                    .map_err(|error| match error {
                        "insufficient-gold" => "repair-insufficient-gold",
                        other => other,
                    }),
                ItemService::Unspecified => unreachable!(),
            }?;
        let Some(cost) = changed else {
            return Err(match service {
                ItemService::Identify => "item-already-identified",
                ItemService::Repair => "item-does-not-need-repair",
                ItemService::Unspecified => unreachable!(),
            });
        };
        outcome.changed = 1;
        outcome.spent = cost;
        outcome.equipment_changed = was_broken;
    }
    if outcome.equipment_changed {
        equipment::recalculate_player(player, items, today);
    }
    Ok(outcome)
}

/// Execute the task-host `CheckItem`/`RepairItem` all-item variants.
///
/// A source argument of zero charges the Windows "all" cost and silently
/// skips each item the player cannot currently afford. Any nonzero argument
/// uses the corresponding free script service. Both variants retain source
/// traversal order: equipment before bag for repair, bag only for identify.
pub fn apply_source_script_all(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    service: ItemService,
    free: bool,
) -> Result<ServiceOutcome, &'static str> {
    if service == ItemService::Unspecified {
        return Err("invalid-item-service");
    }
    let mut outcome = ServiceOutcome {
        changed: 0,
        spent: 0,
        item_name: String::new(),
        equipment_changed: false,
    };
    let honor = player.standing.honor;

    if service == ItemService::Repair {
        for item in player.inventory.equip.iter_mut().flatten() {
            if item.wear_max <= 0 || item.wear >= item.wear_max {
                continue;
            }
            let was_broken = item.wear == 0;
            // Both free and paid source loops set NewState as soon as broken
            // equipped gear is encountered; paid affordability is checked
            // afterward.
            outcome.equipment_changed |= was_broken;
            let cost = if free {
                Some(0)
            } else {
                match repair_one(item, &mut player.wallet.gold, items, honor) {
                    Ok(value) => value,
                    Err("insufficient-gold") => None,
                    Err(error) => return Err(error),
                }
            };
            if free {
                item.wear = item.wear_max;
            }
            if let Some(cost) = cost {
                outcome.changed = outcome.changed.saturating_add(1);
                outcome.spent = outcome.spent.saturating_add(cost);
            }
        }
    }

    for item in player.inventory.bag.iter_mut().flatten() {
        let result = match (service, free) {
            (ItemService::Identify, true) => {
                if item.identified {
                    None
                } else {
                    item.identified = true;
                    Some(0)
                }
            }
            (ItemService::Repair, true) => {
                if item.wear_max <= 0 || item.wear >= item.wear_max {
                    None
                } else {
                    item.wear = item.wear_max;
                    Some(0)
                }
            }
            (ItemService::Identify, false) => {
                match identify_one(item, &mut player.wallet.gold, items, true, honor) {
                    Ok(value) => value,
                    Err("insufficient-gold") => None,
                    Err(error) => return Err(error),
                }
            }
            (ItemService::Repair, false) => {
                match repair_one(item, &mut player.wallet.gold, items, honor) {
                    Ok(value) => value,
                    Err("insufficient-gold") => None,
                    Err(error) => return Err(error),
                }
            }
            (ItemService::Unspecified, _) => unreachable!(),
        };
        if let Some(cost) = result {
            outcome.changed = outcome.changed.saturating_add(1);
            outcome.spent = outcome.spent.saturating_add(cost);
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod source_request_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn data_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn single_identify_and_all_repair_preserve_source_cost_order() {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let mut player = PlayerState {
            name: "item-service-test".into(),
            ..PlayerState::default()
        };
        player.wallet.gold = 1_000_000;
        let mut unidentified = items.new_slot("金鳞刀", 1).expect("item");
        unidentified.identified = false;
        let identify_base = items
            .definition("金鳞刀")
            .unwrap()
            .economy
            .base_price
            .max(0)
            / 4;
        player.inventory.bag[0] = Some(unidentified);
        let identified = apply(
            &mut player,
            &items,
            ItemService::Identify,
            ItemContainer::Bag,
            0,
            false,
            0,
        )
        .expect("identify");
        assert_eq!(identified.spent, identify_base as u64);
        assert!(player.inventory.bag[0].as_ref().unwrap().identified);

        let mut broken = items.new_slot("金鳞刀", 1).expect("item");
        broken.wear = 0;
        player.inventory.equip[7] = Some(broken);
        let repaired = apply(
            &mut player,
            &items,
            ItemService::Repair,
            ItemContainer::Unspecified,
            0,
            true,
            0,
        )
        .expect("repair all");
        assert_eq!(repaired.changed, 1);
        let weapon = player.inventory.equip[7].as_ref().unwrap();
        assert_eq!(weapon.wear, weapon.wear_max);
    }

    #[test]
    fn source_script_identify_distinguishes_free_and_paid_all_variants() {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let mut paid = PlayerState {
            name: "paid-identify".into(),
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 50,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut first = items.new_slot("金鳞刀", 1).expect("first item");
        first.identified = false;
        first.item_class = 1;
        let mut second = items.new_slot("金鳞刀", 1).expect("second item");
        second.identified = false;
        second.item_class = 2;
        paid.inventory.bag[0] = Some(first);
        paid.inventory.bag[1] = Some(second);

        let paid_outcome = apply_source_script_all(&mut paid, &items, ItemService::Identify, false)
            .expect("paid source identify");
        assert_eq!((paid_outcome.changed, paid_outcome.spent), (1, 40));
        assert_eq!(paid.wallet.gold, 10);
        assert!(paid.inventory.bag[0].as_ref().unwrap().identified);
        assert!(!paid.inventory.bag[1].as_ref().unwrap().identified);

        let mut free = paid.clone();
        free.wallet.gold = 0;
        free.inventory.bag[0].as_mut().unwrap().identified = false;
        let free_outcome = apply_source_script_all(&mut free, &items, ItemService::Identify, true)
            .expect("free source identify");
        assert_eq!((free_outcome.changed, free_outcome.spent), (2, 0));
        assert_eq!(free.wallet.gold, 0);
        assert!(free
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.identified));
    }

    #[test]
    fn source_script_repair_traverses_equipment_before_bag_and_flags_broken_gear() {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let mut paid = PlayerState {
            name: "paid-repair".into(),
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 70,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut equipped = items.new_slot("金鳞刀", 1).expect("equipped item");
        equipped.item_class = 1;
        equipped.wear = 0;
        let mut carried = items.new_slot("金鳞刀", 1).expect("carried item");
        carried.wear = 0;
        paid.inventory.equip[7] = Some(equipped);
        paid.inventory.bag[0] = Some(carried);

        let paid_outcome = apply_source_script_all(&mut paid, &items, ItemService::Repair, false)
            .expect("paid source repair");
        assert_eq!((paid_outcome.changed, paid_outcome.spent), (1, 60));
        assert!(paid_outcome.equipment_changed);
        assert_eq!(paid.wallet.gold, 10);
        let equipped = paid.inventory.equip[7].as_ref().unwrap();
        assert_eq!(equipped.wear, equipped.wear_max);
        assert_eq!(paid.inventory.bag[0].as_ref().unwrap().wear, 0);

        let mut unaffordable = paid.clone();
        unaffordable.wallet.gold = 0;
        unaffordable.inventory.equip[7].as_mut().unwrap().wear = 0;
        let unaffordable_outcome =
            apply_source_script_all(&mut unaffordable, &items, ItemService::Repair, false)
                .expect("unaffordable source repair");
        assert_eq!(
            (unaffordable_outcome.changed, unaffordable_outcome.spent),
            (0, 0)
        );
        assert!(
            unaffordable_outcome.equipment_changed,
            "RepairAllItem sets NewState before checking gold"
        );
        assert_eq!(unaffordable.inventory.equip[7].as_ref().unwrap().wear, 0);

        let mut free = paid.clone();
        free.wallet.gold = 0;
        free.inventory.equip[7].as_mut().unwrap().wear = 0;
        let free_outcome = apply_source_script_all(&mut free, &items, ItemService::Repair, true)
            .expect("free source repair");
        assert_eq!((free_outcome.changed, free_outcome.spent), (2, 0));
        assert!(free_outcome.equipment_changed);
        assert_eq!(free.wallet.gold, 0);
        assert!(free
            .inventory
            .equip
            .iter()
            .chain(free.inventory.bag.iter())
            .flatten()
            .all(|item| item.wear == item.wear_max));
    }
}
