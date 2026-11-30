//! Uncapped single-attribute gem inlay (2026-11-21).
//!
//! Any identified equipment piece or mount in the craft bar can stack any of the
//! 19 single-attribute gems with no slot limit. Each stack adds a flat bonus
//! (`value_per_stack`) and doubles the gem cost for the next stack of that stat
//! on that item (`base_cost * 2^stacks`).
use xlqy3_shared::equipment_inlay::{
    EquipmentInlayReject, EquipmentInlayRow, EquipmentInlayState,
};
use xlqy3_shared::equipment_progression::{InlayStack, InlayStat};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::classes;
pub(crate) use super::inlay_declaration::InlayRules;

pub(crate) const CRAFT_EMPTY: &str = xlqy3_shared::tr!("请先将装备或坐骑放入生活技能栏");
pub(crate) const CRAFT_SLOT_COUNT: &str = xlqy3_shared::tr!("生活技能栏只能放置一件物品");
pub(crate) const NOT_INLAYABLE: &str = xlqy3_shared::tr!("只有已鉴定的装备和坐骑可以镶嵌宝石");
pub(crate) const INVALID_STAT: &str = xlqy3_shared::tr!("无效的镶嵌属性");

pub(crate) fn legacy_scroll_gem(scroll_name: &str) -> Option<&'static str> {
    InlayRules::embedded().legacy_scroll_gem(scroll_name)
}

pub(crate) fn all_gem_names() -> impl Iterator<Item = &'static str> {
    InlayRules::embedded()
        .stats
        .iter()
        .map(|rule| rule.gem.as_str())
}

pub(crate) fn roll_default_random_gem<R: rand::Rng + ?Sized>(rng: &mut R) -> &'static str {
    InlayRules::embedded()
        .roll_random_gem(rng)
        .expect("embedded inlay declaration has stats")
}

#[derive(Clone, Copy)]
pub(crate) struct InlayContext<'a> {
    pub(crate) rules: &'a InlayRules,
    pub(crate) today: i32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InlayBonuses {
    pub(crate) life: i32,
    pub(crate) thew: i32,
    pub(crate) mana: i32,
    /// `[力量, 敏捷, 体质, 精神]`
    pub(crate) enhance: [i32; 4],
    /// `[回复生命, 回复体力, 回复法力]`
    pub(crate) restore: [i32; 3],
    /// `[摄取生命, 摄取体力, 摄取法力]`
    pub(crate) fetch: [i32; 3],
    /// `[火攻, 电攻, 冰攻]` (maps to `attack[2..=4]`)
    pub(crate) elem_attack: [i32; 3],
    /// `[火防, 电防, 冰防]` (maps to `defend[2..=4]`)
    pub(crate) elem_defend: [i32; 3],
}

/// Sum all additive gem inlay bonuses on one equipment piece or mount.
pub(crate) fn item_bonuses(item: &ItemSlot) -> InlayBonuses {
    let mut out = InlayBonuses::default();
    for stack in &item.inlay_stacks {
        if stack.count == 0 {
            continue;
        }
        let value = stack.effective_bonus();
        match stack.stat {
            InlayStat::Life => out.life = out.life.saturating_add(value),
            InlayStat::Thew => out.thew = out.thew.saturating_add(value),
            InlayStat::Mana => out.mana = out.mana.saturating_add(value),
            InlayStat::Strength => out.enhance[0] = out.enhance[0].saturating_add(value),
            InlayStat::Agility => out.enhance[1] = out.enhance[1].saturating_add(value),
            InlayStat::Constitution => out.enhance[2] = out.enhance[2].saturating_add(value),
            InlayStat::Spirit => out.enhance[3] = out.enhance[3].saturating_add(value),
            InlayStat::FireDefense => out.elem_defend[0] = out.elem_defend[0].saturating_add(value),
            InlayStat::LightningDefense => {
                out.elem_defend[1] = out.elem_defend[1].saturating_add(value)
            }
            InlayStat::IceDefense => out.elem_defend[2] = out.elem_defend[2].saturating_add(value),
            InlayStat::RestoreLife => out.restore[0] = out.restore[0].saturating_add(value),
            InlayStat::RestoreThew => out.restore[1] = out.restore[1].saturating_add(value),
            InlayStat::RestoreMana => out.restore[2] = out.restore[2].saturating_add(value),
            InlayStat::FetchLife => out.fetch[0] = out.fetch[0].saturating_add(value),
            InlayStat::FetchThew => out.fetch[1] = out.fetch[1].saturating_add(value),
            InlayStat::FetchMana => out.fetch[2] = out.fetch[2].saturating_add(value),
            InlayStat::FireAttack => out.elem_attack[0] = out.elem_attack[0].saturating_add(value),
            InlayStat::LightningAttack => {
                out.elem_attack[1] = out.elem_attack[1].saturating_add(value)
            }
            InlayStat::IceAttack => out.elem_attack[2] = out.elem_attack[2].saturating_add(value),
        }
    }
    out
}

pub(crate) fn total_stacks(item: &ItemSlot) -> u32 {
    item.inlay_stacks
        .iter()
        .map(|stack| u32::from(stack.count))
        .sum()
}

fn stacks_for(item: &ItemSlot, stat: InlayStat) -> u16 {
    item.inlay_stacks
        .iter()
        .find(|stack| stack.stat == stat)
        .map_or(0, |stack| stack.count)
}

/// Count all usable (unexpired) copies of `gem` across the player's backpack.
pub(crate) fn count_bag_gems(player: &PlayerState, gem: &str, today: i32) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == gem && !crate::inventory::is_expired(item, today))
        .map(|item| u32::from(item.quantity))
        .sum()
}

/// Consume `amount` usable copies of `gem` across backpack stacks in source order.
fn take_bag_gems(player: &mut PlayerState, gem: &str, amount: u32, today: i32) -> bool {
    if count_bag_gems(player, gem, today) < amount {
        return false;
    }
    let mut remaining = amount;
    let order = player.inventory.source_ordered_bag_indices();
    for index in order {
        if remaining == 0 {
            break;
        }
        let Some(slot) = player.inventory.bag[index].as_mut() else {
            continue;
        };
        if slot.name != gem || crate::inventory::is_expired(slot, today) {
            continue;
        }
        let available = u32::from(slot.quantity);
        let take = available.min(remaining);
        slot.quantity = slot.quantity.saturating_sub(take as u16);
        remaining -= take;
        if slot.quantity == 0 {
            let source_instance_id = slot.source_instance_id;
            player.inventory.bag[index] = None;
            player
                .inventory
                .note_source_item_removed(source_instance_id);
        }
    }
    remaining == 0
}

fn selection(player: &PlayerState) -> Result<(usize, &ItemSlot), (EquipmentInlayReject, String)> {
    let craft_count = player.inventory.craft.iter().flatten().count();
    if craft_count == 0 {
        return Err((EquipmentInlayReject::CraftEmpty, CRAFT_EMPTY.to_string()));
    }
    if craft_count != 1 {
        return Err((
            EquipmentInlayReject::CraftSlotCount,
            CRAFT_SLOT_COUNT.to_string(),
        ));
    }
    let (index, item) = crate::equipment_lines::craft_item(player).expect("craft_count == 1");
    if !item.identified || !classes::is_equipment_or_mount(item.kind) {
        return Err((
            EquipmentInlayReject::NotInlayable,
            NOT_INLAYABLE.to_string(),
        ));
    }
    Ok((index, item))
}

pub(crate) fn state(
    context: InlayContext<'_>,
    player: &PlayerState,
    outcome: Option<(EquipmentInlayReject, String)>,
) -> EquipmentInlayState {
    let selected = selection(player);
    let (item_name, item_class, total, item_ref) = match &selected {
        Ok((_, item)) => (
            item.name.clone(),
            u8::try_from(item.item_class).unwrap_or(0),
            total_stacks(item),
            Some(*item),
        ),
        Err(_) => {
            let raw = crate::equipment_lines::craft_item(player).map(|(_, it)| it);
            (
                raw.map(|it| it.name.clone()).unwrap_or_default(),
                raw.map_or(0, |it| u8::try_from(it.item_class).unwrap_or(0)),
                raw.map_or(0, total_stacks),
                None,
            )
        }
    };
    let rows = context
        .rules
        .stats
        .iter()
        .map(|rule| {
            let stacks = item_ref.map_or(0, |item| stacks_for(item, rule.stat));
            EquipmentInlayRow {
                stat: rule.stat,
                tier: rule.tier,
                gem: rule.gem.clone(),
                stacks,
                total_bonus: i32::from(stacks).saturating_mul(rule.value_per_stack),
                next_bonus: rule.value_per_stack,
                next_cost: rule.next_cost(stacks),
                gems_available: count_bag_gems(player, &rule.gem, context.today),
            }
        })
        .collect();
    let (reject, message) = outcome.unwrap_or_else(|| match selected {
        Ok(_) => (EquipmentInlayReject::None, String::new()),
        Err(rejection) => rejection,
    });
    EquipmentInlayState {
        reject,
        message,
        item_name,
        item_class,
        total_stacks: total,
        rows,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlayApplied {
    pub(crate) item_name: String,
    pub(crate) stat: InlayStat,
    pub(crate) gem: String,
    pub(crate) cost: u32,
    pub(crate) new_stacks: u16,
    pub(crate) total_bonus: i32,
    pub(crate) message: String,
}

pub(crate) fn apply(
    context: InlayContext<'_>,
    player: &mut PlayerState,
    stat: InlayStat,
) -> Result<InlayApplied, (EquipmentInlayReject, String)> {
    let (craft_index, item) = selection(player)?;
    let Some(rule) = context.rules.rule_for(stat) else {
        return Err((
            EquipmentInlayReject::InvalidStat,
            INVALID_STAT.to_string(),
        ));
    };
    let current_stacks = stacks_for(item, stat);
    let cost = rule.next_cost(current_stacks);
    let available = count_bag_gems(player, &rule.gem, context.today);
    if available < cost {
        return Err((
            EquipmentInlayReject::GemShort,
            xlqy3_shared::tr!(
                "{}不足：需要 {} 颗，当前背包仅有 {} 颗",
                rule.gem,
                cost,
                available
            ),
        ));
    }
    let item_name = item.name.clone();
    let gem = rule.gem.clone();
    let value_per_stack = rule.value_per_stack;
    assert!(take_bag_gems(player, &gem, cost, context.today));

    let item = player.inventory.craft[craft_index]
        .as_mut()
        .expect("selected craft item");
    let new_stacks = current_stacks.saturating_add(1);
    let total_bonus = i32::from(new_stacks).saturating_mul(value_per_stack);
    if let Some(existing) = item.inlay_stacks.iter_mut().find(|s| s.stat == stat) {
        existing.count = new_stacks;
        existing.bonus = total_bonus;
    } else {
        item.inlay_stacks.push(InlayStack {
            stat,
            count: new_stacks,
            bonus: total_bonus,
        });
    }
    item.gem_count = total_stacks(item).min(u32::from(u8::MAX)) as u8;
    let message = xlqy3_shared::tr!(
        "镶嵌成功！{} 的{}提升至 +{}（第{}层）",
        item_name,
        stat.label(),
        total_bonus,
        new_stacks
    );
    Ok(InlayApplied {
        item_name,
        stat,
        gem,
        cost,
        new_stacks,
        total_bonus,
        message,
    })
}

#[cfg(test)]
#[path = "inlay_tests.rs"]
mod tests;
