//! 3.0 equipment is a piece of the original game with random attributes:
//! which piece drops, and how it becomes an ordinary item to wear or sell.

mod drop_levels;

use super::*;
use crate::equipment_lines::EquipmentLineCatalogue;
use crate::items::ItemCatalogue;
use xlqy3_shared::models::{Gender, ItemSlot};
use xlqy3_shared::v3::equipment::V3TempEnchant;
use xlqy3_shared::wu_xing::WuXing;

/// Item kind of each 3.0 place (武器, 头盔, 衣服, 项链, 护腕, 靴子, 戒指).
const PLACE_KINDS: [u8; 7] = [6, 0, 4, 1, 3, 5, 2];
/// The attribute flags with which the original game's tasks give a 神器.
const TASK_REWARD_FLAGS: u32 = 9_999_999;
const BEST_QUALITY: i32 = 4;

/// Who a piece is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wearer {
    profession: i32,
    gender: i32,
    level: u16,
}

impl From<&PlayerState> for Wearer {
    fn from(player: &PlayerState) -> Self {
        Self {
            profession: crate::inventory::source_profession(player.profession),
            gender: match player.gender {
                Gender::Male => 1,
                Gender::Female => 2,
            },
            level: u16::from(player.level),
        }
    }
}

/// A piece of the original game's equipment that 3.0 can drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub(crate) name: String,
    pub(crate) place: u8,
    pub(crate) level: u16,
    /// 0: for everyone.
    profession: i32,
    gender: i32,
}

/// Every piece 3.0 drops: the main equipment lines, which leaves out
/// wedding clothes and prizes.
#[derive(Debug, Default)]
pub struct GearTable {
    pieces: Vec<Piece>,
    mounts: Vec<Mount>,
}

/// A mount of a 坐骑升级 line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mount {
    name: String,
    level: u16,
    profession: i32,
}

impl GearTable {
    pub(crate) fn new(items: &ItemCatalogue, lines: &EquipmentLineCatalogue) -> Self {
        let lines_of_mounts = lines.lines().iter().filter(|line| line.slot == "mount");
        let lines = lines
            .lines()
            .iter()
            .filter(|line| line.id.ends_with("/main"));
        let pieces = lines.flat_map(|line| {
            line.members.iter().filter_map(|member| {
                let definition = items.definition(&member.name)?;
                let kind = definition.kind.source_id;
                Some(Piece {
                    name: member.name.clone(),
                    place: PLACE_KINDS.iter().position(|k| *k == kind)? as u8,
                    level: u16::try_from(definition.requirements.level).ok()?,
                    profession: line.profession,
                    gender: line.gender,
                })
            })
        });
        let mounts = lines_of_mounts.flat_map(|line| {
            line.members.iter().map(|member| Mount {
                name: member.name.clone(),
                level: u16::from(member.tier),
                profession: line.profession,
            })
        });
        Self {
            mounts: mounts.collect(),
            pieces: pieces.collect(),
        }
    }

    /// The best mount among `levels` that `wearer` can use, or the lowest one
    /// while none fits yet. A mount belongs to one profession, so whoever is
    /// not known (`None`) gets that of any of them.
    pub(crate) fn mount<R: Rng + ?Sized>(
        &self,
        wearer: Option<Wearer>,
        levels: &[u8],
        rng: &mut R,
    ) -> Option<&str> {
        let own = wearer.map(|wearer| wearer.profession);
        let known = own.filter(|own| self.mounts.iter().any(|mount| mount.profession == *own));
        let profession = known.unwrap_or_else(|| rng.gen_range(1..=3));
        let level = wearer.map_or(0, |wearer| wearer.level);
        let declared = levels.iter().map(|level| u16::from(*level));
        let wearable = declared.clone().filter(|own| *own <= level).max();
        let wanted = wearable.or_else(|| declared.min())?;
        let mut mounts = self.mounts.iter();
        let mount = mounts.find(|mount| mount.profession == profession && mount.level == wanted)?;
        Some(&mount.name)
    }

    #[cfg(test)]
    pub(crate) fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter()
    }

    /// The best piece for a random place that `wearer` can wear, or the
    /// lowest one while none fits yet.
    pub(crate) fn roll<R: Rng + ?Sized>(&self, wearer: Wearer, rng: &mut R) -> Piece {
        let place = rng.gen_range(0..PLACE_KINDS.len() as u8);
        let fits = |own: i32, wanted: i32| wanted == 0 || own == wanted;
        self.pieces
            .iter()
            .filter(|piece| piece.place == place)
            .filter(|piece| fits(wearer.profession, piece.profession))
            .filter(|piece| fits(wearer.gender, piece.gender))
            .max_by_key(|piece| {
                let level = i32::from(piece.level);
                let wearable = piece.level <= wearer.level;
                (wearable, if wearable { level } else { -level })
            })
            .cloned()
            .unwrap_or_else(|| Piece {
                name: "青锋剑".into(),
                place: 0,
                level: 0,
                profession: 0,
                gender: 0,
            })
    }
}

/// The ordinary item for a 3.0 piece; `None` when the item catalogue does
/// not know it.
pub(crate) fn ordinary_equipment(
    catalogue: &ItemCatalogue,
    piece: &V3EquipmentItem,
    now_ms: u64,
) -> Option<ItemSlot> {
    let tier = piece.tier as i32;
    let flags = if tier > 0 { TASK_REWARD_FLAGS } else { 0 };
    let mut slot = catalogue
        .new_task_reward_slot(
            &piece.name,
            tier,
            BEST_QUALITY,
            flags,
            false,
            piece.enhance_stars,
        )
        .ok()
        .filter(|slot| slot.kind <= 6)?;
    // The element follows from the piece itself, so it is the same on a
    // stall, for the buyer and when worn.
    let sum: i32 = piece.affixes.iter().map(|affix| affix.value).sum();
    slot.wu_xing = WuXing::from_u8(2 + sum.rem_euclid(5) as u8);
    slot.item_uid = piece.item_uid;
    slot.innate_affixes.clone_from(&piece.affixes);
    if let Some(enchant) = piece.temp_enchant.as_ref().filter(|e| e.is_active(now_ms)) {
        put_enchant(&mut slot, enchant, now_ms);
    }
    Some(slot)
}

fn put_enchant(slot: &mut ItemSlot, enchant: &V3TempEnchant, now_ms: u64) {
    slot.v3_enchant_id.clone_from(&enchant.direction_id);
    slot.v3_enchant_value = enchant.value;
    slot.v3_enchant_label = format!("{} +{}{}", enchant.label, enchant.value, enchant.unit);
    slot.v3_enchant_expires_ms = enchant.expires_at_ms;
    slot.v3_enchant_remaining_secs = enchant.remaining_seconds(now_ms);
}

/// How old the time left of an enchantment may be on the client. Writing it
/// more often would detach the affected pages each time.
const REFRESH_SECS: u64 = 60;

/// Take the 24 h enchantments that have run out off the worn items and those
/// in the bag, and bring the time left of the others up to date. Returns
/// whether anything changed.
pub(crate) fn refresh_enchants(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    now_ms: u64,
) -> bool {
    let left = |slot: &ItemSlot| slot.v3_enchant_expires_ms.saturating_sub(now_ms) / 1_000;
    let old = |slot: &ItemSlot| {
        let left = left(slot);
        slot.v3_enchant_expires_ms > 0
            && (left == 0 || left.abs_diff(slot.v3_enchant_remaining_secs) >= REFRESH_SECS)
    };
    let inventory = &mut player.inventory;
    let worn = inventory.equip.iter().flatten().any(old);
    let carried = inventory.bag.items().any(old);
    let refresh = |slot: &mut ItemSlot| V3RuntimeService::refresh_slot_v3_timers(slot, now_ms);
    if worn {
        inventory.equip.iter_mut().flatten().for_each(refresh);
        let today = crate::inventory::source_local_day_at(now_ms);
        crate::equipment::recalculate_player(player, catalogue, today);
    }
    if carried {
        player
            .inventory
            .bag
            .edit_where(old, |cell| refresh(cell.as_mut().unwrap()));
    }
    worn || carried
}

/// An ordinary item named `equip:<n>` or `bag:<n>`.
fn ordinary_item<'a>(player: &'a mut PlayerState, place: &str) -> Option<&'a mut ItemSlot> {
    let (container, index) = place.split_once(':')?;
    let index: usize = index.parse().ok()?;
    match container {
        "equip" => player.inventory.equip.get_mut(index)?.as_mut(),
        "bag" => player.inventory.bag.get_mut(index)?.as_mut(),
        _ => None,
    }
}

impl V3RuntimeService {
    pub(crate) fn with_gear(mut self, gear: GearTable) -> Self {
        self.gear = gear;
        self
    }

    /// 穿戴 of a piece in 3.0's own bag: it takes a place in the ordinary bag
    /// and is put on by the ordinary rules, so what was worn before goes back
    /// into that place whole.
    fn wear(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        item_uid: u64,
    ) -> Result<String, String> {
        let rec = self.ensure_player_record(player);
        let pieces = &rec.bag.equip_bag;
        let piece = pieces
            .iter()
            .find(|piece| piece.item_uid == item_uid)
            .ok_or(xlqy3_shared::tr!("未在装备背包中找到该装备"))?;
        let slot = ordinary_equipment(catalogue, piece, now_ms)
            .ok_or(xlqy3_shared::tr!("这件装备不能穿戴，只能回收"))?;
        let slot = ItemSlot {
            item_uid: 0,
            ..slot
        };
        let name = piece.name.clone();
        let mut next = player.clone();
        let added = hand_over::into_ordinary_bag(&mut next.inventory, catalogue, slot)?;
        let today = crate::inventory::source_local_day_at(now_ms);
        crate::equipment::equip_from_bag(&mut next, catalogue, added.slot, today)
            .map_err(|error| pets::refusal(error.0))?;
        *player = next;
        rec.bag.remove_equipment_by_uid(item_uid);
        let rec = rec.clone();
        self.unsaved.record(&rec);
        Ok(xlqy3_shared::tr!("已穿上「{}」", name))
    }

    /// The answer to 穿戴, and whether the piece was put on.
    pub(crate) fn handle_wear(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        item_uid: u64,
    ) -> (V3StateWire, bool) {
        let done = self.wear(player, catalogue, now_ms, item_uid);
        let worn = done.is_ok();
        let (Ok(message) | Err(message)) = done;
        (self.build_wire_summary(player, now_ms, worn, message), worn)
    }

    /// The 24 h enchantment for an ordinary item, worn or in the bag.
    /// `place` is `equip:<n>` or `bag:<n>`.
    pub(super) fn enchant_ordinary(
        rec: &mut V3PlayerRecord,
        player: &mut PlayerState,
        place: &str,
        direction_id: &str,
        now_ms: u64,
    ) -> Result<TempEnchantReceipt, String> {
        let gold = player.gold;
        let slot = ordinary_item(player, place)
            .filter(|slot| slot.kind <= 6)
            .ok_or(xlqy3_shared::tr!("请选择一件装备"))?;
        if slot.v3_enchant_expires_ms > now_ms {
            return Err(xlqy3_shared::tr!("该装备限时附魔尚未到期，不可叠加时长").into());
        }
        let tier = EquipTier::from_item_class(slot.item_class.clamp(0, 4) as u8);
        let (enchant, receipt) = Self::buy_enchant(rec, tier, direction_id, now_ms, gold)?;
        put_enchant(slot, &enchant, now_ms);
        player.gold -= receipt.money_spent;
        Ok(receipt)
    }
}
