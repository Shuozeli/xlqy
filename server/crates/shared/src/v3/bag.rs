//! XLQY 3.0 Infinite Categorized Bag (`item_uid`-keyed, independent of the ordinary bag cap)
//! and 0%-tax traditional stall / direct trade helpers.
//!
//! Splits storage into two uncapped regions:
//! 1. `equip_bag`: weapons, armor, accessories with multi-dimensional filtering
//!    (slot, tier, affix count, specific affix ID, enchanted status, keyword)
//!    and 寻道大千-style one-click batch recycle.
//! 2. `item_bag`: categorized stackable/unique items across 7 categories with
//!    real-time keyword search and auto-stacking.

use std::collections::BTreeMap;

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::config::{EquipTier, EquipmentRulesConfig};
use super::currency::{credit_money, format_money_zh, spend_money};
use super::equipment::{
    recycle_equipment_batch, should_keep_equipment, EquipFilterRule, RecycleSummary, V3Affix,
    V3EquipmentItem,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Materials,
    GemsTalismans,
    Potions,
    ScrollsTokens,
    CosmeticsMisc,
    PetsMounts,
    QuestItems,
}

impl ItemCategory {
    /// Canonical `v3.fbs` `V3StackItem.category` wire code (`1..=7`),
    /// matching `client/crates/wire/src/v3.rs::map_category`.
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::Materials => 1,
            Self::GemsTalismans => 2,
            Self::Potions => 3,
            Self::ScrollsTokens => 4,
            Self::CosmeticsMisc => 5,
            Self::PetsMounts => 6,
            Self::QuestItems => 7,
        }
    }
}

/// Classify an item name/kind into one of the 7 infinite bag categories.
///
/// Authoritative `ItemSlot.kind` values:
/// `7=Mount`, `8=Pet`, `9=Gem`, `10=Material`, `11=Food`, `12=PetFood`,
/// `13=Charm`, `14=Task`, `15=Obj`.
pub fn categorize_item(name: &str, source_kind: u8) -> ItemCategory {
    match source_kind {
        7 | 8 => return ItemCategory::PetsMounts,
        9 | 13 => return ItemCategory::GemsTalismans,
        10 => return ItemCategory::Materials,
        11 | 12 => return ItemCategory::Potions,
        14 => return ItemCategory::QuestItems,
        _ => {}
    }
    if name.contains("卷轴") || name.contains("令牌") || name.contains("天兽令") {
        return ItemCategory::ScrollsTokens;
    }
    if name.contains("宝石") || name.contains("碎片") || name.contains("符") || name.contains("灵羽")
        || name.contains("强化保护") || name.contains("灵泉露") || name.contains("兽魂石")
    {
        return ItemCategory::GemsTalismans;
    }
    if name.contains("仙子") || name.contains("灵兽") || name.contains("神兽")
        || name.contains("雪刃虎") || name.contains("金猪") || name.contains("齐天大圣")
        || name.contains("高乐") || name.contains("红斗篷") || name.contains("从从")
        || name.contains("幻灵") || name.contains("噬炎鸟") || name.contains("冥光狼")
        || name.contains("玉莲") || name.contains("玄凰")
        || name.contains("天灵焰") || name.contains("云晶雀") || name.contains("化神剑")
        || name.contains("烟波浩淼") || name == "乌龟"
    {
        return ItemCategory::PetsMounts;
    }
    if name.contains("修器包") || name.contains("灵砂") || name.contains("催化液") || name.contains("真火") {
        return ItemCategory::Materials;
    }
    if name.contains("丹") || name.contains("雪莲") || name.contains("宠粮") || name.contains("药")
        || name.contains("散") || name.contains("丸") || name.contains("露")
    {
        return ItemCategory::Potions;
    }
    if name.contains("矿") || name.contains("灵石") || name.contains("草") || name.contains("木")
        || name.contains("莲") || name.contains("泉水") || name.contains("妖骨")
        || name.contains("兽皮") || name.contains("甲片") || name.contains("精华")
        || name.contains("血灵食") || name.contains("灭寂果") || name.contains("硝石")
        || name.contains("琥珀") || name.contains("玛瑙") || name.contains("翡翠")
        || name.contains("红花") || name.contains("灵芝") || name.contains("仙芝")
        || name.contains("蔹莓") || name.contains("首乌") || name.contains("兔毛")
        || name.contains("筋") || name.contains("胆") || name.contains("凝魄")
        || name.contains("丝") || name.contains("骨") || name.contains("皮")
        || name.contains("胆") || name.contains("羽")
    {
        return ItemCategory::Materials;
    }
    if name.contains("任务") || name.contains("书信") || name.contains("订单") || name.contains("手帕") || name.contains("树苗") {
        return ItemCategory::QuestItems;
    }
    ItemCategory::CosmeticsMisc
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3StackItem {
    pub item_uid: u64,
    pub name: String,
    pub category: ItemCategory,
    pub quantity: u64,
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipBagQuery {
    pub slot_kind: Option<u8>,
    pub min_tier: Option<EquipTier>,
    pub min_affixes: Option<usize>,
    pub required_affix_id: Option<String>,
    pub only_enchanted_at_ms: Option<u64>,
    pub keyword: Option<String>,
}

/// Uncapped dual-region XLQY 3.0 inventory keyed by stable `item_uid: u64`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct V3InfiniteBag {
    pub next_uid: u64,
    pub equip_bag: Vec<V3EquipmentItem>,
    pub item_bag: Vec<V3StackItem>,
    /// Authoritative V3 equipment currently listed on `player.inventory.sale`,
    /// keyed by `item_uid` so buyer purchase or seller reclaim transfers the
    /// exact `V3EquipmentItem` (innate affixes + live ticking 24h enchant) atomically.
    #[serde(default)]
    pub stalled_equips: BTreeMap<u64, V3EquipmentItem>,
}

impl V3InfiniteBag {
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

    pub fn remove_equipment_by_uid(&mut self, uid: u64) -> Option<V3EquipmentItem> {
        let pos = self.equip_bag.iter().position(|e| e.item_uid == uid)?;
        Some(self.equip_bag.remove(pos))
    }

    /// Add stackable or unique item into the infinite categorized item bag.
    /// Items without attributes stack by `(name, bound)`.
    pub fn add_item(
        &mut self,
        name: impl Into<String>,
        source_kind: u8,
        quantity: u64,
        bound: bool,
        mount_affixes: Vec<V3Affix>,
    ) -> u64 {
        let name = name.into();
        let category = categorize_item(&name, source_kind);
        let stackable = mount_affixes.is_empty() && category != ItemCategory::PetsMounts;
        if stackable {
            if let Some(existing) = self.item_bag.iter_mut().find(|it| {
                it.name == name
                    && it.bound == bound
                    && it.mount_affixes.is_empty()
            }) {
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

    /// A mount that is tradeable, made as `make` says.
    pub fn add_mount(&mut self, name: impl Into<String>, make: MountMake, affixes: Vec<V3Affix>) -> u64 {
        const MOUNT_KIND: u8 = 7;
        let uid = self.add_item(name, MOUNT_KIND, 1, false, affixes);
        if let Some(mount) = self.item_bag.iter_mut().find(|item| item.item_uid == uid) {
            mount.mount_make = make;
        }
        uid
    }

    pub fn count_item(&self, name: &str) -> u64 {
        self.item_bag
            .iter()
            .filter(|i| i.name == name)
            .map(|i| i.quantity)
            .sum()
    }

    pub fn consume_item(&mut self, name: &str, mut count: u64) -> bool {
        if self.count_item(name) < count {
            return false;
        }
        for item in &mut self.item_bag {
            if item.name == name && count > 0 {
                let take = item.quantity.min(count);
                item.quantity -= take;
                count -= take;
            }
        }
        self.item_bag.retain(|i| i.quantity > 0);
        true
    }

    pub fn query_equipment(&self, q: &EquipBagQuery) -> Vec<&V3EquipmentItem> {
        self.equip_bag
            .iter()
            .filter(|e| {
                if let Some(sk) = q.slot_kind {
                    if e.slot_kind != sk {
                        return false;
                    }
                }
                if let Some(min_t) = q.min_tier {
                    if e.tier < min_t {
                        return false;
                    }
                }
                if let Some(min_a) = q.min_affixes {
                    if e.affixes.len() < min_a {
                        return false;
                    }
                }
                if let Some(ref req_id) = q.required_affix_id {
                    if !e.affixes.iter().any(|a| &a.id == req_id) {
                        return false;
                    }
                }
                if let Some(now_ms) = q.only_enchanted_at_ms {
                    if !e.has_active_enchant(now_ms) {
                        return false;
                    }
                }
                if let Some(ref kw) = q.keyword {
                    if !kw.is_empty()
                        && !e.name.contains(kw)
                        && !e.affixes.iter().any(|a| a.label.contains(kw))
                    {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    pub fn query_items(
        &self,
        category: Option<ItemCategory>,
        keyword: Option<&str>,
    ) -> Vec<&V3StackItem> {
        self.item_bag
            .iter()
            .filter(|i| {
                if let Some(cat) = category {
                    if i.category != cat {
                        return false;
                    }
                }
                if let Some(kw) = keyword {
                    if !kw.is_empty() && !i.name.contains(kw) {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    /// One-click recycle all equipment in `equip_bag` that fails `rule`.
    pub fn one_click_recycle<R: Rng + ?Sized>(
        &mut self,
        rule: &EquipFilterRule,
        eq_cfg: &EquipmentRulesConfig,
        recycle_money_bonus_pct: i32,
        rng: &mut R,
    ) -> RecycleSummary {
        let mut kept = Vec::with_capacity(self.equip_bag.len());
        let mut to_recycle = Vec::new();
        for item in self.equip_bag.drain(..) {
            if should_keep_equipment(&item, rule) {
                kept.push(item);
            } else {
                to_recycle.push(item);
            }
        }
        self.equip_bag = kept;
        recycle_equipment_batch(&to_recycle, eq_cfg, recycle_money_bonus_pct, rng)
    }

    /// Recycle a single equipment item from `equip_bag` by `item_uid`.
    pub fn recycle_equipment_by_uid<R: Rng + ?Sized>(
        &mut self,
        item_uid: u64,
        eq_cfg: &EquipmentRulesConfig,
        recycle_money_bonus_pct: i32,
        rng: &mut R,
    ) -> Option<(V3EquipmentItem, RecycleSummary)> {
        let item = self.remove_equipment_by_uid(item_uid)?;
        let summary = recycle_equipment_batch(
            std::slice::from_ref(&item),
            eq_cfg,
            recycle_money_bonus_pct,
            rng,
        );
        Some((item, summary))
    }
}

/// Tooltip view for a traditional stall listing (0% tax, pure 「钱」, showing
/// live remaining countdown for 24h enchant and pet-bound 灵泉).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StallTooltipView {
    pub item_uid: u64,
    pub name: String,
    pub price_money: u64,
    pub price_zh: String,
    pub enchant_remaining_secs: Option<u64>,
    pub affixes: Vec<V3Affix>,
}

pub fn build_equip_stall_tooltip(
    item: &V3EquipmentItem,
    price_money: u64,
    now_ms: u64,
) -> StallTooltipView {
    let enchant_remaining_secs = item
        .temp_enchant
        .as_ref()
        .filter(|e| e.is_active(now_ms))
        .map(|e| e.remaining_seconds(now_ms));
    StallTooltipView {
        item_uid: item.item_uid,
        name: item.name.clone(),
        price_money,
        price_zh: format_money_zh(price_money),
        enchant_remaining_secs,
        affixes: item.affixes.clone(),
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
    use crate::v3::config::V3ConfigBundle;
    use crate::v3::currency::DEFAULT_MAX_MONEY;
    use crate::v3::equipment::{price_temp_enchant, roll_affixes_for_tier};
    use rand::rngs::SmallRng;
    use rand::SeedableRng;
    use std::path::PathBuf;

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn a_mount_from_before_stays_plain_and_a_new_one_keeps_its_make() {
        // Arrange: how 3.0.5 saved a mount.
        let old = r#"{"item_uid":7,"name":"天灵焰","category":"pets_mounts","quantity":1,"bound":false,"mount_affixes":[]}"#;
        let make = MountMake { item_class: 3, appearance_flags: 5 };
        let mut bag = V3InfiniteBag::default();
        bag.add_mount("云晶雀", make, Vec::new());

        // Act
        let read: V3StackItem = serde_json::from_str(old).expect("still readable");
        let saved = serde_json::to_string(&bag.item_bag[0]).unwrap();
        let again: V3StackItem = serde_json::from_str(&saved).unwrap();

        // Assert
        assert!(read.mount_make.is_plain());
        assert_eq!(serde_json::to_string(&read).unwrap(), old, "written as before");
        assert_eq!((again.mount_make, again.quantity), (make, 1));
    }

    #[test]
    fn infinite_bag_handles_1500_equips_filters_and_one_click_recycles() {
        let cfg = load_cfg();
        let mut rng = SmallRng::seed_from_u64(99);
        let mut bag = V3InfiniteBag::default();
        for i in 0..1500 {
            let tier = if i % 50 == 0 {
                EquipTier::Immortal
            } else {
                EquipTier::Mortal
            };
            let affixes = roll_affixes_for_tier(
                tier,
                1.0,
                &cfg.equipment_rules,
                &cfg.dynamic_rates,
                &mut rng,
            );
            bag.add_equipment(V3EquipmentItem {
                item_uid: 0,
                name: format!("灵兵-{i}"),
                slot_kind: 7,
                tier,
                level: 60,
                enhance_stars: 0,
                affixes,
                temp_enchant: None,
            });
        }
        assert_eq!(bag.equip_bag.len(), 1500);

        let immortals = bag.query_equipment(&EquipBagQuery {
            min_tier: Some(EquipTier::Immortal),
            ..Default::default()
        });
        assert_eq!(immortals.len(), 30);

        let rule = EquipFilterRule::default();
        let summary = bag.one_click_recycle(&rule, &cfg.equipment_rules, 0, &mut rng);
        assert!(summary.recycled_count > 1200);
        assert!(summary.money_gained > 140_000);
        assert!(bag.equip_bag.len() >= 30);
    }

    #[test]
    fn zero_tax_stall_and_remaining_time_tooltips_work() {
        let cfg = load_cfg();
        let now_ms = 1_700_000_000_000_u64;
        let mut eq = V3EquipmentItem {
            item_uid: 77,
            name: "太古神刀".into(),
            slot_kind: 7,
            tier: EquipTier::Divine,
            level: 80,
            enhance_stars: 5,
            affixes: vec![],
            temp_enchant: None,
        };
        let (enchant, _) = price_temp_enchant(
            eq.tier,
            "breaker",
            now_ms,
            &cfg.equipment_rules,
            1_000_000,
            200,
            150,
        )
        .unwrap();
        eq.temp_enchant = Some(enchant);

        // 2 hours later on stall: remaining enchant ticks down continuously!
        let tooltip = build_equip_stall_tooltip(&eq, 150_000_000, now_ms + 7_200_000);
        assert_eq!(tooltip.price_zh, "1亿5000万");
        assert_eq!(tooltip.enchant_remaining_secs, Some(86_400 - 7_200));

        // 0% tax settlement in 「钱」.
        let mut buyer = 500_000_000_u64;
        let mut seller = 2_500_000_000_u64; // > 2.1B!
        let (credited, tax) = settle_v3_trade(
            &mut buyer,
            &mut seller,
            150_000_000,
            cfg.economy.currency.stall_tax_bps,
            DEFAULT_MAX_MONEY,
        )
        .unwrap();
        assert_eq!(tax, 0);
        assert_eq!(credited, 150_000_000);
        assert_eq!(buyer, 350_000_000);
        assert_eq!(seller, 2_650_000_000);
    }

    #[test]
    fn item_category_wire_codes_and_classifier_cover_all_seven_categories() {
        let all = [
            (ItemCategory::Materials, 1),
            (ItemCategory::GemsTalismans, 2),
            (ItemCategory::Potions, 3),
            (ItemCategory::ScrollsTokens, 4),
            (ItemCategory::CosmeticsMisc, 5),
            (ItemCategory::PetsMounts, 6),
            (ItemCategory::QuestItems, 7),
        ];
        for (cat, code) in all {
            assert_eq!(cat.wire_code(), code);
        }
        assert_eq!(categorize_item("生命宝石", 9), ItemCategory::GemsTalismans);
        assert_eq!(categorize_item("坐骑灵羽", 15), ItemCategory::GemsTalismans);
        assert_eq!(categorize_item("强化保护", 15), ItemCategory::GemsTalismans);
        assert_eq!(categorize_item("寒铁矿", 10), ItemCategory::Materials);
        assert_eq!(categorize_item("天蚕丝", 15), ItemCategory::Materials);
        assert_eq!(categorize_item("小还丹", 11), ItemCategory::Potions);
        assert_eq!(categorize_item("土地卷轴", 15), ItemCategory::ScrollsTokens);
        assert_eq!(categorize_item("一级宝箱钥匙", 15), ItemCategory::CosmeticsMisc);
        assert_eq!(categorize_item("化神剑", 7), ItemCategory::PetsMounts);
        assert_eq!(categorize_item("尺素仙笺", 14), ItemCategory::QuestItems);
    }
}
