//! XLQY 3.0 M1 runtime rule enforcement backed by `v3_config` (`data/v3/*.json`).
//!
//! Covers:
//! - 3-track map policy enforcement (Central China NO AFK, NO 免死丹生效)
//! - Permanent `土地卷轴` (teleports ONLY to map entrance, never to Boss coords)
//! - Permanent fee-charging `秘境卷轴` (pays 「钱」 on each entry)
//! - Main-city NPC 「钱」 utility shop (including expensive timed-buff `免死丹`; legacy `免死金牌` delisted)
//! - Tiered equipment repair cost calculation
//! - Gating of removed legacy systems (cash shop, offline AFK, permanent refine,
//!   direct 神器碎片-to-神器 exchange).

use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::v3::config::{EquipTier, MapTrack};
use xlqy3_shared::v3::currency::{format_money_zh, spend_money};

use crate::v3_config;

/// Check whether online AFK / 仙侣助手 is permitted on `map_name`.
pub fn can_use_afk_on_map(map_name: &str) -> Result<(), String> {
    let cfg = v3_config::current();
    let policy = cfg.policy_for_map(map_name);
    if policy.allow_afk {
        Ok(())
    } else {
        Err(xlqy3_shared::tr!(
            fmt "「{map_name}」为手打打宝区域，禁止开启仙侣助手或挂机"
        ))
    }
}

/// Check whether `免死丹` death-immunity buff is permitted on `map_name`.
pub fn can_use_death_immunity_on_map(map_name: &str) -> bool {
    v3_config::current()
        .policy_for_map(map_name)
        .allow_death_immunity
}

/// Items a single use treats specially (a window to open, one dose at a time):
/// 批量使用 refuses them.
pub fn has_its_own_use_rule(name: &str) -> bool {
    matches!(name, "秘境卷轴" | "天兽令") || is_death_immunity_pill(name)
}

/// Whether `item_name` is the configured XLQY 3.0 death-immunity pill (`免死丹`).
pub fn is_death_immunity_pill(item_name: &str) -> bool {
    v3_config::current().economy.death_immunity_pill.item_name == item_name
}

/// Remaining milliseconds on a player's active `免死丹` death-immunity buff (`0` if inactive/expired).
pub fn remaining_death_immunity_ms(player: &PlayerState, now_ms: u64) -> u64 {
    player.death_immunity_expires_at_ms.saturating_sub(now_ms)
}

/// Format a millisecond duration concisely in Chinese (e.g. `23小时59分`, `45分`, `12秒`).
pub fn format_remaining_duration_zh(remaining_ms: u64) -> String {
    let total_secs = remaining_ms.div_ceil(1_000);
    let hours = total_secs / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if hours > 0 && mins > 0 {
        xlqy3_shared::tr!("{}小时{}分", hours, mins)
    } else if hours > 0 {
        xlqy3_shared::tr!("{}小时", hours)
    } else if mins > 0 {
        xlqy3_shared::tr!("{}分", mins)
    } else {
        xlqy3_shared::tr!("{}秒", secs)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathImmunityActivation {
    pub item_name: String,
    pub duration_seconds: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeathImmunityUseError {
    NotDeathImmunityPill,
    AlreadyActive { remaining_ms: u64 },
}

/// Activate the config-driven timed death-immunity buff from consuming `免死丹`.
///
/// When `allow_reuse_while_active` is `false` (default in XLQY 3.0), using a
/// second `免死丹` while the buff is still active is strictly rejected so the
/// pill is not wasted and the buff cannot be stacked or refreshed early.
pub fn activate_death_immunity_pill(
    player: &mut PlayerState,
    item_name: &str,
    now_ms: u64,
) -> Result<DeathImmunityActivation, DeathImmunityUseError> {
    let cfg = v3_config::current();
    let pill = &cfg.economy.death_immunity_pill;
    if pill.item_name != item_name {
        return Err(DeathImmunityUseError::NotDeathImmunityPill);
    }
    let remaining_ms = remaining_death_immunity_ms(player, now_ms);
    if remaining_ms > 0 && !pill.allow_reuse_while_active {
        return Err(DeathImmunityUseError::AlreadyActive { remaining_ms });
    }
    let duration_ms = pill.duration_seconds.saturating_mul(1_000);
    let expires_at_ms = now_ms.saturating_add(duration_ms);
    player.death_immunity_expires_at_ms = expires_at_ms;
    Ok(DeathImmunityActivation {
        item_name: pill.item_name.clone(),
        duration_seconds: pill.duration_seconds,
        expires_at_ms,
    })
}

/// Check whether a map belongs to 华中 (Central China manual-only zone).
pub fn is_central_china_map(map_name: &str) -> bool {
    v3_config::current().policy_for_map(map_name).track == MapTrack::CentralChina
}

/// Resolve the map entrance coordinates for `土地卷轴`.
/// `土地卷轴` ALWAYS teleports to the map's entrance gate — never directly to
/// an arbitrary Boss or chat coordinate.
pub fn land_scroll_entrance(map_name: &str) -> Result<[i32; 2], String> {
    let cfg = v3_config::current();
    let policy = cfg.policy_for_map(map_name);
    if !policy.land_scroll_selectable {
        return Err(xlqy3_shared::tr!(fmt "土地卷轴无法直接传送至「{map_name}」"));
    }
    Ok(policy.entrance)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRealmTravelResult {
    pub destination_id: String,
    pub map_name: String,
    pub entrance: [i32; 2],
    pub fee_paid: u64,
    pub remaining_money: u64,
}

pub(crate) fn can_enter_realm(player: &PlayerState, id: &str) -> bool {
    use xlqy3_shared::models::AscClass;
    id != "wuxing_3f" || matches!(player.asc_class, AscClass::Fourth | AscClass::Fifth)
}

/// Use the permanent `秘境卷轴` to enter a secret realm or dungeon, deducting
/// the configured 「钱」 entry fee from `player.gold`.
pub fn secret_realm_scroll_travel(
    player: &mut PlayerState,
    dest_id_or_map: &str,
) -> Result<SecretRealmTravelResult, String> {
    let cfg = v3_config::current();
    let dest = cfg
        .secret_realm_destination(dest_id_or_map)
        .ok_or_else(|| xlqy3_shared::tr!(fmt "秘境卷轴中不存在目标「{dest_id_or_map}」"))?;
    if !can_enter_realm(player, &dest.id) {
        return Err(xlqy3_shared::tr!("四飞及以上才能进入五行山山洞三").into());
    }
    if !spend_money(&mut player.gold, dest.entry_fee) {
        return Err(xlqy3_shared::tr!(
            "钱不足：进入「{}」需要 {} 钱",
            dest.label,
            format_money_zh(dest.entry_fee)
        ));
    }
    // Use the 五行诀 landing point without changing the ordinary map's policy.
    let entrance = match dest.id.as_str() {
        "wuxing_3f" => [8178, 7712],
        _ => cfg.policy_for_map(&dest.map_name).entrance,
    };
    Ok(SecretRealmTravelResult {
        destination_id: dest.id.clone(),
        map_name: dest.map_name.clone(),
        entrance,
        fee_paid: dest.entry_fee,
        remaining_money: player.gold,
    })
}

/// The 秘境卷轴's id of the 通天塔; a trial has its own id there.
pub(crate) const TOWER: &str = "sky_tower";

/// What opening a run of the dungeon `id` costs.
pub(crate) fn dungeon_fee(id: &str) -> u64 {
    let cfg = v3_config::current();
    cfg.secret_realm_destination(id)
        .map_or(0, |destination| destination.entry_fee)
}

/// Refuses a player who cannot pay for opening a run of the dungeon `id`.
pub(crate) fn can_pay_dungeon(player: &PlayerState, id: &str) -> Result<(), String> {
    let fee = dungeon_fee(id);
    if player.gold >= fee {
        return Ok(());
    }
    Err(xlqy3_shared::tr!("钱不够：开启这个副本需要{}钱", fee))
}

/// Take the fee of a run that has just been opened; returns what was taken.
pub(crate) fn pay_dungeon(player: &mut PlayerState, id: &str) -> u64 {
    let fee = dungeon_fee(id);
    match spend_money(&mut player.gold, fee) {
        true => fee,
        false => 0,
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UtilityPurchaseReceipt {
    pub item_name: String,
    pub price_paid: u64,
    pub expires_at_ms: u64,
    pub remaining_money: u64,
}

/// Purchase an item from the main-city NPC 「钱」 utility shop (replaces the
/// retired 藏珍阁 cash shop). Timed items with `duration_seconds` receive an
/// exact `expires_at_ms` timestamp; consumable buff pills such as `免死丹` have
/// `duration_seconds: null` so their timer only starts when consumed.
#[cfg(test)]
pub fn buy_utility_shop_item(
    player: &mut PlayerState,
    item_name: &str,
    now_ms: u64,
) -> Result<(UtilityPurchaseReceipt, ItemSlot), String> {
    let cfg = v3_config::current();
    if cfg
        .economy
        .utility_shop
        .delisted_items
        .iter()
        .any(|d| d == item_name)
    {
        return Err(xlqy3_shared::tr!(fmt "「{item_name}」已从商店下架"));
    }
    let entry = cfg
        .utility_shop_item(item_name)
        .ok_or_else(|| xlqy3_shared::tr!(fmt "仙宝杂货铺未出售「{item_name}」"))?;
    if !spend_money(&mut player.gold, entry.price) {
        return Err(xlqy3_shared::tr!(
            "钱不足：购买「{}」需要 {} 钱",
            entry.name,
            format_money_zh(entry.price)
        ));
    }
    let expires_at_ms = entry
        .duration_seconds
        .map(|secs| now_ms.saturating_add(secs.saturating_mul(1_000)))
        .unwrap_or(0);
    let mut slot = ItemSlot::default();
    slot.name = entry.name.clone();
    slot.quantity = 1;
    slot.expires_at_ms = expires_at_ms;
    Ok((
        UtilityPurchaseReceipt {
            item_name: entry.name.clone(),
            price_paid: entry.price,
            expires_at_ms,
            remaining_money: player.gold,
        },
        slot,
    ))
}

/// Config-driven tiered equipment repair cost (`missing_ratio` in `0.0..=1.0`).
/// Damaged gear always costs at least `100` 钱 when money repair is enabled.
pub fn equipment_repair_cost(tier: EquipTier, missing_ratio: f64) -> u64 {
    let clamped = missing_ratio.clamp(0.0, 1.0);
    if clamped <= 0.0 {
        return 0;
    }
    let full = v3_config::current().repair_cost_for_tier(tier);
    if full == 0 {
        return 0;
    }
    (((full as f64) * clamped).ceil() as u64).max(100)
}

/// Direct 「钱」 repair cost for a single `ItemSlot` based on its tier and
/// missing durability ratio (`0` when undamaged).
pub fn item_money_repair_cost(item: &ItemSlot) -> u64 {
    if item.wear_max <= 0 || item.wear >= item.wear_max {
        return 0;
    }
    let missing_ratio =
        f64::from(item.wear_max.saturating_sub(item.wear)) / f64::from(item.wear_max);
    let tier = EquipTier::from_item_class(item.item_class.max(0) as u8);
    equipment_repair_cost(tier, missing_ratio)
}

pub fn is_cash_shop_enabled() -> bool {
    v3_config::current().economy.currency.enable_cash_shop
}

pub fn is_money_repair_enabled() -> bool {
    v3_config::current()
        .economy_cycle
        .material_repair
        .money_cost_enabled
}

pub fn is_offline_afk_enabled() -> bool {
    v3_config::current().economy.currency.enable_offline_afk
}

pub fn is_permanent_refine_allowed() -> bool {
    v3_config::current().equipment_rules.allow_permanent_refine
}

pub fn is_shard_direct_exchange_allowed() -> bool {
    v3_config::current()
        .equipment_rules
        .allow_shard_direct_exchange
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn central_china_blocks_afk_and_death_immunity_while_east_allows() {
        assert!(can_use_afk_on_map("武当山").is_err());
        assert!(can_use_afk_on_map("衡山").is_err());
        assert!(!can_use_death_immunity_on_map("武当山"));
        assert!(is_central_china_map("武当山"));

        assert!(can_use_afk_on_map("仙霞岭").is_ok());
        assert!(can_use_death_immunity_on_map("仙霞岭"));
        assert!(can_use_afk_on_map("七星洞二层").is_ok());
    }

    #[test]
    fn secret_realm_scroll_deducts_configured_money_fee() {
        let mut player = PlayerState::default();
        player.gold = 100_000;
        let res = secret_realm_scroll_travel(&mut player, "七星洞二层").expect("travel ok");
        assert_eq!(res.fee_paid, 20_000);
        assert_eq!(player.gold, 80_000);

        player.gold = 10_000;
        assert!(secret_realm_scroll_travel(&mut player, "通天塔").is_err());
        assert_eq!(player.gold, 10_000);
    }

    #[test]
    fn utility_shop_sells_expensive_death_immunity_pill_and_rejects_delisted() {
        let mut player = PlayerState::default();
        player.gold = 6_000_000;
        let now_ms = 1_700_000_000_000_u64;
        let (receipt, item) =
            buy_utility_shop_item(&mut player, "免死丹", now_ms).expect("buy 免死丹");
        assert_eq!(receipt.price_paid, 5_000_000);
        assert_eq!(player.gold, 1_000_000);
        assert_eq!(item.expires_at_ms, 0, "免死丹 only starts timing once eaten");

        // Delisted items (including retired 免死金牌) cannot be purchased.
        assert!(buy_utility_shop_item(&mut player, "免死金牌", now_ms).is_err());
        assert!(buy_utility_shop_item(&mut player, "强化宝石", now_ms).is_err());
        assert!(buy_utility_shop_item(&mut player, "洗练石", now_ms).is_err());
        assert!(buy_utility_shop_item(&mut player, "托管丹", now_ms).is_err());
    }

    #[test]
    fn death_immunity_pill_grants_24h_buff_and_forbids_reuse_while_active() {
        let mut player = PlayerState::default();
        let t0 = 1_700_000_000_000_u64;
        let act = activate_death_immunity_pill(&mut player, "免死丹", t0).expect("first eat");
        assert_eq!(act.duration_seconds, 86_400);
        assert_eq!(player.death_immunity_expires_at_ms, t0 + 86_400_000);

        // Reuse 1 hour later while buff is active MUST fail without changing expiry.
        let t1 = t0 + 3_600_000;
        let err = activate_death_immunity_pill(&mut player, "免死丹", t1).unwrap_err();
        assert_eq!(
            err,
            DeathImmunityUseError::AlreadyActive {
                remaining_ms: 82_800_000
            }
        );
        assert_eq!(player.death_immunity_expires_at_ms, t0 + 86_400_000);

        // Reuse after expiry succeeds cleanly.
        let t2 = t0 + 86_400_000;
        let act2 = activate_death_immunity_pill(&mut player, "免死丹", t2).expect("eat after expiry");
        assert_eq!(act2.expires_at_ms, t2 + 86_400_000);
        assert_eq!(player.death_immunity_expires_at_ms, t2 + 86_400_000);
    }

    #[test]
    fn repair_costs_follow_v3_tier_gradient() {
        assert!(is_money_repair_enabled());
        assert_eq!(equipment_repair_cost(EquipTier::Mortal, 0.0), 0);
        assert_eq!(equipment_repair_cost(EquipTier::Mortal, 1.0), 2_000);
        assert_eq!(equipment_repair_cost(EquipTier::Spirit, 1.0), 6_000);
        assert_eq!(equipment_repair_cost(EquipTier::Treasure, 1.0), 18_000);
        assert_eq!(equipment_repair_cost(EquipTier::Immortal, 1.0), 50_000);
        assert_eq!(equipment_repair_cost(EquipTier::Divine, 1.0), 150_000);
        assert_eq!(equipment_repair_cost(EquipTier::Divine, 0.5), 75_000);
        assert_eq!(equipment_repair_cost(EquipTier::Mortal, 0.001), 100);
    }

    #[test]
    fn legacy_disabled_flags_match_v3_configs() {
        // Classic 藏珍阁 UI is active in pure-「钱」 mode (zero 元宝); offline AFK,
        // permanent refine, and shard direct exchange remain retired.
        assert!(is_cash_shop_enabled());
        assert!(!is_offline_afk_enabled());
        assert!(!is_permanent_refine_allowed());
        assert!(!is_shard_direct_exchange_allowed());
    }
}
