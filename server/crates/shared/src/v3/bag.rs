//! Drain-only legacy XLQY 3.0 bag structs (`V3InfiniteBag` / `V3StackItem`)
//! preserved solely so pre-merge saves migrate seamlessly on login into the
//! single 1,000-slot `world.bag` (with overflow to 2,000-slot `world.store`)
//! and offline world-boss winners never lose a drop.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::currency::{credit_money, format_money_zh, spend_money};
use super::equipment::{V3Affix, V3EquipmentItem};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Materials,
    GemsTalismans,
    Potions,
    ScrollsTokens,
    #[default]
    CosmeticsMisc,
    PetsMounts,
    QuestItems,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3StackItem {
    pub item_uid: u64,
    pub name: String,
    #[serde(default)]
    pub category: ItemCategory,
    pub quantity: u64,
    #[serde(default)]
    pub bound: bool,
    /// The special attributes a mount dropped with.
    #[serde(default)]
    pub mount_affixes: Vec<V3Affix>,
    /// How a mount was made. Mounts from before 3.0.6 are plain 凡器.
    #[serde(default, skip_serializing_if = "MountMake::is_plain")]
    pub mount_make: MountMake,
}

/// What of a mount its name does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountMake {
    /// 0 凡器 to 4 神器, as in `ItemSlot::item_class`.
    pub item_class: u8,
    /// The 附加属性 that are switched on, as in `ItemSlot::appearance_flags`.
    pub appearance_flags: u32,
}

impl MountMake {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

/// Drain-only legacy XLQY 3.0 inventory persisted inside `characters.v3`.
/// Empty containers are omitted on serialization; non-empty entries are
/// migrated into `world.bag` (overflow `world.store`) on login.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3InfiniteBag {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_uid: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equip_bag: Vec<V3EquipmentItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_bag: Vec<V3StackItem>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stalled_equips: BTreeMap<u64, V3EquipmentItem>,
}

impl V3InfiniteBag {
    pub fn is_empty(&self) -> bool {
        self.equip_bag.is_empty() && self.item_bag.is_empty() && self.stalled_equips.is_empty()
    }

    pub fn alloc_uid(&mut self) -> u64 {
        let floor = self
            .equip_bag
            .iter()
            .map(|e| e.item_uid)
            .chain(self.item_bag.iter().map(|i| i.item_uid))
            .chain(self.stalled_equips.keys().copied())
            .max()
            .unwrap_or(0);
        self.next_uid = self.next_uid.max(floor).saturating_add(1).max(1);
        self.next_uid
    }

    pub fn add_equipment(&mut self, mut item: V3EquipmentItem) -> u64 {
        let collides = item.item_uid == 0
            || self.equip_bag.iter().any(|e| e.item_uid == item.item_uid)
            || self.stalled_equips.contains_key(&item.item_uid);
        if collides {
            item.item_uid = self.alloc_uid();
        } else if item.item_uid > self.next_uid {
            self.next_uid = item.item_uid;
        }
        let uid = item.item_uid;
        self.equip_bag.push(item);
        uid
    }

    /// Record a pending stack item (used for offline world-boss winners or
    /// 3,000/3,000-full residual safety until next login migration).
    pub fn add_item(
        &mut self,
        name: impl Into<String>,
        source_kind: u8,
        quantity: u64,
        bound: bool,
        mount_affixes: Vec<V3Affix>,
    ) -> u64 {
        let name = name.into();
        let category = if matches!(source_kind, 7 | 8) {
            ItemCategory::PetsMounts
        } else {
            ItemCategory::CosmeticsMisc
        };
        let stackable = mount_affixes.is_empty() && category != ItemCategory::PetsMounts;
        if stackable {
            if let Some(existing) = self
                .item_bag
                .iter_mut()
                .find(|it| it.name == name && it.bound == bound && it.mount_affixes.is_empty())
            {
                existing.quantity = existing.quantity.saturating_add(quantity);
                return existing.item_uid;
            }
        }
        let uid = self.alloc_uid();
        self.item_bag.push(V3StackItem {
            item_uid: uid,
            name,
            category,
            quantity,
            bound,
            mount_affixes,
            mount_make: MountMake::default(),
        });
        uid
    }

    /// Record a pending boss mount for an offline winner or 3,000-full residual.
    pub fn add_mount(
        &mut self,
        name: impl Into<String>,
        make: MountMake,
        affixes: Vec<V3Affix>,
    ) -> u64 {
        const MOUNT_KIND: u8 = 7;
        let uid = self.add_item(name, MOUNT_KIND, 1, false, affixes);
        if let Some(mount) = self.item_bag.iter_mut().find(|item| item.item_uid == uid) {
            mount.mount_make = make;
        }
        uid
    }
}

/// Settle a traditional stall or direct trade sale in single currency 「钱」.
/// With `tax_bps == 0` (XLQY 3.0 default), seller receives 100% of `price`.
pub fn settle_v3_trade(
    buyer_money: &mut u64,
    seller_money: &mut u64,
    price: u64,
    tax_bps: u32,
    max_balance: u64,
) -> Result<(u64, u64), String> {
    if !spend_money(buyer_money, price) {
        return Err(crate::tr!("钱不足，需要 {} 钱", format_money_zh(price)));
    }
    let tax = ((price as u128) * (tax_bps as u128) / 10_000) as u64;
    let seller_net = price.saturating_sub(tax);
    let credited = credit_money(seller_money, seller_net, max_balance);
    Ok((credited, tax))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::currency::DEFAULT_MAX_MONEY;

    #[test]
    fn a_mount_from_before_stays_plain_and_a_new_one_keeps_its_make() {
        let old = r#"{"item_uid":7,"name":"天灵焰","category":"pets_mounts","quantity":1,"bound":false,"mount_affixes":[]}"#;
        let make = MountMake {
            item_class: 3,
            appearance_flags: 5,
        };
        let mut bag = V3InfiniteBag::default();
        bag.add_mount("云晶雀", make, Vec::new());

        let read: V3StackItem = serde_json::from_str(old).expect("still readable");
        let saved = serde_json::to_string(&bag.item_bag[0]).unwrap();
        let again: V3StackItem = serde_json::from_str(&saved).unwrap();

        assert!(read.mount_make.is_plain());
        assert_eq!(serde_json::to_string(&read).unwrap(), old);
        assert_eq!((again.mount_make, again.quantity), (make, 1));
    }

    #[test]
    fn empty_legacy_bag_omits_fields_and_deserializes_old_format() {
        let empty = V3InfiniteBag::default();
        assert!(empty.is_empty());
        assert_eq!(serde_json::to_string(&empty).unwrap(), "{}");

        let legacy = r#"{"next_uid":5,"equip_bag":[],"item_bag":[],"stalled_equips":{}}"#;
        let parsed: V3InfiniteBag = serde_json::from_str(legacy).unwrap();
        assert!(parsed.is_empty());
        assert_eq!(parsed.next_uid, 5);
    }

    #[test]
    fn zero_tax_trade_settlement_preserves_64bit_money() {
        let mut buyer = 500_000_000_u64;
        let mut seller = 2_500_000_000_u64;
        let (credited, tax) = settle_v3_trade(
            &mut buyer,
            &mut seller,
            150_000_000,
            0,
            DEFAULT_MAX_MONEY,
        )
        .unwrap();
        assert_eq!(tax, 0);
        assert_eq!(credited, 150_000_000);
        assert_eq!(buyer, 350_000_000);
        assert_eq!(seller, 2_650_000_000);
    }
}
