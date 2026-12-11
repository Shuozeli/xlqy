//! 洗练 at 欧冶子 (design §9.5, decision 25, 2026-11-19).
//!
//! Every 仙器 equipment piece or mount has 2 洗练 lines and every 神器 3
//! ([`RefineRules::slots_for`]). A roll spends 洗练石 (one, plus one per
//! locked line) and rerolls every unlocked line into a candidate the server
//! holds ([`PendingRefine`]); the player keeps it or discards it. Tiers roll
//! 白 60 / 蓝 28 / 紫 10 / 金 2 with per-character pity: after
//! `purple_after` rolls without a 紫-or-better line the next roll's first
//! unlocked line is at least 紫, after `gold_after` rolls without 金 it is
//! 金. A 金 line is announced to the world. Lines are permanent, survive
//! upgrades and 锻造神器, and add to the character's stats
//! ([`RefineBonus`]): percent lines scale the finished character value,
//! element lines add points.
use rand::Rng;
use xlqy3_shared::equipment_progression::{EquipmentProgress, RefineLine, RefineStat, RefineTier};
use xlqy3_shared::equipment_refine::{EquipmentRefineReject, EquipmentRefineState};
use xlqy3_shared::formulas::SourceEquipmentTotals;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::classes;
pub(crate) use super::refine_declaration::RefineRules;

/// Reward ledger sources: a roll (spend row listing the stones consumed)
/// and a kept candidate (no amounts).
pub(crate) const SOURCE_ROLL: &str = "refine_roll";
pub(crate) const SOURCE_KEEP: &str = "refine_keep";

pub(crate) const NOT_OPEN: &str = "请先与欧冶子对话";
pub(crate) const CRAFT_SLOT_COUNT: &str = "生活技能栏只能放置一件物品";
pub(crate) const NOT_REFINABLE: &str = "只有仙器和神器装备、坐骑可以洗练";
pub(crate) const LOCK_INVALID: &str = "锁定的属性不存在，或不能全部锁定";
pub(crate) const CANDIDATE_PENDING: &str = "请先选择保留或放弃上一次的洗练结果";
pub(crate) const NO_CANDIDATE: &str = "没有待确认的洗练结果";
pub(crate) const STALE: &str = "装备已经变化，请重新洗练";
pub(crate) const KEPT: &str = "已保留新的洗练属性";
pub(crate) const DISCARDED: &str = "已放弃新的洗练属性，保持原样";

/// The candidate the server holds between a roll and keep/discard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingRefine {
    /// `source_instance_id` of the craft-bar item that was rolled.
    pub(crate) item_id: u64,
    pub(crate) item_name: String,
    /// The item's lines when it was rolled; keep fails if they changed.
    pub(crate) base_lines: Vec<RefineLine>,
    pub(crate) candidate: Vec<RefineLine>,
    pub(crate) lock_mask: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct RefineContext<'a> {
    pub(crate) rules: &'a RefineRules,
    pub(crate) today: i32,
}

/// Stones for one roll with `lock_mask`.
pub(crate) fn stone_cost(rules: &RefineRules, lock_mask: u8) -> u16 {
    rules.roll_cost + rules.lock_cost * u16::try_from(lock_mask.count_ones()).unwrap_or(0)
}

fn reject(kind: EquipmentRefineReject, message: &str) -> (EquipmentRefineReject, String) {
    (kind, message.to_string())
}

/// The craft-bar item that can be refined, its index and line slots.
fn selection<'p>(
    context: RefineContext<'_>,
    player: &'p PlayerState,
) -> Result<(usize, &'p ItemSlot, u8), (EquipmentRefineReject, String)> {
    let selected = crate::equipment_lines::craft_item(player);
    let slots = selected.map_or(0, |(_, item)| {
        if classes::is_equipment_or_mount(item.kind) {
            context.rules.slots_for(item.item_class)
        } else {
            0
        }
    });
    let Some((index, item)) = selected.filter(|_| slots > 0) else {
        return Err(reject(EquipmentRefineReject::NotRefinable, NOT_REFINABLE));
    };
    if player.inventory.craft.iter().flatten().count() != 1 {
        return Err(reject(
            EquipmentRefineReject::CraftSlotCount,
            CRAFT_SLOT_COUNT,
        ));
    }
    Ok((index, item, slots))
}

/// A lock mask names existing lines only and leaves at least one slot free.
fn valid_lock(lock_mask: u8, lines: usize, slots: u8) -> bool {
    let locked = lock_mask.count_ones();
    (0..8_u8).all(|bit| lock_mask & (1 << bit) == 0 || usize::from(bit) < lines)
        && locked < u32::from(slots)
}

/// The view for the current craft item; `pending` only shows when it
/// belongs to that item.
pub(crate) fn state(
    context: RefineContext<'_>,
    player: &PlayerState,
    pending: Option<&PendingRefine>,
    lock_mask: u8,
    outcome: Option<(EquipmentRefineReject, String)>,
) -> EquipmentRefineState {
    let selected = crate::equipment_lines::craft_item(player).map(|(_, item)| item);
    let pending = pending
        .filter(|pending| selected.is_some_and(|item| item.source_instance_id == pending.item_id));
    let lock_mask = pending.map_or(lock_mask, |pending| pending.lock_mask);
    let (stone_index, stones) = crate::equipment_lines::gem_stack(
        player,
        &context.rules.stone,
        stone_cost(context.rules, lock_mask),
        context.today,
    );
    let _ = stone_index;
    let progress = &player.equipment_progress;
    let (reject, message) = outcome.unwrap_or_else(|| match selection(context, player) {
        Ok(_) => (EquipmentRefineReject::None, String::new()),
        Err(rejection) => rejection,
    });
    EquipmentRefineState {
        reject,
        message,
        item_name: selected.map(|item| item.name.clone()).unwrap_or_default(),
        item_class: selected.map_or(0, |item| u8::try_from(item.item_class).unwrap_or(0)),
        line_slots: selected
            .filter(|item| classes::is_equipment_or_mount(item.kind))
            .map_or(0, |item| context.rules.slots_for(item.item_class)),
        lines: selected
            .map(|item| item.refine_lines.clone())
            .unwrap_or_default(),
        candidate: pending
            .map(|pending| pending.candidate.clone())
            .unwrap_or_default(),
        lock_mask,
        stone: context.rules.stone.clone(),
        stone_cost: stone_cost(context.rules, lock_mask),
        stones_available: u32::from(stones),
        rolls_since_purple: u16::try_from(progress.refine_rolls_since_purple).unwrap_or(u16::MAX),
        rolls_since_gold: u16::try_from(progress.refine_rolls_since_gold).unwrap_or(u16::MAX),
        purple_pity: u16::try_from(context.rules.purple_after).unwrap_or(u16::MAX),
        gold_pity: u16::try_from(context.rules.gold_after).unwrap_or(u16::MAX),
    }
}

/// One tier from the declared weights, at least `floor`.
pub(crate) fn roll_tier<R: Rng + ?Sized>(
    rules: &RefineRules,
    floor: RefineTier,
    rng: &mut R,
) -> RefineTier {
    let eligible = rules
        .tier_weights
        .iter()
        .filter(|(tier, _)| *tier >= floor)
        .collect::<Vec<_>>();
    let total = eligible.iter().map(|(_, weight)| *weight).sum::<u32>();
    let mut pick = rng.gen_range(0..total.max(1));
    for (tier, weight) in &eligible {
        if pick < *weight {
            return *tier;
        }
        pick -= weight;
    }
    floor
}

pub(crate) fn roll_line<R: Rng + ?Sized>(
    rules: &RefineRules,
    tier: RefineTier,
    rng: &mut R,
) -> RefineLine {
    let (stat, ranges) = rules.stats[rng.gen_range(0..rules.stats.len())];
    let index = RefineTier::ALL
        .iter()
        .position(|candidate| *candidate == tier)
        .unwrap_or(0);
    let (min, max) = ranges[index];
    RefineLine {
        stat,
        tier,
        value: rng.gen_range(min..=max),
    }
}

/// Reroll every unlocked slot of `current` (locked slots are copied) and
/// advance the pity counters.
pub(crate) fn roll_candidate<R: Rng + ?Sized>(
    rules: &RefineRules,
    progress: &mut EquipmentProgress,
    current: &[RefineLine],
    slots: u8,
    lock_mask: u8,
    rng: &mut R,
) -> Vec<RefineLine> {
    let mut floor = if progress.refine_rolls_since_gold >= rules.gold_after {
        RefineTier::Gold
    } else if progress.refine_rolls_since_purple >= rules.purple_after {
        RefineTier::Purple
    } else {
        RefineTier::White
    };
    let mut candidate = Vec::with_capacity(usize::from(slots));
    for index in 0..slots {
        if lock_mask & (1 << index) != 0 {
            if let Some(line) = current.get(usize::from(index)) {
                candidate.push(*line);
                continue;
            }
        }
        let tier = roll_tier(rules, floor, rng);
        floor = RefineTier::White;
        candidate.push(roll_line(rules, tier, rng));
    }
    let rolled = candidate
        .iter()
        .enumerate()
        .filter(|(index, _)| lock_mask & (1 << index) == 0)
        .map(|(_, line)| line.tier)
        .max()
        .unwrap_or(RefineTier::White);
    progress.refine_rolls_since_purple = if rolled >= RefineTier::Purple {
        0
    } else {
        progress.refine_rolls_since_purple.saturating_add(1)
    };
    progress.refine_rolls_since_gold = if rolled == RefineTier::Gold {
        0
    } else {
        progress.refine_rolls_since_gold.saturating_add(1)
    };
    candidate
}

/// What a roll did, for the session to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RollOutcome {
    pub(crate) pending: PendingRefine,
    /// World announcement when a line reached the broadcast tier.
    pub(crate) broadcast: Option<String>,
    pub(crate) stones: u16,
}

pub(crate) fn lines_text(lines: &[RefineLine]) -> String {
    lines
        .iter()
        .map(RefineLine::text)
        .collect::<Vec<_>>()
        .join("，")
}

/// Spend stones and make a candidate. `pending` must be empty.
pub(crate) fn roll<R: Rng + ?Sized>(
    context: RefineContext<'_>,
    player: &mut PlayerState,
    pending: Option<&PendingRefine>,
    lock_mask: u8,
    rng: &mut R,
) -> Result<RollOutcome, (EquipmentRefineReject, String)> {
    let (_, item, slots) = selection(context, player)?;
    if !valid_lock(lock_mask, item.refine_lines.len(), slots) {
        return Err(reject(EquipmentRefineReject::LockInvalid, LOCK_INVALID));
    }
    let cost = stone_cost(context.rules, lock_mask);
    let (stone_index, _) =
        crate::equipment_lines::gem_stack(player, &context.rules.stone, cost, context.today);
    let Some(stone_index) = stone_index else {
        return Err((
            EquipmentRefineReject::StoneShort,
            xlqy3_shared::tr!("{}不足{cost}个", context.rules.stone),
        ));
    };
    if pending.is_some_and(|pending| pending.item_id == item.source_instance_id) {
        return Err(reject(
            EquipmentRefineReject::CandidatePending,
            CANDIDATE_PENDING,
        ));
    }
    let (item_id, item_name, base_lines) = (
        item.source_instance_id,
        item.name.clone(),
        item.refine_lines.clone(),
    );
    let mut progress = player.equipment_progress.clone();
    let candidate = roll_candidate(
        context.rules,
        &mut progress,
        &base_lines,
        slots,
        lock_mask,
        rng,
    );
    player.equipment_progress = progress;
    crate::crafting::consume_bag_at(&mut player.inventory, stone_index, cost);
    // Reward ledger spend row: the stones this roll consumed.
    player
        .welfare
        .pending_grants
        .push(xlqy3_shared::welfare::RewardGrant {
            source: format!("{SOURCE_ROLL}:{item_name}"),
            day: context.today,
            items: vec![(context.rules.stone.clone(), u32::from(cost))],
            ..Default::default()
        });
    let broadcast_line = candidate
        .iter()
        .enumerate()
        .filter(|(index, _)| lock_mask & (1 << index) == 0)
        .map(|(_, line)| line)
        .find(|line| line.tier >= context.rules.broadcast_tier);
    let broadcast = broadcast_line.map(|line| {
        xlqy3_shared::tr!(
            "恭喜『{}』在欧冶子处洗练{}，得到{}属性：{}",
            player.name,
            item_name,
            line.tier.label(),
            line.text()
        )
    });
    Ok(RollOutcome {
        pending: PendingRefine {
            item_id,
            item_name,
            base_lines,
            candidate,
            lock_mask,
        },
        broadcast,
        stones: cost,
    })
}

/// Replace the craft item's lines with the pending candidate.
pub(crate) fn keep(
    context: RefineContext<'_>,
    player: &mut PlayerState,
    pending: Option<&PendingRefine>,
) -> Result<String, (EquipmentRefineReject, String)> {
    let Some(pending) = pending else {
        return Err(reject(EquipmentRefineReject::NoCandidate, NO_CANDIDATE));
    };
    let (index, item, _) = selection(context, player)?;
    if item.source_instance_id != pending.item_id || item.refine_lines != pending.base_lines {
        return Err(reject(EquipmentRefineReject::Stale, STALE));
    }
    let item = player.inventory.craft[index]
        .as_mut()
        .expect("selected craft item");
    item.refine_lines = pending.candidate.clone();
    let text = lines_text(&pending.candidate);
    let stones = stone_cost(context.rules, pending.lock_mask);
    player
        .welfare
        .pending_grants
        .push(xlqy3_shared::welfare::RewardGrant {
            source: format!("{SOURCE_KEEP}:{}", pending.item_name),
            day: context.today,
            ..Default::default()
        });
    crate::player_log::record(
        player,
        xlqy3_shared::player_log::PlayerLogEntry::equipment_refined(
            &pending.item_name,
            &text,
            stones,
        ),
    );
    Ok(text)
}

/// The 洗练 lines of every worn item, folded into stat bonuses.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct RefineBonus {
    percent: Vec<(RefineStat, i32)>,
    attack_points: [i32; 4],
    defend_points: [i32; 4],
}

impl RefineBonus {
    pub(crate) fn add(&mut self, lines: &[RefineLine]) {
        for line in lines {
            let element = |stat: RefineStat| match stat {
                RefineStat::FireAttack | RefineStat::FireDefense => 0,
                RefineStat::LightningAttack | RefineStat::LightningDefense => 1,
                RefineStat::IceAttack | RefineStat::IceDefense => 2,
                _ => 3,
            };
            match line.stat {
                stat if stat.is_percent() => self.percent.push((stat, line.value)),
                stat @ (RefineStat::FireAttack
                | RefineStat::LightningAttack
                | RefineStat::IceAttack
                | RefineStat::PoisonAttack) => self.attack_points[element(stat)] += line.value,
                stat => self.defend_points[element(stat)] += line.value,
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Add the bonuses to `totals`. Percent lines scale `character`, the
    /// finished values `apply_source_character_stats` produced from the
    /// totals without them.
    pub(crate) fn apply(&self, totals: &mut SourceEquipmentTotals, character: &PlayerState) {
        for index in 0..4 {
            totals.attack[index + 2] += self.attack_points[index];
            totals.defend[index + 2] += self.defend_points[index];
        }
        for (stat, percent) in &self.percent {
            let scaled = |value: i32| value.saturating_mul(*percent) / 100;
            match stat {
                RefineStat::PhysicalAttackPercent => {
                    totals.attack[0] += scaled(character.derived.phys_atk)
                }
                RefineStat::MagicAttackPercent => {
                    totals.attack[1] += scaled(character.derived.magic_atk)
                }
                RefineStat::PhysicalDefensePercent => {
                    totals.defend[0] += scaled(character.derived.phys_def)
                }
                RefineStat::MagicDefensePercent => {
                    totals.defend[1] += scaled(character.derived.magic_def)
                }
                RefineStat::LifePercent => totals.life_max += scaled(character.derived.life_max),
                RefineStat::ManaPercent => totals.mana_max += scaled(character.derived.mana_max),
                RefineStat::ThewPercent => totals.thew_max += scaled(character.derived.thew_max),
                RefineStat::AccuracyPercent => {
                    totals.accuracy += scaled(character.derived.accuracy)
                }
                RefineStat::DodgePercent => totals.dodge += scaled(character.derived.dodge),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "refine_tests.rs"]
mod tests;
