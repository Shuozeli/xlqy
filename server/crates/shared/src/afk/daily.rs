//! 每日任务 v2 (`docs/design/daily-tasks-v2.md`): the durable daily options
//! of [`super::AfkState`] and their rows in `S2cAfkStatus`. The rules (draws,
//! hand-in, rewards, 材料收购) live in the server's `afk::daily`.

use serde::{Deserialize, Serialize};

use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, ForwardsUOffset, Vector, WIPOffset};

/// Options offered per character per day (2 杀怪, then 挖矿, 采集, 剥取).
pub const DAILY_OPTIONS: usize = 5;
/// How many of them a character may do.
pub const DAILY_PICKS: usize = 3;
/// 自选奖励 offered for each finished task.
pub const DAILY_REWARD_CHOICES: usize = 3;

/// What a daily task asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DailyKind {
    /// Kill `required` of the monster `target` on `map`.
    #[default]
    Kill,
    /// Hand in `required` of the raw material `target`.
    Deliver,
}

impl DailyKind {
    pub fn code(self) -> u8 {
        match self {
            Self::Kill => 0,
            Self::Deliver => 2,
        }
    }

    pub fn from_code(code: u8) -> Self {
        if code == Self::Deliver.code() {
            Self::Deliver
        } else {
            Self::Kill
        }
    }
}

/// One of today's options, frozen when the day was drawn.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyTask {
    pub kind: DailyKind,
    pub target: String,
    /// The map to hunt on, or the first map that yields the material.
    pub map: String,
    pub required: u16,
    /// The player picked it; nothing counts before that.
    pub chosen: bool,
    /// Kills so far (a hand-in jumps to `required`).
    pub progress: u16,
    /// The fixed reward and the 活跃度 were granted.
    pub completed: bool,
    /// Task-ledger transition that last changed this task's 活动任务 row.
    pub revision: u64,
}

impl DailyTask {
    /// Picked and not finished.
    pub fn active(&self) -> bool {
        self.chosen && !self.completed
    }

    fn valid(&self) -> bool {
        !self.target.is_empty()
            && !self.map.is_empty()
            && self.required > 0
            && self.progress <= self.required
            && self.completed == (self.progress == self.required)
            && (self.chosen || self.progress == 0)
    }
}

/// 每日任务 state of one character. Missing in saves made before
/// 2026-12-13: decodes as the default (day 0, drawn on the next roll).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyTasks {
    /// Day of `tasks` (0 before the first draw).
    pub day: i32,
    pub tasks: Vec<DailyTask>,
    /// Advances with every draw and every accepted command. A command
    /// carries the revision it was made for, so a double click or a resend
    /// after a reconnect is refused instead of charged twice.
    pub revision: u32,
    /// Finished 杀怪 / 材料 tasks whose 自选奖励 was not picked yet. They
    /// never expire.
    pub kill_picks: u16,
    pub deliver_picks: u16,
    /// 材料收购 hand-ins of `purchase_day`.
    pub purchase_day: i32,
    pub purchases: u8,
    /// Days before `day` on which every task of the day was finished. Missing
    /// in saves made before 2026-12-26.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub earlier_days: u16,
}

fn is_zero(days: &u16) -> bool {
    *days == 0
}

impl DailyTasks {
    /// All tasks a character may do on `day` are done.
    fn finished_day(&self) -> bool {
        self.tasks.iter().filter(|task| task.completed).count() >= DAILY_PICKS
    }

    /// Days on which the character finished all its daily tasks, this one
    /// included. They need not follow each other.
    pub fn finished_days(&self) -> u16 {
        self.earlier_days.saturating_add(u16::from(self.finished_day()))
    }

    /// The options of a new day.
    pub fn start_day(&mut self, day: i32, tasks: Vec<DailyTask>) {
        self.earlier_days = self.finished_days();
        self.day = day;
        self.tasks = tasks;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Options picked today, finished ones included.
    pub fn picked(&self) -> usize {
        self.tasks.iter().filter(|task| task.chosen).count()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.tasks.len() > DAILY_OPTIONS
            || self.picked() > DAILY_PICKS
            || !self.tasks.iter().all(DailyTask::valid)
        {
            return Err("daily tasks are out of range".into());
        }
        Ok(())
    }
}

/// One place a material comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialSourceView {
    pub map: String,
    /// Nodes or monsters that yield it there.
    pub from: Vec<String>,
}

/// One option of today in the status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DailyTaskView {
    pub kind: DailyKind,
    pub target: String,
    pub map: String,
    pub required: u16,
    pub chosen: bool,
    pub progress: u16,
    pub completed: bool,
    /// 挖矿 / 采集 / 剥取 (empty for 杀怪).
    pub skill: String,
    pub sources: Vec<MaterialSourceView>,
}

/// One material of today's 材料收购.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurchaseView {
    pub material: String,
    pub skill: String,
    pub rank: u8,
    pub count: u16,
    pub sources: Vec<MaterialSourceView>,
    pub reward: String,
    /// The pet-material reward to take instead (剥取 only; else empty).
    pub pet_reward: String,
}

/// The 每日任务 part of `S2cAfkStatus` (absent from older servers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DailyTasksView {
    pub revision: u32,
    /// Empty on the day the old 每日委托 still run.
    pub tasks: Vec<DailyTaskView>,
    /// How many of `tasks` may be picked.
    pub picks: u8,
    /// Fixed reward of every task, and 活跃度 per task.
    pub reward: String,
    pub points: u16,
    pub kill_picks: u16,
    pub deliver_picks: u16,
    pub kill_choices: Vec<String>,
    pub deliver_choices: Vec<String>,
    pub purchases_left: u8,
    pub purchases: Vec<PurchaseView>,
    /// Days with every task finished, and the days a trade needs.
    pub finished_days: u16,
    pub trade_days: u16,
}

type Strings<'a> = WIPOffset<Vector<'a, ForwardsUOffset<&'a str>>>;

fn strings<'a>(b: &mut FlatBufferBuilder<'a>, values: &[String]) -> Strings<'a> {
    let rows: Vec<_> = values.iter().map(|value| b.create_string(value)).collect();
    b.create_vector(&rows)
}

type Sources<'a> = WIPOffset<Vector<'a, ForwardsUOffset<p::AfkMaterialSource<'a>>>>;

fn sources<'a>(b: &mut FlatBufferBuilder<'a>, values: &[MaterialSourceView]) -> Sources<'a> {
    let rows: Vec<_> = values
        .iter()
        .map(|source| {
            let map = b.create_string(&source.map);
            let from = strings(b, &source.from);
            p::AfkMaterialSource::create(
                b,
                &p::AfkMaterialSourceArgs {
                    map: Some(map),
                    from: Some(from),
                },
            )
        })
        .collect();
    b.create_vector(&rows)
}

pub(super) fn encode<'a>(
    b: &mut FlatBufferBuilder<'a>,
    view: &DailyTasksView,
) -> WIPOffset<p::AfkDailyTasks<'a>> {
    let tasks: Vec<_> = view
        .tasks
        .iter()
        .map(|task| {
            let target = b.create_string(&task.target);
            let map = b.create_string(&task.map);
            let skill = b.create_string(&task.skill);
            let sources = sources(b, &task.sources);
            p::AfkDailyTask::create(
                b,
                &p::AfkDailyTaskArgs {
                    kind: task.kind.code(),
                    target: Some(target),
                    map: Some(map),
                    required: task.required,
                    chosen: task.chosen,
                    progress: task.progress,
                    completed: task.completed,
                    skill: Some(skill),
                    sources: Some(sources),
                },
            )
        })
        .collect();
    let tasks = b.create_vector(&tasks);
    let purchases: Vec<_> = view
        .purchases
        .iter()
        .map(|row| {
            let material = b.create_string(&row.material);
            let skill = b.create_string(&row.skill);
            let sources = sources(b, &row.sources);
            let reward = b.create_string(&row.reward);
            let pet_reward = b.create_string(&row.pet_reward);
            p::AfkMaterialPurchase::create(
                b,
                &p::AfkMaterialPurchaseArgs {
                    material: Some(material),
                    skill: Some(skill),
                    rank: row.rank,
                    count: row.count,
                    sources: Some(sources),
                    reward: Some(reward),
                    pet_reward: Some(pet_reward),
                },
            )
        })
        .collect();
    let purchases = b.create_vector(&purchases);
    let reward = b.create_string(&view.reward);
    let kill_choices = strings(b, &view.kill_choices);
    let deliver_choices = strings(b, &view.deliver_choices);
    p::AfkDailyTasks::create(
        b,
        &p::AfkDailyTasksArgs {
            revision: view.revision,
            tasks: Some(tasks),
            picks: view.picks,
            reward: Some(reward),
            points: view.points,
            kill_picks: view.kill_picks,
            deliver_picks: view.deliver_picks,
            kill_choices: Some(kill_choices),
            deliver_choices: Some(deliver_choices),
            purchases_left: view.purchases_left,
            purchases: Some(purchases),
            finished_days: view.finished_days,
            trade_days: view.trade_days,
        },
    )
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

fn text_list(value: Option<Vector<'_, ForwardsUOffset<&str>>>) -> Vec<String> {
    value.map(|rows| rows.iter().map(str::to_owned).collect()).unwrap_or_default()
}

fn source_list(
    value: Option<Vector<'_, ForwardsUOffset<p::AfkMaterialSource<'_>>>>,
) -> Vec<MaterialSourceView> {
    value
        .map(|rows| {
            rows.iter()
                .map(|row| MaterialSourceView {
                    map: text(row.map()),
                    from: text_list(row.from()),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn decode(value: p::AfkDailyTasks<'_>) -> DailyTasksView {
    DailyTasksView {
        revision: value.revision(),
        tasks: value
            .tasks()
            .map(|rows| {
                rows.iter()
                    .map(|task| DailyTaskView {
                        kind: DailyKind::from_code(task.kind()),
                        target: text(task.target()),
                        map: text(task.map()),
                        required: task.required(),
                        chosen: task.chosen(),
                        progress: task.progress(),
                        completed: task.completed(),
                        skill: text(task.skill()),
                        sources: source_list(task.sources()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        picks: value.picks(),
        reward: text(value.reward()),
        points: value.points(),
        kill_picks: value.kill_picks(),
        deliver_picks: value.deliver_picks(),
        kill_choices: text_list(value.kill_choices()),
        deliver_choices: text_list(value.deliver_choices()),
        purchases_left: value.purchases_left(),
        finished_days: value.finished_days(),
        trade_days: value.trade_days(),
        purchases: value
            .purchases()
            .map(|rows| {
                rows.iter()
                    .map(|row| PurchaseView {
                        material: text(row.material()),
                        skill: text(row.skill()),
                        rank: row.rank(),
                        count: row.count(),
                        sources: source_list(row.sources()),
                        reward: text(row.reward()),
                        pet_reward: text(row.pet_reward()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod finished_day_tests {
    use super::*;

    fn tasks(finished: usize) -> Vec<DailyTask> {
        (0..DAILY_OPTIONS)
            .map(|index| DailyTask {
                target: "铁矿石".into(),
                map: "杭州城".into(),
                required: 1,
                chosen: index < DAILY_PICKS,
                progress: u16::from(index < finished),
                completed: index < finished,
                ..DailyTask::default()
            })
            .collect()
    }

    #[test]
    fn a_day_counts_once_all_its_tasks_are_finished() {
        // Arrange
        let mut daily = DailyTasks::default();
        let mut days = Vec::new();

        // Act: two whole days, one with a task missing, days without a login.
        for (day, finished) in [(10, 3), (11, 2), (20, 3)] {
            daily.start_day(day, tasks(finished));
            days.push(daily.finished_days());
        }

        // Assert
        assert_eq!(days, [1, 1, 2]);
        assert_eq!(daily.earlier_days, 1);
    }

    #[test]
    fn a_save_without_the_count_still_counts_the_day_it_holds() {
        // Arrange
        let today = DailyTasks { day: 10, tasks: tasks(3), ..DailyTasks::default() };
        let saved = serde_json::to_string(&today).unwrap();

        // Act
        let loaded: DailyTasks = serde_json::from_str(&saved).unwrap();

        // Assert
        assert!(!saved.contains("earlier_days"));
        assert_eq!(loaded.finished_days(), 1);
    }
}
