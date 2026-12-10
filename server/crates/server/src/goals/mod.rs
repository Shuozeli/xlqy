//! Batch 4 长期目标 (design §3.3 weekly, §3.6 成就, §7.4 赛季, decision 16).
//!
//! * 周活跃: the week's sum of daily 活跃度 (`WelfareState::week_points`,
//!   Monday 00:00 server local reset) unlocks the 300/500/700 chests.
//! * 赛季: free 4-week seasons from the declaration. 赛季积分 come from
//!   活跃度 (1:1), 通天塔 weekly first clears, 灵兽谷/御风台 reward runs and
//!   每日委托; every `points_per_level` points is one level (1..=50). A new
//!   season resets points and claims, so unclaimed levels expire with it.
//! * 成就: one-time goals measured from existing state and three counters
//!   (循环任务, 鬼王分身, 黄鹤楼地宫); reached ones are recorded with their day
//!   and claimed once.
//!
//! Every reward goes through `reward_grant::grant_reward`, so it lands in the
//! reward ledger and its 元宝 shares the weekly cap. [`install`] publishes the
//! validated declarations process-wide (like `pet_mount`), because the
//! 活跃度 hooks in `rewards` have no world access.

mod declaration;
#[cfg(test)]
mod tests;

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::welfare::{
    AchievementStatus, SeasonLevelStatus, WeeklyChestStatus, WelfareResult, WelfareStatus,
};

use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward, RewardEntry, RewardSource};
pub(crate) use declaration::{ConditionKind, GoalRules};

/// The 攻城 boss whose kill counts for `ghost_king_kills`.
pub(crate) const GHOST_KING: &str = "幽冥鬼王分身";

/// Ledger kinds.
pub(crate) const SOURCE_WEEKLY: &str = "weekly_activity";
pub(crate) const SOURCE_SEASON: &str = "season.level";
pub(crate) const SOURCE_ACHIEVEMENT: &str = "achievement";

/// The rules a new world starts with (`GameData::goals`): none until
/// start-up loads the declarations; unit tests read the production ones.
pub(crate) fn initial_rules() -> Option<std::sync::Arc<GoalRules>> {
    #[cfg(test)]
    {
        Some(std::sync::Arc::clone(test_rules_shared()))
    }
    #[cfg(not(test))]
    {
        None
    }
}

/// The production declarations, loaded once for unit tests.
#[cfg(test)]
pub(crate) fn test_rules() -> &'static GoalRules {
    test_rules_shared()
}

#[cfg(test)]
fn test_rules_shared() -> &'static std::sync::Arc<GoalRules> {
    static RULES: std::sync::OnceLock<std::sync::Arc<GoalRules>> = std::sync::OnceLock::new();
    RULES.get_or_init(|| {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        std::sync::Arc::new(
            GoalRules::load(&data, crate::pet_mount::test_items()).expect("production goals"),
        )
    })
}

/// Bring the season fields to the season running on `day`. A different (or
/// first) season resets points and claims; between seasons nothing changes.
pub(crate) fn roll_season(player: &mut PlayerState, rules: &GoalRules, day: i32) {
    if let Some(season) = rules.season_at(day) {
        if player.goals.season_id != season.id {
            player.goals.season_id = season.id;
            player.goals.season_points = 0;
            player.goals.season_claimed = 0;
        }
    }
}

/// Add 赛季积分 earned on `day` (nothing between seasons).
pub(crate) fn credit_season_points(
    player: &mut PlayerState,
    rules: Option<&GoalRules>,
    points: u32,
    day: i32,
) {
    let Some(rules) = rules else {
        return;
    };
    if points == 0 || rules.season_at(day).is_none() {
        return;
    }
    roll_season(player, rules, day);
    player.goals.season_points = player.goals.season_points.saturating_add(points);
}

/// 活跃度 actually gained (after the daily cap): 周活跃 and 赛季积分.
/// Called by `rewards` after `roll`, so `week_points` belongs to this week.
pub(crate) fn credit_activity(
    player: &mut PlayerState,
    rules: Option<&GoalRules>,
    gained: u16,
    day: i32,
) {
    if gained == 0 {
        return;
    }
    player.welfare.week_points = player
        .welfare
        .week_points
        .saturating_add(u32::from(gained))
        .min(7 * u32::from(crate::rewards::POINTS_CAP));
    let per_point = rules.map_or(0, |rules| rules.sources.activity_point);
    credit_season_points(player, rules, u32::from(gained) * per_point, day);
}

/// One 通天塔 floor cleared for the first time this week (not 扫荡).
pub(crate) fn credit_tower_first_clear(
    player: &mut PlayerState,
    rules: Option<&GoalRules>,
    day: i32,
) {
    let points = rules.map_or(0, |rules| rules.sources.tower_first_clear);
    credit_season_points(player, rules, points, day);
}

/// One 灵兽谷 / 御风台 reward run.
pub(crate) fn credit_trial_clear(player: &mut PlayerState, rules: Option<&GoalRules>, day: i32) {
    let points = rules.map_or(0, |rules| rules.sources.trial_clear);
    credit_season_points(player, rules, points, day);
}

/// One finished 每日委托.
pub(crate) fn credit_commission(player: &mut PlayerState, rules: Option<&GoalRules>, day: i32) {
    let points = rules.map_or(0, |rules| rules.sources.commission);
    credit_season_points(player, rules, points, day);
}

/// A credited kill: counts 攻城 幽冥鬼王分身 for its achievement.
pub(crate) fn record_kill(player: &mut PlayerState, npc_name: &str) {
    if npc_name == GHOST_KING {
        player.goals.ghost_king_kills = player.goals.ghost_king_kills.saturating_add(1);
    }
}

/// Newly finished 循环任务 (from `rewards::reconcile_cycle`).
pub(crate) fn record_cycle(player: &mut PlayerState, fresh: u8) {
    player.goals.cycle_total = player.goals.cycle_total.saturating_add(u32::from(fresh));
}

/// 黄鹤楼地宫: the source script `迷宫经验奖励.txt` `mgcs` raises
/// `Day/黄鹤楼地宫` once per completion day; count each day once.
pub(crate) fn reconcile_maze(player: &mut PlayerState, today: i32) -> bool {
    if player.quests.task_state.source_day != today || player.goals.maze_day == today {
        return false;
    }
    if crate::task_state::source_value(player, "Day", xlqy3_shared::tr!("黄鹤楼地宫")) < 1 {
        return false;
    }
    player.goals.maze_day = today;
    player.goals.maze_clears = player.goals.maze_clears.saturating_add(1);
    true
}

/// Current value of an achievement's measure.
pub(crate) fn progress(player: &PlayerState, items: &ItemCatalogue, kind: ConditionKind) -> u32 {
    use crate::pet_mount::{MOUNT_KIND, MOUNT_SLOT, PET_KIND, PET_SLOT};
    let worn = || player.inventory.equip.iter().flatten();
    match kind {
        ConditionKind::EnhanceStar => worn()
            .filter(|item| item.kind != PET_KIND)
            .map(|item| u32::from(item.enchant))
            .max()
            .unwrap_or(0),
        ConditionKind::EquipmentLevel => worn()
            .filter(|item| item.kind != PET_KIND)
            .filter_map(|item| items.definition(&item.name))
            .map(|definition| definition.requirements.level.max(0) as u32)
            .max()
            .unwrap_or(0),
        ConditionKind::Ascension => player.profile.asc_class as u32,
        ConditionKind::TowerFloor => u32::from(player.tower.all_time_best_floor),
        ConditionKind::CycleTasks => player.goals.cycle_total,
        ConditionKind::GhostKingKills => player.goals.ghost_king_kills,
        ConditionKind::MazeClears => player.goals.maze_clears,
        ConditionKind::PetAptitude => player.inventory.equip[PET_SLOT]
            .as_ref()
            .filter(|item| item.kind == PET_KIND)
            .map_or(0, |item| u32::from(item.pet_aptitude)),
        ConditionKind::MountTier => player.inventory.equip[MOUNT_SLOT]
            .as_ref()
            .filter(|item| item.kind == MOUNT_KIND)
            .map_or(0, |item| u32::from(item.mount_tier)),
        ConditionKind::RefineGoldLine => worn()
            .flat_map(|item| item.refine_lines.iter())
            .filter(|line| line.tier == xlqy3_shared::equipment_progression::RefineTier::Gold)
            .count() as u32,
    }
}

/// Record every achievement whose condition holds. Returns the names of the
/// newly reached ones.
pub(crate) fn evaluate(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    rules: Option<&GoalRules>,
    day: i32,
) -> Vec<String> {
    let Some(rules) = rules else {
        return Vec::new();
    };
    let mut reached = Vec::new();
    for achievement in &rules.achievements {
        if player.goals.achievement(&achievement.id).is_some() {
            continue;
        }
        if progress(player, items, achievement.condition.kind) >= achievement.condition.target
            && player.goals.reach(&achievement.id, day)
        {
            reached.push(achievement.name.clone());
        }
    }
    reached
}

fn describe(rewards: &[RewardEntry]) -> String {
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

/// 赛季 level reached with `points`.
pub(crate) fn level_for(rules: &GoalRules, points: u32) -> u8 {
    (points / rules.points_per_level).min(u32::from(rules.max_level)) as u8
}

fn grant(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    kind: &'static str,
    detail: String,
    day: i32,
    rewards: &[RewardEntry],
) -> Result<String, WelfareResult> {
    let source = RewardSource { kind, detail, day };
    grant_reward(player, items, &source, rewards)
        .map(|outcome| outcome.describe())
        .map_err(|error| {
            tracing::warn!(%error, "batch-4 reward refused");
            WelfareResult::BagFull
        })
}

/// Claim the 周活跃 chest of `tier`. Call `rewards::roll` first.
pub(crate) fn claim_weekly(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    rules: Option<&GoalRules>,
    tier: u8,
    day: i32,
) -> Result<String, WelfareResult> {
    let rules = rules.ok_or(WelfareResult::Unavailable)?;
    let chest = rules
        .weekly_chests
        .get(usize::from(tier))
        .ok_or(WelfareResult::InvalidTier)?;
    if player.welfare.week_chests_claimed & (1 << tier) != 0 {
        return Err(WelfareResult::AlreadyClaimed);
    }
    if player.welfare.week_points < u32::from(chest.points) {
        return Err(WelfareResult::NotReached);
    }
    let week = crate::rewards::week_of(day);
    let text = grant(
        player,
        items,
        SOURCE_WEEKLY,
        format!("week={week} points={}", chest.points),
        day,
        &chest.rewards,
    )?;
    player.welfare.week_chests_claimed |= 1 << tier;
    Ok(xlqy3_shared::tr!(
        "领取周活跃{}点宝箱：{text}",
        chest.points
    ))
}

/// Claim 赛季 level `level`, or every claimable level when `level` is 0.
pub(crate) fn claim_season(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    rules: Option<&GoalRules>,
    level: u8,
    day: i32,
) -> Result<String, WelfareResult> {
    let rules = rules.ok_or(WelfareResult::Unavailable)?;
    let season = rules.season_at(day).ok_or(WelfareResult::NoSeason)?;
    roll_season(player, rules, day);
    let reached = level_for(rules, player.goals.season_points);
    let wanted: Vec<u8> = if level == 0 {
        (1..=reached)
            .filter(|level| player.goals.season_claimed & (1 << (level - 1)) == 0)
            .collect()
    } else {
        if rules.level(level).is_none() {
            return Err(WelfareResult::UnknownKey);
        }
        if player.goals.season_claimed & (1 << (level - 1)) != 0 {
            return Err(WelfareResult::AlreadyClaimed);
        }
        vec![level]
    };
    if wanted.is_empty() {
        return Err(WelfareResult::NotReached);
    }
    if wanted.iter().any(|level| *level > reached) {
        return Err(WelfareResult::NotReached);
    }
    let mut next = player.clone();
    let mut parts = Vec::new();
    for level in &wanted {
        let declared = rules.level(*level).ok_or(WelfareResult::UnknownKey)?;
        let text = grant(
            &mut next,
            items,
            SOURCE_SEASON,
            format!("season={} level={level}", season.id),
            day,
            &declared.rewards,
        )?;
        next.goals.season_claimed |= 1 << (level - 1);
        parts.push(xlqy3_shared::tr!(fmt "{level}级：{text}"));
    }
    *player = next;
    Ok(xlqy3_shared::tr!(
        "领取{}奖励——{}",
        season.name,
        parts.join("；")
    ))
}

/// Claim the 成就 `id` (evaluated first).
pub(crate) fn claim_achievement(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    rules: Option<&GoalRules>,
    id: &str,
    day: i32,
) -> Result<String, WelfareResult> {
    let rules = rules.ok_or(WelfareResult::Unavailable)?;
    let achievement = rules.achievement(id).ok_or(WelfareResult::UnknownKey)?;
    evaluate(player, items, Some(rules), day);
    match player.goals.achievement(id) {
        None => return Err(WelfareResult::NotReached),
        Some(record) if record.claimed => return Err(WelfareResult::AlreadyClaimed),
        Some(_) => {}
    }
    let text = grant(
        player,
        items,
        SOURCE_ACHIEVEMENT,
        id.to_owned(),
        day,
        &achievement.rewards,
    )?;
    player.goals.mark_claimed(id);
    Ok(xlqy3_shared::tr!(
        "领取成就「{}」：{text}",
        achievement.name
    ))
}

/// Fill the batch-4 part of a status (call `rewards::roll` first; a copy
/// of the season is rolled so a stale season reads as the current one).
pub(crate) fn fill_status(
    status: &mut WelfareStatus,
    player: &PlayerState,
    items: &ItemCatalogue,
    rules: Option<&GoalRules>,
    day: i32,
) {
    let Some(rules) = rules else {
        return;
    };
    let week_live = player.welfare.week == crate::rewards::week_of(day);
    let (week_points, week_claimed) = if week_live {
        (
            player.welfare.week_points,
            player.welfare.week_chests_claimed,
        )
    } else {
        (0, 0)
    };
    status.week_points = week_points;
    status.weekly_chests = rules
        .weekly_chests
        .iter()
        .enumerate()
        .map(|(tier, chest)| {
            let claimed = week_claimed & (1 << tier) != 0;
            WeeklyChestStatus {
                tier: tier as u8,
                points_required: chest.points,
                claimed,
                claimable: !claimed && week_points >= u32::from(chest.points),
                contents: describe(&chest.rewards),
            }
        })
        .collect();
    status.season_level_max = rules.max_level;
    status.season_points_per_level = rules.points_per_level;
    if let Some(season) = rules.season_at(day) {
        let (points, claimed) = if player.goals.season_id == season.id {
            (player.goals.season_points, player.goals.season_claimed)
        } else {
            (0, 0)
        };
        let reached = level_for(rules, points);
        status.season_active = true;
        status.season_id = season.id;
        status.season_name = season.name.clone();
        status.season_start_day = season.start_day;
        status.season_end_day = season.end_day;
        status.season_points = points;
        status.season_level = reached;
        status.season_levels = rules
            .levels
            .iter()
            .map(|level| {
                let was = claimed & (1 << (level.level - 1)) != 0;
                SeasonLevelStatus {
                    level: level.level,
                    points_required: u32::from(level.level) * rules.points_per_level,
                    claimed: was,
                    claimable: !was && level.level <= reached,
                    major: level.major,
                    contents: describe(&level.rewards),
                }
            })
            .collect();
    }
    status.achievements = rules
        .achievements
        .iter()
        .map(|achievement| {
            let record = player.goals.achievement(&achievement.id);
            let value = progress(player, items, achievement.condition.kind);
            AchievementStatus {
                id: achievement.id.clone(),
                name: achievement.name.clone(),
                category: achievement.category.clone(),
                description: achievement.description.clone(),
                progress: value.min(achievement.condition.target),
                target: achievement.condition.target,
                achieved: record.is_some() || value >= achievement.condition.target,
                claimed: record.is_some_and(|record| record.claimed),
                contents: describe(&achievement.rewards),
            }
        })
        .collect();
}
