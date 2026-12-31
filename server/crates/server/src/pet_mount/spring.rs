//! 宠物灵泉回血 (design §8.4, decisions 19–20; user change 2026-11-19).
//!
//! 灵泉 is a timed buff on the pet item (`ItemSlot::pet_spring_expires_day`),
//! so it stays with the pet when pets are swapped. The expiry is a local
//! calendar day with the source `m_Date` semantics: the buff lasts through
//! that day. While it lasts, the *equipped, live* pet heals a flat `heal`
//! life every `interval_secs` seconds (clamped to its maximum life). Nothing
//! is consumed, and a dead pet (life 0) is never revived — revival still
//! follows the source rules.
//!
//! Each 灵兽使者 exchange adds `days` to the later of today and the current
//! expiry; an exchange that would leave more than `max_days` is refused
//! without spending. Expired buffs are cleared every online minute and at
//! login, with a 日志 entry and a system message.
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::pet_mount::spring_active;

use super::{ExchangeCost, SpringRules, TargetSlot, PET_KIND, PET_SLOT};
use crate::items::ItemCatalogue;

/// Ledger source of an exchange: `pet_spring_exchange:<id>`.
pub(crate) const SOURCE_EXCHANGE: &str = "pet_spring_exchange";
/// The buff's name in the 日志 and the expiry message.
pub(crate) const BUFF_LABEL: &str = "灵泉回血";

/// Whether the per-second effect tick at `online_secs` is a heal tick.
pub(crate) fn due(online_secs: i32, rules: &SpringRules) -> bool {
    let interval = i64::from(rules.interval_secs.max(1));
    online_secs > 0 && i64::from(online_secs) % interval == 0
}

/// Whether `pet` carries an active 灵泉 buff on `today`.
pub(crate) fn active(pet: &ItemSlot, today: i32) -> bool {
    pet.kind == PET_KIND && spring_active(pet.pet_spring_expires_day, today)
}

/// The pet's maximum life as the live pet entity has it (source growth,
/// class, binding, stars and 宠物资质).
pub(crate) fn pet_life_max(pet: &ItemSlot, items: &ItemCatalogue) -> Option<i32> {
    let definition = items.definition(&pet.name)?;
    Some(
        crate::equipment::EffectiveItemStats::from_source(pet, definition, items.pet_mount_rules())
            .life,
    )
}

/// One heal on `pet`. Returns whether anything changed.
pub(crate) fn heal(pet: &mut ItemSlot, life_max: i32, rules: &SpringRules, today: i32) -> bool {
    if !active(pet, today) || pet.pet_life <= 0 || life_max <= 0 || pet.pet_life >= life_max {
        return false;
    }
    let healed = (i64::from(pet.pet_life) + i64::from(rules.heal)).min(i64::from(life_max));
    pet.pet_life = healed as i32;
    true
}

/// Heal the equipped pet on a due tick. Returns whether it changed.
pub(crate) fn tick_player(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    rules: &SpringRules,
    today: i32,
) -> bool {
    if player.dead || !due(player.online_time_secs, rules) {
        return false;
    }
    let Some(pet) = player
        .inventory
        .equip
        .get_mut(PET_SLOT)
        .and_then(Option::as_mut)
    else {
        return false;
    };
    let Some(life_max) = pet_life_max(pet, items) else {
        return false;
    };
    heal(pet, life_max, rules, today)
}

/// Clear every expired 灵泉 buff the character owns, record each expiry in
/// the 日志 and return the pet names (for the system message).
pub(crate) fn expire(player: &mut PlayerState, today: i32) -> Vec<String> {
    let mut expired = Vec::new();
    crate::equipment_progression::classes::for_each_item_mut(player, |item, _| {
        if item.pet_spring_expires_day != 0 && !spring_active(item.pet_spring_expires_day, today) {
            item.pet_spring_expires_day = 0;
            expired.push(item.name.clone());
        }
    });
    for pet in &expired {
        crate::player_log::record(
            player,
            xlqy3_shared::player_log::PlayerLogEntry::equipment_effect_expired(pet, BUFF_LABEL),
        );
    }
    expired
}

/// The player-facing line for an expiry.
pub(crate) fn expiry_message(pet: &str) -> String {
    xlqy3_shared::tr!(fmt "{pet}的{BUFF_LABEL}已到期，宠物不受影响")
}

/// `2026-11-26`: the source `m_Date` wording (no zero padding).
pub(crate) fn date_text(day: i32) -> String {
    use chrono::Datelike;
    crate::inventory::date_from_day_number(day).map_or_else(
        || day.to_string(),
        |date| format!("{}-{}-{}", date.year(), date.month(), date.day()),
    )
}

/// A finished 灵兽使者 exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exchanged {
    /// Days added.
    pub(crate) days: i32,
    /// The new expiry day (the buff lasts through it).
    pub(crate) expires_day: i32,
    pub(crate) text: String,
}

/// Exchange `exchange_id` into 灵泉 days on the equipped pet.
pub(crate) fn exchange(
    player: &mut PlayerState,
    rules: &SpringRules,
    exchange_id: &str,
    today: i32,
) -> Result<Exchanged, String> {
    exchange_on(player, rules, exchange_id, TargetSlot::Equip(PET_SLOT), today)
}

/// Exchange `exchange_id` into 灵泉 days on any selected pet (equipped OR bag).
/// All or nothing; a refusal returns the player-facing reason. Days that would
/// pass the cap are refused rather than wasted.
pub(crate) fn exchange_on(
    player: &mut PlayerState,
    rules: &SpringRules,
    exchange_id: &str,
    slot: TargetSlot,
    today: i32,
) -> Result<Exchanged, String> {
    let exchange = rules
        .exchanges
        .iter()
        .find(|exchange| exchange.id == exchange_id)
        .ok_or(xlqy3_shared::tr!("没有这个兑换项"))?;
    let current = match slot.item_ref(player) {
        Some(pet) if pet.kind == PET_KIND => pet.pet_spring_expires_day,
        _ => {
            let msg = if matches!(slot, TargetSlot::Equip(_)) {
                xlqy3_shared::tr!("请先装备要注入灵泉的宠物")
            } else {
                xlqy3_shared::tr!("请先选择要注入灵泉的宠物")
            };
            return Err(msg.into());
        }
    };
    let base = if spring_active(current, today) {
        current
    } else {
        today
    };
    let expires_day = base.saturating_add(exchange.days);
    let cap_day = today.saturating_add(rules.max_days);
    if expires_day > cap_day {
        return Err(xlqy3_shared::tr!(
            "宠物灵泉有效期至{}，最多只能保留{}天，暂不能兑换",
            date_text(current),
            rules.max_days
        ));
    }
    let mut next = player.clone();
    let (spent_numen, spent_items, cost_text) = match &exchange.cost {
        ExchangeCost::Item { name, count } => {
            if !super::take_bag_items(&mut next, name, u32::from(*count), today) {
                return Err(xlqy3_shared::tr!(fmt "{name}不足{count}个"));
            }
            (
                0,
                vec![(name.clone(), u32::from(*count))],
                format!("{name}×{count}"),
            )
        }
        ExchangeCost::Numen { amount } => {
            if next.numen < *amount {
                return Err(xlqy3_shared::tr!(fmt "元神不足{amount}"));
            }
            next.numen -= *amount;
            (i64::from(*amount), Vec::new(), xlqy3_shared::tr!(fmt "元神{amount}"))
        }
    };
    let pet = slot.item_mut(&mut next).expect("checked target pet");
    let pet_name = if pet.pet_name.is_empty() {
        pet.name.clone()
    } else {
        pet.pet_name.clone()
    };
    pet.pet_spring_expires_day = expires_day;
    super::ledger_spend(
        &mut next,
        format!("{SOURCE_EXCHANGE}:{}", exchange.id),
        today,
        spent_numen,
        spent_items,
    );
    *player = next;
    Ok(Exchanged {
        days: exchange.days,
        expires_day,
        text: xlqy3_shared::tr!(
            "消耗{cost_text}，宠物「{}」灵泉+{}天（有效期至 {}）",
            pet_name,
            exchange.days,
            date_text(expires_day)
        ),
    })
}
