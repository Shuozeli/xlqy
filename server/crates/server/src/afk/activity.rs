//! 活动任务 (2026-11-19): what the player accepts at the 活动大使 becomes a
//! task in the ordinary task log (desktop 任务 window, web 任务 tab), with
//! objectives, live progress, a location, rewards and an abandon command.
//!
//! Two kinds share one task id space (`activity:<key>`):
//! * 每日委托 (`activity:commission/<entry id>`): the accepted commissions of
//!   [`xlqy3_shared::afk::AfkState::commissions`]; progress, completion and
//!   rewards stay in [`super::commissions`].
//! * declared goals (`activity:daily/tower`, `activity:weekly/active`, ...)
//!   of the 活动任务 declaration (`afk::declaration`), stored in
//!   [`xlqy3_shared::afk::AfkState::activities`] and counted from existing
//!   server events (real 通天塔 floor clears, rewarded 灵兽谷/御风台 runs, the
//!   week's 周活跃).
//!
//! Everything completes automatically on reaching its count; the reward goes
//! through [`grant_reward`] (ledger source `activity_task:<id>@<period>`).
//! Daily tasks disappear on the next local day, weekly ones on Monday. Rows
//! are never stored in `TaskState`: [`snapshot_rows`] projects them into
//! `S2cTaskSnapshot` (`TaskLifecycleRecord::activity`), and every change
//! advances `TaskState::transition_seq`, so the session sends a new
//! snapshot with the command that caused it.

use std::collections::HashMap;
#[cfg(test)]
use std::sync::OnceLock;

use anyhow::{bail, ensure, Result};
use xlqy3_shared::afk::{ActivityTask, Commission};
use xlqy3_shared::models::{
    PlayerState, TaskLifecycleRecord, TaskLifecycleStatus, TaskObjectiveKind, TaskObjectiveRecord,
};

use super::activity_text as text;
pub(crate) use super::activity_text::accepted_text;
use super::declaration::{
    ActivityCatalogue, ActivityDecl, ActivityEvent, ActivityPeriod, CommissionCatalogue,
};
use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward, RewardSource};

/// Task id prefix of every 活动任务 row.
pub(crate) const ID_PREFIX: &str = "activity:";
/// Key prefix of a commission row (after [`ID_PREFIX`]).
pub(crate) const COMMISSION_KEY: &str = "commission/";
/// Ledger source kind of a completed declared 活动任务.
pub(crate) const LEDGER_KIND: &str = "activity_task";

pub(crate) fn is_activity_id(task_id: &str) -> bool {
    task_id.starts_with(ID_PREFIX)
}

fn commission_key(commission: &Commission) -> String {
    format!("{COMMISSION_KEY}{}", commission.id)
}

/// Day number of the period `today` belongs to.
pub(crate) fn period_of(period: ActivityPeriod, today: i32) -> i32 {
    match period {
        ActivityPeriod::Daily => today,
        ActivityPeriod::Weekly => crate::rewards::week_of(today),
    }
}

/// What the task snapshot and the 活动任务 rows need from the declarations
/// (`GameData::afk_display`).
pub(crate) struct Display {
    /// Reward text per 每日委托 entry id.
    commission_rewards: HashMap<String, String>,
    pub(crate) activities: ActivityCatalogue,
}

pub(crate) fn build_display(
    commissions: &CommissionCatalogue,
    activities: &ActivityCatalogue,
) -> Display {
    let commission_rewards = commissions
        .tiers
        .iter()
        .flat_map(|tier| {
            let reward = super::commissions::describe_rewards(&tier.rewards);
            tier.entries
                .iter()
                .map(move |entry| (entry.id.clone(), reward.clone()))
        })
        .collect();
    Display {
        commission_rewards,
        activities: activities.clone(),
    }
}

/// The tables a new world starts with (`GameData::afk_display`): none until
/// start-up loads the declarations; unit tests read the production ones.
pub(crate) fn initial_display() -> Option<std::sync::Arc<Display>> {
    #[cfg(test)]
    {
        Some(std::sync::Arc::clone(test_display()))
    }
    #[cfg(not(test))]
    {
        None
    }
}

/// The production tables, loaded once for unit tests.
#[cfg(test)]
pub(crate) fn test_display() -> &'static std::sync::Arc<Display> {
    static DISPLAY: OnceLock<std::sync::Arc<Display>> = OnceLock::new();
    DISPLAY.get_or_init(|| {
        let items = crate::pet_mount::test_items();
        std::sync::Arc::new(build_display(
            &super::declaration::production_for_tests(items),
            &super::declaration::activities_for_tests(items),
        ))
    })
}

/// One 接取 row of the 今日日常 page: `key` follows [`ID_PREFIX`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) key: String,
    pub(crate) label: String,
}

/// What may still be accepted today. `available(event)` says whether the
/// system behind a declared goal is open (tower / trial declarations).
pub(crate) fn offers(
    player: &PlayerState,
    display: Option<&Display>,
    today: i32,
    available: impl Fn(ActivityEvent) -> bool,
) -> Vec<Offer> {
    let mut rows = Vec::new();
    if player.afk.commission_day == today {
        for commission in player.afk.commissions.iter().filter(|c| !c.accepted) {
            rows.push(Offer {
                key: commission_key(commission),
                label: text::accept_label(&text::commission_title(commission)),
            });
        }
    }
    if let Some(display) = display {
        for decl in &display.activities.tasks {
            let period = period_of(decl.period, today);
            let taken = player
                .afk
                .activities
                .iter()
                .any(|task| task.id == decl.id && task.period == period);
            if !taken && available(decl.event) {
                rows.push(Offer {
                    key: decl.id.clone(),
                    label: text::accept_label(text::decl_title(decl)),
                });
            }
        }
    }
    rows
}

fn week_points(player: &PlayerState, today: i32) -> u32 {
    if player.welfare.week == crate::rewards::week_of(today) {
        player.welfare.week_points
    } else {
        0
    }
}

/// Accept the offer `key`. Returns the task title, or the refusal text.
pub(crate) fn accept(
    player: &mut PlayerState,
    display: Option<&Display>,
    key: &str,
    today: i32,
    available: impl Fn(ActivityEvent) -> bool,
) -> std::result::Result<String, String> {
    let refused = || xlqy3_shared::tr!("这个活动现在不能接取。").to_owned();
    if let Some(id) = key.strip_prefix(COMMISSION_KEY) {
        if player.afk.commission_day != today {
            return Err(refused());
        }
        let Some(index) = player
            .afk
            .commissions
            .iter()
            .position(|commission| commission.id == id && !commission.accepted)
        else {
            return Err(refused());
        };
        let revision = crate::task_state::next_revision(player).map_err(|_| refused())?;
        let commission = &mut player.afk.commissions[index];
        commission.accepted = true;
        commission.revision = revision;
        let title = text::commission_title(commission);
        log_accepted(player, &title);
        return Ok(title);
    }
    let Some(decl) = display.and_then(|display| display.activities.get(key)) else {
        return Err(refused());
    };
    let period = period_of(decl.period, today);
    if !available(decl.event)
        || player.afk.activities.len() >= xlqy3_shared::afk::ACTIVITY_TASK_LIMIT
        || player
            .afk
            .activities
            .iter()
            .any(|task| task.id == decl.id && task.period == period)
    {
        return Err(refused());
    }
    // A goal of the previous period is replaced (the minute roll may not
    // have run yet).
    player.afk.activities.retain(|task| task.id != decl.id);
    let revision = crate::task_state::next_revision(player).map_err(|_| refused())?;
    let progress = match decl.event {
        ActivityEvent::WeekActivity => week_points(player, today).min(decl.count),
        _ => 0,
    };
    player.afk.activities.push(ActivityTask {
        id: decl.id.clone(),
        period,
        required: decl.count,
        progress,
        completed: false,
        revision,
    });
    let title = text::decl_title(decl).to_owned();
    log_accepted(player, &title);
    Ok(title)
}

fn log_accepted(player: &mut PlayerState, title: &str) {
    crate::player_log::record(
        player,
        xlqy3_shared::player_log::PlayerLogEntry::quest(true, title),
    );
}

/// Abandon an unfinished 活动任务 from the task log (`expected_revision` is
/// the row's revision). A commission goes back to 未接 with its progress
/// cleared; a declared goal is removed and may be accepted again.
pub(crate) fn abandon(
    player: &mut PlayerState,
    display: Option<&Display>,
    task_id: &str,
    expected_revision: u64,
) -> Result<String> {
    let Some(key) = task_id.strip_prefix(ID_PREFIX) else {
        bail!("not an activity task");
    };
    if let Some(id) = key.strip_prefix(COMMISSION_KEY) {
        let index = player
            .afk
            .commissions
            .iter()
            .position(|c| c.id == id && c.accepted && !c.completed)
            .ok_or_else(|| anyhow::anyhow!("no open commission {id}"))?;
        ensure!(
            player.afk.commissions[index].revision == expected_revision,
            "stale activity revision"
        );
        let revision = crate::task_state::next_revision(player)?;
        let commission = &mut player.afk.commissions[index];
        commission.accepted = false;
        commission.progress = 0;
        commission.revision = revision;
        return Ok(text::commission_title(commission));
    }
    let index = player
        .afk
        .activities
        .iter()
        .position(|task| task.id == key && !task.completed)
        .ok_or_else(|| anyhow::anyhow!("no open activity task {key}"))?;
    ensure!(
        player.afk.activities[index].revision == expected_revision,
        "stale activity revision"
    );
    crate::task_state::next_revision(player)?;
    let task = player.afk.activities.remove(index);
    Ok(display
        .and_then(|display| display.activities.get(&task.id))
        .map_or(task.id, |decl| text::decl_title(decl).to_owned()))
}

/// Grant the reward of a reached declared goal. `None` when the grant failed
/// (the goal stays reached-but-open and is retried by the next refresh).
fn complete(
    player: &mut PlayerState,
    decl: &ActivityDecl,
    index: usize,
    items: &ItemCatalogue,
    today: i32,
) -> Option<String> {
    let task = &player.afk.activities[index];
    let source = RewardSource {
        kind: LEDGER_KIND,
        detail: format!("{}@{}", task.id, task.period),
        day: today,
    };
    let granted = match grant_reward(player, items, &source, &decl.rewards) {
        Ok(outcome) => outcome.describe(),
        Err(error) => {
            tracing::warn!(%error, task = %decl.id, "activity task reward failed");
            return None;
        }
    };
    let revision = crate::task_state::next_revision(player).ok()?;
    let task = &mut player.afk.activities[index];
    task.completed = true;
    task.revision = revision;
    let title = text::decl_title(decl);
    crate::player_log::record(
        player,
        xlqy3_shared::player_log::PlayerLogEntry::quest(false, title),
    );
    Some(text::completed_text(title, &granted))
}

/// Count one `event` for the open declared goals of this period; reached
/// goals complete at once. Returns the completion messages.
pub(crate) fn record(
    player: &mut PlayerState,
    display: Option<&Display>,
    items: &ItemCatalogue,
    event: ActivityEvent,
    today: i32,
) -> Vec<String> {
    let Some(display) = display else {
        return Vec::new();
    };
    let mut messages = Vec::new();
    for index in 0..player.afk.activities.len() {
        let task = &player.afk.activities[index];
        let Some(decl) = display.activities.get(&task.id) else {
            continue;
        };
        if decl.event != event
            || event == ActivityEvent::WeekActivity
            || task.completed
            || task.period != period_of(decl.period, today)
        {
            continue;
        }
        let Ok(revision) = crate::task_state::next_revision(player) else {
            break;
        };
        let task = &mut player.afk.activities[index];
        task.progress = (task.progress + 1).min(task.required);
        task.revision = revision;
        if task.progress == task.required {
            messages.extend(complete(player, decl, index, items, today));
        }
    }
    messages
}

/// Bring the goals to `today`: drop goals of past periods and unknown ones,
/// follow the week's 周活跃, and complete reached goals (also retrying a
/// failed grant). Returns (changed, completion messages).
pub(crate) fn refresh(
    player: &mut PlayerState,
    display: Option<&Display>,
    items: &ItemCatalogue,
    today: i32,
) -> (bool, Vec<String>) {
    let Some(display) = display else {
        return (false, Vec::new());
    };
    let before = player.afk.activities.len();
    player.afk.activities.retain(|task| {
        display
            .activities
            .get(&task.id)
            .is_some_and(|decl| task.period == period_of(decl.period, today))
    });
    let mut changed = player.afk.activities.len() != before;
    if changed {
        // The removal changed the task log: a new snapshot goes out.
        let _ = crate::task_state::next_revision(player);
    }
    let mut messages = Vec::new();
    let week = week_points(player, today);
    for index in 0..player.afk.activities.len() {
        let task = &player.afk.activities[index];
        let decl = display.activities.get(&task.id).expect("retained above");
        if task.completed {
            continue;
        }
        if decl.event == ActivityEvent::WeekActivity && task.progress != week.min(task.required) {
            let Ok(revision) = crate::task_state::next_revision(player) else {
                break;
            };
            let task = &mut player.afk.activities[index];
            task.progress = week.min(task.required);
            task.revision = revision;
            changed = true;
        }
        if player.afk.activities[index].progress == player.afk.activities[index].required {
            messages.extend(complete(player, decl, index, items, today));
            changed = true;
        }
    }
    (changed, messages)
}

#[allow(clippy::too_many_arguments)]
fn record_row(
    id: String,
    title: String,
    completed: bool,
    revision: u64,
    requirement_text: String,
    description: &str,
    reward_text: String,
    activity_map: &str,
) -> TaskLifecycleRecord {
    TaskLifecycleRecord {
        id,
        title,
        status: if completed {
            TaskLifecycleStatus::Completed
        } else {
            TaskLifecycleStatus::Active
        },
        step: 0,
        cycle: 1,
        completion_count: u32::from(completed),
        repeatable: false,
        failure_reason: String::new(),
        revision,
        task_type: text::task_type().to_owned(),
        npc_names: vec![crate::rewards::ambassador::NPC_NAME.to_owned()],
        requirement_text,
        description: description.to_owned(),
        reward_text,
        activity: true,
        activity_map: activity_map.to_owned(),
        hierarchy: Vec::new(),
    }
}

fn objective_row(
    task_id: &str,
    kind: TaskObjectiveKind,
    target: &str,
    required: u32,
    progress: u32,
    revision: u64,
) -> TaskObjectiveRecord {
    TaskObjectiveRecord {
        id: format!("{task_id}#1"),
        task_id: task_id.to_owned(),
        cycle: 1,
        step: 0,
        kind,
        target: target.to_owned(),
        required,
        progress,
        complete: progress >= required,
        revision,
    }
}

/// The 活动任务 rows of the task snapshot (accepted commissions, then the
/// declared goals in acceptance order).
pub(crate) fn snapshot_rows(
    player: &PlayerState,
    display: Option<&Display>,
) -> (Vec<TaskLifecycleRecord>, Vec<TaskObjectiveRecord>) {
    let mut records = Vec::new();
    let mut objectives = Vec::new();
    for commission in player.afk.commissions.iter().filter(|c| c.accepted) {
        let id = format!("{ID_PREFIX}{}", commission_key(commission));
        let reward = display
            .and_then(|display| display.commission_rewards.get(&commission.id))
            .cloned()
            .unwrap_or_default();
        let kind = match commission.kind {
            xlqy3_shared::afk::CommissionKind::Kill => TaskObjectiveKind::Kill,
            xlqy3_shared::afk::CommissionKind::Gather => TaskObjectiveKind::Gather,
        };
        objectives.push(objective_row(
            &id,
            kind,
            &commission.target,
            u32::from(commission.required),
            u32::from(commission.progress),
            commission.revision,
        ));
        records.push(record_row(
            id,
            text::commission_title(commission),
            commission.completed,
            commission.revision,
            text::commission_requirement(commission),
            text::commission_description(),
            reward,
            &commission.map,
        ));
    }
    let Some(display) = display else {
        return (records, objectives);
    };
    for task in &player.afk.activities {
        let Some(decl) = display.activities.get(&task.id) else {
            continue;
        };
        let id = format!("{ID_PREFIX}{}", task.id);
        let (kind, target) = text::decl_objective(decl);
        objectives.push(objective_row(
            &id,
            kind,
            target,
            task.required,
            task.progress,
            task.revision,
        ));
        let map = match decl.event {
            ActivityEvent::WeekActivity => "",
            _ => crate::rewards::ambassador::MAP_NAME,
        };
        records.push(record_row(
            id,
            text::decl_title(decl).to_owned(),
            task.completed,
            task.revision,
            text::decl_requirement(decl),
            text::decl_description(decl),
            super::commissions::describe_rewards(&decl.rewards),
            map,
        ));
    }
    (records, objectives)
}
