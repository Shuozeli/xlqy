//! Source normal-shop repair operations. Nothing is ever unidentified in 3.0
//! (owner, 2026-12-26); clients up to 3.0.1 can still ask for it.

use crate::{equipment, items::ItemCatalogue, shop::pk_buy_item_cost};
use xlqy3_shared::models::{ItemContainer, ItemService, ItemSlot, PlayerState};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceOutcome {
    pub changed: u16,
    pub spent: u64,
    pub item_name: String,
    pub equipment_changed: bool,
}

impl ServiceOutcome {
    /// One of many items: one that needs nothing or costs too much is skipped.
    fn add(&mut self, repaired: Result<Option<u64>, &'static str>) -> Result<(), &'static str> {
        match repaired {
            Ok(Some(cost)) => {
                self.changed = self.changed.saturating_add(1);
                self.spent = self.spent.saturating_add(cost);
                Ok(())
            }
            Ok(None) | Err("insufficient-gold") => Ok(()),
            Err(error) => Err(error),
        }
    }
}

fn definition_price(items: &ItemCatalogue, item: &ItemSlot) -> Result<i32, &'static str> {
    items
        .definition(&item.name)
        .map(|definition| definition.economy.base_price)
        .ok_or("unknown-source-item")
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
    // m_OnSale: a vending player may still repair.
    if player.dead {
        return Err("invalid-state");
    }
    match service {
        ItemService::Repair => {
            if crate::social::is_feud_locked(player) {
                return Err("feud-locked-no-repair");
            }
        }
        ItemService::Identify => return Err("item-already-identified"),
        ItemService::Unspecified => return Err("invalid-item-service"),
    }
    let mut outcome = ServiceOutcome::default();
    let honor = player.honor_v2;
    if all_items {
        for item in player.inventory.equip.iter_mut().flatten() {
            // RepairAllItem sets NewState before checking affordability,
            // so even an unrepaired zero-wear equipped item requests the
            // source state rebuild/publication.
            outcome.equipment_changed |= item.wear == 0 && item.wear < item.wear_max;
            outcome.add(repair_one(item, &mut player.gold, items, honor))?;
        }
        for item in player.inventory.bag.iter_mut().flatten() {
            outcome.add(repair_one(item, &mut player.gold, items, honor))?;
        }
    } else {
        let item = match container {
            ItemContainer::Bag => player.inventory.bag.get_mut(usize::from(slot)),
            ItemContainer::Equip => player.inventory.equip.get_mut(usize::from(slot)),
            _ => return Err("invalid-item-service-container"),
        }
        .and_then(Option::as_mut)
        .ok_or("empty-item-slot")?;
        outcome.item_name = item.name.clone();
        let was_broken = container == ItemContainer::Equip && item.wear == 0;
        // RepairItem says nothing when the gold is short (GameMain.cpp:
        // 13114 / 13138).
        let cost = repair_one(item, &mut player.gold, items, honor)
            .map_err(|error| match error {
                "insufficient-gold" => "repair-insufficient-gold",
                other => other,
            })?
            .ok_or("item-does-not-need-repair")?;
        outcome.changed = 1;
        outcome.spent = cost;
        outcome.equipment_changed = was_broken;
    }
    if outcome.equipment_changed {
        equipment::recalculate_player(player, items, today);
    }
    Ok(outcome)
}

/// Execute the task-host `RepairItem` all-item variants.
///
/// A source argument of zero charges the Windows "all" cost and silently
/// skips each item the player cannot currently afford. Any nonzero argument
/// repairs for free. Both retain the source order: equipment before bag.
pub fn repair_all_by_script(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    free: bool,
) -> Result<ServiceOutcome, &'static str> {
    if crate::social::is_feud_locked(player) {
        return Err("feud-locked-no-repair");
    }
    let mut outcome = ServiceOutcome::default();
    let honor = player.honor_v2;
    let worn = player.inventory.equip.iter_mut().flatten().map(|item| (item, true));
    let carried = player.inventory.bag.iter_mut().flatten().map(|item| (item, false));
    for (item, worn) in worn.chain(carried) {
        if item.wear_max <= 0 || item.wear >= item.wear_max {
            continue;
        }
        // Both source loops set NewState as soon as broken equipped gear is
        // encountered; paid affordability is checked afterward.
        outcome.equipment_changed |= worn && item.wear == 0;
        if free {
            item.wear = item.wear_max;
            outcome.changed = outcome.changed.saturating_add(1);
        } else {
            outcome.add(repair_one(item, &mut player.gold, items, honor))?;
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
    fn all_repair_mends_what_the_player_wears() {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let mut player = PlayerState {
            name: "item-service-test".into(),
            ..PlayerState::default()
        };
        player.gold = 1_000_000;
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
    fn source_script_repair_traverses_equipment_before_bag_and_flags_broken_gear() {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let mut paid = PlayerState {
            name: "paid-repair".into(),
            gold: 70,
            ..PlayerState::default()
        };
        let mut equipped = items.new_slot("金鳞刀", 1).expect("equipped item");
        equipped.item_class = 1;
        equipped.wear = 0;
        let mut carried = items.new_slot("金鳞刀", 1).expect("carried item");
        carried.wear = 0;
        paid.inventory.equip[7] = Some(equipped);
        paid.inventory.bag[0] = Some(carried);

        let paid_outcome = repair_all_by_script(&mut paid, &items, false)
            .expect("paid source repair");
        assert_eq!((paid_outcome.changed, paid_outcome.spent), (1, 60));
        assert!(paid_outcome.equipment_changed);
        assert_eq!(paid.gold, 10);
        let equipped = paid.inventory.equip[7].as_ref().unwrap();
        assert_eq!(equipped.wear, equipped.wear_max);
        assert_eq!(paid.inventory.bag[0].as_ref().unwrap().wear, 0);

        let mut unaffordable = paid.clone();
        unaffordable.gold = 0;
        unaffordable.inventory.equip[7].as_mut().unwrap().wear = 0;
        let unaffordable_outcome =
            repair_all_by_script(&mut unaffordable, &items, false)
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
        free.gold = 0;
        free.inventory.equip[7].as_mut().unwrap().wear = 0;
        let free_outcome = repair_all_by_script(&mut free, &items, true)
            .expect("free source repair");
        assert_eq!((free_outcome.changed, free_outcome.spent), (2, 0));
        assert!(free_outcome.equipment_changed);
        assert_eq!(free.gold, 0);
        assert!(free
            .inventory
            .equip
            .iter()
            .chain(free.inventory.bag.iter())
            .flatten()
            .all(|item| item.wear == item.wear_max));
    }
}
