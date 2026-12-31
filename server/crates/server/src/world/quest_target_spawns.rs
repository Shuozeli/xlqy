//! Remake overlay: quest kill targets that the selected server only created by
//! script next to the player (`AddNpc` / `AddPosNpc` at a task step) become
//! ordinary fixed spawns with a short respawn, so players and the server-side
//! 仙侣助手 can find and grind them (user decision in the 2026-11-18 parity audit,
//! "用户决定：脚本刷出的任务怪改为固定刷怪").
//!
//! `data/monsters/by_map.json` stays a faithful projection of the source `.npc`
//! tables; this separate declaration makes the deviation explicit. It is a
//! versioned declaration input only: it is validated fail-closed into typed
//! spawn rows and never served (clients see the placements inside the
//! FlatBuffers map frames and live NPC events).
//!
//! Every declared name also suppresses the task-script `AddNpc`/`AddPosNpc`/
//! `AddMapNpcPos` of that name (so a quest step no longer adds temporary
//! duplicates), and task-script `DeleteNpc` never removes an overlay spawn.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

const FORMAT: &str = "xlqy-quest-target-spawns";
const SCHEMA_VERSION: u32 = 1;
/// Upper bound per group: these are small grind clusters, not populations.
const MAX_POSITIONS_PER_GROUP: usize = 8;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(crate) provenance: HashMap<String, String>,
    pub(crate) respawn_secs: u32,
    pub(crate) groups: Vec<GroupDecl>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroupDecl {
    pub(crate) quest: String,
    pub(crate) name: String,
    pub(crate) map: String,
    /// Source script that created the target (audit only).
    pub(crate) source_script: String,
    /// Source coordinate (helper `AddPosNpc`, or the talk NPC for `AddNpc`).
    pub(crate) source_anchor: [u16; 2],
    pub(crate) positions: Vec<[u16; 2]>,
}

/// One validated overlay spawn row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestTargetSpawn {
    pub spawn_id: String,
    pub quest: String,
    pub name: String,
    pub map: String,
    pub source_script: String,
    pub source_anchor: (u16, u16),
    pub x: u16,
    pub y: u16,
}

/// The typed overlay: spawn rows per map plus the suppressed script names.
#[derive(Debug, Clone, Default)]
pub(crate) struct QuestTargetSpawns {
    pub respawn_secs: u32,
    pub by_map: HashMap<String, Vec<QuestTargetSpawn>>,
    pub names: HashSet<String>,
}

impl QuestTargetSpawns {
    /// Read the overlay declaration from `data/world_tables.fbs`. An absent
    /// bundle is an empty overlay (test data directories); a present one must validate.
    pub(crate) fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        if !path.is_file() {
            tracing::warn!("world_tables.fbs not found — no quest-target overlay spawns");
            return Ok(Self::default());
        }
        let bytes = std::fs::read(&path)
            .with_context(|| format!("read quest-target overlay {}", path.display()))?;
        let declaration = crate::world_tables_fbs::monsters::decode_quest_target_spawns(&bytes)
            .with_context(|| format!("decode quest-target overlay {}", path.display()))?;
        Self::from_declaration(declaration)
            .with_context(|| format!("validate quest-target overlay {}", path.display()))
    }

    fn from_declaration(declaration: Declaration) -> Result<Self> {
        ensure!(
            declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
            "unsupported quest-target overlay {} v{}",
            declaration.format,
            declaration.schema_version
        );
        ensure!(
            (1..=3_600).contains(&declaration.respawn_secs),
            "quest-target respawn {} s is outside 1..=3600",
            declaration.respawn_secs
        );
        ensure!(
            !declaration.groups.is_empty(),
            "quest-target overlay declares no groups"
        );
        let mut overlay = Self {
            respawn_secs: declaration.respawn_secs,
            ..Self::default()
        };
        let mut seen_groups = HashSet::new();
        for group in declaration.groups {
            for (field, value) in [
                ("quest", &group.quest),
                ("name", &group.name),
                ("map", &group.map),
                ("source_script", &group.source_script),
            ] {
                ensure!(
                    !value.trim().is_empty() && value.trim() == value,
                    "quest-target group has an empty or padded {field}"
                );
            }
            ensure!(
                seen_groups.insert((group.map.clone(), group.name.clone())),
                "quest-target group {}/{} is declared twice",
                group.map,
                group.name
            );
            ensure!(
                (1..=MAX_POSITIONS_PER_GROUP).contains(&group.positions.len()),
                "quest-target group {}/{} needs 1..={} positions",
                group.map,
                group.name,
                MAX_POSITIONS_PER_GROUP
            );
            let mut seen_positions = HashSet::new();
            for (index, [x, y]) in group.positions.iter().copied().enumerate() {
                ensure!(
                    seen_positions.insert((x, y)),
                    "quest-target group {}/{} repeats position ({x},{y})",
                    group.map,
                    group.name
                );
                overlay
                    .by_map
                    .entry(group.map.clone())
                    .or_default()
                    .push(QuestTargetSpawn {
                        spawn_id: format!(
                            "npc-spawn/quest-target/{}/{}/{:02}",
                            group.map,
                            group.name,
                            index + 1
                        ),
                        quest: group.quest.clone(),
                        name: group.name.clone(),
                        map: group.map.clone(),
                        source_script: group.source_script.clone(),
                        source_anchor: (group.source_anchor[0], group.source_anchor[1]),
                        x,
                        y,
                    });
            }
            overlay.names.insert(group.name);
        }
        Ok(overlay)
    }

    pub(crate) fn count(&self) -> usize {
        self.by_map.values().map(Vec::len).sum()
    }

    /// Whether a task-script spawn of `name` is replaced by fixed spawns.
    pub(crate) fn suppresses_script_spawn(&self, name: &str) -> bool {
        self.names.contains(name)
    }
}

#[cfg(test)]
impl QuestTargetSpawns {
    pub(crate) fn parse(raw: &str) -> Result<Self> {
        let declaration: Declaration = serde_json::from_str(raw)?;
        Self::from_declaration(declaration)
    }
}

#[cfg(test)]
#[path = "quest_target_spawns_tests.rs"]
mod tests;
