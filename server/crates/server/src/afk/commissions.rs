//! 每日委托 (design §3.3): three random commissions per character per day,
//! drawn from the declaration tier of the character's ascension stage and
//! level, accepted at the 活动大使, tracked by the server and completed
//! automatically when the count is reached: 10 活跃度 each
//! ([`crate::rewards::credit_commission`]) and the tier reward through
//! [`crate::reward_grant::grant_reward`] (ledger source
//! `daily_commission:<entry id>`). The player hunts them with the normal
//! 仙侣助手 挂机 or by hand.

use rand::Rng;
use xlqy3_shared::afk::{Commission, CommissionKind, CommissionView};
use xlqy3_shared::map_key::base_map_name;
use xlqy3_shared::models::PlayerState;

use super::declaration::{CommissionCatalogue, Entry};
use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward, RewardSource};

/// Ledger source kind of a completed commission.
pub(crate) const LEDGER_KIND: &str = "daily_commission";

/// Bring the commissions to `today`: on a new day draw a fresh set from the
/// character's tier (unaccepted). `can_gather(entry)` says whether the
/// character can work a 采集 entry at all (its gathering skill); entries it
/// cannot do are never drawn. Returns true when the set changed.
pub(crate) fn roll(
    player: &mut PlayerState,
    catalogue: &CommissionCatalogue,
    today: i32,
    rng: &mut impl Rng,
    can_gather: impl Fn(&Entry) -> bool,
) -> bool {
    if player.afk.commission_day == today {
        return false;
    }
    player.afk.commission_day = today;
    if player
        .afk
        .commissions
        .iter()
        .any(|commission| commission.accepted)
    {
        // Yesterday's accepted commissions leave the task log (活动任务).
        let _ = crate::task_state::next_revision(player);
    }
    player.afk.commissions.clear();
    let Some(tier) = catalogue.tier_for(player.profile.asc_class as u8, player.progress.level)
    else {
        return true;
    };
    let mut pool: Vec<&Entry> = tier
        .entries
        .iter()
        .filter(|entry| match entry.kind {
            super::declaration::EntryKind::Kill => true,
            super::declaration::EntryKind::Gather => can_gather(entry),
        })
        .collect();
    while player.afk.commissions.len() < usize::from(catalogue.per_day) && !pool.is_empty() {
        let total: u32 = pool.iter().map(|entry| entry.weight).sum();
        let mut pick = rng.gen_range(0..total);
        let index = pool
            .iter()
            .position(|entry| {
                if pick < entry.weight {
                    true
                } else {
                    pick -= entry.weight;
                    false
                }
            })
            .expect("weighted pick within the total");
        let entry = pool.remove(index);
        player.afk.commissions.push(Commission {
            id: entry.id.clone(),
            kind: entry.kind.into(),
            target: entry.target.clone(),
            map: entry.map.clone(),
            required: entry.count,
            progress: 0,
            accepted: false,
            completed: false,
            revision: 0,
        });
    }
    true
}

/// Accept every open commission of today (at the 活动大使). Returns how many
/// were newly accepted.
pub(crate) fn accept_all(player: &mut PlayerState, today: i32) -> usize {
    if player.afk.commission_day != today {
        return 0;
    }
    if player
        .afk
        .commissions
        .iter()
        .all(|commission| commission.accepted)
    {
        return 0;
    }
    // Each accepted commission becomes a 活动任务 row of the task log.
    let Ok(revision) = crate::task_state::next_revision(player) else {
        return 0;
    };
    let mut accepted = 0;
    for commission in &mut player.afk.commissions {
        if !commission.accepted {
            commission.accepted = true;
            commission.revision = revision;
            accepted += 1;
        }
    }
    accepted
}

/// One finished commission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Completed {
    pub(crate) message: String,
}

fn progress(
    player: &mut PlayerState,
    catalogue: &CommissionCatalogue,
    items: &ItemCatalogue,
    goals: Option<&crate::goals::GoalRules>,
    kind: CommissionKind,
    target: &str,
    map: &str,
    today: i32,
) -> Vec<Completed> {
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
        let Some((tier, _)) = catalogue.entry(&commission.id) else {
            continue;
        };
        let source = RewardSource {
            kind: LEDGER_KIND,
            detail: commission.id.clone(),
            day: today,
        };
        let granted = match grant_reward(player, items, &source, &tier.rewards) {
            Ok(outcome) => outcome.describe(),
            Err(error) => {
                tracing::warn!(%error, commission = %commission.id, "commission reward failed");
                continue;
            }
        };
        player.afk.commissions[index].completed = true;
        crate::rewards::credit_commission(player, goals, today);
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
    catalogue: &CommissionCatalogue,
    items: &ItemCatalogue,
    goals: Option<&crate::goals::GoalRules>,
    npc_name: &str,
    map: &str,
    today: i32,
) -> Vec<Completed> {
    progress(
        player,
        catalogue,
        items,
        goals,
        CommissionKind::Kill,
        npc_name,
        map,
        today,
    )
}

/// One successful 采集 from the node `node_name`.
pub(crate) fn record_gather(
    player: &mut PlayerState,
    catalogue: &CommissionCatalogue,
    items: &ItemCatalogue,
    goals: Option<&crate::goals::GoalRules>,
    node_name: &str,
    map: &str,
    today: i32,
) -> Vec<Completed> {
    progress(
        player,
        catalogue,
        items,
        goals,
        CommissionKind::Gather,
        node_name,
        map,
        today,
    )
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

/// Status rows (today only).
pub(crate) fn views(
    player: &PlayerState,
    catalogue: Option<&CommissionCatalogue>,
    today: i32,
) -> Vec<CommissionView> {
    if player.afk.commission_day != today {
        return Vec::new();
    }
    player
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
            reward: catalogue
                .and_then(|catalogue| catalogue.entry(&commission.id))
                .map(|(tier, _)| describe_rewards(&tier.rewards))
                .unwrap_or_default(),
        })
        .collect()
}

pub(crate) fn describe_rewards(rewards: &[crate::reward_grant::RewardEntry]) -> String {
    use crate::reward_grant::RewardEntry;
    rewards
        .iter()
        .map(|reward| match reward {
            RewardEntry::Numen { amount } => xlqy3_shared::tr!(fmt "元神×{amount}"),
            RewardEntry::Gold { amount } => xlqy3_shared::tr!(fmt "仙币×{amount}"),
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
    if player.afk.commission_day != today || player.afk.commissions.is_empty() {
        return xlqy3_shared::tr!("每日委托：今天没有委托").to_owned();
    }
    let rows: Vec<String> = player
        .afk
        .commissions
        .iter()
        .map(|commission| {
            let state = if commission.completed {
                xlqy3_shared::tr!("已完成").to_owned()
            } else if commission.accepted {
                format!("{}/{}", commission.progress, commission.required)
            } else {
                xlqy3_shared::tr!("未接").to_owned()
            };
            format!("{}（{state}）", title(commission))
        })
        .collect();
    xlqy3_shared::tr!("每日委托：{}", rows.join("、"))
}

/// Whether any commission of today is still open (not accepted).
pub(crate) fn has_unaccepted(player: &PlayerState, today: i32) -> bool {
    player.afk.commission_day == today
        && player
            .afk
            .commissions
            .iter()
            .any(|commission| !commission.accepted)
}
