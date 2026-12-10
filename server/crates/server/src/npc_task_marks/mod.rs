//! The `!` / `?` marks over task NPC heads (docs/npc-task-marks.md).
//!
//! The original client decides them itself from its task log
//! (`KmTaskLog::Update` -> `CanTask`, TaskLog.cpp:143-220, 525-606) whenever
//! a map loads, the task log changes or the character levels up
//! (GameMain.cpp:386, 919-920, 988, 1422, 3224). The remake keeps the task
//! log on the server, so the server evaluates the same rules for the
//! character's current map and pushes the complete list in one FlatBuffers
//! `S2cNpcTaskMarks` frame whenever the map, level or task log changes.

mod catalogue;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

pub(crate) use catalogue::MarkCatalogue;
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::npc_task_marks::{marks_frame, NpcTaskMark, NpcTaskMarkKind, NpcTaskMarks};

/// The tables a new world starts with (`GameData::npc_task_marks`): none
/// until start-up loads them; unit tests read the production data.
pub(crate) fn initial_catalogue() -> Option<std::sync::Arc<MarkCatalogue>> {
    #[cfg(test)]
    {
        Some(std::sync::Arc::clone(test_catalogue()))
    }
    #[cfg(not(test))]
    {
        None
    }
}

/// The production tables, loaded once for unit tests.
#[cfg(test)]
pub(crate) fn test_catalogue() -> &'static std::sync::Arc<MarkCatalogue> {
    static CATALOGUE: std::sync::OnceLock<std::sync::Arc<MarkCatalogue>> =
        std::sync::OnceLock::new();
    CATALOGUE.get_or_init(|| {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        std::sync::Arc::new(MarkCatalogue::load(&data).expect("production NPC task mark tables"))
    })
}

/// `KmTaskLog::NpcCanTask` (TaskLog.cpp:538-579): the first `TaskNPC.ini`
/// slot whose task is not in the task log decides; a slot more than four
/// levels away is skipped. `None` when no slot qualifies.
fn offer_mark(
    catalogue: &MarkCatalogue,
    player: &PlayerState,
    npc: &str,
) -> Option<NpcTaskMarkKind> {
    let level = i32::from(player.progress.level);
    for slot in catalogue.offers.get(npc)? {
        // `if (!m_IniFile.FindSection(TaskName))`: logged tasks (running or
        // finished) never offer again until the log entry is deleted.
        if player
            .quests
            .task_state
            .source_logs
            .contains_key(&slot.task)
        {
            continue;
        }
        if level - slot.level >= 0 {
            return Some(NpcTaskMarkKind::Offer);
        }
        if slot.level - level < 5 {
            return Some(NpcTaskMarkKind::NearOffer);
        }
    }
    None
}

/// `m_TaskNpc`: the NPCs of every logged task's current numeric section
/// (`KmTaskLog::AddNpc`, TaskLog.cpp:388-424; a finished task's `完成` value
/// names no section, so it adds nobody) plus the `VIP.ini` NPCs the level
/// still shows (`KmTaskLog::AddVIP`, TaskLog.cpp:433-464).
fn task_npcs<'a>(catalogue: &'a MarkCatalogue, player: &PlayerState) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for (task, step) in &player.quests.task_state.source_logs {
        let Some(npcs) = catalogue
            .step_npcs
            .get(task)
            .and_then(|steps| steps.get(step))
        else {
            continue;
        };
        names.extend(npcs.iter().map(String::as_str));
    }
    let level = i32::from(player.progress.level);
    for (name, vip) in &catalogue.vips {
        // `if (GpSpc->m_Level > 等级) continue;`
        if level <= vip.level {
            names.insert(name.as_str());
        }
    }
    names
}

/// `KmTaskLog::VIPFlag` (TaskLog.cpp:581-606), run only when no offer mark
/// was set: a `VIP.ini` NPC shows `蓝问号` when its `标识` is set and nothing
/// otherwise; any other task NPC shows `问号`.
fn question_mark(
    catalogue: &MarkCatalogue,
    task_npcs: &HashSet<&str>,
    npc: &str,
) -> Option<NpcTaskMarkKind> {
    if !task_npcs.contains(npc) {
        return None;
    }
    match catalogue.vips.get(npc) {
        Some(vip) if vip.flag => Some(NpcTaskMarkKind::VipQuestion),
        Some(_) => None,
        None => Some(NpcTaskMarkKind::Question),
    }
}

/// The marks of every NPC name on the player's current map, in `.npc` order.
pub(crate) fn compute(catalogue: &MarkCatalogue, player: &PlayerState) -> NpcTaskMarks {
    let task_npcs = task_npcs(catalogue, player);
    let marks = catalogue
        .map_npcs
        .get(&player.location.map)
        .into_iter()
        .flatten()
        .filter_map(|name| {
            let kind = offer_mark(catalogue, player, name)
                .or_else(|| question_mark(catalogue, &task_npcs, name))?;
            Some(NpcTaskMark {
                name: name.clone(),
                kind,
            })
        })
        .collect();
    NpcTaskMarks {
        map_id: player.location.map.clone(),
        marks,
    }
}

/// What the marks depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Inputs {
    map: String,
    level: u8,
    task_seq: u64,
    logs: usize,
}

impl Inputs {
    fn of(player: &PlayerState) -> Self {
        Self {
            map: player.location.map.clone(),
            level: player.progress.level,
            task_seq: player.quests.task_state.transition_seq,
            logs: player.quests.task_state.source_logs.len(),
        }
    }
}

/// Connection-local push state: the first observation (login) and every
/// later map, level or task-log change send one complete list.
#[derive(Debug)]
pub(crate) struct NpcTaskMarkWatch {
    /// The world's tables (`GameData::npc_task_marks`); none: no marks.
    catalogue: Option<std::sync::Arc<MarkCatalogue>>,
    sent: Option<Inputs>,
}

impl NpcTaskMarkWatch {
    pub(crate) fn new(catalogue: Option<std::sync::Arc<MarkCatalogue>>) -> Self {
        Self {
            catalogue,
            sent: None,
        }
    }

    /// The `S2cNpcTaskMarks` frame to push, when an input changed.
    pub(crate) fn take_frame(&mut self, player: &PlayerState) -> Option<Vec<u8>> {
        let inputs = Inputs::of(player);
        if self.sent.as_ref() == Some(&inputs) {
            return None;
        }
        let catalogue = self.catalogue.as_deref()?;
        self.sent = Some(inputs);
        Some(marks_frame(&compute(catalogue, player)))
    }
}
