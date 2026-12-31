//! 活动任务: the tasks of the day and week in the ordinary task log (desktop
//! 任务 window, web 任务 tab), with objectives, live progress, a location and
//! rewards.
//!
//! Two kinds share one task id space (`activity:<key>`):
//! * 每日任务 the player picked (`activity:commission/<1..5>`, [`super::daily`];
//!   on the update day also old 每日委托, `activity:commission/<entry id>`).
//!   Abandoning one gives the pick back.
//! * declared goals (`activity:daily/tower`, `activity:weekly/active`, ...)
//!   of the 活动任务 declaration (`afk::declaration`), stored in
//!   [`xlqy3_shared::afk::AfkState::activities`] and counted from existing
//!   server events (real 通天塔 floor clears, rewarded 灵兽谷/御风台 runs, the
//!   week's 周活跃). They run by themselves every day and week; nobody has to
//!   accept them.
//!
//! Goals complete automatically on reaching their count; the reward goes
//! through [`grant_reward`] (ledger source `activity_task:<id>@<period>`).
//! Daily tasks disappear on the next local day, weekly ones on Monday. Rows
//! are never stored in `TaskState`: [`snapshot_rows`] projects them into
//! `S2cTaskSnapshot` (`TaskLifecycleRecord::activity`), and every change
//! advances `TaskState::transition_seq`, so the session sends a new
//! snapshot with the command that caused it.

#[cfg(test)]
use std::sync::OnceLock;

use anyhow::{bail, ensure, Result};
use xlqy3_shared::afk::{ActivityTask, Commission, DailyKind};
use xlqy3_shared::models::{
    PlayerState, TaskLifecycleRecord, TaskLifecycleStatus, TaskObjectiveKind, TaskObjectiveRecord,
};

use super::activity_text as text;
use super::commissions::describe_rewards;
use super::daily_declaration::{DailyCatalogue, Stage};
use super::declaration::{ActivityCatalogue, ActivityDecl, ActivityEvent, ActivityPeriod};
use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward, RewardSource};

/// Task id prefix of every 活动任务 row.
pub(crate) const ID_PREFIX: &str = "activity:";
/// Key prefix of a commission row (after [`ID_PREFIX`]).
pub(crate) const COMMISSION_KEY: &str = "commission/";
/// Key prefixes of the other 今日日常 rows ([`offers`]).
const DELIVER_KEY: &str = "deliver/";
const PICK_KEY: &str = "pick/";
const GOAL_KEY: &str = "goal/";
/// Choice id prefix of those rows. Older clients accept every
/// [`ID_PREFIX`] row at once on 「全部接取」; they must not hand in materials
/// or pick rewards that way.
pub(crate) const ACTION_PREFIX: &str = "daily:";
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
    stages: Vec<Stage>,
    pub(crate) activities: ActivityCatalogue,
}

pub(crate) fn build_display(daily: &DailyCatalogue, activities: &ActivityCatalogue) -> Display {
    Display {
        stages: daily.stages.clone(),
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
            &super::daily_declaration::production_for_tests(items),
            &super::declaration::activities_for_tests(items),
        ))
    })
}

/// One 每日任务 row of the 活动大使's 今日日常 page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    /// The dialogue choice id.
    pub(crate) id: String,
    pub(crate) label: String,
}

/// 今日日常 rows, so a client without the 每日任务 panel can do everything
/// there: pick an option (`activity:commission/<n>`, in the order of the
/// status rows), hand in a picked material task (`daily:deliver/<n>`), hand
/// in the materials of a goal (`daily:goal/<goal id>`) and take a 自选奖励
/// (`daily:pick/<kind code>-<n>`).
pub(crate) fn offers(
    player: &PlayerState,
    catalogue: Option<&DailyCatalogue>,
    display: Option<&Display>,
    today: i32,
) -> Vec<Offer> {
    let daily = &player.afk.daily;
    let mut rows = Vec::new();
    if daily.day == today {
        let can_choose = super::daily::can_choose(player, today);
        for (index, task) in daily.tasks.iter().enumerate() {
            if !task.chosen && can_choose {
                rows.push(Offer {
                    id: format!("{ID_PREFIX}{COMMISSION_KEY}{}", index + 1),
                    label: text::accept_label(&super::daily::title(task)),
                });
            } else if task.active() && task.kind == DailyKind::Deliver {
                rows.push(Offer {
                    id: format!("{ACTION_PREFIX}{DELIVER_KEY}{}", index + 1),
                    label: text::deliver_label(&task.target, u32::from(task.required)),
                });
            }
        }
    }
    let goals = display.map_or(&[][..], |display| &display.activities.tasks);
    for decl in goals.iter().filter(|decl| open_goal(player, decl, today).is_some()) {
        if let Some(item) = &decl.item {
            rows.push(Offer {
                id: format!("{ACTION_PREFIX}{GOAL_KEY}{}", decl.id),
                label: text::deliver_label(item, decl.count),
            });
        }
    }
    let Some(catalogue) = catalogue else {
        return rows;
    };
    for (kind, picks) in [
        (DailyKind::Kill, daily.kill_picks),
        (DailyKind::Deliver, daily.deliver_picks),
    ] {
        if picks == 0 {
            continue;
        }
        for (index, rewards) in catalogue.choices(kind).iter().enumerate() {
            rows.push(Offer {
                id: format!("{ACTION_PREFIX}{PICK_KEY}{}-{}", kind.code(), index + 1),
                label: text::pick_label(&describe_rewards(rewards)),
            });
        }
    }
    rows
}

/// Run one [`offers`] row. The open dialogue page is the guard against a
/// double click: every answer closes it.
pub(crate) fn accept(
    player: &mut PlayerState,
    ctx: &super::daily::Context<'_>,
    id: &str,
) -> std::result::Result<String, String> {
    let refused = || xlqy3_shared::tr!("这个活动现在不能操作。").to_owned();
    let number = |text: &str| text.parse::<usize>().ok()?.checked_sub(1);
    let revision = player.afk.daily.revision;
    let key = id
        .strip_prefix(ID_PREFIX)
        .or_else(|| id.strip_prefix(ACTION_PREFIX))
        .ok_or_else(refused)?;
    if let Some(index) = key.strip_prefix(COMMISSION_KEY) {
        let index = number(index).ok_or_else(refused)?;
        super::daily::choose(player, ctx.today, index, revision)
    } else if let Some(index) = key.strip_prefix(DELIVER_KEY) {
        let index = number(index).ok_or_else(refused)?;
        super::daily::deliver(player, ctx, index, revision)
    } else if let Some(goal) = key.strip_prefix(GOAL_KEY) {
        deliver(player, ctx, goal).unwrap_or_else(|| Err(refused()))
    } else {
        let (kind, choice) = key
            .strip_prefix(PICK_KEY)
            .and_then(|rest| rest.split_once('-'))
            .ok_or_else(refused)?;
        let kind = DailyKind::from_code(kind.parse().map_err(|_| refused())?);
        let choice = number(choice).ok_or_else(refused)?;
        super::daily::pick_reward(player, ctx, kind, choice, revision)
    }
}

/// Where the unfinished goal `decl` of this day or week is.
fn open_goal(player: &PlayerState, decl: &ActivityDecl, today: i32) -> Option<usize> {
    let period = period_of(decl.period, today);
    let open = |task: &ActivityTask| {
        task.id == decl.id && task.period == period && !task.completed
    };
    player.afk.activities.iter().position(open)
}

/// Hand in all materials of the goal `id`: they go and the reward comes, or
/// nothing changes. `None`: there is no such open goal.
fn deliver(
    player: &mut PlayerState,
    ctx: &super::daily::Context<'_>,
    id: &str,
) -> Option<std::result::Result<String, String>> {
    let decl = ctx.display?.activities.get(id)?;
    let item = decl.item.as_deref()?;
    let index = open_goal(player, decl, ctx.today)?;
    let mut next = player.clone();
    let count = u16::try_from(decl.count).ok()?;
    if let Err(missing) = super::daily::take_materials(&mut next, item, count, ctx.today) {
        return Some(Err(missing));
    }
    crate::pet_mount::ledger_spend(
        &mut next,
        format!("{LEDGER_KIND}.spend:{id}"),
        ctx.today,
        0,
        vec![(item.to_owned(), decl.count)],
    );
    next.afk.activities[index].progress = decl.count;
    let done = complete(&mut next, decl, index, ctx.items, ctx.today)
        .ok_or_else(super::daily::bag_full)
        .and_then(|message| super::daily::reconcile(&mut next).map(|()| message));
    if done.is_ok() {
        super::daily::commit(player, next);
    }
    Some(done)
}

/// Count a kill for the goals. Returns the completion messages.
pub(crate) fn record_kill(
    player: &mut PlayerState,
    ctx: &super::daily::Context<'_>,
    npc_name: &str,
    npc_class: u8,
    map: &str,
) -> Vec<String> {
    match ActivityEvent::kill(npc_name, npc_class, map) {
        Some(event) => record(player, ctx.display, ctx.items, event, ctx.today),
        None => Vec::new(),
    }
}

fn week_points(player: &PlayerState, today: i32) -> u32 {
    if player.welfare.week == crate::rewards::week_of(today) {
        player.welfare.week_points
    } else {
        0
    }
}

/// Abandon an unfinished task from the task log (`expected_revision` is the
/// row's revision): a picked 每日任务 goes back to the options and an old
/// commission starts over, both with their progress cleared. The declared
/// goals run by themselves and cannot be abandoned.
pub(crate) fn abandon(
    player: &mut PlayerState,
    task_id: &str,
    expected_revision: u64,
) -> Result<String> {
    let Some(id) = task_id
        .strip_prefix(ID_PREFIX)
        .and_then(|key| key.strip_prefix(COMMISSION_KEY))
    else {
        bail!("activity task {task_id} cannot be abandoned");
    };
    if let Some(index) = id.parse::<usize>().ok().and_then(|number| number.checked_sub(1)) {
        let daily = &player.afk.daily;
        ensure!(
            daily.tasks.get(index).is_some_and(|task| task.revision == expected_revision),
            "stale activity revision"
        );
        let (day, revision) = (daily.day, daily.revision);
        return super::daily::drop_task(player, day, index, revision).map_err(anyhow::Error::msg);
    }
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
    commission.progress = 0;
    commission.revision = revision;
    Ok(xlqy3_shared::tr!("「{}」已重新开始。", text::commission_title(commission)))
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

/// Start the goals of this day and week that do not run yet. Returns whether
/// any was added.
fn start_goals(player: &mut PlayerState, display: &Display, today: i32) -> bool {
    let mut added = false;
    for decl in &display.activities.tasks {
        let period = period_of(decl.period, today);
        let taken = |task: &ActivityTask| task.id == decl.id && task.period == period;
        if player.afk.activities.iter().any(taken) {
            continue;
        }
        // Goals of the previous period are replaced.
        player.afk.activities.retain(|task| task.id != decl.id);
        if player.afk.activities.len() >= xlqy3_shared::afk::ACTIVITY_TASK_LIMIT {
            break;
        }
        let Ok(revision) = crate::task_state::next_revision(player) else {
            break;
        };
        player.afk.activities.push(ActivityTask {
            id: decl.id.clone(),
            period,
            required: decl.count,
            progress: 0,
            completed: false,
            revision,
        });
        added = true;
    }
    added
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
    start_goals(player, display, today);
    let mut messages = Vec::new();
    for index in 0..player.afk.activities.len() {
        let task = &player.afk.activities[index];
        let Some(decl) = display.activities.get(&task.id) else {
            continue;
        };
        if !decl.event.counts(event)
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
/// start the missing ones, follow the week's 周活跃, and complete reached goals (also retrying a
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
    changed |= start_goals(player, display, today);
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

/// The 活动任务 rows of the task snapshot (picked 每日任务, then the declared
/// goals).
pub(crate) fn snapshot_rows(
    player: &PlayerState,
    display: Option<&Display>,
) -> (Vec<TaskLifecycleRecord>, Vec<TaskObjectiveRecord>) {
    let mut records = Vec::new();
    let mut objectives = Vec::new();
    for commission in player.afk.commissions.iter().filter(|c| c.accepted) {
        let id = format!("{ID_PREFIX}{}", commission_key(commission));
        let reward =
            describe_rewards(&super::commissions::legacy_rewards(player.asc_class as u8));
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
    let reward = display
        .stages
        .iter()
        .find(|stage| stage.covers(player.asc_class as u8))
        .map(|stage| describe_rewards(&stage.rewards))
        .unwrap_or_default();
    for (index, task) in player.afk.daily.tasks.iter().enumerate() {
        if !task.chosen {
            continue;
        }
        let id = format!("{ID_PREFIX}{COMMISSION_KEY}{}", index + 1);
        objectives.push(objective_row(
            &id,
            match task.kind {
                DailyKind::Kill => TaskObjectiveKind::Kill,
                DailyKind::Deliver => TaskObjectiveKind::Item,
            },
            &task.target,
            u32::from(task.required),
            u32::from(task.progress),
            task.revision,
        ));
        records.push(record_row(
            id,
            super::daily::title(task),
            task.completed,
            task.revision,
            text::daily_requirement(task),
            text::daily_description(task.kind),
            reward.clone(),
            &task.map,
        ));
    }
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
            ActivityEvent::WeekActivity
            | ActivityEvent::CentralEliteKill
            | ActivityEvent::WorldBossKill => "",
            _ => crate::rewards::ambassador::MAP_NAME,
        };
        records.push(record_row(
            id,
            text::decl_title(decl).to_owned(),
            task.completed,
            task.revision,
            text::decl_requirement(decl),
            text::decl_description(decl),
            describe_rewards(&decl.rewards),
            map,
        ));
    }
    (records, objectives)
}
