//! The 每日任务 and 收购 tabs, built from the server's [`DailyTasks`] plus
//! what only the client knows: how many of a material the bag holds and where
//! its source stands on the current map. The server owns every rule and
//! checks every command again.

use crate::afk::{AfkAction, AfkRequest, DailyTask, DailyTasks, MaterialSource};
use crate::i18n::display_name;
use crate::model::UiModel;
use crate::world::WorldSnapshot;
use crate::MapNpcPlacement;

use super::projection::CardAction;

/// Task-log ids of the options, `<n>` from 1 (`afk::activity` on the server).

/// A 每日任务 / 材料收购 command of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskCommand {
    Choose(u8),
    Drop(u8),
    Deliver(u8),
    /// 自选奖励 `option` of a finished 材料 (`deliver`) or 杀怪 task.
    Pick { deliver: bool, option: u8 },
    /// Hand in purchase row `index`, for the pet material if `pet`.
    Sell { index: u8, pet: bool },
}

impl TaskCommand {
    /// The request, made for the state the player saw.
    pub(super) fn request(self, revision: u32) -> AfkRequest {
        let (action, index, option) = match self {
            Self::Choose(index) => (AfkAction::ChooseDaily, index, 0),
            Self::Drop(index) => (AfkAction::DropDaily, index, 0),
            Self::Deliver(index) => (AfkAction::DeliverDaily, index, 0),
            Self::Pick { deliver, option } => (AfkAction::PickDailyReward, u8::from(deliver), option),
            Self::Sell { index, pet } => (AfkAction::SellMaterial, index, u8::from(pet)),
        };
        AfkRequest { index, option, revision, ..AfkRequest::new(action) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    /// May still be picked.
    Open,
    /// All picks are used.
    Closed,
    Chosen,
    Done,
}

/// One option of the day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskOption {
    pub index: u8,
    /// Hand-in (else a kill task).
    pub deliver: bool,
    /// 杀怪 / 挖矿 / 采集 / 剥取.
    pub tag: String,
    pub title: String,
    /// Where the monster or the material is.
    pub place: String,
    /// Kills made, or how many of the material the bag holds.
    pub progress: u32,
    pub required: u32,
    pub state: TaskState,
    /// 前往 of a picked task.
    pub go: Option<CardAction>,
}

impl TaskOption {
    /// A picked hand-in the bag can pay now.
    pub fn ready(&self) -> bool {
        self.deliver && self.state == TaskState::Chosen && self.progress >= self.required
    }
}

/// Unpicked 自选奖励 of one task kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RewardPick {
    pub deliver: bool,
    pub count: u16,
    pub choices: Vec<String>,
}

/// One material of today's 材料收购.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PurchaseRow {
    pub index: u8,
    pub tag: String,
    pub rank: u8,
    pub material: String,
    pub place: String,
    pub have: u32,
    pub count: u32,
    pub reward: String,
    /// Pet material to take instead (empty: no choice).
    pub pet_reward: String,
}

/// Both tabs; `None` in the panel view with a server that has neither.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyTasksView {
    /// Empty while the old 每日委托 of the update day run.
    pub options: Vec<TaskOption>,
    pub picked: usize,
    pub done: usize,
    pub picks: usize,
    pub points: u16,
    pub reward: String,
    pub rewards: Vec<RewardPick>,
    pub purchases_left: u8,
    pub purchases: Vec<PurchaseRow>,
    /// A command is waiting for its answer.
    pub pending: bool,
    pub notice: String,
}

/// How many of `name` the bag holds that may be handed in (认主 and expired
/// ones may not).
fn bag_count(world: &WorldSnapshot, name: &str, today: i32) -> u32 {
    world
        .bag
        .iter()
        .filter(|item| item.name == name && !item.bound)
        .filter(|item| item.expires_at_day == 0 || item.expires_at_day >= today)
        .map(|item| u32::try_from(item.qty).unwrap_or(0))
        .sum()
}

/// The task-log row of option `index`: the server pushes it on every kill.
fn log_row(world: &WorldSnapshot, index: usize) -> Option<&crate::world::QuestObj> {
    let number = index + 1;
    world
        .quests
        .iter()
        .find(|quest| {
            quest.id.strip_prefix(crate::COMMISSION_TASK_PREFIX).and_then(|id| id.parse().ok()) == Some(number)
        })?
        .objectives
        .first()
}

/// Kills of a picked option: the newer of the last status and the task log.
pub(crate) fn kills(world: &WorldSnapshot, index: usize, task: &DailyTask) -> u32 {
    let logged = log_row(world, index).map_or(0, |row| u32::try_from(row.progress).unwrap_or(0));
    logged.max(u32::from(task.progress)).min(u32::from(task.required))
}

/// What a status is missing: the state it was made for and how many kill
/// tasks the task log already shows finished.
pub type MissingStatus = (u32, usize);

/// Whether the panel must ask for a new status: a kill pushes the task log
/// but no status, and finishing a task brings a 自选奖励. Asks once.
pub fn missing_status(model: &UiModel, world: &WorldSnapshot) -> Option<MissingStatus> {
    let daily = model.assistant.tasks.afk.as_ref()?.daily.as_ref()?;
    let finished = daily
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, task)| task.chosen && !task.deliver && !task.completed)
        .filter(|(index, _)| log_row(world, *index).is_some_and(|row| row.complete))
        .count();
    let missing = (finished > 0).then_some((daily.revision, finished))?;
    (model.daily_panel.synced != Some(missing)).then_some(missing)
}

fn skill_tag(skill: &str) -> String {
    match skill {
        "挖矿" => crate::tr!("挖矿").to_owned(),
        "采集" => crate::tr!("采集").to_owned(),
        // 剥取 is a skill name of the session's name table.
        name => display_name(name),
    }
}

/// 「杭州城（初级矿藏）、仙霞岭（一级矿藏）」.
fn places(sources: &[MaterialSource]) -> String {
    let joined = |names: &[String]| {
        names.iter().map(|name| display_name(name)).collect::<Vec<_>>().join("/")
    };
    sources
        .iter()
        .map(|source| crate::tr!("{}（{}）", display_name(&source.map), joined(&source.from)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 前往: the nearest of `names` on the current map, else the map to travel to.
fn go(
    world: &WorldSnapshot,
    placements: &[MapNpcPlacement],
    places: &[(&str, Vec<&str>)],
) -> Option<CardAction> {
    let here = places.iter().find(|(map, _)| *map == world.char.map);
    let Some((_, names)) = here else {
        return places.first().map(|(map, _)| CardAction::Travel((*map).to_owned()));
    };
    let distance = |p: &&MapNpcPlacement| {
        let (dx, dy) = (i64::from(p.x) - world.char.x, i64::from(p.y) - world.char.y);
        dx * dx + dy * dy
    };
    placements
        .iter()
        .filter(|p| p.x >= 0 && p.y >= 0 && names.contains(&p.name.as_str()))
        .min_by_key(distance)
        .map(|p| CardAction::FindNpc { name: p.name.clone(), x: p.x, y: p.y })
}

fn option(
    world: &WorldSnapshot,
    placements: &[MapNpcPlacement],
    today: i32,
    closed: bool,
    (index, task): (usize, &DailyTask),
) -> TaskOption {
    let state = match (task.completed, task.chosen) {
        (true, _) => TaskState::Done,
        (_, true) => TaskState::Chosen,
        _ if closed => TaskState::Closed,
        _ => TaskState::Open,
    };
    let target = display_name(&task.target);
    let required = u32::from(task.required.max(1));
    let title = if task.deliver {
        crate::tr!("上交{} ×{}", target, required)
    } else {
        crate::tr!("击败{} ×{}", target, required)
    };
    let place = if task.deliver { places(&task.sources) } else { display_name(&task.map) };
    let progress = match state {
        TaskState::Done => required,
        _ if task.deliver => bag_count(world, &task.target, today),
        TaskState::Chosen => kills(world, index, task),
        _ => 0,
    };
    let spots: Vec<(&str, Vec<&str>)> = if task.deliver {
        task.sources
            .iter()
            .map(|source| (source.map.as_str(), source.from.iter().map(String::as_str).collect()))
            .collect()
    } else {
        vec![(task.map.as_str(), vec![task.target.as_str()])]
    };
    TaskOption {
        index: index as u8,
        deliver: task.deliver,
        tag: if task.deliver { skill_tag(&task.skill) } else { crate::tr!("杀怪").to_owned() },
        title,
        place,
        progress,
        required,
        state,
        go: (state == TaskState::Chosen).then(|| go(world, placements, &spots)).flatten(),
    }
}

fn reward_picks(daily: &DailyTasks) -> Vec<RewardPick> {
    [(false, daily.kill_picks, &daily.kill_choices), (true, daily.deliver_picks, &daily.deliver_choices)]
        .into_iter()
        .filter(|(_, count, _)| *count > 0)
        .map(|(deliver, count, choices)| RewardPick { deliver, count, choices: choices.clone() })
        .collect()
}

/// The last answer; without one, how far the character is from trading.
fn notice(answer: &str, daily: &DailyTasks) -> String {
    if !answer.is_empty() || daily.finished_days >= daily.trade_days {
        return answer.to_owned();
    }
    crate::tr!(
        "做完当天3个任务算一天，满{}天就能交易和摆摊（不用连续），现在{}天",
        daily.trade_days,
        daily.finished_days
    )
}

pub(super) fn project(
    model: &UiModel,
    world: &WorldSnapshot,
    placements: &[MapNpcPlacement],
) -> Option<DailyTasksView> {
    let tasks = &model.assistant.tasks;
    let afk = tasks.afk.as_ref()?;
    let daily = afk.daily.as_ref()?;
    let today = afk.commission_day;
    let picked = daily.tasks.iter().filter(|task| task.chosen).count();
    let picks = usize::from(daily.picks);
    let options = daily
        .tasks
        .iter()
        .enumerate()
        .map(|row| option(world, placements, today, picked >= picks, row))
        .collect();
    let purchases = daily
        .purchases
        .iter()
        .enumerate()
        .map(|(index, row)| PurchaseRow {
            index: index as u8,
            tag: skill_tag(&row.skill),
            rank: row.rank,
            material: display_name(&row.material),
            place: places(&row.sources),
            have: bag_count(world, &row.material, today),
            count: u32::from(row.count.max(1)),
            reward: row.reward.clone(),
            pet_reward: row.pet_reward.clone(),
        })
        .collect();
    let hint = &model.daily_panel.hint;
    Some(DailyTasksView {
        options,
        picked,
        done: daily.tasks.iter().filter(|task| task.completed).count(),
        picks,
        points: daily.points,
        reward: daily.reward.clone(),
        rewards: reward_picks(daily),
        purchases_left: daily.purchases_left,
        purchases,
        pending: tasks.afk_pending,
        notice: notice(if hint.is_empty() { &afk.message } else { hint }, daily),
    })
}
