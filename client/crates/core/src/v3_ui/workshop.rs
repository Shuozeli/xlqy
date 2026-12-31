//! What the workshop works on and the commands it sends. The server's side is
//! `rewards/workshop_remote.rs`; no NPC is needed.

use super::tables::GEM_RULES;
use super::{V3ActionRequest, V3LiveState};
use crate::equipment_progression::InlayStat;
use crate::model::EquipSlot;
use crate::world::{ItemInstance, WorldSnapshot};

/// The chosen piece: worn, in the ordinary bag, or in 3.0's own bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkshopTarget {
    Equip(usize),
    Bag(usize),
    V3Equip(u64),
}

impl WorkshopTarget {
    /// How the server names the place; it cannot work on 3.0's own bag.
    pub fn wire_slot(self) -> Option<(&'static str, usize)> {
        match self {
            Self::Equip(idx) => Some(("equip", idx)),
            Self::Bag(idx) => Some(("bag", idx)),
            Self::V3Equip(_) => None,
        }
    }

    /// `equip:<n>`, `bag:<n>` or `v3:<uid>`, as a page names its rows.
    pub fn key(self) -> String {
        match self {
            Self::Equip(idx) => format!("equip:{idx}"),
            Self::Bag(idx) => format!("bag:{idx}"),
            Self::V3Equip(uid) => format!("v3:{uid}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let (kind, at) = key.split_once(':')?;
        match kind {
            "equip" => at.parse().ok().map(Self::Equip),
            "bag" => at.parse().ok().map(Self::Bag),
            "v3" => at.parse().ok().map(Self::V3Equip),
            _ => None,
        }
    }

    /// `workshop:<op>:<place>`, or `None` for a piece the server cannot reach.
    pub fn command(self, op: &str) -> Option<String> {
        self.wire_slot()
            .map(|(kind, idx)| format!("workshop:{op}:{kind}:{idx}"))
    }

    /// The ordinary item there.
    pub fn item(self, world: &WorldSnapshot) -> Option<&ItemInstance> {
        let (kind, idx) = self.wire_slot()?;
        let items = if kind == "equip" { &world.equip } else { &world.bag };
        items.iter().find(|item| item.i == idx as i64)
    }
}

/// What a piece can become: gear, a pet or a mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkshopKind {
    Gear,
    Pet,
    Mount,
}

/// `equip_slot` of an item is its source kind (坐骑 7, 宠物 8), not a place on
/// the body.
fn kind_of(item: &ItemInstance) -> WorkshopKind {
    let is = |slot: EquipSlot| {
        u8::try_from(item.equip_slot).is_ok_and(|kind| slot.accepts_kind(kind))
    };
    if is(EquipSlot::Pet) {
        WorkshopKind::Pet
    } else if is(EquipSlot::Mount) {
        WorkshopKind::Mount
    } else {
        WorkshopKind::Gear
    }
}

/// One line of the list of what the workshop can work on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopRow {
    pub target: WorkshopTarget,
    pub kind: WorkshopKind,
    /// As the item is called in the data; a pet by the name it was given.
    pub name: String,
    pub tier: u8,
    pub star: u8,
    pub aptitude: i64,
    pub mount_tier: i64,
}

/// Everything one can work on: worn, carried, and the equipment of 3.0.
pub fn workshop_rows(
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
) -> Vec<WorkshopRow> {
    let row = |item: &ItemInstance, target, kind| WorkshopRow {
        target,
        kind,
        name: if item.pet_name.is_empty() {
            item.name.clone()
        } else {
            item.pet_name.clone()
        },
        tier: item.item_class.clamp(0, 4) as u8,
        star: item.enchant.clamp(0, 16) as u8,
        aptitude: item.pet_aptitude,
        mount_tier: item.mount_tier,
    };
    let mut rows = Vec::new();
    if let Some(world) = world {
        for item in &world.equip {
            // What is worn says by its place what it is.
            let kind = match u32::try_from(item.i).ok().and_then(EquipSlot::from_idx) {
                Some(EquipSlot::Pet) => WorkshopKind::Pet,
                Some(EquipSlot::Mount) => WorkshopKind::Mount,
                _ => WorkshopKind::Gear,
            };
            rows.push(row(item, WorkshopTarget::Equip(item.i as usize), kind));
        }
        let carried = world.bag.iter().filter(|item| item.equippable);
        rows.extend(carried.map(|item| {
            row(item, WorkshopTarget::Bag(item.i as usize), kind_of(item))
        }));
    }
    let own = live.map_or(&[][..], |live| &live.equips);
    rows.extend(own.iter().map(|piece| WorkshopRow {
        target: WorkshopTarget::V3Equip(piece.item_uid),
        kind: WorkshopKind::Gear,
        name: piece.name.clone(),
        tier: piece.tier,
        star: piece.enhance_stars,
        aptitude: 0,
        mount_tier: 0,
    }));
    rows
}

/// The tier of the chosen piece, and its present enchantment with the seconds
/// left.
pub fn enchant_state(
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    target: WorkshopTarget,
) -> Option<(usize, Option<(String, u64)>)> {
    if let WorkshopTarget::V3Equip(uid) = target {
        let piece = live?.equips.iter().find(|piece| piece.item_uid == uid)?;
        let label = piece.enchant_label.clone();
        let now = label.map(|label| (label, piece.enchant_remaining_secs));
        return Some((usize::from(piece.tier.min(4)), now));
    }
    let item = target.item(world?)?;
    let secs = item.v3_enchant_remaining_secs;
    let now = (secs > 0).then(|| (item.v3_enchant_label.clone(), secs));
    Some((item.item_class.clamp(0, 4) as usize, now))
}

/// Put the enchantment on the chosen piece.
pub fn enchant_request(target: WorkshopTarget, enchant: &str) -> V3ActionRequest {
    match target {
        WorkshopTarget::V3Equip(item_uid) => V3ActionRequest::TempEnchant24h {
            item_uid,
            enchant_id: enchant.into(),
        },
        WorkshopTarget::Equip(slot) => {
            V3ActionRequest::TempEnchantOrdinary(format!("{enchant}@equip:{slot}"))
        }
        WorkshopTarget::Bag(slot) => {
            V3ActionRequest::TempEnchantOrdinary(format!("{enchant}@bag:{slot}"))
        }
    }
}

/// 兽魂石 for each of the ten steps of a pet's 资质, and what a pet gains in
/// percent at 0 to 10.
pub const APTITUDE_COSTS: [u16; 10] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 15];
pub const APTITUDE_PCTS: [u8; 11] = [0, 3, 6, 9, 12, 15, 18, 22, 26, 30, 35];

/// 坐骑灵羽 for each of a mount's ten 阶.
pub const MOUNT_TIER_COSTS: [u16; 10] = [3, 5, 8, 10, 12, 15, 18, 21, 25, 30];

/// How many of `name` the player carries, in both bags.
pub fn count_item(world: Option<&WorldSnapshot>, live: Option<&V3LiveState>, name: &str) -> u64 {
    let ordinary: u64 = world.map_or(0, |world| {
        let named = world.bag.iter().filter(|item| item.name == name);
        named.map(|item| item.qty.max(0) as u64).sum()
    });
    let own: u64 = live.map_or(0, |live| {
        let named = live.items.iter().filter(|item| item.name == name);
        named.map(|item| item.quantity).sum()
    });
    ordinary + own
}

/// A gem a piece takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlayGem {
    /// The attribute as `workshop:inlay` numbers it.
    pub stat: usize,
    pub name: &'static str,
    /// What one layer adds.
    pub effect: String,
    /// How many of them the first layer takes.
    pub first_cost: u32,
}

/// Every gem of the server's rules, in the order of its attributes.
pub fn inlay_gems() -> impl Iterator<Item = InlayGem> {
    let numbered = GEM_RULES.iter().zip(InlayStat::ALL);
    numbered.map(|(&(name, first_cost, adds), stat)| InlayGem {
        stat: stat as usize,
        name,
        effect: format!("{} +{adds}", stat.label()),
        first_cost,
    })
}

/// Each layer of one gem costs twice the one before.
pub fn inlay_cost(first: u32, layers: u32) -> u32 {
    first.saturating_mul(1 << layers.min(16))
}

#[cfg(test)]
#[path = "workshop_tests.rs"]
mod tests;
