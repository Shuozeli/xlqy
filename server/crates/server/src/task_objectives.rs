//! TASK-004 active-task objective subscriptions and source kill-counter bridge.
//!
//! A subscription is useful only when its owning lifecycle record still has
//! the same active cycle and step. Stale records remain durable evidence but
//! can never receive an event. One event advances the player ledger once and
//! stamps every matching objective with that same revision.

pub(crate) mod quest_people;
mod shared_counts;
#[cfg(test)]
mod standing_count_tests;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use xlqy3_shared::models::{
    PlayerState, TaskLifecycleStatus, TaskObjectiveKind, TaskObjectiveRecord, TaskPresentationTimer,
};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct SourceRequirement {
    id: String,
    name: String,
    required: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
struct SourceStep {
    index: i32,
    #[serde(default)]
    npc_names: Vec<String>,
    #[serde(default)]
    requirement_text: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    reward_text: String,
    timer_seconds: u32,
    requirements: Vec<SourceRequirement>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
struct SourceTask {
    id: String,
    #[serde(default)]
    task_type: String,
    /// Source `[层次]` tree parents, decoded from `scripts.fbs`.
    #[serde(skip)]
    hierarchy: Vec<String>,
    completion_steps: i32,
    steps: Vec<SourceStep>,
}

impl SourceTask {
    /// Whether a step at or after `from_step` has a requirement row `target`.
    fn declares(&self, target: &str, from_step: i32) -> bool {
        self.steps
            .iter()
            .filter(|step| step.index >= from_step)
            .any(|step| {
                step.requirements
                    .iter()
                    .any(|requirement| requirement.name == target)
            })
    }
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct SourceSummary {
    task_count: usize,
    step_count: usize,
    requirement_count: usize,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct SourceContract {
    authority: String,
    requirement_count_field: String,
    progress_resolution: String,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct SourceCatalogue {
    schema_version: u8,
    contract: SourceContract,
    summary: SourceSummary,
    tasks: Vec<SourceTask>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TaskObjectiveCatalogue {
    tasks: HashMap<String, SourceTask>,
    /// `context task -> kill target -> owning task`, for the reward scripts
    /// that open the tracker of a follow-up task (see [`derive_kill_owners`]).
    kill_owners: HashMap<String, HashMap<String, String>>,
    /// `script name -> quests it writes the log of` (see [`shared_counts`]).
    script_quests: HashMap<String, BTreeSet<String>>,
    /// Whom the prologue sends the player to (see [`quest_people`]).
    prologue_people: Vec<String>,
    step_count: usize,
    requirement_count: usize,
}

fn canonical_source_task_id(id: &str) -> &str {
    // Selected source scripts address task variables/logs without filename
    // padding. One original definition is stored as `青炔火玉 .txt`, while
    // every executable dialogue/reward script uses `$青炔火玉`. Treat file
    // boundary whitespace as packaging noise so both surfaces share the one
    // authoritative lifecycle identity.
    id.trim()
}

fn build_placement(name: &str, is_talk: bool) -> Result<quest_people::Placement> {
    use serde::de::value::{Error as DeError, MapDeserializer};
    let interaction = if is_talk { "Talk" } else { "" };
    let entries = [("name", name), ("interaction", interaction)];
    quest_people::Placement::deserialize(MapDeserializer::<_, DeError>::new(entries.into_iter()))
        .map_err(|err| anyhow::anyhow!("decode compiled quest-person placement: {err}"))
}

#[cfg(test)]
fn placements_from_json(
    data_root: &Path,
) -> Result<impl Iterator<Item = quest_people::Placement>> {
    let path = data_root.join("monsters/by_map.json");
    let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    let maps: HashMap<String, Vec<quest_people::Placement>> =
        serde_json::from_slice(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(maps.into_values().flatten())
}

impl TaskObjectiveCatalogue {
    #[cfg(test)]
    pub fn load(data_root: &Path) -> Result<Self> {
        let task_ir = crate::task_ir::TaskIrCatalogue::load(data_root)?;
        Self::load_with_ir(data_root, &task_ir)
    }

    pub fn load_with_ir(
        data_root: &Path,
        task_ir: &crate::task_ir::TaskIrCatalogue,
    ) -> Result<Self> {
        let path = data_root.join("tasks/scripts.fbs");
        let raw = std::fs::read(&path)
            .with_context(|| format!("read compiled task objective catalogue {}", path.display()))?;
        let decoded = crate::task_ir::fbs::decode_task_objectives(&raw).with_context(|| {
            format!("decode compiled task objective catalogue {}", path.display())
        })?;
        let mut tasks = HashMap::with_capacity(decoded.tasks.len());
        for raw_task in decoded.tasks {
            let id = canonical_source_task_id(&raw_task.id).to_string();
            let hierarchy = task_ir.task_hierarchy(&id).to_vec();
            if id.is_empty() || tasks.contains_key(&id) {
                bail!("invalid or duplicate task objective definition");
            }
            let steps = raw_task
                .steps
                .into_iter()
                .map(|s| SourceStep {
                    index: s.index,
                    npc_names: s.npc_names,
                    requirement_text: s.requirement_text,
                    description: s.description,
                    reward_text: s.reward_text,
                    timer_seconds: s.timer_seconds,
                    requirements: s
                        .requirements
                        .into_iter()
                        .map(|r| SourceRequirement {
                            id: r.id,
                            name: r.name,
                            required: r.required,
                        })
                        .collect(),
                })
                .collect();
            tasks.insert(
                id.clone(),
                SourceTask {
                    id,
                    task_type: raw_task.task_type,
                    hierarchy,
                    completion_steps: raw_task.completion_steps,
                    steps,
                },
            );
        }
        let step_count = decoded.step_count;
        let mut requirement_count = decoded.requirement_count;
        requirement_count += derive_scripted_kill_requirements(&mut tasks, task_ir)?;
        let kill_owners = derive_kill_owners(&tasks, task_ir);
        let mut compiled_placements = Vec::with_capacity(decoded.quest_people.len());
        for (name, is_talk) in &decoded.quest_people {
            compiled_placements.push(build_placement(name, *is_talk)?);
        }
        let prologue_people = quest_people::complete(&mut tasks, compiled_placements.into_iter());
        Ok(Self {
            tasks,
            kill_owners,
            script_quests: shared_counts::script_quests(task_ir),
            prologue_people,
            step_count,
            requirement_count,
        })
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    pub fn step_count(&self) -> usize {
        self.step_count
    }

    pub fn requirement_count(&self) -> usize {
        self.requirement_count
    }

    pub fn completion_steps(&self, task_id: &str) -> Option<i32> {
        self.tasks.get(task_id).map(|task| task.completion_steps)
    }

    pub fn timer_seconds(&self, task_id: &str, step: i32) -> Option<u32> {
        self.tasks
            .get(task_id)
            .and_then(|task| task.steps.iter().find(|candidate| candidate.index == step))
            .map(|candidate| candidate.timer_seconds)
            .filter(|seconds| *seconds != 0)
    }

    /// Materialize only source requirements whose name is an authoritative
    /// item identity. All remaining rows stay ambiguous until a trusted script
    /// registers a concrete event subscription (notably SetKillNpc).
    pub fn materialize_item_requirements(
        &self,
        player: &mut PlayerState,
        items: &crate::items::ItemCatalogue,
    ) -> Result<bool> {
        let mut changed = self.sync_presentations(player);
        changed |= self.rebind_explicit_requirements(player)?;
        changed |= self.materialize_registered_kill_requirements(player)?;
        let mut pending = Vec::new();
        for task in player.task_state.records.values() {
            if task.status != TaskLifecycleStatus::Active {
                continue;
            }
            let Some(source_task) = self.tasks.get(&task.id) else {
                continue;
            };
            let Some(step) = source_task
                .steps
                .iter()
                .find(|step| step.index == task.step)
            else {
                continue;
            };
            for requirement in &step.requirements {
                let has_explicit_subscription =
                    player.task_state.objectives.values().any(|objective| {
                        objective.task_id == task.id
                            && objective.cycle == task.cycle
                            && objective.step == task.step
                            && objective.target == requirement.name
                            && objective.kind != TaskObjectiveKind::Item
                    });
                if !has_explicit_subscription && items.definition(&requirement.name).is_some() {
                    pending.push((
                        task.id.clone(),
                        requirement.id.clone(),
                        requirement.name.clone(),
                        requirement.required,
                    ));
                }
            }
        }
        for (task_id, objective_id, item_name, required) in pending {
            let progress = source_requirement_progress(player, &item_name);
            changed |= register(
                player,
                &task_id,
                &objective_id,
                TaskObjectiveKind::Item,
                &item_name,
                required,
                progress,
            )?;
        }
        Ok(changed)
    }

    /// The selected client can call `ResetKillNum` before the following
    /// `AddTaskLog` in the same dialogue branch (太湖妖怪 is the canonical
    /// example). The reset is already an authoritative raw kill subscription;
    /// once its owner task becomes active, bind it to the matching declared
    /// requirement so snapshots expose the same counter as a typed objective.
    /// A raw target that is absent from the active source step remains raw and
    /// is never classified from prose or its name alone.
    fn materialize_registered_kill_requirements(&self, player: &mut PlayerState) -> Result<bool> {
        let mut pending = Vec::new();
        for task in player.task_state.records.values() {
            if task.status != TaskLifecycleStatus::Active {
                continue;
            }
            let Some(step) = self
                .tasks
                .get(&task.id)
                .and_then(|source| source.steps.iter().find(|step| step.index == task.step))
            else {
                continue;
            };
            for requirement in &step.requirements {
                let Some(progress) = player
                    .task_state
                    .source_kill_counts
                    .get(&requirement.name)
                    .copied()
                else {
                    continue;
                };
                let is_current_kill = player
                    .task_state
                    .objectives
                    .get(&requirement.id)
                    .is_some_and(|objective| {
                        objective.task_id == task.id
                            && objective.cycle == task.cycle
                            && objective.step == task.step
                            && objective.target == requirement.name
                            && objective.kind == TaskObjectiveKind::Kill
                    });
                if !is_current_kill {
                    pending.push((
                        task.id.clone(),
                        requirement.id.clone(),
                        requirement.name.clone(),
                        requirement.required,
                        progress,
                    ));
                }
            }
        }

        let mut changed = false;
        for (task_id, objective_id, target, required, progress) in pending {
            changed |= register(
                player,
                &task_id,
                &objective_id,
                TaskObjectiveKind::Kill,
                &target,
                required,
                progress,
            )?;
        }
        Ok(changed)
    }

    /// Keep the typed lifecycle record aligned with the exact source TaskLog
    /// section selected by the authoritative task step. Presentation belongs
    /// in the snapshot so every client renders the same source-backed text.
    pub(crate) fn sync_presentations(&self, player: &mut PlayerState) -> bool {
        // The 层次 parents belong to the task, not the step, so finished
        // records get them too (TaskLog.cpp:175-186 nests both groups).
        let mut changed = false;
        for record in player.task_state.records.values_mut() {
            if let Some(task) = self.tasks.get(&record.id) {
                if record.hierarchy != task.hierarchy {
                    record.hierarchy.clone_from(&task.hierarchy);
                    changed = true;
                }
            }
        }
        let source_logs = &player.task_state.source_logs;
        let prologue_named = quest_people::hides_nobody(player, |record| {
            self.tasks
                .get(&record.id)
                .and_then(|task| task.steps.iter().find(|step| step.index == record.step))
                .is_some_and(|step| !step.npc_names.is_empty() || !step.requirements.is_empty())
        });
        let pending = player
            .task_state
            .records
            .values()
            .filter_map(|record| {
                let task = self.tasks.get(&record.id)?;
                // TaskLog.cpp:236-350 ShowIntro reads the section numbered by
                // the current `完成` value, so a finished task shows its
                // terminal section (usually absent, hence empty) rather than
                // the last active step.
                let (index, finished) = match record.status {
                    TaskLifecycleStatus::Active => (record.step, false),
                    TaskLifecycleStatus::Completed => {
                        (source_logs.get(&record.id).copied().unwrap_or(0), true)
                    }
                    _ => return None,
                };
                let step = task.steps.iter().find(|candidate| candidate.index == index);
                if step.is_none() && !finished {
                    return None;
                }
                Some((
                    record.id.clone(),
                    task.task_type.clone(),
                    if !finished && prologue_named && record.id == quest_people::PROLOGUE {
                        self.prologue_people.clone()
                    } else {
                        step.map(|step| step.npc_names.clone()).unwrap_or_default()
                    },
                    step.map(|step| step.requirement_text.clone())
                        .unwrap_or_default(),
                    step.map(|step| step.description.clone())
                        .unwrap_or_default(),
                    step.map(|step| step.reward_text.clone())
                        .unwrap_or_default(),
                ))
            })
            .collect::<Vec<_>>();
        for (id, task_type, npc_names, requirement_text, description, reward_text) in pending {
            let Some(record) = player.task_state.records.get_mut(&id) else {
                continue;
            };
            if record.task_type != task_type
                || record.npc_names != npc_names
                || record.requirement_text != requirement_text
                || record.description != description
                || record.reward_text != reward_text
            {
                record.task_type = task_type;
                record.npc_names = npc_names;
                record.requirement_text = requirement_text;
                record.description = description;
                record.reward_text = reward_text;
                changed = true;
            }
        }
        changed
    }

    /// A selected-server script can register an objective immediately before
    /// `SetTaskLog` advances the task panel step. Rebind that explicit,
    /// authoritative classification to the matching requirement in the new
    /// step. This also prevents an NPC/item name collision from downgrading a
    /// script-declared Kill objective into an inferred Item objective.
    fn rebind_explicit_requirements(&self, player: &mut PlayerState) -> Result<bool> {
        let mut pending = Vec::new();
        for task in player.task_state.records.values() {
            if task.status != TaskLifecycleStatus::Active {
                continue;
            }
            let Some(step) = self
                .tasks
                .get(&task.id)
                .and_then(|source| source.steps.iter().find(|step| step.index == task.step))
            else {
                continue;
            };
            for requirement in &step.requirements {
                if player
                    .task_state
                    .objectives
                    .get(&requirement.id)
                    .is_some_and(|objective| {
                        objective.task_id == task.id
                            && objective.cycle == task.cycle
                            && objective.step == task.step
                            && objective.target == requirement.name
                    })
                {
                    continue;
                }
                if let Some(explicit) = player.task_state.objectives.values().find(|objective| {
                    objective.task_id == task.id
                        && objective.cycle == task.cycle
                        && objective.target == requirement.name
                        && objective.kind != TaskObjectiveKind::Item
                }) {
                    pending.push((
                        explicit.id.clone(),
                        task.id.clone(),
                        requirement.id.clone(),
                        explicit.kind,
                        requirement.name.clone(),
                        requirement.required,
                        explicit.progress,
                    ));
                }
            }
        }

        let mut changed = false;
        for (old_id, task_id, objective_id, kind, target, required, progress) in pending {
            changed |= register(
                player,
                &task_id,
                &objective_id,
                kind,
                &target,
                required,
                progress,
            )?;
            if old_id != objective_id {
                changed |= player.task_state.objectives.remove(&old_id).is_some();
            }
        }
        Ok(changed)
    }

    /// Register the four explicit selected-build timed steps. The timer row is
    /// source data, so this does not classify prose or requirement names.
    pub fn materialize_timer_requirements(&self, player: &mut PlayerState) -> Result<bool> {
        self.materialize_timer_requirements_at(player, current_epoch_seconds())
    }

    pub fn materialize_timer_requirements_at(
        &self,
        player: &mut PlayerState,
        now_epoch_seconds: i64,
    ) -> Result<bool> {
        let mut pending = Vec::new();
        for task in player.task_state.records.values() {
            if task.status != TaskLifecycleStatus::Active {
                continue;
            }
            let Some(step) = self
                .tasks
                .get(&task.id)
                .and_then(|source| source.steps.iter().find(|step| step.index == task.step))
            else {
                continue;
            };
            if step.timer_seconds == 0 {
                continue;
            }
            let objective_id = format!("source-timer:{}:{}", task.id, task.step);
            let objective_is_current =
                player
                    .task_state
                    .objectives
                    .get(&objective_id)
                    .is_some_and(|objective| {
                        objective.task_id == task.id
                            && objective.cycle == task.cycle
                            && objective.step == task.step
                            && objective.kind == TaskObjectiveKind::Timer
                            && objective.target == task.id
                            && objective.required == step.timer_seconds
                    });
            let timer_is_current = player
                .task_state
                .presentation_timers
                .get(&objective_id)
                .is_some_and(|timer| {
                    timer.task_id == task.id
                        && timer.cycle == task.cycle
                        && timer.step == task.step
                        && timer.duration_seconds == step.timer_seconds
                        && timer.deadline_epoch_seconds
                            == timer
                                .started_at_epoch_seconds
                                .saturating_add(i64::from(timer.duration_seconds))
                });
            if !objective_is_current || !timer_is_current {
                pending.push((
                    task.id.clone(),
                    task.step,
                    objective_id,
                    step.timer_seconds,
                    objective_is_current,
                    timer_is_current,
                ));
            }
        }
        let mut changed = false;
        for (task_id, step, objective_id, seconds, objective_is_current, timer_is_current) in
            pending
        {
            if !objective_is_current {
                changed |= register(
                    player,
                    &task_id,
                    &objective_id,
                    TaskObjectiveKind::Timer,
                    &task_id,
                    seconds,
                    0,
                )?;
            }
            if !timer_is_current {
                changed |= self.start_timer_at(player, &task_id, step, "", now_epoch_seconds)?;
            }
        }
        Ok(changed)
    }

    /// Start or restart one selected timed step from an authoritative server
    /// `GetCurrTime` call. `source_key` is retained exactly even when it is
    /// the selected scripts' generic `t`/`lut` rather than the task panel's
    /// expected `T<task>` key.
    pub fn start_timer_at(
        &self,
        player: &mut PlayerState,
        task_id: &str,
        step: i32,
        source_key: &str,
        started_at_epoch_seconds: i64,
    ) -> Result<bool> {
        let Some(duration_seconds) = self.timer_seconds(task_id, step) else {
            return Ok(false);
        };
        let owner = player
            .task_state
            .records
            .get(task_id)
            .ok_or_else(|| anyhow::anyhow!("unknown timer task"))?;
        if owner.status != TaskLifecycleStatus::Active || owner.step != step {
            bail!("timer start does not match the active task step");
        }
        let cycle = owner.cycle;
        let id = format!("source-timer:{task_id}:{step}");
        let deadline_epoch_seconds = started_at_epoch_seconds
            .checked_add(i64::from(duration_seconds))
            .ok_or_else(|| anyhow::anyhow!("task timer deadline overflow"))?;
        let reliability_deviation = source_key != format!("T{task_id}");
        let already_current = player
            .task_state
            .presentation_timers
            .get(&id)
            .is_some_and(|timer| {
                timer.task_id == task_id
                    && timer.cycle == cycle
                    && timer.step == step
                    && timer.duration_seconds == duration_seconds
                    && timer.source_key == source_key
                    && timer.started_at_epoch_seconds == started_at_epoch_seconds
                    && timer.deadline_epoch_seconds == deadline_epoch_seconds
                    && timer.reliability_deviation == reliability_deviation
            });
        if already_current {
            return Ok(false);
        }
        let objective_is_current = player
            .task_state
            .objectives
            .get(&id)
            .is_some_and(|objective| {
                objective.task_id == task_id
                    && objective.cycle == cycle
                    && objective.step == step
                    && objective.kind == TaskObjectiveKind::Timer
                    && objective.target == task_id
                    && objective.required == duration_seconds
            });
        if !objective_is_current {
            register(
                player,
                task_id,
                &id,
                TaskObjectiveKind::Timer,
                task_id,
                duration_seconds,
                0,
            )?;
        }
        let revision = crate::task_state::next_revision(player)?;
        if let Some(objective) = player.task_state.objectives.get_mut(&id) {
            objective.progress = 0;
            objective.complete = false;
            objective.revision = revision;
        }
        player.task_state.presentation_timers.insert(
            id.clone(),
            TaskPresentationTimer {
                id,
                task_id: task_id.to_string(),
                cycle,
                step,
                duration_seconds,
                source_key: source_key.to_string(),
                started_at_epoch_seconds,
                deadline_epoch_seconds,
                reliability_deviation,
                revision,
            },
        );
        Ok(true)
    }

    /// `SetKillNpc`/`SetKillNum` from a script whose task context is
    /// `context_task`. Returns `false` when no source task declares the target.
    ///
    /// The selected server writes its `杀怪记录` row without looking at the
    /// task log, and many reward scripts do so before the line that starts
    /// the task (文清奖励.txt:16-19 writes 火精 before
    /// `SetTaskVar($青炔火玉,1)`). A declared target of a task that is not
    /// active yet is therefore stored as the raw row; the typed objective is
    /// bound once the task reaches the declaring step.
    pub fn register_source_kill(
        &self,
        player: &mut PlayerState,
        context_task: &str,
        target: &str,
        progress: u32,
    ) -> Result<bool> {
        let owner = if self.declares(context_task, target, 0) {
            context_task
        } else if let Some(owner) = self
            .kill_owners
            .get(context_task)
            .and_then(|targets| targets.get(target))
        {
            owner.as_str()
        } else {
            return Ok(false);
        };
        let is_active = player
            .task_state
            .records
            .get(owner)
            .is_some_and(|record| record.status == TaskLifecycleStatus::Active);
        if is_active {
            return self.register_source_requirement(
                player,
                owner,
                TaskObjectiveKind::Kill,
                target,
                progress,
            );
        }
        if !self.declares(owner, target, crate::task_state::source_log(player, owner)) {
            return Ok(false);
        }
        set_source_kill_value(player, target, progress)?;
        Ok(true)
    }

    /// Whether `task_id` declares `target` at `from_step` or a later step.
    fn declares(&self, task_id: &str, target: &str, from_step: i32) -> bool {
        self.tasks
            .get(task_id)
            .is_some_and(|task| task.declares(target, from_step))
    }

    /// Binds the declared requirement of `target`. Returns `false` only when no
    /// step declares it, never because the count stands at `progress` already.
    pub fn register_source_requirement(
        &self,
        player: &mut PlayerState,
        task_id: &str,
        kind: TaskObjectiveKind,
        target: &str,
        progress: u32,
    ) -> Result<bool> {
        let task = player
            .task_state
            .records
            .get(task_id)
            .ok_or_else(|| anyhow::anyhow!("unknown source objective task"))?;
        if task.status != TaskLifecycleStatus::Active {
            bail!("source objective owner is not active");
        }
        let current_step = task.step;
        let requirement = self.tasks.get(task_id).and_then(|source| {
            // The selected Win32 scripts can call SetKillNpc/SetKillNum just
            // before SetTaskLog advances the visible task step. Prefer the
            // current step, but permit the nearest later step that explicitly
            // declares the same source requirement. The objective is created
            // inside the same server transaction; rebind_explicit_requirements
            // moves its ownership to the declared step after SetTaskLog commits,
            // before any snapshot is emitted. Targets absent from the task
            // catalogue still fail closed.
            source
                .steps
                .iter()
                .find(|step| step.index == current_step)
                .and_then(|step| {
                    step.requirements
                        .iter()
                        .find(|requirement| requirement.name == target)
                })
                .or_else(|| {
                    source
                        .steps
                        .iter()
                        .filter(|step| step.index > current_step)
                        .filter_map(|step| {
                            step.requirements
                                .iter()
                                .find(|requirement| requirement.name == target)
                                .map(|requirement| (step.index, requirement))
                        })
                        .min_by_key(|(step, _)| *step)
                        .map(|(_, requirement)| requirement)
                })
        });
        let Some(requirement) = requirement else {
            return Ok(false);
        };
        match kind {
            TaskObjectiveKind::Kill => register_kill(
                player,
                task_id,
                &requirement.id,
                target,
                requirement.required,
                progress,
            )?,
            TaskObjectiveKind::Scripted => register(
                player,
                task_id,
                &requirement.id,
                kind,
                target,
                requirement.required,
                progress,
            )?,
            _ => bail!("source requirement adapter received invalid objective kind"),
        };
        Ok(true)
    }
}

/// The selected task package has a small set of combat steps whose task INI
/// omits a structured requirement row. Their server reward scripts remain
/// authoritative: `SetKillNum($Target, 0)` plus one unambiguous
/// `If($Target < N)` gate declares the exact target and count. Join that
/// compiled evidence back into the matching task step so the VM can register
/// the typed kill subscription without weakening fail-closed checks.
///
/// The step is the only one whose prose names the target. When none or several
/// do, it is the step whose `If($Task == step)` branch checks the count:
/// 文清奖励.txt:23-25 for 火精 (the prose only says 帮助文清解开心结) and
/// 前尘往事.txt:15-16 for 雷啸 (both steps carry the same prose).
fn derive_scripted_kill_requirements(
    tasks: &mut HashMap<String, SourceTask>,
    task_ir: &crate::task_ir::TaskIrCatalogue,
) -> Result<usize> {
    let mut added = 0usize;
    for script in &task_ir.server_scripts {
        // Most gates live in `<Task>奖励.txt` or `<Task>.txt`; others are
        // named after the NPC (文清奖励.txt) and only their first
        // `GetTaskLog($Task)` tells the task, as it does for the running VM.
        let Some(task_id) = scripted_kill_task(tasks, script) else {
            continue;
        };
        for target in scripted_kill_targets(script) {
            // 施老头的奖励.txt: the prose of 鳞片的奥秘 names 蟒蛇王, but its
            // kill row belongs to 消灭毒蛇 (see `derive_kill_owners`).
            let follow_up_declares = script_task_logs(script).any(|other| {
                other != task_id
                    && tasks
                        .get(other)
                        .is_some_and(|task| task.declares(target, 0))
            });
            if follow_up_declares {
                continue;
            }
            let task = tasks.get_mut(&task_id).expect("selected source task");
            let thresholds = kill_gates(script, target)
                .map(|instruction| instruction.right.value)
                .collect::<BTreeSet<_>>();
            if thresholds.len() != 1 {
                continue;
            }
            let required = u32::try_from(*thresholds.first().expect("one source threshold"))
                .context("source scripted-kill threshold outside u32")?;
            let named_steps = task
                .steps
                .iter()
                .filter(|step| {
                    step.requirement_text.contains(target) || step.description.contains(target)
                })
                .map(|step| step.index)
                .collect::<BTreeSet<_>>();
            let step_index = if named_steps.len() == 1 {
                named_steps.first().copied()
            } else {
                gated_task_step(script, &task_id, target)
                    .filter(|step| named_steps.is_empty() || named_steps.contains(step))
            };
            let Some(step) =
                step_index.and_then(|index| task.steps.iter_mut().find(|step| step.index == index))
            else {
                continue;
            };
            if step
                .requirements
                .iter()
                .any(|requirement| requirement.name == target)
            {
                continue;
            }
            let id = format!("scripted-kill:{task_id}:{}:{target}", step.index);
            validate_text(&id, "derived scripted-kill identity")?;
            step.requirements.push(SourceRequirement {
                id,
                name: target.to_string(),
                required,
            });
            added += 1;
        }
    }
    Ok(added)
}

/// A reward script can turn in one task and open the kill tracker of the next
/// one before that task starts: 施老头的奖励.txt reads 鳞片的奥秘 first and
/// registers the four snakes 消灭毒蛇 declares. The owner is the one other task
/// the script reads with `GetTaskLog` that declares the target; an ambiguous
/// owner stays unregistered and fails closed.
fn derive_kill_owners(
    tasks: &HashMap<String, SourceTask>,
    task_ir: &crate::task_ir::TaskIrCatalogue,
) -> HashMap<String, HashMap<String, String>> {
    let mut candidates: HashMap<(String, String), BTreeSet<String>> = HashMap::new();
    for script in &task_ir.server_scripts {
        let targets = scripted_kill_targets(script);
        if targets.is_empty() {
            continue;
        }
        let Some(context) = crate::task_ir::source_task_context(script) else {
            continue;
        };
        for target in targets {
            if tasks
                .get(&context)
                .is_some_and(|task| task.declares(target, 0))
            {
                continue;
            }
            candidates
                .entry((context.clone(), target.to_string()))
                .or_default()
                .extend(
                    script_task_logs(script)
                        .filter(|id| tasks.get(*id).is_some_and(|task| task.declares(target, 0)))
                        .map(str::to_string),
                );
        }
    }
    let mut owners: HashMap<String, HashMap<String, String>> = HashMap::new();
    for ((context, target), tasks) in candidates {
        if tasks.len() != 1 {
            continue;
        }
        let owner = tasks.into_iter().next().expect("one owning task");
        owners.entry(context).or_default().insert(target, owner);
    }
    owners
}

/// The catalogue task a kill-tracking reward script belongs to: the VM's task
/// context, else the task the file is named after.
fn scripted_kill_task(
    tasks: &HashMap<String, SourceTask>,
    script: &crate::task_ir::IrScript,
) -> Option<String> {
    let context = crate::task_ir::source_task_context(script)?;
    if tasks.contains_key(&context) {
        return Some(context);
    }
    let stem = crate::task_ir::source_script_name(script)?;
    let task_id = stem.strip_suffix("奖励").unwrap_or(&stem);
    tasks.contains_key(task_id).then(|| task_id.to_string())
}

/// The `$Target` of every reachable `SetKillNum`/`SetKillNpc`.
fn scripted_kill_targets(script: &crate::task_ir::IrScript) -> BTreeSet<&str> {
    script
        .instructions
        .iter()
        .filter(|instruction| {
            instruction.source_vm_reachable
                && matches!(instruction.host_name.as_str(), "SetKillNum" | "SetKillNpc")
        })
        .filter_map(|instruction| instruction.arguments.first())
        .filter(|argument| argument.kind == "variable" && !argument.name.is_empty())
        .map(|argument| argument.name.as_str())
        .collect()
}

/// The task of every reachable `GetTaskLog($Task)`.
fn script_task_logs(script: &crate::task_ir::IrScript) -> impl Iterator<Item = &str> {
    script
        .instructions
        .iter()
        .filter(|instruction| {
            instruction.source_vm_reachable && instruction.host_name == "GetTaskLog"
        })
        .filter_map(|instruction| instruction.arguments.first())
        .map(|argument| argument.name.as_str())
        .filter(|name| !name.is_empty())
}

/// Whether `instruction` is the count gate `If($Target < N)`.
fn is_kill_gate(instruction: &crate::task_ir::IrInstruction, target: &str) -> bool {
    instruction.source_vm_reachable
        && instruction.op == "if"
        && instruction.left.kind == "variable"
        && instruction.left.name == target
        && instruction.operator.normalized == "<"
        && instruction.right.kind == "integer"
        && instruction.right.value > 0
}

fn kill_gates<'a>(
    script: &'a crate::task_ir::IrScript,
    target: &'a str,
) -> impl Iterator<Item = &'a crate::task_ir::IrInstruction> {
    script
        .instructions
        .iter()
        .filter(move |instruction| is_kill_gate(instruction, target))
}

/// The one step whose `If($Task == step)` branch holds the count gates of
/// `target`. `$Task` counts as the step only while it was last read by
/// `GetTaskLog`; `GetTaskVar` reuses the name for an unrelated value.
fn gated_task_step(script: &crate::task_ir::IrScript, task_id: &str, target: &str) -> Option<i32> {
    let mut holds_log = false;
    let mut branches: Vec<Option<i64>> = Vec::new();
    let mut steps = BTreeSet::new();
    for instruction in &script.instructions {
        let reads_task = instruction
            .arguments
            .first()
            .is_some_and(|argument| argument.name == task_id);
        match instruction.op.as_str() {
            "if" => {
                if is_kill_gate(instruction, target) {
                    steps.insert(branches.iter().rev().find_map(|step| *step)?);
                }
                let selects_step = holds_log
                    && instruction.left.name == task_id
                    && instruction.operator.normalized == "=="
                    && instruction.right.kind == "integer";
                branches.push(selects_step.then_some(instruction.right.value));
            }
            "end_if" => {
                branches.pop();
            }
            _ if reads_task && instruction.host_name == "GetTaskLog" => holds_log = true,
            _ if reads_task && instruction.host_name.starts_with("Get") => holds_log = false,
            _ => {}
        }
    }
    let step = steps.pop_first().filter(|_| steps.is_empty())?;
    i32::try_from(step).ok()
}

fn validate_text(value: &str, label: &str) -> Result<()> {
    if value.is_empty() || value.len() > 160 || value.chars().any(char::is_control) {
        bail!("invalid task objective {label}");
    }
    Ok(())
}

fn owner_is_active(player: &PlayerState, objective: &TaskObjectiveRecord) -> bool {
    player
        .task_state
        .records
        .get(&objective.task_id)
        .is_some_and(|task| {
            task.status == TaskLifecycleStatus::Active
                && task.cycle == objective.cycle
                && task.step == objective.step
        })
}

pub fn register(
    player: &mut PlayerState,
    task_id: &str,
    objective_id: &str,
    kind: TaskObjectiveKind,
    target: &str,
    required: u32,
    progress: u32,
) -> Result<bool> {
    validate_text(task_id, "task identity")?;
    validate_text(objective_id, "identity")?;
    validate_text(target, "target")?;
    if kind == TaskObjectiveKind::Unspecified {
        bail!("task objective kind is unspecified");
    }
    if required == 0 {
        bail!("task objective target count is zero");
    }
    let owner = player
        .task_state
        .records
        .get(task_id)
        .ok_or_else(|| anyhow::anyhow!("unknown objective task"))?;
    if owner.status != TaskLifecycleStatus::Active {
        bail!("only an active task can register an objective");
    }
    let progress = progress.min(required);
    let candidate = TaskObjectiveRecord {
        id: objective_id.to_string(),
        task_id: task_id.to_string(),
        cycle: owner.cycle,
        step: owner.step,
        kind,
        target: target.to_string(),
        required,
        progress,
        complete: progress >= required,
        revision: 0,
    };
    if player
        .task_state
        .objectives
        .get(objective_id)
        .is_some_and(|existing| {
            let mut existing = existing.clone();
            existing.revision = 0;
            existing == candidate
        })
    {
        return Ok(false);
    }
    let revision = crate::task_state::next_revision(player)?;
    let mut candidate = candidate;
    candidate.revision = revision;
    player
        .task_state
        .objectives
        .insert(objective_id.to_string(), candidate);
    Ok(true)
}

pub fn register_kill(
    player: &mut PlayerState,
    task_id: &str,
    objective_id: &str,
    npc_name: &str,
    required: u32,
    initial: u32,
) -> Result<bool> {
    let checkpoint = player.clone();
    let result = (|| {
        let variable =
            i32::try_from(initial).map_err(|_| anyhow::anyhow!("kill count outside i32"))?;
        let changed = register(
            player,
            task_id,
            objective_id,
            TaskObjectiveKind::Kill,
            npc_name,
            required,
            initial,
        )?;
        let kill_changed = player.task_state.source_kill_counts.get(npc_name) != Some(&initial);
        let variable_changed = player.task_vars.get(npc_name) != Some(&variable);
        if kill_changed || variable_changed {
            let revision = crate::task_state::next_revision(player)?;
            player
                .task_state
                .source_kill_counts
                .insert(npc_name.to_string(), initial);
            player.task_vars.insert(npc_name.to_string(), variable);
            if let Some(objective) = player.task_state.objectives.get_mut(objective_id) {
                objective.revision = revision;
            }
        }
        Ok(changed || kill_changed || variable_changed)
    })();
    if result.is_err() {
        *player = checkpoint;
    }
    result
}

pub fn source_kill_count(player: &PlayerState, npc_name: &str) -> u32 {
    player
        .task_state
        .source_kill_counts
        .get(npc_name)
        .copied()
        .unwrap_or(0)
}

/// Write the selected server's shared `杀怪记录` value without changing which
/// task owns the subscription. This is used by client ResetKillNum and by the
/// generic sectioned task-value API; active objective views follow the same
/// global counter while historical records remain untouched.
pub fn set_source_kill_value(player: &mut PlayerState, npc_name: &str, value: u32) -> Result<bool> {
    validate_text(npc_name, "kill target")?;
    let value_i32 = i32::try_from(value)
        .map_err(|_| anyhow::anyhow!("kill count outside selected-server integer"))?;
    let objective_ids: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == TaskObjectiveKind::Kill
                && objective.target == npc_name
                && owner_is_active(player, objective)
        })
        .map(|(id, _)| id.clone())
        .collect();
    let objective_changed = objective_ids.iter().any(|id| {
        let objective = &player.task_state.objectives[id];
        let progress = value.min(objective.required);
        objective.progress != progress || objective.complete != (progress >= objective.required)
    });
    let count_changed = player.task_state.source_kill_counts.get(npc_name) != Some(&value);
    let variable_changed = player.task_vars.get(npc_name) != Some(&value_i32);
    if !count_changed && !variable_changed && !objective_changed {
        return Ok(false);
    }

    let revision = crate::task_state::next_revision(player)?;
    player
        .task_state
        .source_kill_counts
        .insert(npc_name.to_string(), value);
    player.task_vars.insert(npc_name.to_string(), value_i32);
    for id in objective_ids {
        let objective = player
            .task_state
            .objectives
            .get_mut(&id)
            .expect("source kill objective selected above");
        objective.progress = value.min(objective.required);
        objective.complete = objective.progress >= objective.required;
        objective.revision = revision;
    }
    Ok(true)
}

pub fn reset_kill_count(player: &mut PlayerState, npc_name: &str) -> Result<bool> {
    set_source_kill_value(player, npc_name, 0)
}

#[cfg(test)]
pub fn set_kill_count(
    player: &mut PlayerState,
    task_id: &str,
    objective_id: &str,
    npc_name: &str,
    required: u32,
    value: u32,
) -> Result<bool> {
    register_kill(player, task_id, objective_id, npc_name, required, value)
}

pub fn delete_kill_count(player: &mut PlayerState, npc_name: &str) -> Result<bool> {
    validate_text(npc_name, "kill target")?;
    let objective_ids: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == TaskObjectiveKind::Kill && objective.target == npc_name
        })
        .map(|(id, _)| id.clone())
        .collect();
    let has_count = player.task_state.source_kill_counts.contains_key(npc_name);
    let has_variable = player.task_vars.contains_key(npc_name);
    if objective_ids.is_empty() && !has_count && !has_variable {
        return Ok(false);
    }
    crate::task_state::next_revision(player)?;
    for id in objective_ids {
        player.task_state.objectives.remove(&id);
    }
    player.task_state.source_kill_counts.remove(npc_name);
    player.task_vars.remove(npc_name);
    Ok(true)
}

pub fn advance(
    player: &mut PlayerState,
    kind: TaskObjectiveKind,
    target: &str,
    amount: u32,
) -> Result<bool> {
    if kind == TaskObjectiveKind::Unspecified || amount == 0 {
        return Ok(false);
    }
    validate_text(target, "event target")?;
    let matching: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == kind
                && objective.target == target
                && (kind == TaskObjectiveKind::Kill || !objective.complete)
                && owner_is_active(player, objective)
        })
        .map(|(id, _)| id.clone())
        .collect();
    // The selected server's `杀怪记录` table is itself the subscription.
    // ResetKillNum creates that row even for source-script combat whose task
    // INI has no structured requirement (for example 慧清的魔宠).  A typed
    // objective enriches the presentation when one exists, but must not be a
    // second prerequisite for crediting an already registered source row.
    let has_raw_kill_subscription = kind == TaskObjectiveKind::Kill
        && player.task_state.source_kill_counts.contains_key(target);
    if matching.is_empty() && !has_raw_kill_subscription {
        return Ok(false);
    }

    let kill_value = if kind == TaskObjectiveKind::Kill {
        let value = source_kill_count(player, target)
            .checked_add(amount)
            .ok_or_else(|| anyhow::anyhow!("kill counter exhausted"))?;
        i32::try_from(value).map_err(|_| anyhow::anyhow!("kill count outside i32"))?;
        Some(value)
    } else {
        None
    };
    let revision = crate::task_state::next_revision(player)?;
    for id in matching {
        let objective = player.task_state.objectives.get_mut(&id).unwrap();
        let progress = kill_value.unwrap_or_else(|| objective.progress.saturating_add(amount));
        objective.progress = progress.min(objective.required);
        objective.complete = objective.progress >= objective.required;
        objective.revision = revision;
    }
    if let Some(value) = kill_value {
        let value_i32 = i32::try_from(value).expect("kill count validated before mutation");
        player
            .task_state
            .source_kill_counts
            .insert(target.to_string(), value);
        player.task_vars.insert(target.to_string(), value_i32);
    }
    Ok(true)
}

/// Remove typed-objective kill rows once no objective in the current active
/// task cycle/step owns them. A source-only row created by ResetKillNum has no
/// TaskObjectiveRecord by design and remains subscribed until DelKillNpc,
/// matching the selected server's four-slot `杀怪记录` lifecycle.
pub fn reconcile_source_kill_counters(player: &mut PlayerState) -> Result<bool> {
    let stale_targets: Vec<_> = player
        .task_state
        .source_kill_counts
        .keys()
        .filter(|target| {
            let has_typed_owner = player.task_state.objectives.values().any(|objective| {
                objective.kind == TaskObjectiveKind::Kill
                    && objective.target.as_str() == target.as_str()
            });
            has_typed_owner
                && !player.task_state.objectives.values().any(|objective| {
                    objective.kind == TaskObjectiveKind::Kill
                        && objective.target.as_str() == target.as_str()
                        && owner_is_active(player, objective)
                })
        })
        .cloned()
        .collect();
    if stale_targets.is_empty() {
        return Ok(false);
    }
    crate::task_state::next_revision(player)?;
    for target in stale_targets {
        player.task_state.source_kill_counts.remove(&target);
        player.task_vars.remove(&target);
    }
    Ok(true)
}

pub fn current_epoch_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

fn timer_elapsed_seconds(timer: &TaskPresentationTimer, now_epoch_seconds: i64) -> u32 {
    let elapsed = now_epoch_seconds
        .saturating_sub(timer.started_at_epoch_seconds)
        .max(0);
    u32::try_from(elapsed)
        .unwrap_or(u32::MAX)
        .min(timer.duration_seconds)
}

/// Reconcile every current timed-step subscription to authoritative wall
/// clock time on the global one-second session tick. Offline time therefore
/// remains observable after reconnect.
/// Called from the combat path: advance kill objectives for a given NPC type.
///
/// Also maintains the explicitly seeded legacy `kill_{npc}` task variable that
/// source task scripts use as a subscription marker (moved from the retired
/// `quest.rs`; semantics unchanged).
pub fn record_kill(npc_name: &str, player: &mut PlayerState) -> Result<bool> {
    let checkpoint = player.clone();
    let result = (|| {
        // The older normalized QuestCatalogue uses an explicitly seeded
        // `kill_{npc}` task variable as its subscription marker. Keep that
        // compatibility namespace separate from the selected server's
        // same-name `杀怪记录` counter owned by TaskObjective records.
        let legacy_key = format!("kill_{npc_name}");
        let legacy_value = player
            .task_vars
            .get(&legacy_key)
            .copied()
            .map(|value| {
                value
                    .checked_add(1)
                    .ok_or_else(|| anyhow::anyhow!("legacy kill count exhausted"))
            })
            .transpose()?;
        let objective_changed = advance(
            player,
            xlqy3_shared::models::TaskObjectiveKind::Kill,
            npc_name,
            1,
        )?;
        let legacy_changed = if let Some(value) = legacy_value {
            if objective_changed {
                // `advance` already assigned this gameplay event one task
                // revision; the compatibility projection joins that atomic
                // event instead of manufacturing another revision.
                player.task_vars.insert(legacy_key, value);
                true
            } else {
                crate::task_state::set_source_var(player, &legacy_key, value)?
            }
        } else {
            false
        };
        Ok(objective_changed || legacy_changed)
    })();
    if result.is_err() {
        *player = checkpoint;
    }
    result
}

pub fn advance_timers(player: &mut PlayerState, seconds: u32) -> Result<bool> {
    if seconds == 0 {
        return Ok(false);
    }
    advance_timers_at(player, current_epoch_seconds())
}

pub fn advance_timers_at(player: &mut PlayerState, now_epoch_seconds: i64) -> Result<bool> {
    let updates: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == TaskObjectiveKind::Timer
                && !objective.complete
                && owner_is_active(player, objective)
        })
        .filter_map(|(id, objective)| {
            let timer = player.task_state.presentation_timers.get(id)?;
            let progress = timer_elapsed_seconds(timer, now_epoch_seconds);
            (progress != objective.progress).then_some((id.clone(), progress))
        })
        .collect();
    if updates.is_empty() {
        return Ok(false);
    }
    let revision = crate::task_state::next_revision(player)?;
    for (id, progress) in updates {
        let objective = player.task_state.objectives.get_mut(&id).unwrap();
        objective.progress = progress;
        objective.complete = progress >= objective.required;
        objective.revision = revision;
    }
    Ok(true)
}

pub const PARTY_MEMBER_COUNT_TARGET: &str = "members";

/// Project the source server's `GetTeamNum` value into any current party
/// objective. A player outside a party has zero members, matching GameFunc.cpp.
pub fn reconcile_party_progress(player: &mut PlayerState, members: usize) -> Result<bool> {
    let members = u32::try_from(members).map_err(|_| anyhow::anyhow!("party size outside u32"))?;
    set_progress(
        player,
        TaskObjectiveKind::Party,
        PARTY_MEMBER_COUNT_TARGET,
        members,
    )
}

/// Replace current progress for non-accumulating events such as inventory,
/// party size, escort state, or an authoritative timer remainder.
pub fn set_progress(
    player: &mut PlayerState,
    kind: TaskObjectiveKind,
    target: &str,
    value: u32,
) -> Result<bool> {
    validate_text(target, "event target")?;
    let updates: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == kind
                && objective.target == target
                && owner_is_active(player, objective)
                && objective.progress != value.min(objective.required)
        })
        .map(|(id, _)| id.clone())
        .collect();
    if updates.is_empty() {
        return Ok(false);
    }
    let revision = crate::task_state::next_revision(player)?;
    for id in updates {
        let objective = player.task_state.objectives.get_mut(&id).unwrap();
        objective.progress = value.min(objective.required);
        objective.complete = objective.progress >= objective.required;
        objective.revision = revision;
    }
    Ok(true)
}

pub fn reconcile_item_progress(player: &mut PlayerState) -> Result<bool> {
    let updates: Vec<_> = player
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            objective.kind == TaskObjectiveKind::Item && owner_is_active(player, objective)
        })
        .filter_map(|(id, objective)| {
            let progress =
                source_requirement_progress(player, &objective.target).min(objective.required);
            (progress != objective.progress).then_some((id.clone(), progress))
        })
        .collect();
    if updates.is_empty() {
        return Ok(false);
    }
    let revision = crate::task_state::next_revision(player)?;
    for (id, progress) in updates {
        let objective = player.task_state.objectives.get_mut(&id).unwrap();
        objective.progress = progress;
        objective.complete = progress >= objective.required;
        objective.revision = revision;
    }
    Ok(true)
}

/// What the task window shows for an item: every stack of the backpack
/// together, as the scripts count, or else those of the quick bar.
pub fn inventory_count(player: &PlayerState, item_name: &str) -> u32 {
    let units = |slots: &xlqy3_shared::slot_pages::SlotPages| -> u32 {
        (slots.iter().flatten())
            .filter(|item| item.name == item_name)
            .map(|item| u32::from(item.quantity))
            .sum()
    };
    match units(&player.inventory.bag) {
        0 => units(&player.inventory.quick),
        carried => carried,
    }
}

/// Exact TaskLog.cpp requirement resolution: a nonzero same-name task
/// variable wins; only zero falls back to the current carried-item count.
pub fn source_requirement_progress(player: &PlayerState, name: &str) -> u32 {
    let variable = player.task_vars.get(name).copied().unwrap_or(0);
    if variable != 0 {
        u32::try_from(variable.max(0)).unwrap_or(0)
    } else {
        inventory_count(player, name)
    }
}

#[cfg(test)]
pub fn snapshot_records(player: &PlayerState) -> Vec<TaskObjectiveRecord> {
    snapshot_records_at(player, current_epoch_seconds())
}

pub fn snapshot_records_at(
    player: &PlayerState,
    now_epoch_seconds: i64,
) -> Vec<TaskObjectiveRecord> {
    player
        .task_state
        .objectives
        .values()
        .filter(|objective| owner_is_active(player, objective))
        .map(|objective| {
            let mut objective = objective.clone();
            if objective.kind == TaskObjectiveKind::Item && owner_is_active(player, &objective) {
                objective.progress =
                    source_requirement_progress(player, &objective.target).min(objective.required);
                objective.complete = objective.progress >= objective.required;
            } else if objective.kind == TaskObjectiveKind::Timer
                && owner_is_active(player, &objective)
            {
                if let Some(timer) = player.task_state.presentation_timers.get(&objective.id) {
                    objective.progress = timer_elapsed_seconds(timer, now_epoch_seconds);
                    objective.complete = objective.progress >= objective.required;
                }
            }
            objective
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_player(task: &str) -> PlayerState {
        let mut player = PlayerState::default();
        accept(&mut player, task);
        player
    }

    fn accept(player: &mut PlayerState, task: &str) {
        crate::task_state::offer(player, task, task, false).unwrap();
        let revision = player.task_state.records[task].revision;
        crate::task_state::apply_command(
            player,
            task,
            xlqy3_shared::models::TaskCommandKind::Accept,
            revision,
        )
        .unwrap();
    }

    #[test]
    fn source_filename_padding_does_not_split_the_task_lifecycle_identity() {
        assert_eq!(canonical_source_task_id("青炔火玉 "), "青炔火玉");
        assert_eq!(canonical_source_task_id("太公垂钓"), "太公垂钓");
    }

    #[test]
    fn production_qinghuo_definition_uses_the_executable_script_identity() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = TaskObjectiveCatalogue::load(&data).expect("source objective catalogue");
        assert_eq!(catalogue.completion_steps("青炔火玉"), Some(3));
        assert_eq!(catalogue.completion_steps("青炔火玉 "), None);
    }

    #[test]
    fn every_event_kind_updates_only_matching_active_owner() {
        let mut player = active_player("source-task");
        let kinds = [
            TaskObjectiveKind::Talk,
            TaskObjectiveKind::Item,
            TaskObjectiveKind::Kill,
            TaskObjectiveKind::Travel,
            TaskObjectiveKind::Interact,
            TaskObjectiveKind::Gather,
            TaskObjectiveKind::Timer,
            TaskObjectiveKind::Escort,
            TaskObjectiveKind::Party,
            TaskObjectiveKind::Scripted,
        ];
        for (index, kind) in kinds.into_iter().enumerate() {
            register(
                &mut player,
                "source-task",
                &format!("objective-{index}"),
                kind,
                &format!("target-{index}"),
                2,
                0,
            )
            .unwrap();
        }
        for (index, kind) in kinds.into_iter().enumerate() {
            assert!(advance(&mut player, kind, &format!("target-{index}"), 1).unwrap());
        }
        assert!(player
            .task_state
            .objectives
            .values()
            .all(|objective| objective.progress == 1));

        crate::task_state::fail(&mut player, "source-task", "fixture").unwrap();
        assert!(!advance(&mut player, TaskObjectiveKind::Talk, "target-0", 1).unwrap());
        assert_eq!(player.task_state.objectives["objective-0"].progress, 1);
    }

    #[test]
    fn source_kill_counter_requires_a_registered_raw_or_typed_subscription() {
        let mut player = active_player("hunt");
        assert!(!advance(&mut player, TaskObjectiveKind::Kill, "土豹", 1).unwrap());
        register_kill(&mut player, "hunt", "hunt:0:土豹", "土豹", 2, 0).unwrap();
        assert!(advance(&mut player, TaskObjectiveKind::Kill, "土豹", 1).unwrap());
        assert_eq!(source_kill_count(&player, "土豹"), 1);
        assert_eq!(player.task_vars["土豹"], 1);
        assert!(advance(&mut player, TaskObjectiveKind::Kill, "土豹", 5).unwrap());
        assert_eq!(source_kill_count(&player, "土豹"), 6);
        assert_eq!(player.task_state.objectives["hunt:0:土豹"].progress, 2);
        assert!(delete_kill_count(&mut player, "土豹").unwrap());
        assert!(!player.task_state.source_kill_counts.contains_key("土豹"));

        assert!(reset_kill_count(&mut player, "慧清的魔宠").unwrap());
        assert!(advance(&mut player, TaskObjectiveKind::Kill, "慧清的魔宠", 1,).unwrap());
        assert_eq!(source_kill_count(&player, "慧清的魔宠"), 1);
        assert_eq!(player.task_vars["慧清的魔宠"], 1);
        assert!(player
            .task_state
            .objectives
            .values()
            .all(|objective| { objective.target != "慧清的魔宠" }));
        assert!(!reconcile_source_kill_counters(&mut player).unwrap());
        assert_eq!(source_kill_count(&player, "慧清的魔宠"), 1);
        assert!(delete_kill_count(&mut player, "慧清的魔宠").unwrap());
        assert!(!advance(&mut player, TaskObjectiveKind::Kill, "慧清的魔宠", 1,).unwrap());
    }

    #[test]
    fn source_reset_keeps_the_subscription_and_rewinds_active_progress() {
        let mut player = active_player("hunt");
        register_kill(&mut player, "hunt", "hunt:狼", "野狼", 2, 1).unwrap();
        assert!(advance(&mut player, TaskObjectiveKind::Kill, "野狼", 2).unwrap());
        assert_eq!(source_kill_count(&player, "野狼"), 3);
        assert!(player.task_state.objectives["hunt:狼"].complete);

        assert!(reset_kill_count(&mut player, "野狼").unwrap());
        assert_eq!(player.task_state.source_kill_counts.get("野狼"), Some(&0));
        assert_eq!(player.task_vars.get("野狼"), Some(&0));
        let objective = &player.task_state.objectives["hunt:狼"];
        assert_eq!(objective.progress, 0);
        assert!(!objective.complete);
        assert!(!reset_kill_count(&mut player, "野狼").unwrap());

        let mut unowned = PlayerState::default();
        assert!(reset_kill_count(&mut unowned, "新目标").unwrap());
        assert_eq!(
            unowned.task_state.source_kill_counts.get("新目标"),
            Some(&0)
        );
        assert_eq!(unowned.task_vars.get("新目标"), Some(&0));
    }

    #[test]
    fn taihu_resets_before_task_activation_materialize_four_typed_kill_objectives() {
        const TASK: &str = "太湖妖怪";
        const TARGETS: [&str; 4] = ["虾将", "蛙魔", "蟾蜍妖", "蟹魔将"];
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = TaskObjectiveCatalogue::load(&data).expect("source objective catalogue");
        let mut player = PlayerState::default();

        // Original 慧明方丈 G_10 executes these resets before AddTaskLog.
        for target in TARGETS {
            assert!(reset_kill_count(&mut player, target).unwrap());
        }
        crate::task_state::activate_from_source(&mut player, TASK, TASK, 0, false)
            .expect("activate Taihu task after source resets");

        assert!(catalogue
            .materialize_registered_kill_requirements(&mut player)
            .expect("bind registered source counters"));
        let visible = snapshot_records(&player);
        assert_eq!(visible.len(), 4);
        for target in TARGETS {
            let objective = visible
                .iter()
                .find(|objective| objective.target == target)
                .unwrap_or_else(|| panic!("missing typed Taihu objective for {target}"));
            assert_eq!(objective.task_id, TASK);
            assert_eq!(objective.kind, TaskObjectiveKind::Kill);
            assert_eq!((objective.progress, objective.required), (0, 4));
            assert!(!objective.complete);
        }
    }

    #[test]
    fn item_requirement_uses_nonzero_task_variable_then_inventory_fallback() {
        let mut player = active_player("collect");
        player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 2,
            ..Default::default()
        });
        register(
            &mut player,
            "collect",
            "collect:herb",
            TaskObjectiveKind::Item,
            "药草",
            3,
            0,
        )
        .unwrap();
        assert!(reconcile_item_progress(&mut player).unwrap());
        assert_eq!(player.task_state.objectives["collect:herb"].progress, 2);

        player.task_vars.insert("药草".into(), 1);
        assert!(reconcile_item_progress(&mut player).unwrap());
        assert_eq!(player.task_state.objectives["collect:herb"].progress, 1);

        player.task_vars.insert("药草".into(), 0);
        assert!(reconcile_item_progress(&mut player).unwrap());
        assert_eq!(player.task_state.objectives["collect:herb"].progress, 2);

        player.inventory.bag[1] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 9,
            ..Default::default()
        });
        player.inventory.quick[0] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 7,
            ..Default::default()
        });
        assert_eq!(
            source_requirement_progress(&player, "药草"),
            11,
            "every carried stack counts, as in the scripts",
        );
        player.inventory.bag[0] = None;
        assert_eq!(source_requirement_progress(&player, "药草"), 9);
        player.inventory.bag[1] = None;
        assert_eq!(
            source_requirement_progress(&player, "药草"),
            7,
            "quick items are the source FindItem fallback after carry items",
        );

        player.task_vars.insert("药草".into(), -3);
        assert_eq!(
            source_requirement_progress(&player, "药草"),
            0,
            "a negative nonzero variable suppresses inventory fallback",
        );
    }

    #[test]
    fn step_and_cycle_binding_prevent_stale_progress() {
        let mut player = active_player("steps");
        register(
            &mut player,
            "steps",
            "old-step",
            TaskObjectiveKind::Travel,
            "杭州城",
            1,
            0,
        )
        .unwrap();
        crate::task_state::set_step(&mut player, "steps", 1).unwrap();
        assert!(!advance(&mut player, TaskObjectiveKind::Travel, "杭州城", 1).unwrap());
        assert_eq!(player.task_state.objectives["old-step"].progress, 0);
        assert!(snapshot_records(&player).is_empty());
    }

    #[test]
    fn a_completed_task_shows_its_terminal_section_not_the_last_step() {
        // Arrange: step 1 has text; the terminal 完成 value 2 has no section.
        let task = "【启缘篇】消灭害虫";
        let mut player = active_player(task);
        let mut catalogue = TaskObjectiveCatalogue::default();
        catalogue.tasks.insert(
            task.into(),
            SourceTask {
                id: task.into(),
                task_type: "新手任务".into(),
                hierarchy: Vec::new(),
                completion_steps: 2,
                steps: vec![SourceStep {
                    index: 1,
                    npc_names: vec!["严老汉".into()],
                    requirement_text: "帮助严老汉消灭花蝴蝶".into(),
                    description: "田里的庄稼正遭受虫害。".into(),
                    reward_text: "经验：根据等级奖励".into(),
                    ..Default::default()
                }],
            },
        );
        crate::task_state::set_source_log(&mut player, task, 1).unwrap();
        catalogue.sync_presentations(&mut player);
        crate::task_state::set_source_log(&mut player, task, 2).unwrap();
        crate::task_state::complete(&mut player, task).unwrap();

        // Act
        let changed = catalogue.sync_presentations(&mut player);

        // Assert: TaskLog.cpp:236-350 reads section `完成` = 2.
        assert!(changed);
        let record = &player.task_state.records[task];
        assert!(record.npc_names.is_empty());
        assert!(record.requirement_text.is_empty());
        assert!(record.description.is_empty());
        assert!(record.reward_text.is_empty());
    }

    /// The people of a task's step as the task window lists them.
    fn people_of(catalogue: &TaskObjectiveCatalogue, task: &str, step: i32) -> Vec<String> {
        catalogue.tasks[task]
            .steps
            .iter()
            .find(|row| row.index == step)
            .expect("a step")
            .npc_names
            .clone()
    }

    #[test]
    fn a_step_names_the_people_its_text_only_colours() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let catalogue = TaskObjectiveCatalogue::load(&data).unwrap();

        // Assert: neither script lists anybody.
        assert_eq!(people_of(&catalogue, "仙霞接人", 1), ["苦道人"]);
        assert_eq!(people_of(&catalogue, "魔海螳螂", 1), ["韩闯"]);
    }

    #[test]
    fn the_prologue_names_its_friend_unless_a_quest_would_hide_behind_it() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut catalogue = TaskObjectiveCatalogue::load(&data).unwrap();
        let nobody = SourceStep { index: 0, ..Default::default() };
        catalogue.tasks.get_mut("魔海螳螂").unwrap().steps = vec![nobody];
        let people = |others: &[&str]| {
            let mut player = active_player("序言");
            for other in others {
                accept(&mut player, other);
                // The scripts of 仙霞接人 begin with step 1.
                let record = player.task_state.records.get_mut(*other).unwrap();
                record.step = i32::from(*other == "仙霞接人");
            }

            // Act
            catalogue.sync_presentations(&mut player);
            player.task_state.records["序言"].npc_names.clone()
        };

        // Assert
        assert_eq!(people(&[]), ["韩闯"]);
        assert_eq!(people(&["仙霞接人"]), ["韩闯"], "names 苦道人 itself");
        assert!(people(&["仙霞接人", "魔海螳螂"]).is_empty(), "one names nobody");
    }

    #[test]
    fn the_prologue_is_sent_behind_what_there_is_to_do() {
        // Arrange
        let mut player = active_player("序言");
        accept(&mut player, "弦真之虑");
        accept(&mut player, "魔海螳螂");
        let mut records: Vec<_> = player.task_state.records.values().cloned().collect();

        // Act
        quest_people::prologue_last(&mut records);

        // Assert
        let order: Vec<&str> = records.iter().map(|record| record.id.as_str()).collect();
        assert_eq!(order, ["弦真之虑", "魔海螳螂", "序言"]);
    }

    #[test]
    fn explicit_kill_registration_survives_source_step_advance() {
        let mut player = active_player("【启缘篇】消灭害虫");
        let mut catalogue = TaskObjectiveCatalogue::default();
        catalogue.tasks.insert(
            "【启缘篇】消灭害虫".into(),
            SourceTask {
                id: "【启缘篇】消灭害虫".into(),
                task_type: "新手任务".into(),
                hierarchy: Vec::new(),
                completion_steps: 2,
                steps: vec![
                    SourceStep {
                        index: 0,
                        timer_seconds: 0,
                        requirements: vec![SourceRequirement {
                            id: "step-0-butterfly".into(),
                            name: "花蝴蝶".into(),
                            required: 20,
                        }],
                        ..Default::default()
                    },
                    SourceStep {
                        index: 1,
                        npc_names: vec!["严老汉".into()],
                        requirement_text: "帮助严老汉消灭花蝴蝶".into(),
                        description: "田里的庄稼正遭受虫害。".into(),
                        reward_text: "经验：根据等级奖励".into(),
                        timer_seconds: 0,
                        requirements: vec![SourceRequirement {
                            id: "step-1-butterfly".into(),
                            name: "花蝴蝶".into(),
                            required: 20,
                        }],
                        ..Default::default()
                    },
                ],
            },
        );

        assert!(catalogue
            .register_source_requirement(
                &mut player,
                "【启缘篇】消灭害虫",
                TaskObjectiveKind::Kill,
                "花蝴蝶",
                0,
            )
            .unwrap());
        crate::task_state::set_source_log(&mut player, "【启缘篇】消灭害虫", 1).unwrap();
        assert!(snapshot_records(&player).is_empty());

        assert!(catalogue.sync_presentations(&mut player));
        let record = &player.task_state.records["【启缘篇】消灭害虫"];
        assert_eq!(record.task_type, "新手任务");
        assert_eq!(record.npc_names, ["严老汉"]);
        assert_eq!(record.requirement_text, "帮助严老汉消灭花蝴蝶");
        assert_eq!(record.description, "田里的庄稼正遭受虫害。");
        assert_eq!(record.reward_text, "经验：根据等级奖励");

        assert!(catalogue.rebind_explicit_requirements(&mut player).unwrap());
        let visible = snapshot_records(&player);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "step-1-butterfly");
        assert_eq!(visible[0].kind, TaskObjectiveKind::Kill);
        assert_eq!(visible[0].target, "花蝴蝶");
        assert!(!player
            .task_state
            .objectives
            .contains_key("step-0-butterfly"));
    }

    #[test]
    fn compiled_liu_reward_script_declares_the_missing_ghost_kill_objective() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = TaskObjectiveCatalogue::load(&data).expect("source objective catalogue");
        let mut player = PlayerState::default();
        crate::task_state::activate_from_source(&mut player, "柳家大院", "柳家大院", 0, false)
            .expect("active liu courtyard");

        assert!(catalogue
            .register_source_requirement(
                &mut player,
                "柳家大院",
                TaskObjectiveKind::Kill,
                "鬼魂",
                0,
            )
            .expect("register source ghost tracker"));
        let objective = player
            .task_state
            .objectives
            .values()
            .find(|objective| objective.task_id == "柳家大院" && objective.target == "鬼魂")
            .expect("typed ghost objective");
        assert_eq!(
            (objective.required, objective.progress, objective.step),
            (1, 0, 0)
        );

        crate::task_state::set_source_log(&mut player, "柳家大院", 1)
            .expect("advance to ghost step");
        assert!(catalogue
            .rebind_explicit_requirements(&mut player)
            .expect("rebind source ghost objective"));
        let objective = snapshot_records(&player)
            .into_iter()
            .find(|objective| objective.task_id == "柳家大院" && objective.target == "鬼魂")
            .expect("visible ghost objective");
        assert_eq!(
            (objective.required, objective.progress, objective.step),
            (1, 0, 1)
        );
    }

    fn source_catalogue() -> (TaskObjectiveCatalogue, crate::task_ir::TaskIrCatalogue) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
        let catalogue = TaskObjectiveCatalogue::load_with_ir(&data, &ir).expect("objectives");
        (catalogue, ir)
    }

    /// `(step, required)` of every step of `task` that declares `target`.
    fn declarations(
        catalogue: &TaskObjectiveCatalogue,
        task: &str,
        target: &str,
    ) -> Vec<(i32, u32)> {
        catalogue.tasks[task]
            .steps
            .iter()
            .flat_map(|step| {
                step.requirements
                    .iter()
                    .filter(|requirement| requirement.name == target)
                    .map(|requirement| (step.index, requirement.required))
            })
            .collect()
    }

    #[test]
    fn scripted_kill_without_prose_is_declared_on_the_step_that_checks_it() {
        // Arrange: 文清奖励.txt is named after the NPC and no step of
        // 青炔火玉 mentions 火精; both steps of 前尘往事 mention 雷啸.
        let (catalogue, _) = source_catalogue();

        // Act
        let fire_spirit = declarations(&catalogue, "青炔火玉", "火精");
        let lei_xiao = declarations(&catalogue, "前尘往事", "雷啸");

        // Assert
        assert_eq!(fire_spirit, [(1, 1)]);
        assert_eq!(lei_xiao, [(1, 1)]);
    }

    #[test]
    fn kill_registered_before_its_task_starts_is_bound_once_the_task_is_active() {
        // Arrange: the woman has no 青炔火玉 record when 文清奖励.txt:16 runs.
        let (catalogue, _) = source_catalogue();
        let mut player = PlayerState::default();

        // Act: 文清奖励.txt:16-19, the snapshot pass, then one kill.
        let declared = catalogue
            .register_source_kill(&mut player, "青炔火玉", "火精", 0)
            .unwrap();
        crate::task_state::set_source_var(&mut player, "青炔火玉", 1).unwrap();
        crate::task_state::activate_from_source(&mut player, "青炔火玉", "青炔火玉", 0, false)
            .unwrap();
        crate::task_state::set_source_log(&mut player, "青炔火玉", 1).unwrap();
        catalogue
            .materialize_registered_kill_requirements(&mut player)
            .unwrap();
        record_kill("火精", &mut player).unwrap();

        // Assert
        assert!(declared);
        assert_eq!(source_kill_count(&player, "火精"), 1);
        let visible = snapshot_records(&player);
        assert_eq!(visible.len(), 1, "{visible:?}");
        assert_eq!(visible[0].kind, TaskObjectiveKind::Kill);
        assert_eq!((visible[0].step, visible[0].required), (1, 1));
        assert!(visible[0].complete);
    }

    #[test]
    fn kill_registered_for_the_follow_up_task_belongs_to_that_task() {
        // Arrange: 施老头的奖励.txt runs in the context of 鳞片的奥秘, whose
        // only step asks for 蟒蛇鳞, and opens the tracker of 消灭毒蛇.
        let (catalogue, _) = source_catalogue();
        let mut player = PlayerState::default();
        crate::task_state::activate_from_source(&mut player, "鳞片的奥秘", "鳞片的奥秘", 1, false)
            .unwrap();

        // Act
        for target in ["眼镜蛇", "蝮蛇", "竹叶青", "蟒蛇王"] {
            assert!(catalogue
                .register_source_kill(&mut player, "鳞片的奥秘", target, 0)
                .unwrap());
        }
        crate::task_state::activate_from_source(&mut player, "消灭毒蛇", "消灭毒蛇", 1, false)
            .unwrap();
        catalogue
            .materialize_registered_kill_requirements(&mut player)
            .unwrap();

        // Assert
        let mut visible = snapshot_records(&player)
            .into_iter()
            .map(|objective| (objective.task_id, objective.target, objective.required))
            .collect::<Vec<_>>();
        visible.sort_by_key(|(_, _, required)| *required);
        let snake = |name: &str, required| ("消灭毒蛇".to_string(), name.to_string(), required);
        assert_eq!(
            visible,
            [
                snake("蟒蛇王", 3),
                snake("竹叶青", 10),
                snake("蝮蛇", 20),
                snake("眼镜蛇", 30)
            ]
        );
    }

    #[test]
    fn undeclared_kill_target_stays_refused_before_and_after_the_task_starts() {
        // Arrange
        let (catalogue, _) = source_catalogue();
        let mut waiting = PlayerState::default();
        let mut started = active_player("青炔火玉");

        // Act
        let before = catalogue.register_source_kill(&mut waiting, "青炔火玉", "未声明怪物", 0);
        let after = catalogue.register_source_kill(&mut started, "青炔火玉", "未声明怪物", 0);
        let unknown_task = catalogue.register_source_kill(&mut waiting, "没有的任务", "火精", 0);

        // Assert
        assert!(!before.unwrap() && !after.unwrap() && !unknown_task.unwrap());
        assert!(waiting.task_state.source_kill_counts.is_empty());
        assert!(started.task_state.source_kill_counts.is_empty());
    }

    /// Every reward script a player can reach registers only declared kill
    /// targets. The exceptions are selected scripts nothing hands off to.
    #[test]
    fn every_reachable_kill_tracker_has_a_declared_objective() {
        // Arrange
        const UNCALLED: [&str; 9] = [
            "task\\旅行任务\\智斗的奖励.txt",
            "task\\杭州城\\消灭蝴蝶.txt",
            "task\\杭州城\\野狼.txt",
            "task\\江陵府\\十年生死两茫茫.txt",
            "task\\江陵府\\守护怪物.txt",
            "task\\江陵府\\心魔.txt",
            "task\\活动\\删除\\五子闯天关\\闯关打怪.txt",
            "task\\活动\\删除\\钟仙\\消灭魔鬼.txt",
            "task\\特殊任务\\赏金\\赏金奖励.txt",
        ];
        let (catalogue, ir) = source_catalogue();

        // Act
        let mut sites = 0usize;
        let mut undeclared = std::collections::BTreeMap::<&str, BTreeSet<&str>>::new();
        for script in &ir.server_scripts {
            let mut context = crate::task_ir::source_task_context(script);
            for instruction in script
                .instructions
                .iter()
                .filter(|instruction| instruction.source_vm_reachable)
            {
                let Some(argument) = instruction.arguments.first() else {
                    continue;
                };
                let name = argument.string().or_else(|| argument.variable());
                match (instruction.host_name.as_str(), name) {
                    ("AddTaskLog", Some(name)) => context = Some(name.to_string()),
                    ("SetKillNum" | "SetKillNpc", Some(target)) => {
                        sites += 1;
                        let declared = catalogue
                            .register_source_kill(
                                &mut PlayerState::default(),
                                context.as_deref().unwrap_or_default(),
                                target,
                                0,
                            )
                            .unwrap();
                        if !declared {
                            undeclared.entry(&script.id).or_default().insert(target);
                        }
                    }
                    _ => {}
                }
            }
        }
        let handed_off = ir
            .client_scripts
            .iter()
            .chain(&ir.server_scripts)
            .flat_map(|script| &script.instructions)
            .filter(|instruction| {
                instruction.source_vm_reachable && instruction.op == "script_handoff"
            })
            .map(|instruction| instruction.normalized_target.to_lowercase())
            .collect::<BTreeSet<_>>();

        // Assert
        assert!(sites > 300, "kill tracker scan found only {sites} sites");
        assert!(
            undeclared.keys().all(|id| UNCALLED.contains(id)),
            "undeclared kill targets: {undeclared:?}"
        );
        assert!(UNCALLED
            .iter()
            .all(|id| !handed_off.contains(&id.to_lowercase())));
    }

    /// The scripts, and so every save and snapshot, name tasks by `$Task`,
    /// which cannot carry the padding of a file name such as `青炔火玉 .txt`.
    #[test]
    fn no_loaded_task_identity_keeps_file_name_padding() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let raw = std::fs::read(data.join("tasks/task_objectives.json")).unwrap();
        let source: SourceCatalogue = serde_json::from_slice(&raw).unwrap();

        // Act
        let (catalogue, ir) = source_catalogue();
        let padded = source
            .tasks
            .iter()
            .map(|task| task.id.as_str())
            .filter(|id| id.trim() != *id)
            .collect::<Vec<_>>();

        // Assert
        assert_eq!(padded, ["青炔火玉 "]);
        assert!(catalogue.tasks.keys().all(|id| id.trim() == id));
        assert_eq!(ir.task_hierarchy("青炔火玉"), ["主线任务", "第一章"]);
    }

    #[test]
    fn explicit_kill_registration_can_precede_declared_source_step() {
        let mut player = active_player("月光宝盒");
        let mut catalogue = TaskObjectiveCatalogue::default();
        catalogue.tasks.insert(
            "月光宝盒".into(),
            SourceTask {
                id: "月光宝盒".into(),
                task_type: "【序篇】".into(),
                hierarchy: Vec::new(),
                completion_steps: 3,
                steps: vec![
                    SourceStep {
                        index: 0,
                        ..Default::default()
                    },
                    SourceStep {
                        index: 1,
                        requirements: vec![SourceRequirement {
                            id: "step-1-fire-toad".into(),
                            name: "守月火蟾精".into(),
                            required: 1,
                        }],
                        ..Default::default()
                    },
                ],
            },
        );

        assert!(catalogue
            .register_source_requirement(
                &mut player,
                "月光宝盒",
                TaskObjectiveKind::Kill,
                "守月火蟾精",
                0,
            )
            .unwrap());
        let provisional = snapshot_records(&player);
        assert_eq!(provisional.len(), 1);
        assert_eq!(provisional[0].step, 0);

        crate::task_state::set_source_log(&mut player, "月光宝盒", 1).unwrap();
        assert!(catalogue.rebind_explicit_requirements(&mut player).unwrap());
        let visible = snapshot_records(&player);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "step-1-fire-toad");
        assert_eq!(visible[0].kind, TaskObjectiveKind::Kill);
        assert_eq!(visible[0].target, "守月火蟾精");
    }

    #[test]
    fn kill_counters_are_raw_atomic_and_retired_between_steps() {
        let mut player = active_player("repeat-hunt");
        register_kill(
            &mut player,
            "repeat-hunt",
            "repeat-hunt:0:wolf",
            "野狼",
            2,
            7,
        )
        .unwrap();
        assert_eq!(source_kill_count(&player, "野狼"), 7);
        assert_eq!(
            player.task_state.objectives["repeat-hunt:0:wolf"].progress,
            2
        );

        set_kill_count(
            &mut player,
            "repeat-hunt",
            "repeat-hunt:0:wolf",
            "野狼",
            u32::MAX,
            i32::MAX as u32,
        )
        .unwrap();
        let checkpoint = player.clone();
        assert!(advance(&mut player, TaskObjectiveKind::Kill, "野狼", 1).is_err());
        assert_eq!(
            serde_json::to_value(&player).unwrap(),
            serde_json::to_value(&checkpoint).unwrap(),
            "overflow must not partially mutate state"
        );

        crate::task_state::set_step(&mut player, "repeat-hunt", 1).unwrap();
        assert!(reconcile_source_kill_counters(&mut player).unwrap());
        assert_eq!(source_kill_count(&player, "野狼"), 0);
        assert!(!player.task_vars.contains_key("野狼"));
        assert!(player
            .task_state
            .objectives
            .contains_key("repeat-hunt:0:wolf"));
    }

    #[test]
    fn explicit_source_timers_and_party_rosters_use_authoritative_events() {
        let mut player = active_player("timed-party");
        let mut catalogue = TaskObjectiveCatalogue::default();
        catalogue.tasks.insert(
            "timed-party".into(),
            SourceTask {
                id: "timed-party".into(),
                completion_steps: 1,
                steps: vec![SourceStep {
                    index: 0,
                    timer_seconds: 3,
                    requirements: vec![],
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        assert!(catalogue
            .materialize_timer_requirements_at(&mut player, 100)
            .unwrap());
        assert!(!catalogue
            .materialize_timer_requirements_at(&mut player, 100)
            .unwrap());
        let durable = &player.task_state.presentation_timers["source-timer:timed-party:0"];
        assert_eq!(
            (
                durable.started_at_epoch_seconds,
                durable.deadline_epoch_seconds,
                durable.source_key.as_str(),
                durable.reliability_deviation,
            ),
            (100, 103, "", true),
        );
        assert!(advance_timers_at(&mut player, 102).unwrap());
        let timer = &player.task_state.objectives["source-timer:timed-party:0"];
        assert_eq!(
            (timer.progress, timer.required, timer.complete),
            (2, 3, false)
        );
        assert!(advance_timers_at(&mut player, 103).unwrap());
        assert!(player.task_state.objectives["source-timer:timed-party:0"].complete);
        assert!(!advance_timers_at(&mut player, 104).unwrap());

        assert!(catalogue
            .start_timer_at(&mut player, "timed-party", 0, "t", 200)
            .unwrap());
        assert_eq!(
            player.task_state.presentation_timers["source-timer:timed-party:0"]
                .deadline_epoch_seconds,
            203,
        );
        assert!(!player.task_state.objectives["source-timer:timed-party:0"].complete);
        assert!(matches!(
            crate::task_state::snapshot_at(&player, &crate::world::test_game_data(), 201),
            xlqy3_shared::models::S2cMsg::TaskSnapshot {
                server_time_epoch_seconds: 201,
                ref timers,
                ref objectives,
                ..
            } if timers.len() == 1
                && timers[0].source_key == "t"
                && timers[0].reliability_deviation
                && objectives
                    .iter()
                    .find(|objective| objective.id == "source-timer:timed-party:0")
                    .is_some_and(|objective| objective.progress == 1 && !objective.complete)
        ));

        register(
            &mut player,
            "timed-party",
            "party-members",
            TaskObjectiveKind::Party,
            PARTY_MEMBER_COUNT_TARGET,
            2,
            0,
        )
        .unwrap();
        assert!(reconcile_party_progress(&mut player, 1).unwrap());
        assert_eq!(player.task_state.objectives["party-members"].progress, 1);
        assert!(reconcile_party_progress(&mut player, 2).unwrap());
        assert!(player.task_state.objectives["party-members"].complete);
    }
}

#[cfg(test)]
mod record_kill_tests {
    use super::*;
    use xlqy3_shared::models::TaskCommandKind;

    fn make_player() -> PlayerState {
        let mut p = PlayerState::default();
        p.name = "TestPlayer".into();
        p.level = 5;
        p.exp = 0;
        p
    }

    #[test]
    fn record_kill_increments_counter() {
        let mut player = make_player();
        assert!(!record_kill("土豹", &mut player).unwrap());
        crate::task_state::offer(&mut player, "hunt", "hunt", false).unwrap();
        let revision = player.task_state.records["hunt"].revision;
        crate::task_state::apply_command(&mut player, "hunt", TaskCommandKind::Accept, revision)
            .unwrap();
        register_kill(&mut player, "hunt", "hunt:土豹", "土豹", 3, 0).unwrap();
        record_kill("土豹", &mut player).unwrap();
        record_kill("土豹", &mut player).unwrap();
        assert_eq!(player.task_vars.get("土豹").copied(), Some(2));
        assert_eq!(source_kill_count(&player, "土豹"), 2);
    }

    #[test]
    fn record_kill_preserves_the_explicit_legacy_quest_subscription() {
        let mut player = make_player();
        player.task_vars.insert("kill_山鸡".into(), 0);
        let revision = player.task_state.transition_seq;
        assert!(record_kill("山鸡", &mut player).unwrap());
        assert_eq!(player.task_vars.get("kill_山鸡"), Some(&1));
        assert_eq!(player.task_state.transition_seq, revision + 1);
        assert!(!player.task_state.source_kill_counts.contains_key("山鸡"));

        assert!(!record_kill("未订阅怪物", &mut player).unwrap());
        assert!(!player.task_vars.contains_key("kill_未订阅怪物"));
    }

    fn load_from_json_with_ir(
        data_root: &Path,
        task_ir: &crate::task_ir::TaskIrCatalogue,
    ) -> Result<TaskObjectiveCatalogue> {
        let path = data_root.join("tasks/task_objectives.json");
        let raw = std::fs::read(&path)?;
        let source: SourceCatalogue = serde_json::from_slice(&raw)?;
        assert_eq!(source.schema_version, 1);
        assert_eq!(source.contract.authority, "server");
        assert!(source.contract.requirement_count_field.contains("cardinality"));
        assert!(source.contract.progress_resolution.contains("inventory count"));
        assert_eq!(source.summary.task_count, source.tasks.len());
        let mut tasks = HashMap::with_capacity(source.tasks.len());
        let mut step_count = 0usize;
        let mut requirement_count = 0usize;
        for mut task in source.tasks {
            task.id = canonical_source_task_id(&task.id).to_string();
            task.hierarchy = task_ir.task_hierarchy(&task.id).to_vec();
            step_count += task.steps.len();
            for step in &task.steps {
                requirement_count += step.requirements.len();
            }
            tasks.insert(task.id.clone(), task);
        }
        assert_eq!(step_count, source.summary.step_count);
        assert_eq!(requirement_count, source.summary.requirement_count);
        requirement_count += derive_scripted_kill_requirements(&mut tasks, task_ir)?;
        let kill_owners = derive_kill_owners(&tasks, task_ir);
        let prologue_people =
            quest_people::complete(&mut tasks, placements_from_json(data_root)?);
        Ok(TaskObjectiveCatalogue {
            tasks,
            kill_owners,
            script_quests: shared_counts::script_quests(task_ir),
            prologue_people,
            step_count,
            requirement_count,
        })
    }

    #[test]
    fn scripts_fbs_task_objectives_match_legacy_json_exactly() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("load scripts.fbs");
        let from_fbs =
            TaskObjectiveCatalogue::load_with_ir(&data, &ir).expect("objectives from scripts.fbs");
        let from_json =
            load_from_json_with_ir(&data, &ir).expect("objectives from legacy json");
        assert_eq!(from_fbs, from_json);
    }
}
