//! The four source tables behind the NPC task marks, read from the static
//! `data/tasks/task_presentation.json` (a build input decomposed from the
//! selected client package; never served).
//!
//! * `offer_npcs` is the client's `\Task\TaskNPC.ini` (`m_CanTask`, loaded at
//!   TaskLog.cpp:131): per NPC section the ordered `任务N` / `等级N` slots.
//! * `vip_npcs` is `\Task\VIP.ini` (`m_VIP`, TaskLog.cpp:132): `等级` and `标识`.
//! * `tasks[].steps[].npc_names` is each `\Task\<任务>.txt` numeric section's
//!   `Npc1..NpcNum` (read by `KmTaskLog::AddNpc`, TaskLog.cpp:388-424).
//! * `maps[].placements` is the selected map `.npc` file (`m_NpcFile`,
//!   `KmTaskLog::LoadNpc`, TaskLog.cpp:380-386).
//!
//! Validation fails closed: an unknown format/version or a malformed table
//! refuses to start the server instead of drawing guessed marks.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

pub(crate) const PRESENTATION_PATH: &str = "tasks/task_presentation.json";
const FORMAT: &str = "xlqy3-task-presentation";
const VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
struct Presentation {
    schema_version: u32,
    contract: Contract,
    offer_npcs: Vec<OfferNpc>,
    vip_npcs: Vec<VipNpc>,
    tasks: Vec<Task>,
    maps: Vec<Map>,
}

#[derive(Debug, Deserialize)]
struct Contract {
    format: String,
}

#[derive(Debug, Deserialize)]
struct OfferNpc {
    name: String,
    rows: Vec<OfferRow>,
}

#[derive(Debug, Deserialize)]
struct OfferRow {
    task_id: String,
    /// `GetInt(..., "等级N", 0)` (TaskLog.cpp:565): 0 when the key is absent.
    marker_level: i32,
    /// `None` when the `任务N` key is absent: `GetString` then fails and the
    /// slot is skipped (TaskLog.cpp:559).
    task_source_line: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct VipNpc {
    name: String,
    /// `GetInt(..., "等级", 1)` (TaskLog.cpp:444).
    level: i32,
    /// `GetInteger(..., "标识", 0)` (TaskLog.cpp:594).
    marker_flag: i32,
}

#[derive(Debug, Deserialize)]
struct Task {
    id: String,
    steps: Vec<Step>,
}

#[derive(Debug, Deserialize)]
struct Step {
    index: i32,
    npc_names: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Map {
    name: String,
    placements: Vec<Placement>,
}

#[derive(Debug, Deserialize)]
struct Placement {
    name: String,
}

/// One declared `TaskNPC.ini` slot whose `任务N` key is present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OfferSlot {
    pub(crate) task: String,
    pub(crate) level: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Vip {
    pub(crate) level: i32,
    pub(crate) flag: bool,
}

/// The validated mark tables.
#[derive(Debug, Default)]
pub(crate) struct MarkCatalogue {
    pub(crate) offers: HashMap<String, Vec<OfferSlot>>,
    pub(crate) vips: HashMap<String, Vip>,
    /// Task id -> numeric section -> `Npc1..NpcNum`.
    pub(crate) step_npcs: HashMap<String, HashMap<i32, Vec<String>>>,
    /// Map name -> distinct placement names in `.npc` order.
    pub(crate) map_npcs: HashMap<String, Vec<String>>,
}

impl MarkCatalogue {
    pub(crate) fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(PRESENTATION_PATH);
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read NPC task mark tables {}", path.display()))?;
        let presentation: Presentation = serde_json::from_str(&raw)
            .with_context(|| format!("decode NPC task mark tables {}", path.display()))?;
        Self::from_presentation(presentation)
    }

    fn from_presentation(presentation: Presentation) -> Result<Self> {
        ensure!(
            presentation.schema_version == VERSION && presentation.contract.format == FORMAT,
            "unsupported task presentation format for NPC task marks"
        );
        let mut catalogue = Self::default();
        for npc in presentation.offer_npcs {
            ensure!(
                !npc.name.trim().is_empty(),
                "TaskNPC section without a name"
            );
            let mut slots = Vec::with_capacity(npc.rows.len());
            for row in npc.rows {
                if row.task_source_line.is_none() {
                    continue;
                }
                ensure!(row.marker_level >= 0, "TaskNPC slot with a negative level");
                slots.push(OfferSlot {
                    task: row.task_id,
                    level: row.marker_level,
                });
            }
            // Duplicate sections were merged first-key-wins by the export.
            if catalogue.offers.insert(npc.name.clone(), slots).is_some() {
                bail!("duplicate TaskNPC section '{}'", npc.name);
            }
        }
        for vip in presentation.vip_npcs {
            ensure!(!vip.name.trim().is_empty(), "VIP section without a name");
            let entry = Vip {
                level: vip.level,
                flag: vip.marker_flag != 0,
            };
            if catalogue.vips.insert(vip.name.clone(), entry).is_some() {
                bail!("duplicate VIP section '{}'", vip.name);
            }
        }
        for task in presentation.tasks {
            ensure!(!task.id.trim().is_empty(), "task without an id");
            let mut steps = HashMap::with_capacity(task.steps.len());
            for step in task.steps {
                if steps.insert(step.index, step.npc_names).is_some() {
                    bail!("task '{}' repeats step {}", task.id, step.index);
                }
            }
            if catalogue.step_npcs.insert(task.id.clone(), steps).is_some() {
                bail!("duplicate task '{}'", task.id);
            }
        }
        for map in presentation.maps {
            ensure!(!map.name.trim().is_empty(), "map without a name");
            let mut seen = HashSet::new();
            let names = map
                .placements
                .into_iter()
                .map(|placement| placement.name)
                .filter(|name| !name.is_empty() && seen.insert(name.clone()))
                .collect();
            if catalogue.map_npcs.insert(map.name.clone(), names).is_some() {
                bail!("duplicate map '{}'", map.name);
            }
        }
        ensure!(
            !catalogue.offers.is_empty() && !catalogue.map_npcs.is_empty(),
            "NPC task mark tables are empty"
        );
        Ok(catalogue)
    }
}
