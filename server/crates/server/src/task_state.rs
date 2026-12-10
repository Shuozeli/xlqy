//! Durable TASK-003 lifecycle ledger and selected-source compatibility layer.
//!
//! The Windows server stores integer namespaces named `任务变量` and
//! `任务记录`. Those values remain lossless in `PlayerState`; this module adds
//! explicit offer/accept/terminal transitions, optimistic record revisions,
//! migration, and deterministic client snapshots without inventing browser
//! authority.

use anyhow::{bail, Result};
use xlqy3_shared::models::{
    PlayerState, S2cMsg, TaskCommandKind, TaskLifecycleRecord, TaskLifecycleStatus,
    TaskObjectiveKind, TaskPresentationTimer,
};

pub const TASK_STATE_SCHEMA_VERSION: u8 = 5;

const SOURCE_TASK_LOG_SECTION: &str = "任务记录";
const SOURCE_TASK_VARIABLE_SECTION: &str = "任务变量";
const SOURCE_KILL_SECTION: &str = "杀怪记录";
const SOURCE_DAILY_SECTION: &str = "Day";
const LEGACY_TASK_VALUE_PREFIX: &str = "source_task_value:";

fn validate_id(task_id: &str) -> Result<()> {
    if task_id.is_empty() || task_id.len() > 160 || task_id.chars().any(char::is_control) {
        bail!("invalid task identity");
    }
    Ok(())
}

fn write_source_log_value(player: &mut PlayerState, task_id: &str, value: i32) {
    let was_present = player.quests.task_state.source_logs.contains_key(task_id);
    if !was_present {
        player
            .quests
            .task_state
            .source_log_order
            .retain(|name| name != task_id);
        player
            .quests
            .task_state
            .source_log_order
            .push(task_id.to_string());
    } else if !player
        .quests
        .task_state
        .source_log_order
        .iter()
        .any(|name| name == task_id)
    {
        player
            .quests
            .task_state
            .source_log_order
            .push(task_id.to_string());
    }
    player
        .quests
        .task_state
        .source_logs
        .insert(task_id.to_string(), value);
}

fn erase_source_log_value(player: &mut PlayerState, task_id: &str) -> bool {
    let removed = player
        .quests
        .task_state
        .source_logs
        .remove(task_id)
        .is_some();
    player
        .quests
        .task_state
        .source_log_order
        .retain(|name| name != task_id);
    removed
}

fn clear_source_log_values(player: &mut PlayerState) {
    player.quests.task_state.source_logs.clear();
    player.quests.task_state.source_log_order.clear();
}

pub(crate) fn next_revision(player: &mut PlayerState) -> Result<u64> {
    player.quests.task_state.transition_seq = player
        .quests
        .task_state
        .transition_seq
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("task transition sequence exhausted"))?;
    Ok(player.quests.task_state.transition_seq)
}

fn require_revision(record: &TaskLifecycleRecord, expected_revision: u64) -> Result<()> {
    if record.revision != expected_revision {
        bail!(
            "stale task revision: expected {}, current {}",
            expected_revision,
            record.revision
        );
    }
    Ok(())
}

fn transition(
    player: &mut PlayerState,
    task_id: &str,
    expected_revision: u64,
    from: TaskLifecycleStatus,
    to: TaskLifecycleStatus,
) -> Result<()> {
    validate_id(task_id)?;
    let record = player
        .quests
        .task_state
        .records
        .get(task_id)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    require_revision(record, expected_revision)?;
    if record.status != from {
        bail!("invalid task transition {:?} -> {:?}", record.status, to);
    }
    let revision = next_revision(player)?;
    let record = player.quests.task_state.records.get_mut(task_id).unwrap();
    record.status = to;
    record.revision = revision;
    if to != TaskLifecycleStatus::Failed {
        record.failure_reason.clear();
    }
    Ok(())
}

pub fn migrate_player(player: &mut PlayerState) -> Result<bool> {
    if player.quests.task_state.schema_version > TASK_STATE_SCHEMA_VERSION {
        bail!(
            "unsupported task-state schema {}",
            player.quests.task_state.schema_version
        );
    }
    if player.quests.task_state.transition_seq == u64::MAX {
        bail!("task transition sequence is exhausted");
    }
    let mut changed = player
        .quests
        .task_state
        .migrate_legacy(&player.quests.task_vars, &player.quests.task_log);
    // Death-script support originally flattened arbitrary m_TaskVar sections
    // into the public 任务变量 map. Lift those internal compatibility keys into
    // the sectioned store once and remove the synthetic names from snapshots.
    let legacy_values: Vec<_> = player
        .quests
        .task_vars
        .iter()
        .filter_map(|(name, value)| {
            name.strip_prefix(LEGACY_TASK_VALUE_PREFIX)
                .and_then(|rest| rest.split_once(':'))
                .map(|(section, key)| (name.clone(), section.to_string(), key.to_string(), *value))
        })
        .collect();
    for (legacy_name, section, key, value) in legacy_values {
        validate_source_value_part(&section, "section")?;
        validate_source_value_part(&key, "key")?;
        if !is_canonical_source_section(&section) {
            player
                .quests
                .task_state
                .source_values
                .entry(section)
                .or_default()
                .entry(key)
                .or_insert(value);
        }
        player.quests.task_vars.remove(&legacy_name);
        changed = true;
    }
    if player.quests.task_state.schema_version != TASK_STATE_SCHEMA_VERSION {
        bail!(
            "unsupported task-state schema {}",
            player.quests.task_state.schema_version
        );
    }
    for (key, record) in &player.quests.task_state.records {
        validate_id(key)?;
        if record.id != *key {
            bail!("task record identity does not match its ledger key");
        }
        if record.status == TaskLifecycleStatus::Unspecified
            || record.cycle == 0
            || record.revision == 0
            || record.revision > player.quests.task_state.transition_seq
        {
            bail!("invalid durable task record '{key}'");
        }
    }
    for key in player.quests.task_state.source_logs.keys() {
        validate_id(key)?;
    }
    let mut ordered_source_logs = std::collections::BTreeSet::new();
    for key in &player.quests.task_state.source_log_order {
        validate_id(key)?;
        if !player.quests.task_state.source_logs.contains_key(key)
            || !ordered_source_logs.insert(key.as_str())
        {
            bail!("invalid durable task-log insertion order");
        }
    }
    if ordered_source_logs.len() != player.quests.task_state.source_logs.len() {
        bail!("task-log insertion order does not cover the source namespace");
    }
    for (key, timer) in &player.quests.task_state.presentation_timers {
        validate_id(key)?;
        validate_id(&timer.id)?;
        validate_id(&timer.task_id)?;
        if timer.id != *key
            || timer.cycle == 0
            || timer.duration_seconds == 0
            || timer.revision == 0
            || timer.revision > player.quests.task_state.transition_seq
            || timer.deadline_epoch_seconds
                != timer
                    .started_at_epoch_seconds
                    .checked_add(i64::from(timer.duration_seconds))
                    .ok_or_else(|| anyhow::anyhow!("task timer deadline overflow"))?
        {
            bail!("invalid durable task presentation timer '{key}'");
        }
        let objective = player
            .quests
            .task_state
            .objectives
            .get(key)
            .ok_or_else(|| anyhow::anyhow!("task timer has no matching objective"))?;
        if objective.task_id != timer.task_id
            || objective.cycle != timer.cycle
            || objective.step != timer.step
            || objective.kind != TaskObjectiveKind::Timer
            || objective.required != timer.duration_seconds
        {
            bail!("task timer does not match its objective");
        }
    }
    for (key, objective) in &player.quests.task_state.objectives {
        validate_id(key)?;
        validate_id(&objective.task_id)?;
        validate_id(&objective.target)?;
        if objective.id != *key
            || objective.kind == TaskObjectiveKind::Unspecified
            || objective.cycle == 0
            || objective.required == 0
            || objective.progress > objective.required
            || objective.complete != (objective.progress >= objective.required)
            || objective.revision == 0
            || objective.revision > player.quests.task_state.transition_seq
            || !player
                .quests
                .task_state
                .records
                .contains_key(&objective.task_id)
        {
            bail!("invalid durable task objective '{key}'");
        }
    }
    for (key, value) in &player.quests.task_state.source_kill_counts {
        validate_id(key)?;
        if *value > i32::MAX as u32 {
            bail!("source kill count is outside the selected-server integer range");
        }
    }
    for (section, values) in &player.quests.task_state.source_values {
        validate_source_value_part(section, "section")?;
        if is_canonical_source_section(section) || values.is_empty() {
            bail!("invalid custom source task-value section");
        }
        for key in values.keys() {
            validate_source_value_part(key, "key")?;
        }
    }
    Ok(changed)
}

fn validate_source_value_part(value: &str, label: &str) -> Result<()> {
    // Empty strings are observable for the selected scripts whose unquoted
    // GetParamStr calls scan to NUL. The Windows store accepts that call; keep
    // it isolated in the custom namespace while rejecting unsafe text.
    if value.len() > 160 || value.chars().any(char::is_control) {
        bail!("invalid source task-value {label}");
    }
    Ok(())
}

fn is_canonical_source_section(section: &str) -> bool {
    matches!(
        section,
        SOURCE_TASK_LOG_SECTION | SOURCE_TASK_VARIABLE_SECTION | SOURCE_KILL_SECTION
    )
}

pub fn offer(
    player: &mut PlayerState,
    task_id: &str,
    title: &str,
    repeatable: bool,
) -> Result<bool> {
    validate_id(task_id)?;
    if let Some(record) = player.quests.task_state.records.get(task_id) {
        if matches!(
            record.status,
            TaskLifecycleStatus::Offered | TaskLifecycleStatus::Active
        ) {
            return Ok(false);
        }
        if record.status == TaskLifecycleStatus::Completed {
            bail!("completed task requires an explicit repeat transition");
        }
    }
    let revision = next_revision(player)?;
    let old = player.quests.task_state.records.remove(task_id);
    let cycle = old.as_ref().map_or(1, |record| record.cycle.max(1));
    let completion_count = old.as_ref().map_or(0, |record| record.completion_count);
    player.quests.task_state.records.insert(
        task_id.to_string(),
        TaskLifecycleRecord {
            id: task_id.to_string(),
            title: if title.is_empty() { task_id } else { title }.to_string(),
            status: TaskLifecycleStatus::Offered,
            step: 0,
            cycle,
            completion_count,
            repeatable,
            failure_reason: String::new(),
            revision,
            ..TaskLifecycleRecord::default()
        },
    );
    Ok(true)
}

pub fn apply_command(
    player: &mut PlayerState,
    task_id: &str,
    kind: TaskCommandKind,
    expected_revision: u64,
) -> Result<()> {
    match kind {
        TaskCommandKind::Accept => transition(
            player,
            task_id,
            expected_revision,
            TaskLifecycleStatus::Offered,
            TaskLifecycleStatus::Active,
        ),
        TaskCommandKind::Decline => transition(
            player,
            task_id,
            expected_revision,
            TaskLifecycleStatus::Offered,
            TaskLifecycleStatus::Declined,
        ),
        TaskCommandKind::Abandon => {
            transition(
                player,
                task_id,
                expected_revision,
                TaskLifecycleStatus::Active,
                TaskLifecycleStatus::Abandoned,
            )?;
            // The selected client removes `任务记录` when a task is discarded
            // so a later offer does not inherit the abandoned attempt's step.
            erase_source_log_value(player, task_id);
            Ok(())
        }
        TaskCommandKind::Repeat => repeat(player, task_id, expected_revision),
        TaskCommandKind::Reset => {
            bail!("source task reset requires an allowlisted server runtime")
        }
        TaskCommandKind::Hint => {
            bail!("source task hint requires its authoritative script capability")
        }
        TaskCommandKind::Unspecified => bail!("unspecified task command"),
    }
}

pub fn repeat(player: &mut PlayerState, task_id: &str, expected_revision: u64) -> Result<()> {
    validate_id(task_id)?;
    let record = player
        .quests
        .task_state
        .records
        .get(task_id)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    require_revision(record, expected_revision)?;
    if record.status != TaskLifecycleStatus::Completed || !record.repeatable {
        bail!("task is not a completed repeatable task");
    }
    let next_cycle = record
        .cycle
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("task cycle counter exhausted"))?;
    let revision = next_revision(player)?;
    let record = player.quests.task_state.records.get_mut(task_id).unwrap();
    record.status = TaskLifecycleStatus::Offered;
    record.step = 0;
    record.cycle = next_cycle;
    record.failure_reason.clear();
    record.revision = revision;
    erase_source_log_value(player, task_id);
    Ok(())
}

pub fn set_step(player: &mut PlayerState, task_id: &str, step: i32) -> Result<()> {
    validate_id(task_id)?;
    let status = player
        .quests
        .task_state
        .records
        .get(task_id)
        .map(|record| record.status)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    if status != TaskLifecycleStatus::Active {
        bail!("only an active task can advance");
    }
    let step = step.max(0);
    if player.quests.task_state.records[task_id].step == step
        && player.quests.task_state.source_logs.get(task_id) == Some(&step)
    {
        return Ok(());
    }
    let revision = next_revision(player)?;
    let record = player.quests.task_state.records.get_mut(task_id).unwrap();
    record.step = step;
    record.revision = revision;
    write_source_log_value(player, task_id, step);
    Ok(())
}

pub fn complete(player: &mut PlayerState, task_id: &str) -> Result<()> {
    validate_id(task_id)?;
    let status = player
        .quests
        .task_state
        .records
        .get(task_id)
        .map(|record| record.status)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    if status != TaskLifecycleStatus::Active {
        bail!("only an active task can complete");
    }
    let next_completion_count = player.quests.task_state.records[task_id]
        .completion_count
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("task completion counter exhausted"))?;
    let revision = next_revision(player)?;
    let record = player.quests.task_state.records.get_mut(task_id).unwrap();
    record.status = TaskLifecycleStatus::Completed;
    record.completion_count = next_completion_count;
    record.failure_reason.clear();
    record.revision = revision;
    if !record.repeatable && !player.quests.task_log.iter().any(|entry| entry == task_id) {
        player.quests.task_log.push(task_id.to_string());
    }
    Ok(())
}

#[cfg(test)]
pub fn fail(player: &mut PlayerState, task_id: &str, reason: &str) -> Result<()> {
    validate_id(task_id)?;
    let status = player
        .quests
        .task_state
        .records
        .get(task_id)
        .map(|record| record.status)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    if status != TaskLifecycleStatus::Active {
        bail!("only an active task can fail");
    }
    let revision = next_revision(player)?;
    let record = player.quests.task_state.records.get_mut(task_id).unwrap();
    record.status = TaskLifecycleStatus::Failed;
    record.failure_reason = reason.chars().take(160).collect();
    record.revision = revision;
    Ok(())
}

/// Source scripts often create the first integer log in the same operation
/// that accepts a task. This helper records that exact value while making the
/// normalized offer/accept transition explicit in one server transaction.
pub fn activate_from_source(
    player: &mut PlayerState,
    task_id: &str,
    title: &str,
    step: i32,
    repeatable: bool,
) -> Result<()> {
    validate_id(task_id)?;
    if !player.quests.task_state.records.contains_key(task_id)
        || !matches!(
            player.quests.task_state.records[task_id].status,
            TaskLifecycleStatus::Offered | TaskLifecycleStatus::Active
        )
    {
        offer(player, task_id, title, repeatable)?;
    }
    if player.quests.task_state.records[task_id].status == TaskLifecycleStatus::Offered {
        let revision = player.quests.task_state.records[task_id].revision;
        apply_command(player, task_id, TaskCommandKind::Accept, revision)?;
    }
    if player.quests.task_state.records[task_id].status != TaskLifecycleStatus::Active {
        bail!("source log cannot activate a terminal task implicitly");
    }
    set_step(player, task_id, step)
}

/// Validate the selected task leaf before its server-owned reset script runs.
///
/// The browser contributes only an exact task ID and the revision it rendered.
/// Completion is rechecked against the source log and selected definition so
/// a forged, stale, terminal, or no-longer-visible leaf cannot reach the VM.
pub fn validate_source_reset(
    player: &PlayerState,
    task_id: &str,
    expected_revision: u64,
    completion_steps: i32,
) -> Result<()> {
    validate_id(task_id)?;
    if completion_steps <= 0 {
        bail!("task reset has no valid completion threshold");
    }
    let record = player
        .quests
        .task_state
        .records
        .get(task_id)
        .ok_or_else(|| anyhow::anyhow!("unknown task"))?;
    require_revision(record, expected_revision)?;
    if record.status != TaskLifecycleStatus::Active {
        bail!("only an active task can be reset");
    }
    let step = player
        .quests
        .task_state
        .source_logs
        .get(task_id)
        .copied()
        .ok_or_else(|| anyhow::anyhow!("task reset leaf is not in the source log"))?;
    if step >= completion_steps {
        bail!("completed task cannot be reset");
    }
    Ok(())
}

/// Reconcile the normalized lifecycle overlay after one compiled reset script
/// has removed its exact source-log keys.
///
/// Reset scripts can delete whole chains, not only the selected leaf. Every
/// removed log becomes abandoned and loses its stale objective/timer
/// subscriptions. The source script itself remains responsible for its exact
/// task-variable, item, kill-count, and effect mutations.
pub fn finalize_source_reset(
    player: &mut PlayerState,
    selected_task_id: &str,
    source_log_order_before: &[String],
) -> Result<Vec<String>> {
    validate_id(selected_task_id)?;
    let removed = source_log_order_before
        .iter()
        .filter(|task_id| !player.quests.task_state.source_logs.contains_key(*task_id))
        .cloned()
        .collect::<Vec<_>>();
    if !removed.iter().any(|task_id| task_id == selected_task_id) {
        bail!("reset script did not delete the selected task log");
    }
    let removed_set = removed
        .iter()
        .map(String::as_str)
        .collect::<std::collections::HashSet<_>>();

    player
        .quests
        .task_log
        .retain(|task_id| !removed_set.contains(task_id.as_str()));
    player
        .quests
        .task_state
        .objectives
        .retain(|_, objective| !removed_set.contains(objective.task_id.as_str()));
    player
        .quests
        .task_state
        .presentation_timers
        .retain(|_, timer| !removed_set.contains(timer.task_id.as_str()));

    for task_id in &removed {
        let Some(record) = player.quests.task_state.records.get(task_id) else {
            continue;
        };
        let needs_transition = record.status != TaskLifecycleStatus::Abandoned
            || record.step != 0
            || !record.failure_reason.is_empty();
        if !needs_transition {
            continue;
        }
        let revision = next_revision(player)?;
        let record = player
            .quests
            .task_state
            .records
            .get_mut(task_id)
            .expect("selected reset lifecycle record");
        record.status = TaskLifecycleStatus::Abandoned;
        record.step = 0;
        record.failure_reason.clear();
        record.revision = revision;
    }
    Ok(removed)
}

pub fn source_log(player: &PlayerState, task_id: &str) -> i32 {
    player
        .quests
        .task_state
        .source_logs
        .get(task_id)
        .copied()
        .unwrap_or(0)
}

/// Exact selected-server `SetTaskLog` namespace write. If the corresponding
/// normalized task is active, the same atomic transition also advances its
/// visible step; terminal meaning still requires `complete`, `fail`, etc.
pub fn set_source_log(player: &mut PlayerState, task_id: &str, value: i32) -> Result<bool> {
    validate_id(task_id)?;
    if player.quests.task_state.source_logs.get(task_id) == Some(&value) {
        return Ok(false);
    }
    let revision = next_revision(player)?;
    write_source_log_value(player, task_id, value);
    if let Some(record) = player.quests.task_state.records.get_mut(task_id) {
        if record.status == TaskLifecycleStatus::Active {
            record.step = value.max(0);
            record.revision = revision;
        }
    }
    Ok(true)
}

/// Exact selected-server `DeleTaskLog` erase. Lifecycle reopening is kept a
/// separate explicit transition so deleting one raw integer cannot silently
/// turn a completed or failed task back into an active task.
pub fn delete_source_log(player: &mut PlayerState, task_id: &str) -> Result<bool> {
    validate_id(task_id)?;
    if !player.quests.task_state.source_logs.contains_key(task_id) {
        return Ok(false);
    }
    next_revision(player)?;
    erase_source_log_value(player, task_id);
    Ok(true)
}

pub fn set_source_var(player: &mut PlayerState, name: &str, value: i32) -> Result<bool> {
    validate_id(name)?;
    if player.quests.task_vars.get(name) == Some(&value)
        && !player.quests.task_strings.contains_key(name)
    {
        return Ok(false);
    }
    next_revision(player)?;
    player.quests.task_vars.insert(name.to_string(), value);
    player.quests.task_strings.remove(name);
    Ok(true)
}

pub fn set_source_string(player: &mut PlayerState, name: &str, value: String) -> Result<bool> {
    validate_id(name)?;
    if player.quests.task_strings.get(name) == Some(&value)
        && !player.quests.task_vars.contains_key(name)
    {
        return Ok(false);
    }
    next_revision(player)?;
    player.quests.task_vars.remove(name);
    player.quests.task_strings.insert(name.to_string(), value);
    Ok(true)
}

pub fn delete_source_var(player: &mut PlayerState, name: &str) -> Result<bool> {
    validate_id(name)?;
    if !player.quests.task_vars.contains_key(name) && !player.quests.task_strings.contains_key(name)
    {
        return Ok(false);
    }
    next_revision(player)?;
    player.quests.task_vars.remove(name);
    player.quests.task_strings.remove(name);
    Ok(true)
}

pub fn adjust_source_var(
    player: &mut PlayerState,
    name: &str,
    delta: i32,
    clamp_zero: bool,
) -> Result<i32> {
    validate_id(name)?;
    let current = player.quests.task_vars.get(name).copied().unwrap_or(0);
    let mut value = current
        .checked_add(delta)
        .ok_or_else(|| anyhow::anyhow!("task variable integer overflow"))?;
    if clamp_zero {
        value = value.max(0);
    }
    set_source_var(player, name, value)?;
    Ok(value)
}

/// Exact integer lookup over the selected server's sectioned `m_TaskVar`
/// store. Canonical namespaces share the same durable structures as their
/// dedicated host APIs; only other sections live in `source_values`.
pub fn source_value(player: &PlayerState, section: &str, key: &str) -> i32 {
    match section {
        SOURCE_TASK_LOG_SECTION => source_log(player, key),
        SOURCE_TASK_VARIABLE_SECTION => player.quests.task_vars.get(key).copied().unwrap_or(0),
        SOURCE_KILL_SECTION => i32::try_from(
            player
                .quests
                .task_state
                .source_kill_counts
                .get(key)
                .copied()
                .unwrap_or(0),
        )
        .expect("loaded source kill counts fit the selected-server integer"),
        _ => player
            .quests
            .task_state
            .source_values
            .get(section)
            .and_then(|values| values.get(key))
            .copied()
            .unwrap_or(0),
    }
}

pub fn set_source_value(
    player: &mut PlayerState,
    section: &str,
    key: &str,
    value: i32,
) -> Result<bool> {
    validate_source_value_part(section, "section")?;
    validate_source_value_part(key, "key")?;
    match section {
        SOURCE_TASK_LOG_SECTION => {
            validate_id(key)?;
            set_source_log(player, key, value)
        }
        SOURCE_TASK_VARIABLE_SECTION => {
            validate_id(key)?;
            set_source_var(player, key, value)
        }
        SOURCE_KILL_SECTION => {
            validate_id(key)?;
            let value = u32::try_from(value)
                .map_err(|_| anyhow::anyhow!("source kill count cannot be negative"))?;
            crate::task_objectives::set_source_kill_value(player, key, value)
        }
        _ => {
            if player
                .quests
                .task_state
                .source_values
                .get(section)
                .and_then(|values| values.get(key))
                == Some(&value)
            {
                return Ok(false);
            }
            next_revision(player)?;
            player
                .quests
                .task_state
                .source_values
                .entry(section.to_string())
                .or_default()
                .insert(key.to_string(), value);
            Ok(true)
        }
    }
}

pub fn adjust_source_value(
    player: &mut PlayerState,
    section: &str,
    key: &str,
    delta: i32,
) -> Result<bool> {
    let value = source_value(player, section, key)
        .checked_add(delta)
        .ok_or_else(|| anyhow::anyhow!("source task-value integer overflow"))?;
    set_source_value(player, section, key, value)
}

pub fn delete_source_value(player: &mut PlayerState, section: &str, key: &str) -> Result<bool> {
    validate_source_value_part(section, "section")?;
    validate_source_value_part(key, "key")?;
    match section {
        SOURCE_TASK_LOG_SECTION => {
            validate_id(key)?;
            delete_source_log(player, key)
        }
        SOURCE_TASK_VARIABLE_SECTION => {
            validate_id(key)?;
            delete_source_var(player, key)
        }
        SOURCE_KILL_SECTION => {
            validate_id(key)?;
            crate::task_objectives::delete_kill_count(player, key)
        }
        _ => {
            let present = player
                .quests
                .task_state
                .source_values
                .get(section)
                .is_some_and(|values| values.contains_key(key));
            if !present {
                return Ok(false);
            }
            next_revision(player)?;
            let values = player
                .quests
                .task_state
                .source_values
                .get_mut(section)
                .expect("source task-value section checked above");
            values.remove(key);
            if values.is_empty() {
                player.quests.task_state.source_values.remove(section);
            }
            Ok(true)
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DailyResetOutcome {
    pub changed: bool,
    pub reset: bool,
}

/// Apply the source once-per-online-minute date check. A migrated save with no
/// previous day marker adopts today without losing counters; every subsequent
/// calendar-day mismatch erases the complete `Day` section atomically.
pub fn reset_daily_values(player: &mut PlayerState, today: i32) -> Result<DailyResetOutcome> {
    if player.quests.task_state.source_day == today {
        return Ok(DailyResetOutcome::default());
    }
    let reset = player.quests.task_state.source_day != 0;
    next_revision(player)?;
    if reset {
        player
            .quests
            .task_state
            .source_values
            .remove(SOURCE_DAILY_SECTION);
    }
    player.quests.task_state.source_day = today;
    Ok(DailyResetOutcome {
        changed: true,
        reset,
    })
}

/// Source `TMainForm::SpcClassUpgrade` clears only the `任务变量` and
/// `杀怪记录` sections on the fourth and fifth upgrades. Task records and
/// custom sections survive. The explicit web objective overlay keeps active
/// kill/timer subscriptions but rewinds their now-missing source values.
pub fn clear_source_ascension_sections(player: &mut PlayerState) -> Result<bool> {
    let reset_objective_ids: Vec<_> = player
        .quests
        .task_state
        .objectives
        .iter()
        .filter(|(_, objective)| {
            matches!(
                objective.kind,
                TaskObjectiveKind::Kill | TaskObjectiveKind::Timer
            )
        })
        .map(|(id, _)| id.clone())
        .collect();
    let objective_changed = reset_objective_ids.iter().any(|id| {
        let objective = &player.quests.task_state.objectives[id];
        objective.progress != 0 || objective.complete
    });
    let changed = !player.quests.task_vars.is_empty()
        || !player.quests.task_strings.is_empty()
        || !player.quests.task_state.source_kill_counts.is_empty()
        || !player.quests.task_state.presentation_timers.is_empty()
        || objective_changed;
    if !changed {
        return Ok(false);
    }

    let revision = next_revision(player)?;
    player.quests.task_vars.clear();
    player.quests.task_strings.clear();
    player.quests.task_state.source_kill_counts.clear();
    player.quests.task_state.presentation_timers.clear();
    for id in reset_objective_ids {
        let objective = player
            .quests
            .task_state
            .objectives
            .get_mut(&id)
            .expect("selected source reset objective");
        if objective.progress != 0 || objective.complete {
            objective.progress = 0;
            objective.complete = false;
            objective.revision = revision;
        }
    }
    Ok(true)
}

/// Source `TMainForm::ClearTaskLog`: erase the three canonical character task
/// sections together. Custom sections such as `Day` survive, matching the
/// original separate `EraseSection` calls. The explicit lifecycle/objective
/// overlay is cleared with its source records so it cannot keep a wiped task
/// active or terminal in the browser.
pub fn clear_source_task_data(player: &mut PlayerState) -> Result<()> {
    next_revision(player)?;
    player.quests.task_vars.clear();
    player.quests.task_strings.clear();
    player.quests.task_log.clear();
    player.quests.task_state.records.clear();
    clear_source_log_values(player);
    player.quests.task_state.presentation_timers.clear();
    player.quests.task_state.objectives.clear();
    player.quests.task_state.source_kill_counts.clear();
    Ok(())
}

/// The task snapshot of `player`; its 活动任务 rows read the world's AFK
/// display tables (`GameData::afk_display`).
pub fn snapshot(player: &PlayerState, data: &crate::world::GameData) -> S2cMsg {
    snapshot_at(
        player,
        data,
        crate::task_objectives::current_epoch_seconds(),
    )
}

fn presentation_timer_is_current(player: &PlayerState, timer: &TaskPresentationTimer) -> bool {
    player
        .quests
        .task_state
        .records
        .get(&timer.task_id)
        .is_some_and(|record| {
            record.status == TaskLifecycleStatus::Active
                && record.cycle == timer.cycle
                && record.step == timer.step
        })
}

fn first_inventory_counts(player: &PlayerState) -> Vec<(String, u32)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut counts = Vec::new();
    for index in player.inventory.source_ordered_bag_indices() {
        let item = player.inventory.bag[index]
            .as_ref()
            .expect("ordered occupied bag slot");
        if item.quantity > 0 && seen.insert(item.name.clone()) {
            counts.push((item.name.clone(), u32::from(item.quantity)));
        }
    }
    for index in player.inventory.source_ordered_quick_indices() {
        let item = player.inventory.quick[index]
            .as_ref()
            .expect("ordered occupied quick slot");
        if item.quantity > 0 && seen.insert(item.name.clone()) {
            counts.push((item.name.clone(), u32::from(item.quantity)));
        }
    }
    counts
}

pub fn snapshot_at(
    player: &PlayerState,
    data: &crate::world::GameData,
    server_time_epoch_seconds: i64,
) -> S2cMsg {
    let mut variables: Vec<_> = player
        .quests
        .task_vars
        .iter()
        .map(|(key, value)| (key.clone(), *value))
        .collect();
    variables.sort_by(|left, right| left.0.cmp(&right.0));
    let mut strings: Vec<_> = player
        .quests
        .task_strings
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    strings.sort_by(|left, right| left.0.cmp(&right.0));
    // 活动任务 rows follow the durable records (`afk::activity`).
    let (activity_records, activity_objectives) =
        crate::afk::activity::snapshot_rows(player, data.afk_display.as_deref());
    let mut records: Vec<_> = player.quests.task_state.records.values().cloned().collect();
    records.extend(activity_records);
    let mut objectives =
        crate::task_objectives::snapshot_records_at(player, server_time_epoch_seconds);
    objectives.extend(activity_objectives);
    S2cMsg::TaskSnapshot {
        transition_seq: player.quests.task_state.transition_seq,
        server_time_epoch_seconds,
        records,
        objectives,
        variables,
        strings,
        source_logs: player
            .quests
            .task_state
            .source_log_order
            .iter()
            .filter_map(|key| {
                player
                    .quests
                    .task_state
                    .source_logs
                    .get(key)
                    .map(|value| (key.clone(), *value))
            })
            .collect(),
        source_kill_counts: player
            .quests
            .task_state
            .source_kill_counts
            .iter()
            .map(|(key, value)| (key.clone(), *value))
            .collect(),
        timers: player
            .quests
            .task_state
            .presentation_timers
            .values()
            .filter(|timer| presentation_timer_is_current(player, timer))
            .cloned()
            .collect(),
        first_inventory_counts: first_inventory_counts(player),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_requires_valid_revision_and_explicit_transitions() {
        let mut player = PlayerState::default();
        assert!(offer(&mut player, "mirror", "东施借镜", false).unwrap());
        let offered = player.quests.task_state.records["mirror"].clone();
        assert_eq!(offered.status, TaskLifecycleStatus::Offered);
        assert!(apply_command(
            &mut player,
            "mirror",
            TaskCommandKind::Accept,
            offered.revision + 1,
        )
        .is_err());
        apply_command(
            &mut player,
            "mirror",
            TaskCommandKind::Accept,
            offered.revision,
        )
        .unwrap();
        set_step(&mut player, "mirror", 1).unwrap();
        complete(&mut player, "mirror").unwrap();
        let completed = &player.quests.task_state.records["mirror"];
        assert_eq!(completed.status, TaskLifecycleStatus::Completed);
        assert_eq!(completed.completion_count, 1);
        assert!(player.quests.task_log.iter().any(|entry| entry == "mirror"));
    }

    #[test]
    fn decline_abandon_failure_and_repeat_remain_distinct() {
        let mut player = PlayerState::default();
        offer(&mut player, "repeat", "循环", true).unwrap();
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Decline, revision).unwrap();
        assert_eq!(
            player.quests.task_state.records["repeat"].status,
            TaskLifecycleStatus::Declined
        );
        offer(&mut player, "repeat", "循环", true).unwrap();
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Accept, revision).unwrap();
        set_step(&mut player, "repeat", 3).unwrap();
        assert_eq!(source_log(&player, "repeat"), 3);
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Abandon, revision).unwrap();
        assert_eq!(source_log(&player, "repeat"), 0);
        offer(&mut player, "repeat", "循环", true).unwrap();
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Accept, revision).unwrap();
        fail(&mut player, "repeat", "timer").unwrap();
        assert_eq!(
            player.quests.task_state.records["repeat"].status,
            TaskLifecycleStatus::Failed
        );
        offer(&mut player, "repeat", "循环", true).unwrap();
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Accept, revision).unwrap();
        complete(&mut player, "repeat").unwrap();
        let revision = player.quests.task_state.records["repeat"].revision;
        apply_command(&mut player, "repeat", TaskCommandKind::Repeat, revision).unwrap();
        let repeated = &player.quests.task_state.records["repeat"];
        assert_eq!(repeated.status, TaskLifecycleStatus::Offered);
        assert_eq!(repeated.cycle, 2);
        assert_eq!(repeated.completion_count, 1);
    }

    #[test]
    fn legacy_fields_migrate_without_loss_and_snapshots_are_sorted() {
        let mut player = PlayerState::default();
        player.quests.task_vars.insert("task_zeta".into(), 2);
        player.quests.task_vars.insert("alpha".into(), 7);
        player
            .quests
            .task_vars
            .insert("source-task-log:旧任务".into(), 3);
        player.quests.task_log.push("done".into());
        assert!(migrate_player(&mut player).unwrap());
        assert_eq!(
            player.quests.task_state.records["zeta"].status,
            TaskLifecycleStatus::Active
        );
        assert_eq!(
            player.quests.task_state.records["done"].status,
            TaskLifecycleStatus::Completed
        );
        assert_eq!(player.quests.task_state.source_logs["旧任务"], 3);
        assert_eq!(player.quests.task_state.source_log_order, ["旧任务"]);
        assert_eq!(
            player.quests.task_state.records["旧任务"].status,
            TaskLifecycleStatus::Active
        );
        assert_eq!(player.quests.task_state.records["旧任务"].step, 3);
        assert_eq!(player.quests.task_vars["task_zeta"], 2);
        assert_eq!(player.quests.task_log, vec!["done"]);
        assert!(matches!(
            snapshot(&player, &crate::world::test_game_data()),
            S2cMsg::TaskSnapshot { variables, .. }
                if variables.iter().map(|row| row.0.as_str()).collect::<Vec<_>>()
                    == vec!["alpha", "source-task-log:旧任务", "task_zeta"]
        ));
    }

    #[test]
    fn exact_source_log_writes_sync_active_steps_without_implicit_reactivation() {
        let mut player = PlayerState::default();
        activate_from_source(&mut player, "source-task", "源任务", 0, false).unwrap();
        assert!(set_source_log(&mut player, "source-task", 4).unwrap());
        assert_eq!(source_log(&player, "source-task"), 4);
        assert_eq!(player.quests.task_state.records["source-task"].step, 4);
        assert!(set_source_log(&mut player, "source-task", -2).unwrap());
        assert_eq!(source_log(&player, "source-task"), -2);
        assert_eq!(player.quests.task_state.records["source-task"].step, 0);
        assert!(delete_source_log(&mut player, "source-task").unwrap());
        assert_eq!(source_log(&player, "source-task"), 0);
        assert_eq!(
            player.quests.task_state.records["source-task"].status,
            TaskLifecycleStatus::Active,
        );
        assert_eq!(player.quests.task_state.records["source-task"].step, 0);
    }

    #[test]
    fn source_reset_validation_refuses_stale_completed_and_generic_dispatch() {
        let mut player = PlayerState::default();
        activate_from_source(&mut player, "reset-task", "重置任务", 0, false).unwrap();
        let revision = player.quests.task_state.records["reset-task"].revision;
        validate_source_reset(&player, "reset-task", revision, 2).unwrap();
        assert!(validate_source_reset(&player, "reset-task", revision + 1, 2).is_err());
        assert!(validate_source_reset(&player, "missing-task", revision, 2).is_err());

        let checkpoint = serde_json::to_value(&player).unwrap();
        assert!(
            apply_command(&mut player, "reset-task", TaskCommandKind::Reset, revision,).is_err()
        );
        assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);

        set_source_log(&mut player, "reset-task", 2).unwrap();
        let completed_revision = player.quests.task_state.records["reset-task"].revision;
        assert!(validate_source_reset(&player, "reset-task", completed_revision, 2).is_err());
        complete(&mut player, "reset-task").unwrap();
        let terminal_revision = player.quests.task_state.records["reset-task"].revision;
        assert!(validate_source_reset(&player, "reset-task", terminal_revision, 3).is_err());
    }

    #[test]
    fn source_reset_reconciles_every_deleted_log_and_allows_reoffer() {
        let mut player = PlayerState::default();
        activate_from_source(&mut player, "reset-root", "重置根", 0, false).unwrap();
        activate_from_source(&mut player, "reset-child", "重置子项", 2, false).unwrap();
        complete(&mut player, "reset-child").unwrap();
        assert!(player
            .quests
            .task_log
            .iter()
            .any(|task_id| task_id == "reset-child"));

        let child = player.quests.task_state.records["reset-child"].clone();
        player.quests.task_state.objectives.insert(
            "reset-child/objective".into(),
            xlqy3_shared::models::TaskObjectiveRecord {
                id: "reset-child/objective".into(),
                task_id: "reset-child".into(),
                cycle: child.cycle,
                step: child.step,
                kind: TaskObjectiveKind::Timer,
                target: "reset-child".into(),
                required: 60,
                progress: 1,
                complete: false,
                revision: child.revision,
            },
        );
        player.quests.task_state.presentation_timers.insert(
            "reset-child/objective".into(),
            TaskPresentationTimer {
                id: "reset-child/objective".into(),
                task_id: "reset-child".into(),
                cycle: child.cycle,
                step: child.step,
                duration_seconds: 60,
                source_key: "Treset-child".into(),
                started_at_epoch_seconds: 100,
                deadline_epoch_seconds: 160,
                reliability_deviation: false,
                revision: child.revision,
            },
        );

        let before = player.quests.task_state.source_log_order.clone();
        delete_source_log(&mut player, "reset-root").unwrap();
        delete_source_log(&mut player, "reset-child").unwrap();
        assert_eq!(
            finalize_source_reset(&mut player, "reset-root", &before).unwrap(),
            ["reset-root", "reset-child"]
        );
        for task_id in ["reset-root", "reset-child"] {
            let record = &player.quests.task_state.records[task_id];
            assert_eq!(record.status, TaskLifecycleStatus::Abandoned);
            assert_eq!(record.step, 0);
            assert!(!player.quests.task_state.source_logs.contains_key(task_id));
        }
        assert!(!player
            .quests
            .task_log
            .iter()
            .any(|task_id| task_id == "reset-child"));
        assert!(player.quests.task_state.objectives.is_empty());
        assert!(player.quests.task_state.presentation_timers.is_empty());

        activate_from_source(&mut player, "reset-root", "重置根", 1, false).unwrap();
        assert_eq!(
            player.quests.task_state.records["reset-root"].status,
            TaskLifecycleStatus::Active
        );
        assert_eq!(source_log(&player, "reset-root"), 1);
    }

    #[test]
    fn snapshot_atomically_projects_strings_and_first_bag_then_quick_stacks() {
        let mut player = PlayerState::default();
        player
            .quests
            .task_strings
            .insert("后文字".into(), "后值".into());
        player
            .quests
            .task_strings
            .insert("先文字".into(), "先值".into());
        player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 2,
            ..Default::default()
        });
        player.inventory.bag[1] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 9,
            ..Default::default()
        });
        player.inventory.bag[2] = Some(xlqy3_shared::models::ItemSlot {
            name: "灵石".into(),
            quantity: 3,
            ..Default::default()
        });
        player.inventory.quick[0] = Some(xlqy3_shared::models::ItemSlot {
            name: "药草".into(),
            quantity: 7,
            ..Default::default()
        });
        player.inventory.quick[1] = Some(xlqy3_shared::models::ItemSlot {
            name: "符纸".into(),
            quantity: 4,
            ..Default::default()
        });
        player.inventory.normalize_source_item_order();
        let later_visual_herb = player.inventory.bag[1].as_ref().unwrap().source_instance_id;
        let earlier_visual_herb = player.inventory.bag[0].as_ref().unwrap().source_instance_id;
        let spirit_stone = player.inventory.bag[2].as_ref().unwrap().source_instance_id;
        player.inventory.bag_traversal_order =
            vec![later_visual_herb, spirit_stone, earlier_visual_herb];

        assert!(matches!(
            snapshot_at(&player, &crate::world::test_game_data(), 123),
            S2cMsg::TaskSnapshot {
                server_time_epoch_seconds: 123,
                strings,
                first_inventory_counts,
                ..
            } if strings == vec![
                ("先文字".to_string(), "先值".to_string()),
                ("后文字".to_string(), "后值".to_string()),
            ] && first_inventory_counts == vec![
                ("药草".to_string(), 9),
                ("灵石".to_string(), 3),
                ("符纸".to_string(), 4),
            ]
        ));
    }

    #[test]
    fn source_log_updates_retain_order_and_delete_then_reinsert_appends() {
        let mut player = PlayerState::default();
        assert!(set_source_log(&mut player, "后接任务", 1).unwrap());
        assert!(set_source_log(&mut player, "先名字任务", 2).unwrap());
        assert!(set_source_log(&mut player, "后接任务", 3).unwrap());
        assert_eq!(
            player.quests.task_state.source_log_order,
            ["后接任务", "先名字任务"],
        );
        assert!(matches!(
            snapshot(&player, &crate::world::test_game_data()),
            S2cMsg::TaskSnapshot { source_logs, .. }
                if source_logs == vec![
                    ("后接任务".to_string(), 3),
                    ("先名字任务".to_string(), 2),
                ]
        ));

        assert!(delete_source_log(&mut player, "后接任务").unwrap());
        assert!(set_source_log(&mut player, "后接任务", 4).unwrap());
        assert_eq!(
            player.quests.task_state.source_log_order,
            ["先名字任务", "后接任务"],
        );
        let mut restored: PlayerState =
            serde_json::from_str(&serde_json::to_string(&player).unwrap()).unwrap();
        assert!(migrate_player(&mut restored).unwrap());
        assert_eq!(
            restored.quests.task_state.source_log_order,
            ["先名字任务", "后接任务"],
        );
        assert!(!migrate_player(&mut restored).unwrap());
        assert!(matches!(
            snapshot(&restored, &crate::world::test_game_data()),
            S2cMsg::TaskSnapshot { source_logs, .. }
                if source_logs == vec![
                    ("先名字任务".to_string(), 2),
                    ("后接任务".to_string(), 4),
                ]
        ));
    }

    #[test]
    fn schema_three_source_logs_keep_valid_prefix_and_append_missing_keys() {
        let mut player = PlayerState::default();
        player.quests.task_state.schema_version = 3;
        player
            .quests
            .task_state
            .source_logs
            .insert("甲任务".into(), 1);
        player
            .quests
            .task_state
            .source_logs
            .insert("乙任务".into(), 2);
        player.quests.task_state.source_log_order =
            vec!["乙任务".into(), "不存在".into(), "乙任务".into()];

        assert!(migrate_player(&mut player).unwrap());
        assert_eq!(player.quests.task_state.schema_version, 5);
        assert_eq!(
            player.quests.task_state.source_log_order,
            ["乙任务", "甲任务"]
        );
        assert!(
            player.quests.task_state.records["乙任务"].revision
                < player.quests.task_state.records["甲任务"].revision,
        );
        assert!(!migrate_player(&mut player).unwrap());
    }

    #[test]
    fn sectioned_values_share_canonical_namespaces_and_preserve_types() {
        let mut player = PlayerState::default();
        assert!(set_source_value(&mut player, "Day", "循环活动", 2).unwrap());
        assert!(adjust_source_value(&mut player, "Day", "循环活动", 3).unwrap());
        assert_eq!(source_value(&player, "Day", "循环活动"), 5);

        assert!(set_source_string(&mut player, "临时", "名字".into()).unwrap());
        assert!(set_source_value(&mut player, "任务变量", "临时", 7).unwrap());
        assert_eq!(player.quests.task_vars["临时"], 7);
        assert!(!player.quests.task_strings.contains_key("临时"));
        assert_eq!(source_value(&player, "任务变量", "临时"), 7);

        assert!(set_source_value(&mut player, "任务记录", "源任务", 4).unwrap());
        assert_eq!(source_log(&player, "源任务"), 4);
        assert!(delete_source_value(&mut player, "任务记录", "源任务").unwrap());
        assert_eq!(source_log(&player, "源任务"), 0);

        assert!(delete_source_value(&mut player, "Day", "循环活动").unwrap());
        assert!(!player.quests.task_state.source_values.contains_key("Day"));
    }

    #[test]
    fn legacy_flat_values_migrate_once_and_daily_rollover_is_section_scoped() {
        let mut player = PlayerState::default();
        player
            .quests
            .task_vars
            .insert("source_task_value:Day:实力大考验".into(), 3);
        assert!(migrate_player(&mut player).unwrap());
        assert_eq!(source_value(&player, "Day", "实力大考验"), 3);
        assert!(!player
            .quests
            .task_vars
            .contains_key("source_task_value:Day:实力大考验"));
        assert!(!migrate_player(&mut player).unwrap());

        set_source_value(&mut player, "Task", "保留", 9).unwrap();
        let adopted = reset_daily_values(&mut player, 20_000).unwrap();
        assert!(adopted.changed);
        assert!(!adopted.reset);
        assert_eq!(source_value(&player, "Day", "实力大考验"), 3);

        let unchanged = reset_daily_values(&mut player, 20_000).unwrap();
        assert_eq!(unchanged, DailyResetOutcome::default());
        let reset = reset_daily_values(&mut player, 20_001).unwrap();
        assert!(reset.changed && reset.reset);
        assert_eq!(source_value(&player, "Day", "实力大考验"), 0);
        assert_eq!(source_value(&player, "Task", "保留"), 9);
    }

    #[test]
    fn ascension_section_clear_rewinds_kills_and_preserves_task_records_and_custom_sections() {
        let mut player = PlayerState::default();
        activate_from_source(&mut player, "ascension-owner", "飞升前置", 3, false).unwrap();
        crate::task_objectives::register_kill(
            &mut player,
            "ascension-owner",
            "ascension-kill",
            "天劫守卫",
            4,
            4,
        )
        .unwrap();
        player.quests.task_vars.insert("飞升临时数值".into(), 9);
        player
            .quests
            .task_strings
            .insert("飞升临时文字".into(), "保留前".into());
        player.quests.task_log.push("历史完成记录".into());
        set_source_value(&mut player, "Day", "循环活动", 7).unwrap();

        let revision_before = player.quests.task_state.transition_seq;
        assert!(clear_source_ascension_sections(&mut player).unwrap());
        assert_eq!(player.quests.task_state.transition_seq, revision_before + 1);
        assert!(player.quests.task_vars.is_empty());
        assert!(player.quests.task_strings.is_empty());
        assert!(player.quests.task_state.source_kill_counts.is_empty());
        assert_eq!(player.quests.task_log, ["历史完成记录"]);
        assert_eq!(source_log(&player, "ascension-owner"), 3);
        assert_eq!(source_value(&player, "Day", "循环活动"), 7);
        assert_eq!(
            player.quests.task_state.records["ascension-owner"].status,
            TaskLifecycleStatus::Active,
        );
        let objective = &player.quests.task_state.objectives["ascension-kill"];
        assert_eq!((objective.progress, objective.complete), (0, false));
        assert_eq!(objective.revision, revision_before + 1);

        let revision_after = player.quests.task_state.transition_seq;
        assert!(!clear_source_ascension_sections(&mut player).unwrap());
        assert_eq!(player.quests.task_state.transition_seq, revision_after);
    }
}
