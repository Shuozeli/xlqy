//! 奖励核心 (design `docs/design/afk-quest-reward-design.md` §3.3-3.5, §3.7,
//! §6.1; batch 1): 活跃度 and its chests, monthly 签到, the weekly 元宝 cap,
//! 满级经验转元神 accounting and the durable reward ledger.
//!
//! Per-character state is `PlayerState::welfare` (shared `welfare` module,
//! versioned in the player save). Everything here is server-authoritative:
//! clients see it only through `welfare.fbs` frames and the 活动大使 NPC
//! dialogue. Every grant is queued on the character as a
//! [`RewardGrant`](xlqy3_shared::welfare::RewardGrant) and written to the
//! ledger only after the owning session committed the command
//! ([`flush_pending_grants`]); a rolled-back command restores the player
//! clone and with it drops the queued grant.

pub(crate) mod ambassador;
pub(crate) mod ledger;
pub(crate) mod schedule;
pub(crate) mod session;
mod tables;
pub(crate) mod workshop_remote;

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate};
use rand::Rng;
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::welfare::{
    ChestStatus, PointSource, RewardGrant, SignMilestoneStatus, WelfareResult, WelfareState,
    WelfareStatus, EXP_PER_NUMEN,
};

use crate::items::ItemCatalogue;
pub(crate) use tables::{Reward, CHESTS, SIGN_DAILY, SIGN_MILESTONES};

/// 活跃度 per day.
pub(crate) const POINTS_CAP: u16 = 100;
/// Each 循环任务 completion (`Day/循环活动`), at most ten a day.
pub(crate) const CYCLE_POINTS: u16 = 5;
pub(crate) const CYCLE_MAX: u8 = 10;
/// Each full online hour, at most two a day.
pub(crate) const ONLINE_POINTS: u16 = 5;
pub(crate) const ONLINE_MAX_POINTS: u16 = 10;
/// Taking part in a timed event (killing one of its monsters), once a day.
pub(crate) const EVENT_POINTS: u16 = 10;
/// Killing a world boss without the assistant running, once a day.
pub(crate) const BOSS_POINTS: u16 = 10;
/// 每日委托 (`afk::commissions`): each of three commissions.
pub(crate) const COMMISSION_POINTS: u16 = 10;
/// A finished 每日任务: three of them fill the day.
pub(crate) const DAILY_TASK_POINTS: u16 = 35;
pub(crate) const COMMISSION_MAX_POINTS: u16 = 100;
/// Clearing at least one 通天塔 floor, once a day.
pub(crate) const TOWER_POINTS: u16 = 10;
/// 灵兽谷 or 御风台 cleared (pet/mount progression): once a day for either.
pub(crate) const TRIAL_POINTS: u16 = 10;
/// Design decision 5: characters per account per day that may claim chests.
pub(crate) const ACCOUNT_CHEST_CHARACTERS: usize = 2;
/// Design §3.5 / decision 2: 元宝 per character per week from these systems.
pub(crate) const WEEK_ITEM_GOLD_CAP: u32 = 500;

/// Ledger sources.
pub(crate) const SOURCE_CHEST: &str = "activity_chest";
pub(crate) const SOURCE_SIGN_IN: &str = "sign_in";
pub(crate) const SOURCE_SIGN_MILESTONE: &str = "sign_in_milestone";
pub(crate) const SOURCE_EXP_TO_NUMEN: &str = "exp_to_numen";

/// Day number of the Monday of `day`'s week (server local calendar).
pub(crate) fn week_of(day: i32) -> i32 {
    let weekday = crate::inventory::date_from_day_number(day)
        .map_or(0, |date| date.weekday().num_days_from_monday() as i32);
    day - weekday
}

/// Bring the daily and weekly counters to `today`. Returns true when
/// anything was cleared.
pub(crate) fn roll(state: &mut WelfareState, today: i32) -> bool {
    let mut changed = false;
    if state.day != today {
        let carry = WelfareState {
            sign_month: state.sign_month,
            sign_mask: state.sign_mask,
            sign_milestones: state.sign_milestones,
            week: state.week,
            week_item_gold: state.week_item_gold,
            week_points: state.week_points,
            week_chests_claimed: state.week_chests_claimed,
            cap_exp_remainder: state.cap_exp_remainder,
            cap_numen_unledgered: state.cap_numen_unledgered,
            pending_grants: std::mem::take(&mut state.pending_grants),
            day: today,
            ..WelfareState::default()
        };
        *state = carry;
        changed = true;
    }
    let week = week_of(today);
    if state.week != week {
        state.week = week;
        state.week_item_gold = 0;
        state.week_points = 0;
        state.week_chests_claimed = 0;
        changed = true;
    }
    changed
}

/// Add 活跃度 under the daily cap and pass what was actually gained to the
/// batch-4 周活跃 and 赛季 counters. Call [`roll`] first.
fn add_points(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    points: u16,
    today: i32,
) {
    let state = &mut player.welfare;
    let before = state.points;
    state.points = state.points.saturating_add(points).min(POINTS_CAP);
    let gained = state.points - before;
    crate::goals::credit_activity(player, goals, gained, today);
}

/// Convert newly finished 循环任务 (the source `Day/循环活动` counter, which
/// the ten-a-day scripts raise by one per completion) into points.
pub(crate) fn reconcile_cycle(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    today: i32,
) -> bool {
    let mut changed = roll(&mut player.welfare, today);
    let done = cycle_done_today(player, today);
    if done > player.welfare.cycle_counted {
        let fresh = done - player.welfare.cycle_counted;
        player.welfare.cycle_counted = done;
        crate::goals::record_cycle(player, fresh);
        add_points(player, goals, u16::from(fresh) * CYCLE_POINTS, today);
        changed = true;
    }
    changed |= crate::goals::reconcile_maze(player, today);
    changed
}

/// 循环任务 finished today. Until the minute tick clears the source `Day`
/// section for a new day, its value still belongs to yesterday and counts 0.
pub(crate) fn cycle_done_today(player: &PlayerState, today: i32) -> u8 {
    if player.task_state.source_day != today {
        return 0;
    }
    let done = crate::task_state::source_value(player, "Day", xlqy3_shared::tr!("循环活动")).clamp(0, 10);
    (done as u8).min(CYCLE_MAX)
}

/// One online minute: count it and award each full hour (two at most).
pub(crate) fn tick_online_minute(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    today: i32,
) -> bool {
    roll(&mut player.welfare, today);
    let state = &mut player.welfare;
    state.online_secs = state.online_secs.saturating_add(60);
    let earned = (u16::try_from(state.online_secs / 3_600).unwrap_or(u16::MAX))
        .saturating_mul(ONLINE_POINTS)
        .min(ONLINE_MAX_POINTS);
    if earned > state.online_points {
        let fresh = earned - state.online_points;
        state.online_points = earned;
        add_points(player, goals, fresh, today);
    }
    true
}

/// What a killed NPC counts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KillClass {
    /// A monster spawned by a timed event of the minute script.
    Event,
    /// A world boss of a timed event (七星洞, 花雨洞, 试炼, 五行, 万邪岭).
    Boss,
}

/// Credit one kill. Any event kill (bosses included) counts as taking part
/// in a timed event; a boss killed while the assistant is not running also
/// gives the world-boss points. Each is granted once a day.
pub(crate) fn credit_kill(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    npc_name: &str,
    today: i32,
    manual: bool,
) -> bool {
    crate::goals::record_kill(player, npc_name);
    let Some(class) = crate::world::welfare_kill_class(npc_name) else {
        return npc_name == crate::goals::GHOST_KING;
    };
    roll(&mut player.welfare, today);
    let mut changed = npc_name == crate::goals::GHOST_KING;
    if player.welfare.event_points == 0 {
        player.welfare.event_points = EVENT_POINTS;
        add_points(player, goals, EVENT_POINTS, today);
        changed = true;
    }
    if class == KillClass::Boss && manual && player.welfare.boss_points == 0 {
        player.welfare.boss_points = BOSS_POINTS;
        add_points(player, goals, BOSS_POINTS, today);
        changed = true;
    }
    changed
}

/// A cleared 通天塔 floor (real clear, not 扫荡): 10 points once a day.
pub(crate) fn credit_tower_clear(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    today: i32,
) -> bool {
    roll(&mut player.welfare, today);
    if player.welfare.tower_points >= TOWER_POINTS {
        return false;
    }
    player.welfare.tower_points = TOWER_POINTS;
    add_points(player, goals, TOWER_POINTS, today);
    true
}

/// A finished 灵兽谷 or 御风台 run: 10 points once a day for either.
pub(crate) fn credit_trial_clear(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    today: i32,
) -> bool {
    roll(&mut player.welfare, today);
    if player.welfare.trial_points >= TRIAL_POINTS {
        return false;
    }
    player.welfare.trial_points = TRIAL_POINTS;
    add_points(player, goals, TRIAL_POINTS, today);
    true
}

/// A finished 每日任务 (or, on the update day, old 每日委托): `points`, at
/// most [`COMMISSION_MAX_POINTS`] a day.
pub(crate) fn credit_commission(
    player: &mut PlayerState,
    goals: Option<&crate::goals::GoalRules>,
    points: u16,
    today: i32,
) -> bool {
    roll(&mut player.welfare, today);
    // 赛季积分 for every finished commission (batch 4).
    crate::goals::credit_commission(player, goals, today);
    let points = points.min(COMMISSION_MAX_POINTS.saturating_sub(player.welfare.commission_points));
    if points == 0 {
        return false;
    }
    player.welfare.commission_points += points;
    add_points(player, goals, points, today);
    true
}

/// Move 元神 minted from capped experience into a ledger grant.
pub(crate) fn queue_exp_conversion_grant(player: &mut PlayerState, today: i32) -> bool {
    let minted = std::mem::take(&mut player.welfare.cap_numen_unledgered);
    if minted <= 0 {
        return false;
    }
    player.welfare.pending_grants.push(RewardGrant {
        source: SOURCE_EXP_TO_NUMEN.into(),
        day: today,
        numen: minted,
        ..RewardGrant::default()
    });
    true
}

/// Characters of each account that claimed a chest, for one day. Seeded from
/// the ledger at startup so a restart keeps the limit.
#[derive(Debug, Default)]
pub(crate) struct AccountChestClaims {
    by_account: HashMap<String, (i32, BTreeSet<String>)>,
}

impl AccountChestClaims {
    pub(crate) fn seed(&mut self, day: i32, rows: impl IntoIterator<Item = (String, String)>) {
        for (account, character) in rows {
            let entry = self
                .by_account
                .entry(account)
                .or_insert_with(|| (day, BTreeSet::new()));
            if entry.0 != day {
                *entry = (day, BTreeSet::new());
            }
            entry.1.insert(character);
        }
    }

    fn today(&self, account: &str, day: i32) -> Option<&BTreeSet<String>> {
        self.by_account
            .get(account)
            .filter(|(entry_day, _)| *entry_day == day)
            .map(|(_, names)| names)
    }

    pub(crate) fn count(&self, account: &str, day: i32) -> usize {
        self.today(account, day).map_or(0, BTreeSet::len)
    }

    pub(crate) fn holds(&self, account: &str, character: &str, day: i32) -> bool {
        self.today(account, day)
            .is_some_and(|names| names.contains(character))
    }

    pub(crate) fn can_claim(&self, account: &str, character: &str, day: i32) -> bool {
        self.holds(account, character, day) || self.count(account, day) < ACCOUNT_CHEST_CHARACTERS
    }

    fn reserve(&mut self, account: &str, character: &str, day: i32) {
        let entry = self
            .by_account
            .entry(account.to_owned())
            .or_insert_with(|| (day, BTreeSet::new()));
        if entry.0 != day {
            *entry = (day, BTreeSet::new());
        }
        entry.1.insert(character.to_owned());
    }
}

/// Grant 元宝 under the weekly cap; returns what was actually granted. Every
/// server-defined 元宝 grant (rewards core and `reward_grant`) goes through
/// here, so the cap covers all of them. Call [`roll`] first.
pub(crate) fn grant_item_gold(player: &mut PlayerState, amount: u32) -> u32 {
    let room = WEEK_ITEM_GOLD_CAP.saturating_sub(player.welfare.week_item_gold);
    let granted = amount.min(room);
    player.welfare.week_item_gold += granted;
    player.item_gold = player.item_gold.saturating_add(u64::from(granted));
    granted
}

/// Whether a reward's 元宝 counts against [`WEEK_ITEM_GOLD_CAP`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeeklyCap {
    Capped,
    /// 累签 milestones are monthly (at most four a month), so the weekly
    /// cap neither limits them nor counts them (survey fix 2026-11-22).
    Exempt,
}

/// What [`apply_reward`] granted, and the 元宝 the weekly cap withheld.
struct Applied {
    grant: RewardGrant,
    withheld: u32,
}

/// The note appended to a claim message when the weekly cap withheld 元宝.
fn withheld_note(withheld: u32) -> String {
    if withheld == 0 {
        return String::new();
    }
    xlqy3_shared::tr!("（本周元宝已达上限，{}元宝未发放）", withheld)
}

/// Apply `reward` all-or-nothing. Items are bound (认主) so they cannot be
/// funnelled between accounts. Returns the ledger grant.
fn apply_reward(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    reward: &Reward,
    source: String,
    today: i32,
    cap: WeeklyCap,
) -> Result<Applied, WelfareResult> {
    let mut inventory = player.inventory.clone();
    let mut granted_items = Vec::new();
    for (name, quantity) in reward.items.iter() {
        let mut slot: ItemSlot = items
            .new_source_slot(name, *quantity)
            .map_err(|_| WelfareResult::Unavailable)?;
        slot.bound = true;
        crate::inventory::receive_source_item_to_bag(&mut inventory, items, slot)
            .map_err(|_| WelfareResult::BagFull)?;
        granted_items.push(((*name).to_owned(), u32::from(*quantity)));
    }
    player.inventory = inventory;
    let gold = crate::gold::credit_gold(&mut player.gold, u64::from(reward.gold));
    player.numen = player.numen.saturating_add(reward.numen);
    let item_gold = match cap {
        WeeklyCap::Capped => grant_item_gold(player, reward.item_gold),
        WeeklyCap::Exempt => {
            player.item_gold = player.item_gold.saturating_add(u64::from(reward.item_gold));
            reward.item_gold
        }
    };
    Ok(Applied {
        grant: RewardGrant {
            source,
            day: today,
            gold: i64::try_from(gold).unwrap_or(i64::MAX),
            numen: i64::from(reward.numen),
            item_gold: i64::from(item_gold),
            items: granted_items,
        },
        withheld: reward.item_gold - item_gold,
    })
}

/// One finished claim: the message lists what was granted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claimed {
    pub(crate) message: String,
}

/// Claim the chest of `tier` (0..4). `account` is the owning account; the
/// account limit counts the characters that claimed today.
pub(crate) fn claim_chest(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    claims: &mut AccountChestClaims,
    account: Option<&str>,
    tier: u8,
    today: i32,
    rng: &mut impl Rng,
) -> Result<Claimed, WelfareResult> {
    roll(&mut player.welfare, today);
    let chest = CHESTS
        .get(usize::from(tier))
        .ok_or(WelfareResult::InvalidTier)?;
    if player.welfare.chests_claimed & (1 << tier) != 0 {
        return Err(WelfareResult::AlreadyClaimed);
    }
    if player.welfare.points < chest.points {
        return Err(WelfareResult::NotEnoughPoints);
    }
    let account = account.ok_or(WelfareResult::Unavailable)?;
    if !claims.can_claim(account, &player.name, today) {
        return Err(WelfareResult::AccountLimit);
    }
    let mut reward = chest.reward.resolved(today, rng);
    if let Some((name, chance)) = chest.bonus {
        if rng.gen_range(0..chance) == 0 {
            reward.items = tables::with_bonus(reward.items, name);
        }
    }
    let Applied { grant, withheld } = apply_reward(
        player,
        items,
        &reward,
        format!("{SOURCE_CHEST}:{}", chest.points),
        today,
        WeeklyCap::Capped,
    )?;
    player.welfare.chests_claimed |= 1 << tier;
    claims.reserve(account, &player.name, today);
    let mut message =
        xlqy3_shared::tr!("领取{}点活跃宝箱：{}", chest.points, describe_grant(&grant));
    message.push_str(&withheld_note(withheld));
    player.welfare.pending_grants.push(grant);
    Ok(Claimed { message })
}

/// YYYYMM of `date`.
fn month_key(date: NaiveDate) -> u32 {
    date.year() as u32 * 100 + date.month()
}

fn days_in_month(date: NaiveDate) -> u8 {
    let (year, month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1)
        .and_then(|next| next.pred_opt())
        .map_or(31, |last| last.day() as u8)
}

fn roll_month(state: &mut WelfareState, month: u32) {
    if state.sign_month != month {
        state.sign_month = month;
        state.sign_mask = 0;
        state.sign_milestones = 0;
    }
}

/// 今日签到: once a day; no make-up for missed days. Reaching 7/14/21/28
/// signed days of the month adds that milestone's reward.
pub(crate) fn sign_in(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    today: i32,
    rng: &mut impl Rng,
) -> Result<Claimed, WelfareResult> {
    let date = crate::inventory::date_from_day_number(today).ok_or(WelfareResult::Unavailable)?;
    roll(&mut player.welfare, today);
    roll_month(&mut player.welfare, month_key(date));
    let bit = 1u32 << (date.day() - 1);
    if player.welfare.sign_mask & bit != 0 {
        return Err(WelfareResult::AlreadySigned);
    }
    let signed = (player.welfare.sign_mask | bit).count_ones() as u8;
    let milestone = SIGN_MILESTONES
        .iter()
        .enumerate()
        .find(|(index, milestone)| {
            milestone.days == signed && player.welfare.sign_milestones & (1 << index) == 0
        })
        .map(|(index, milestone)| (index, milestone));
    // Placeholders (random gems, today's key) resolve once, before the trial.
    let daily_reward = SIGN_DAILY.resolved(today, rng);
    let milestone = milestone.map(|(index, milestone)| {
        (index, milestone.days, milestone.reward.resolved(today, rng))
    });
    let mut combined = daily_reward.clone();
    if let Some((_, _, reward)) = &milestone {
        combined = tables::combine(&combined, reward);
    }
    // One all-or-nothing application, then split for the ledger.
    let mut trial = player.clone();
    apply_reward(&mut trial, items, &combined, String::new(), today, WeeklyCap::Exempt)?;
    let Applied {
        grant: daily,
        withheld,
    } = apply_reward(
        player,
        items,
        &daily_reward,
        SOURCE_SIGN_IN.into(),
        today,
        WeeklyCap::Capped,
    )?;
    player.welfare.sign_mask |= bit;
    let mut message = xlqy3_shared::tr!("签到成功（本月第{signed}天）：{}", describe_grant(&daily));
    message.push_str(&withheld_note(withheld));
    player.welfare.pending_grants.push(daily);
    if let Some((index, days, reward)) = milestone {
        let Applied { grant, .. } = apply_reward(
            player,
            items,
            &reward,
            format!("{SOURCE_SIGN_MILESTONE}:{days}"),
            today,
            WeeklyCap::Exempt,
        )?;
        player.welfare.sign_milestones |= 1 << index;
        message.push_str(&xlqy3_shared::tr!(
            "；累计{}天奖励：{}",
            days,
            describe_grant(&grant)
        ));
        player.welfare.pending_grants.push(grant);
    }
    Ok(Claimed { message })
}

/// Short Chinese description of a grant.
pub(crate) fn describe_grant(grant: &RewardGrant) -> String {
    let mut parts = Vec::new();
    for (name, quantity) in &grant.items {
        parts.push(format!("{name}×{quantity}"));
    }
    if grant.gold > 0 {
        parts.push(xlqy3_shared::tr!("钱×{}", grant.gold));
    }
    if grant.numen > 0 {
        parts.push(xlqy3_shared::tr!("元神×{}", grant.numen));
    }
    if grant.item_gold > 0 {
        parts.push(xlqy3_shared::tr!("元宝×{}", grant.item_gold));
    }
    if parts.is_empty() {
        xlqy3_shared::tr!("无").into()
    } else {
        parts.join("、")
    }
}

/// What the status needs from outside the character.
pub(crate) struct StatusContext {
    pub(crate) today: i32,
    pub(crate) account_claimers: usize,
    pub(crate) account_slot_held: bool,
}

/// Complete status for the 福利 page and the 活动大使 menu. Call [`roll`]
/// first so stale counters never show.
pub(crate) fn status(player: &PlayerState, context: &StatusContext) -> WelfareStatus {
    let state = &player.welfare;
    let today_live = state.day == context.today;
    let date = crate::inventory::date_from_day_number(context.today)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(1970, 1, 1).expect("epoch"));
    let month = month_key(date);
    let (sign_mask, sign_milestones) = if state.sign_month == month {
        (state.sign_mask, state.sign_milestones)
    } else {
        (0, 0)
    };
    let signed = sign_mask.count_ones() as u8;
    let points = if today_live { state.points } else { 0 };
    let claimed = if today_live { state.chests_claimed } else { 0 };
    let slot_ok = context.account_slot_held || context.account_claimers < ACCOUNT_CHEST_CHARACTERS;
    let week_gold = if state.week == week_of(context.today) {
        state.week_item_gold
    } else {
        0
    };
    let daily = |value: u16| if today_live { value } else { 0 };
    WelfareStatus {
        result: WelfareResult::None,
        message: String::new(),
        day: context.today,
        points,
        points_cap: POINTS_CAP,
        sources: vec![
            PointSource {
                label: xlqy3_shared::tr!("循环任务").into(),
                points: daily(u16::from(state.cycle_counted) * CYCLE_POINTS),
                max_points: u16::from(CYCLE_MAX) * CYCLE_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("在线时长").into(),
                points: daily(state.online_points),
                max_points: ONLINE_MAX_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("定时活动").into(),
                points: daily(state.event_points),
                max_points: EVENT_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("世界首领（手动）").into(),
                points: daily(state.boss_points),
                max_points: BOSS_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("通天塔").into(),
                points: daily(state.tower_points),
                max_points: TOWER_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("灵兽谷/御风台").into(),
                points: daily(state.trial_points),
                max_points: TRIAL_POINTS,
            },
            PointSource {
                label: xlqy3_shared::tr!("每日任务").into(),
                points: daily(state.commission_points),
                max_points: COMMISSION_MAX_POINTS,
            },
        ],
        chests: CHESTS
            .iter()
            .enumerate()
            .map(|(tier, chest)| {
                let was_claimed = claimed & (1 << tier) != 0;
                ChestStatus {
                    tier: tier as u8,
                    points_required: chest.points,
                    claimed: was_claimed,
                    claimable: !was_claimed && points >= chest.points && slot_ok,
                    contents: chest.describe(context.today),
                }
            })
            .collect(),
        account_claimers: u8::try_from(context.account_claimers).unwrap_or(u8::MAX),
        account_claimers_max: ACCOUNT_CHEST_CHARACTERS as u8,
        account_slot_held: context.account_slot_held,
        sign_month: month,
        sign_month_days: days_in_month(date),
        sign_mask,
        signed_today: sign_mask & (1 << (date.day() - 1)) != 0,
        sign_today: date.day() as u8,
        sign_daily_contents: SIGN_DAILY.describe(context.today),
        sign_milestones: SIGN_MILESTONES
            .iter()
            .enumerate()
            .map(|(index, milestone)| SignMilestoneStatus {
                days: milestone.days,
                reached: sign_milestones & (1 << index) != 0 || signed >= milestone.days,
                contents: milestone.reward.describe(context.today),
            })
            .collect(),
        week_item_gold: week_gold,
        week_item_gold_cap: WEEK_ITEM_GOLD_CAP,
        exp_to_numen_remainder: state.cap_exp_remainder,
        exp_per_numen: EXP_PER_NUMEN,
        at_level_cap: player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class),
        // The default operations calendar until `session::status_for` fills
        // the world's calendar, clock, 通天塔 and trials.
        calendar: schedule::week_rows(&Default::default(), date),
        calendar_weekday: schedule::clock(date, chrono::NaiveTime::MIN).0,
        // Batch 4 fields are filled by `goals::fill_status`.
        ..WelfareStatus::default()
    }
}
