//! The old 每日委托 (until 2026-12-13): three commissions drawn per day and
//! finished automatically when their count is reached, 10 活跃度 each. Today
//! [`super::daily`] (每日任务 v2) replaces them; a save of the update day
//! still carries its commissions, and they can be finished until midnight.
//!
//! The entry points of the kill/gather callers, the status and the 活动大使
//! (which serve both) live here too.

use rand::Rng;
use xlqy3_shared::afk::{Commission, CommissionKind, CommissionView, DailyKind};
use xlqy3_shared::map_key::base_map_name;
use xlqy3_shared::models::PlayerState;

use super::daily::{self, Context};
use super::daily_declaration::DailyCatalogue;
use crate::reward_grant::{grant_reward, RewardEntry, RewardSource};

/// Ledger source kind of a completed commission.
pub(crate) const LEDGER_KIND: &str = "daily_commission";

/// Whether `today` is an update day whose old commissions still run.
fn legacy_day(player: &PlayerState, today: i32) -> bool {
    player.afk.commission_day == today && !player.afk.commissions.is_empty()
}

/// Bring the daily tasks to `today`: draw the new options, or, on the update
/// day, start the old commissions that were not accepted yet (nothing hands
/// them out any more). Returns true when something changed.
pub(crate) fn roll(
    player: &mut PlayerState,
    catalogue: &DailyCatalogue,
    today: i32,
    rng: &mut impl Rng,
) -> bool {
    if legacy_day(player, today) {
        if player.afk.commissions.iter().all(|commission| commission.accepted) {
            return false;
        }
        let Ok(revision) = crate::task_state::next_revision(player) else {
            return false;
        };
        for commission in player.afk.commissions.iter_mut().filter(|c| !c.accepted) {
            commission.accepted = true;
            commission.revision = revision;
        }
        return true;
    }
    if player.afk.daily.day == today {
        return false;
    }
    if player.afk.commissions.iter().any(|commission| commission.accepted) {
        // Yesterday's accepted commissions leave the task log (活动任务).
        let _ = crate::task_state::next_revision(player);
    }
    player.afk.commission_day = today;
    player.afk.commissions.clear();
    daily::roll(player, catalogue, today, rng);
    true
}

/// Reward of an old commission by ascension stage, as it was.
pub(crate) fn legacy_rewards(ascension: u8) -> Vec<RewardEntry> {
    let (numen, gold) = match ascension {
        0 => (30, 10_000),
        1 | 2 => (60, 20_000),
        _ => (100, 30_000),
    };
    vec![
        RewardEntry::Numen { amount: numen },
        RewardEntry::Gold { amount: gold },
        RewardEntry::RandomInlayGem { count: 1 },
    ]
}

/// One finished commission or daily task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Completed {
    pub(crate) message: String,
}

fn progress(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    kind: CommissionKind,
    target: &str,
    map: &str,
) -> Vec<Completed> {
    let today = ctx.today;
    if player.afk.commission_day != today {
        return Vec::new();
    }
    let map = base_map_name(map);
    let mut finished = Vec::new();
    for index in 0..player.afk.commissions.len() {
        let commission = &player.afk.commissions[index];
        if !commission.accepted
            || commission.completed
            || commission.kind != kind
            || commission.target != target
            || commission.map != map
        {
            continue;
        }
        // Live 活动任务 progress: the task log gets a new snapshot.
        let Ok(revision) = crate::task_state::next_revision(player) else {
            break;
        };
        let commission = &mut player.afk.commissions[index];
        commission.revision = revision;
        commission.progress = (commission.progress + 1).min(commission.required);
        if commission.progress == commission.required {
            finished.push(index);
        }
    }
    let mut completed = Vec::new();
    for index in finished {
        let commission = player.afk.commissions[index].clone();
        let rewards = legacy_rewards(player.asc_class as u8);
        let source = RewardSource {
            kind: LEDGER_KIND,
            detail: commission.id.clone(),
            day: today,
        };
        let granted = match grant_reward(player, ctx.items, &source, &rewards) {
            Ok(outcome) => outcome.describe(),
            Err(error) => {
                tracing::warn!(%error, commission = %commission.id, "commission reward failed");
                continue;
            }
        };
        player.afk.commissions[index].completed = true;
        crate::rewards::credit_commission(player, ctx.goals, crate::rewards::COMMISSION_POINTS, today);
        crate::player_log::record(
            player,
            xlqy3_shared::player_log::PlayerLogEntry::quest(false, &title(&commission)),
        );
        completed.push(Completed {
            message: xlqy3_shared::tr!("每日委托「{}」完成：{granted}", title(&commission)),
        });
    }
    completed
}

/// A kill credited to the character (`map` may be an instance key).
pub(crate) fn record_kill(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    npc_name: &str,
    npc_class: u8,
    map: &str,
) -> Vec<Completed> {
    let mut completed = progress(player, ctx, CommissionKind::Kill, npc_name, map);
    completed.extend(daily::record_kill(player, ctx, npc_name, map));
    let goals = super::activity::record_kill(player, ctx, npc_name, npc_class, map);
    completed.extend(goals.into_iter().map(|message| Completed { message }));
    completed
}

/// One successful 采集 from the node `node_name` (old commissions only).
pub(crate) fn record_gather(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    node_name: &str,
    map: &str,
) -> Vec<Completed> {
    progress(player, ctx, CommissionKind::Gather, node_name, map)
}

/// Short Chinese title, e.g. `洞庭湖·食人鳄×50`.
pub(crate) fn title(commission: &Commission) -> String {
    let verb = match commission.kind {
        CommissionKind::Kill => xlqy3_shared::tr!("击败"),
        CommissionKind::Gather => xlqy3_shared::tr!("采集"),
    };
    format!(
        "{}{verb}{}×{}",
        commission.map, commission.target, commission.required
    )
}

/// `S2cAfkStatus::commissions` (today only): the old commissions, or today's
/// 每日任务 for clients that do not know them. Those pair the open rows with
/// the 今日日常 choices of the 活动大使 in order, so a task that cannot be
/// picked any more is left out in both.
pub(crate) fn views(
    player: &PlayerState,
    catalogue: Option<&DailyCatalogue>,
    today: i32,
) -> Vec<CommissionView> {
    if legacy_day(player, today) {
        let reward = describe_rewards(&legacy_rewards(player.asc_class as u8));
        return player
            .afk
            .commissions
            .iter()
            .map(|commission| CommissionView {
                kind: commission.kind,
                target: commission.target.clone(),
                map: commission.map.clone(),
                required: commission.required,
                progress: commission.progress,
                accepted: commission.accepted,
                completed: commission.completed,
                reward: reward.clone(),
            })
            .collect();
    }
    let Some(catalogue) = catalogue.filter(|_| player.afk.daily.day == today) else {
        return Vec::new();
    };
    let can_choose = daily::can_choose(player, today);
    let reward = daily::reward_text(player, catalogue);
    player
        .afk
        .daily
        .tasks
        .iter()
        .filter(|task| task.chosen || can_choose)
        .map(|task| CommissionView {
            kind: match task.kind {
                DailyKind::Kill => CommissionKind::Kill,
                DailyKind::Deliver => CommissionKind::Gather,
            },
            target: task.target.clone(),
            map: task.map.clone(),
            required: task.required,
            progress: task.progress,
            accepted: task.chosen,
            completed: task.completed,
            reward: reward.clone(),
        })
        .collect()
}

pub(crate) fn describe_rewards(rewards: &[crate::reward_grant::RewardEntry]) -> String {
    use crate::reward_grant::RewardEntry;
    rewards
        .iter()
        .map(|reward| match reward {
            RewardEntry::Numen { amount } => xlqy3_shared::tr!(fmt "元神×{amount}"),
            RewardEntry::Gold { amount } => xlqy3_shared::tr!(fmt "钱×{amount}"),
            RewardEntry::Yuanbao { amount } => xlqy3_shared::tr!(fmt "元宝×{amount}"),
            RewardEntry::Item { name, count } => format!("{name}×{count}"),
            RewardEntry::RandomInlayGem { count } => xlqy3_shared::tr!(fmt "随机属性宝石×{count}"),
            RewardEntry::Title { title } => xlqy3_shared::tr!(fmt "称号「{title}」"),
        })
        .collect::<Vec<_>>()
        .join("、")
}

/// The 活动大使 今日日常 line.
pub(crate) fn daily_line(player: &PlayerState, today: i32) -> String {
    let state = |completed: bool, progress: u16, required: u16| {
        if completed {
            xlqy3_shared::tr!("已完成").to_owned()
        } else {
            format!("{progress}/{required}")
        }
    };
    if legacy_day(player, today) {
        let rows: Vec<String> = player
            .afk
            .commissions
            .iter()
            .map(|c| format!("{}（{}）", title(c), state(c.completed, c.progress, c.required)))
            .collect();
        return xlqy3_shared::tr!("每日委托：{}", rows.join("、"));
    }
    let daily = &player.afk.daily;
    if daily.day != today || daily.tasks.is_empty() {
        return xlqy3_shared::tr!("每日任务：今天还没有任务").to_owned();
    }
    let rows: Vec<String> = daily
        .tasks
        .iter()
        .filter(|task| task.chosen)
        .map(|task| {
            let verb = match task.kind {
                DailyKind::Kill => xlqy3_shared::tr!("击败"),
                DailyKind::Deliver => xlqy3_shared::tr!("上交"),
            };
            let state = state(task.completed, task.progress, task.required);
            format!("{verb}{}×{}（{state}）", task.target, task.required)
        })
        .collect();
    if rows.is_empty() {
        return xlqy3_shared::tr!(
            "每日任务：{}个里选{}个做，还没有选",
            daily.tasks.len(),
            xlqy3_shared::afk::DAILY_PICKS
        );
    }
    xlqy3_shared::tr!("每日任务：{}", rows.join("、"))
}
