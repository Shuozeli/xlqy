//! Versioned TASK-002 IR model and authoritative control-flow interpreter.
//!
//! The converter compiles both legacy client dialogue scripts and server task
//! scripts into this data model. The browser never loads or executes it. Host
//! queries/mutations are supplied by the authenticated server session; TASK-003
//! through TASK-005 add durable lifecycle and transactional command semantics.

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Datelike, Timelike};
use rand::Rng;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use uuid::Uuid;
#[cfg(test)]
mod always_open_window_tests;
mod ascension_exp_pills;
#[cfg(test)]
mod ascension_exp_pills_tests;
pub(crate) mod carried;
#[cfg(test)]
mod carried_tests;
mod cash_menu_pages;
#[cfg(test)]
mod cash_menu_pages_tests;
mod couple_consent;
#[cfg(test)]
mod couple_consent_tests;
mod couple_rewards;
#[cfg(test)]
mod couple_rewards_tests;
#[cfg(test)]
mod dianchi_ferry_tests;
mod divorce;
#[cfg(test)]
mod divorce_tests;
pub(crate) mod eight_immortals;
#[cfg(test)]
mod equipment_upgrade_tests;
mod event_rewards;
#[cfg(test)]
mod event_rewards_tests;
mod exchange_batch;
#[cfg(test)]
mod exchange_fireworks_tests;
mod batch_use;
pub(crate) mod exp_pill;
pub(crate) mod soul_exp;
#[cfg(test)]
mod exp_pill_tests;
mod item_use_guards;
pub(crate) mod fbs;
#[cfg(test)]
mod fbs_tests;
mod free_guild_creation;
#[cfg(test)]
mod free_guild_creation_tests;
mod gear_class;
#[cfg(test)]
mod gear_class_tests;
mod item_origin;
#[cfg(test)]
mod item_origin_tests;
#[cfg(test)]
mod maze_route_tests;
mod masters;
#[cfg(test)]
mod masters_tests;
pub(crate) use masters::{had_apprentice_reward, ReleaseReward};
#[cfg(test)]
mod opened_quests_tests;
mod ouyezi_enhance;
#[cfg(test)]
mod ouyezi_enhance_tests;
pub(crate) use ouyezi_enhance::CONFIRM_SCRIPT as ENHANCE_CONFIRM_SCRIPT;
mod ouyezi_upgrade;
mod quest_pieces;
#[cfg(test)]
mod quest_pieces_tests;
#[cfg(test)]
mod quoted_name_tests;
mod solo_team_gate;
mod source_if;
mod source_line_repairs;
#[cfg(test)]
mod source_line_repairs_tests;
#[cfg(test)]
mod take_item_log_tests;
mod two_person_quests;
#[cfg(test)]
mod two_person_quests_tests;
#[cfg(test)]
mod unused_random_tests;
#[cfg(test)]
mod task_query_rows_tests;

use xlqy3_shared::item_ledger;
use xlqy3_shared::models::{
    DialogueChoice, DialogueGlyph, DialogueNodeKind, DialoguePage, DialoguePortraitKind,
    DialoguePresentation, DialogueResponseKind, Gender, Inventory, ItemContainer, ItemSlot,
    PlayerState, S2cMsg,
};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskDefinitionId {
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaskIrCatalogue {
    #[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
    pub schema_version: u32,
    #[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
    pub contract: TaskIrContract,
    pub summary: TaskIrSummary,
    pub client_scripts: Vec<IrScript>,
    pub server_scripts: Vec<IrScript>,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
    pub task_definitions: Vec<TaskDefinitionId>,
    /// Exact case-sensitive task ID -> server-owned reset capability.
    ///
    /// Decoded from compiled `scripts.fbs` at load time. The browser
    /// can name only the task; it cannot choose a script path or mutate this
    /// allowlist.
    #[serde(skip)]
    reset_capabilities: HashMap<String, TaskResetCapability>,
    /// Ordered, validated projection of the selected client's TaskNPC.ini.
    #[serde(skip)]
    query_rows: Vec<TaskQueryRow>,
    /// Task id -> source `[层次]` parent nodes of the task-log tree.
    #[serde(skip)]
    task_hierarchies: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
pub struct TaskIrContract {
    pub format: String,
    pub authority: String,
    pub client_execution: String,
    pub browser_boundary: String,
    pub lua_boundary: String,
    pub unsupported_policy: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaskIrSummary {
    pub client_script_count: usize,
    pub server_script_count: usize,
    #[allow(dead_code)] // source-schema mirror, validated in legacy JSON differential tests
    pub definition_count: usize,
    pub instruction_count: usize,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub source_vm_reachable_instruction_count: usize,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub dialogue_count: usize,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub choice_prompt_count: usize,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub choice_option_count: usize,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub unsupported_instruction_count: usize,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrSource {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub encoding: String,
    #[serde(default)]
    pub decode_replacement: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IrScript {
    pub id: String,
    pub runtime: String,
    pub virtual_path: String,
    #[serde(default)]
    pub source: IrSource,
    pub entry_procedure: String,
    pub source_vm_parse_status: String,
    pub source_vm_first_invalid_line: Option<u32>,
    #[serde(default)]
    pub operation_counts: HashMap<String, usize>,
    #[serde(default)]
    pub procedure_indices: HashMap<String, usize>,
    #[serde(default)]
    pub label_indices: HashMap<String, usize>,
    #[serde(default)]
    pub instructions: Vec<IrInstruction>,
    /// Derived at catalogue load: a `RunTask`/`RunTalk` handoff reaches a
    /// script that needs a concrete teammate (or cannot be resolved), so this
    /// script keeps its source team-size gates for a solo actor.
    #[serde(skip)]
    pub solo_team_gate_blocked: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct TaskResetCapability {
    pub capability_id: String,
    pub basename: String,
    pub task_id: Option<String>,
    pub ir_id: String,
    pub virtual_path: String,
    pub source: IrSource,
    pub parse_status: String,
    pub first_invalid_line: Option<u32>,
    #[serde(default)]
    pub operation_counts: HashMap<String, usize>,
    pub unsupported_instruction_count: usize,
    pub delete_task_log_call_count: usize,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskResetPresentationCatalogue {
    schema_version: u32,
    contract: TaskResetPresentationContract,
    summary: TaskResetPresentationSummary,
    reset_capabilities: Vec<TaskResetCapability>,
    offer_npcs: Vec<TaskOfferNpc>,
    maps: Vec<TaskPresentationMap>,
    #[serde(default)]
    tasks: Vec<TaskPresentationHierarchy>,
}

/// Source `[层次]` keys of one task record (TaskLog.cpp:175-186), in file order.
#[cfg(test)]
#[derive(Debug, Clone, Deserialize)]
struct TaskPresentationHierarchy {
    id: String,
    #[serde(default)]
    hierarchy: Vec<TaskPresentationHierarchyLevel>,
}

#[cfg(test)]
#[derive(Debug, Clone, Deserialize)]
struct TaskPresentationHierarchyLevel {
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskQueryRow {
    pub npc: String,
    pub task_id: String,
    pub level: i32,
    pub destinations: Vec<TaskQueryDestination>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskQueryDestination {
    pub map: String,
    pub x: i32,
    pub y: i32,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskOfferNpc {
    name: String,
    rows: Vec<TaskOfferRow>,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskOfferRow {
    task_id: String,
    resolution: String,
    query_level: i32,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskPresentationMap {
    name: String,
    placements: Vec<TaskPresentationPlacement>,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskPresentationPlacement {
    name: String,
    x: i32,
    y: i32,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskResetPresentationContract {
    format: String,
    authority: String,
    reset_execution: String,
    browser_execution: String,
}

#[cfg(test)]
#[derive(Debug, Deserialize)]
struct TaskResetPresentationSummary {
    reset_capability_count: usize,
    task_with_reset_count: usize,
    task_without_reset_count: usize,
    reset_without_task_count: usize,
    offer_npc_count: usize,
    offer_slot_count: usize,
    resolved_offer_slot_count: usize,
    blank_offer_slot_count: usize,
    unresolved_offer_slot_count: usize,
    map_count: usize,
    placement_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IrInstruction {
    pub op: String,
    pub source_line: u32,
    pub raw: String,
    #[serde(default = "default_reachable")]
    pub source_vm_reachable: bool,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub name: String,
    #[serde(default)]
    pub target: IrOperand,
    #[serde(default)]
    pub value: IrOperand,
    #[serde(default)]
    pub left: IrOperand,
    #[serde(default)]
    pub right: IrOperand,
    #[serde(default)]
    pub operator: IrOperator,
    #[serde(default)]
    pub host_name: String,
    #[serde(default)]
    pub arguments: Vec<IrArgument>,
    #[serde(default)]
    pub portrait: String,
    #[serde(default)]
    pub speaker: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub choices: Vec<IrChoice>,
    #[serde(default)]
    pub target_runtime: String,
    #[serde(default)]
    pub normalized_target: String,
    #[serde(default)]
    pub resolution: String,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub resolved_sources: Vec<String>,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub reason: String,
    /// Precomputed matching `EndIf` instruction index for `op == "if"`.
    #[serde(skip)]
    pub(crate) jump_target: Option<usize>,
}

fn default_reachable() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IrOperand {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: i64,
    #[serde(default)]
    pub raw: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IrOperator {
    #[serde(default)]
    pub normalized: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum IrArgValue {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    String(String),
}

impl IrArgValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }
}

impl From<i64> for IrArgValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<i32> for IrArgValue {
    fn from(v: i32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<usize> for IrArgValue {
    fn from(v: usize) -> Self {
        Self::Int(v as i64)
    }
}

impl From<bool> for IrArgValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<&str> for IrArgValue {
    fn from(v: &str) -> Self {
        Self::String(v.to_owned())
    }
}

impl From<String> for IrArgValue {
    fn from(v: String) -> Self {
        Self::String(v)
    }
}

impl PartialEq<i64> for IrArgValue {
    fn eq(&self, other: &i64) -> bool {
        matches!(self, Self::Int(v) if v == other)
    }
}

impl<'de> serde::Deserialize<'de> for IrArgValue {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = IrArgValue;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("null, bool, integer, or string")
            }

            fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::Null)
            }

            fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::Null)
            }

            fn visit_bool<E: serde::de::Error>(
                self,
                v: bool,
            ) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::Bool(v))
            }

            fn visit_i64<E: serde::de::Error>(
                self,
                v: i64,
            ) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::Int(v))
            }

            fn visit_u64<E: serde::de::Error>(
                self,
                v: u64,
            ) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::Int(v as i64))
            }

            fn visit_str<E: serde::de::Error>(
                self,
                v: &str,
            ) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::String(v.to_owned()))
            }

            fn visit_string<E: serde::de::Error>(
                self,
                v: String,
            ) -> std::result::Result<Self::Value, E> {
                Ok(IrArgValue::String(v))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

#[cfg(test)]
impl From<serde_json::Value> for IrArgValue {
    fn from(v: serde_json::Value) -> Self {
        match v {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(b),
            serde_json::Value::Number(n) => n.as_i64().map_or(Self::Null, Self::Int),
            serde_json::Value::String(s) => Self::String(s),
            _ => Self::Null,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IrArgument {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub raw: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: IrArgValue,
}

impl IrArgument {
    pub fn string(&self) -> Option<&str> {
        self.value.as_str()
    }

    pub fn integer(&self) -> Option<i64> {
        self.value.as_i64()
    }

    pub fn variable(&self) -> Option<&str> {
        (self.kind == "variable").then_some(self.name.as_str())
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrChoice {
    pub id: String,
    pub source_ordinal: i64,
    pub label: String,
}

impl TaskIrCatalogue {
    /// Every NPC display name a script's `NpcAttack` can turn hostile.
    ///
    /// Uses the same quoted-name projection as the runtime host (the text up
    /// to the first `"`; variable arguments perform no lookup). Unreachable
    /// instructions are included: the result only widens the static visual
    /// registry, so over-inclusion is harmless while omission strands a
    /// hostile NPC without a sprite.
    pub(crate) fn script_npc_attack_targets(&self) -> std::collections::BTreeSet<String> {
        self.client_scripts
            .iter()
            .chain(&self.server_scripts)
            .flat_map(|script| &script.instructions)
            .filter(|instruction| instruction.host_name == "NpcAttack")
            .filter_map(|instruction| instruction.arguments.first()?.string())
            .map(|value| value.split('"').next().unwrap_or(value).to_string())
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// Every NPC display name a task or talk script can spawn with
    /// `AddNpc`/`AddPosNpc`/`AddMapNpc`/`AddMapNpcPos`, projected exactly as
    /// the runtime host reads the name argument. Unreachable instructions are
    /// included so a visual-coverage guard over-approximates.
    #[cfg(test)]
    pub(crate) fn script_spawned_npc_names(&self) -> std::collections::BTreeSet<String> {
        self.client_scripts
            .iter()
            .chain(&self.server_scripts)
            .flat_map(|script| &script.instructions)
            .filter_map(|instruction| {
                let index = match instruction.host_name.as_str() {
                    "AddNpc" | "AddPosNpc" => 0,
                    "AddMapNpc" | "AddMapNpcPos" => 1,
                    _ => return None,
                };
                source_string_argument(instruction, index).ok()
            })
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    }
}

impl TaskIrCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join("tasks/scripts.fbs");
        let raw = std::fs::read(&path)
            .with_context(|| format!("read compiled script IR {}", path.display()))?;
        let (mut catalogue, _audit, dialogue_heads) = fbs::decode_catalogue(&raw)
            .with_context(|| format!("decode compiled script IR {}", path.display()))?;
        let _ = DIALOGUE_HEAD_PATHS.set(dialogue_heads);
        catalogue.apply_load_time_patches(data_dir)?;
        catalogue.precompute_if_jumps();
        Ok(catalogue)
    }

    fn apply_load_time_patches(&mut self, data_dir: &Path) -> Result<()> {
        self.repair_source_lines()?;
        self.ask_for_one_or_more()?;
        self.close_gear_conversion()?;
        self.install_ouyezi_upgrade_window()?;
        self.install_ouyezi_enhance_prompt()?;
        self.install_free_guild_creation()?;
        self.remove_cash_menu_pages(&crate::shop::removed_cash_pages(data_dir)?)?;
        self.install_exp_pill_value()?;
        self.install_item_use_guards()?;
        self.install_daily_soul_exp()?;
        self.install_weekly_eight_immortals()?;
        self.install_daily_event_rewards()?;
        self.pay_couples_once()?;
        self.ask_both_of_a_couple()?;
        self.ask_before_a_divorce()?;
        self.ask_master_and_apprentice()?;
        self.replace_quest_pieces_once()?;
        self.tell_that_quests_need_two()?;
        self.remove_ascension_exp_pills()?;
        solo_team_gate::mark_handoff_pair_dependencies(self);
        Ok(())
    }

    fn precompute_if_jumps(&mut self) {
        for script in self
            .client_scripts
            .iter_mut()
            .chain(&mut self.server_scripts)
        {
            let targets: Vec<Option<usize>> = (0..script.instructions.len())
                .map(|idx| {
                    (script.instructions[idx].op == "if")
                        .then(|| matching_end_if(&script.instructions, idx))
                        .flatten()
                })
                .collect();
            for (ins, target) in script.instructions.iter_mut().zip(targets) {
                ins.jump_target = target;
            }
        }
    }
}

#[cfg(test)]
impl TaskIrCatalogue {
    pub(crate) fn load_from_json(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join("tasks/task_ir.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read task IR {}", path.display()))?;
        let mut catalogue: Self = serde_json::from_str(&raw)
            .with_context(|| format!("decode task IR {}", path.display()))?;
        if catalogue.schema_version != 1 {
            bail!("unsupported task IR schema {}", catalogue.schema_version);
        }
        if catalogue.contract.format != "xlqy3-task-ir"
            || catalogue.contract.authority != "server"
            || catalogue.contract.client_execution != "forbidden"
            || catalogue.contract.unsupported_policy
                != "source parser truncation executes the compiled prefix then stops; other reachable unsupported forms fail closed with exact source diagnostic"
        {
            bail!("invalid task IR authority contract");
        }
        if catalogue.summary.client_script_count != catalogue.client_scripts.len()
            || catalogue.summary.server_script_count != catalogue.server_scripts.len()
            || catalogue.summary.definition_count != catalogue.task_definitions.len()
        {
            bail!("task IR summary does not match catalogue payload");
        }
        catalogue.load_reset_capabilities(data_dir)?;
        catalogue.apply_load_time_patches(data_dir)?;
        catalogue.precompute_if_jumps();
        Ok(catalogue)
    }

    fn load_reset_capabilities(&mut self, data_dir: &Path) -> Result<()> {
        let path = data_dir.join("tasks/task_presentation.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read task presentation {}", path.display()))?;
        let presentation: TaskResetPresentationCatalogue = serde_json::from_str(&raw)
            .with_context(|| format!("decode task presentation {}", path.display()))?;
        if presentation.schema_version != 1
            || presentation.contract.format != "xlqy3-task-presentation"
            || presentation.contract.authority
                != "server-state-with-static-client-presentation-data"
            || presentation.contract.reset_execution
                != "server-only allowlisted compiled IR capability"
            || presentation.contract.browser_execution
                != "presentation data only; reset instructions are intentionally excluded"
        {
            bail!("invalid task reset authority contract");
        }
        if presentation.summary.reset_capability_count != presentation.reset_capabilities.len()
            || presentation.summary.reset_capability_count != 400
            || presentation.summary.task_with_reset_count != 367
            || presentation.summary.task_without_reset_count != 19
            || presentation.summary.reset_without_task_count != 33
        {
            bail!("task reset summary does not match the selected source package");
        }
        if presentation.summary.offer_npc_count != presentation.offer_npcs.len()
            || presentation.summary.offer_slot_count != 181
            || presentation.summary.resolved_offer_slot_count != 179
            || presentation.summary.blank_offer_slot_count != 1
            || presentation.summary.unresolved_offer_slot_count != 1
            || presentation.summary.map_count != presentation.maps.len()
            || presentation.summary.map_count != 80
            || presentation.summary.placement_count != 1600
        {
            bail!("task query summary does not match the selected source package");
        }

        let mut destinations_by_npc: HashMap<String, Vec<TaskQueryDestination>> = HashMap::new();
        let mut placement_count = 0usize;
        for map in &presentation.maps {
            if map.name.trim().is_empty() {
                bail!("task query contains an empty map name");
            }
            placement_count += map.placements.len();
            for placement in &map.placements {
                if placement.name.trim().is_empty() {
                    continue;
                }
                destinations_by_npc
                    .entry(placement.name.clone())
                    .or_default()
                    .push(TaskQueryDestination {
                        map: map.name.clone(),
                        x: placement.x,
                        y: placement.y,
                    });
            }
        }
        if placement_count != presentation.summary.placement_count {
            bail!("task query placement count mismatch");
        }

        // KmSearchTask::ShowSearch lists every declared `任务N`/`等级N` slot
        // of every TaskNPC.ini section (1..=数量), whether or not the task name
        // is blank or resolves to a task definition: the row is only an NPC
        // name for SearchNpc/AutoMove. Blank and unresolved slots are therefore
        // listed too; only their resolution is validated here.
        let mut query_rows = Vec::with_capacity(presentation.summary.offer_slot_count);
        let mut resolved_rows = 0usize;
        for npc in &presentation.offer_npcs {
            if npc.name.trim().is_empty() {
                bail!("task query contains an empty NPC name");
            }
            for row in &npc.rows {
                if row.query_level < 0 {
                    bail!("task query contains a negative level");
                }
                match row.resolution.as_str() {
                    "resolved" if !row.task_id.trim().is_empty() => resolved_rows += 1,
                    "blank" if row.task_id.is_empty() => {}
                    "unresolved" if !row.task_id.trim().is_empty() => {}
                    "resolved" | "blank" | "unresolved" => {
                        bail!("task query row does not match its resolution")
                    }
                    _ => bail!("task query contains an unknown resolution"),
                }
                query_rows.push(TaskQueryRow {
                    npc: npc.name.clone(),
                    task_id: row.task_id.clone(),
                    level: row.query_level,
                    destinations: destinations_by_npc
                        .get(&npc.name)
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
        if resolved_rows != presentation.summary.resolved_offer_slot_count
            || query_rows.len() != presentation.summary.offer_slot_count
        {
            bail!("task query row count mismatch");
        }

        let mut server_scripts = HashMap::with_capacity(self.server_scripts.len());
        for script in &self.server_scripts {
            if server_scripts.insert(script.id.as_str(), script).is_some() {
                bail!("duplicate server task IR id '{}'", script.id);
            }
        }
        let definition_ids = self
            .task_definitions
            .iter()
            .filter_map(|definition| (!definition.id.is_empty()).then_some(definition.id.as_str()))
            .collect::<HashSet<_>>();
        let selected_reset_ids = self
            .server_scripts
            .iter()
            .filter(|script| script.id.to_lowercase().starts_with("task\\删除任务\\"))
            .map(|script| script.id.clone())
            .collect::<HashSet<_>>();
        if selected_reset_ids.len() != presentation.summary.reset_capability_count {
            bail!("task reset presentation does not cover every selected reset IR script");
        }

        let mut seen_capabilities = HashSet::new();
        let mut seen_ir = HashSet::new();
        let mut reset_capabilities =
            HashMap::with_capacity(presentation.summary.task_with_reset_count);
        let mut reset_only_count = 0usize;
        for capability in presentation.reset_capabilities {
            let valid_capability_id = capability
                .capability_id
                .strip_prefix("task-reset:")
                .is_some_and(|suffix| {
                    suffix.len() == 24
                        && suffix
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                });
            if !valid_capability_id
                || !seen_capabilities.insert(capability.capability_id.clone())
                || !seen_ir.insert(capability.ir_id.clone())
                || !selected_reset_ids.contains(capability.ir_id.as_str())
            {
                bail!("invalid or duplicate task reset capability");
            }
            let script = server_scripts
                .get(capability.ir_id.as_str())
                .copied()
                .ok_or_else(|| {
                    anyhow!(
                        "task reset capability references missing IR '{}'",
                        capability.ir_id
                    )
                })?;
            let delete_count = script
                .instructions
                .iter()
                .filter(|instruction| {
                    instruction.op == "host_call" && instruction.host_name == "DeleTaskLog"
                })
                .count();
            if capability.basename.is_empty()
                || capability.ir_id
                    != xlqy3_shared::tr!("task\\删除任务\\{}.txt", capability.basename)
                || script.runtime != "server"
                || script.virtual_path != capability.virtual_path
                || script.source != capability.source
                || script.source.sha256.len() != 64
                || !script
                    .source
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                || script.source_vm_parse_status != "source-vm-parseable"
                || script.source_vm_parse_status != capability.parse_status
                || script.source_vm_first_invalid_line != capability.first_invalid_line
                || script.operation_counts != capability.operation_counts
                || capability.unsupported_instruction_count != 0
                || script
                    .operation_counts
                    .get("unsupported")
                    .copied()
                    .unwrap_or(0)
                    != 0
                || delete_count != capability.delete_task_log_call_count
            {
                bail!(
                    "task reset capability '{}' does not match its hash-pinned IR",
                    capability.capability_id
                );
            }
            if let Some(task_id) = capability.task_id.clone() {
                if task_id != capability.basename
                    || !definition_ids.contains(task_id.as_str())
                    || reset_capabilities.insert(task_id, capability).is_some()
                {
                    bail!("invalid or duplicate exact task reset mapping");
                }
            } else {
                reset_only_count += 1;
            }
        }
        if seen_ir != selected_reset_ids
            || reset_capabilities.len() != presentation.summary.task_with_reset_count
            || reset_only_count != presentation.summary.reset_without_task_count
        {
            bail!("task reset allowlist coverage mismatch");
        }
        self.reset_capabilities = reset_capabilities;
        self.query_rows = query_rows;
        self.task_hierarchies = presentation
            .tasks
            .into_iter()
            .filter(|task| !task.hierarchy.is_empty())
            .map(|task| {
                (
                    task.id.trim().to_string(),
                    task.hierarchy
                        .into_iter()
                        .map(|level| level.value)
                        .filter(|value| !value.is_empty())
                        .collect(),
                )
            })
            .collect();
        Ok(())
    }
}

impl TaskIrCatalogue {
    /// Source `[层次]` parent nodes of a task's log entry; empty for none.
    pub fn task_hierarchy(&self, task_id: &str) -> &[String] {
        self.task_hierarchies
            .get(task_id)
            .map_or(&[], Vec::as_slice)
    }

    pub fn query_rows(&self) -> &[TaskQueryRow] {
        &self.query_rows
    }

    pub fn script(&self, id: &str) -> Option<&IrScript> {
        let canonical = id.trim().replace('/', "\\");
        let canonical = canonical.trim_start_matches('\\');
        self.client_scripts
            .iter()
            .chain(self.server_scripts.iter())
            .find(|script| script.id.eq_ignore_ascii_case(canonical))
    }

    /// Install a process-local alias for one selected-client dialogue script.
    ///
    /// This is used only by the debug-simulation browser harness when it
    /// mirrors an original task provider onto the task's target map. The
    /// cloned instructions, source metadata and server-side VM execution stay
    /// unchanged; only the map-qualified lookup identity differs.
    pub(crate) fn install_debug_client_script_alias(
        &mut self,
        source_id: &str,
        alias_id: &str,
    ) -> Result<()> {
        let canonical = alias_id.trim().replace('/', "\\");
        let canonical = canonical.trim_start_matches('\\').to_string();
        anyhow::ensure!(!canonical.is_empty(), "empty debug dialogue alias");
        let mut script = self
            .script(source_id)
            .filter(|script| script.runtime.eq_ignore_ascii_case("client"))
            .cloned()
            .ok_or_else(|| anyhow!("unknown debug dialogue source script: {source_id}"))?;
        // Somebody else may have the same name on the target map.
        self.client_scripts
            .retain(|other| !other.id.eq_ignore_ascii_case(&canonical));
        script.id.clone_from(&canonical);
        script.virtual_path = format!("\\{canonical}");
        self.client_scripts.push(script);
        Ok(())
    }

    /// Whether starting this selected source script can consume the global
    /// active/deleted-character catalogue. Missing scripts fail closed.
    pub(crate) fn script_requires_character_catalogue(&self, id: &str) -> bool {
        let Some(root) = self.script(id) else {
            return true;
        };
        let mut pending = vec![root];
        let mut visited = HashSet::new();
        while let Some(script) = pending.pop() {
            if !visited.insert(script.id.to_ascii_lowercase()) {
                continue;
            }
            if script.instructions.iter().any(|instruction| {
                instruction.source_vm_reachable
                    && matches!(
                        instruction.host_name.as_str(),
                        "FindPlayer" | "RenamePlayer" | "GetDelName" | "RestorePlayer"
                    )
            }) {
                return true;
            }
            for handoff in script.instructions.iter().filter(|instruction| {
                instruction.source_vm_reachable && instruction.op == "script_handoff"
            }) {
                if handoff.normalized_target.is_empty() {
                    return true;
                }
                let Some(target) = self.script(&handoff.normalized_target) else {
                    return true;
                };
                pending.push(target);
            }
        }
        false
    }

    /// Exact selected-source repair for the unreachable 月光宝盒 kill gate.
    ///
    /// The Windows server only increments the four registered kill counters.
    /// Its selected 苦道人 client script has no RunTask handoff in state 3,
    /// so the server script which grants 月之宝盒 is otherwise never re-run.
    /// Keep this capability hash-pinned and server-selected: neither a browser
    /// nor a client packet may name an arbitrary script path.
    pub(crate) fn moon_box_kill_recheck_script(&self) -> Option<&IrScript> {
        let script = self
            .server_scripts
            .iter()
            .find(|script| script.id == r"task\主线任务\月光宝盒.txt")?;
        (script.runtime == "server"
            && script.virtual_path == r"\Task\主线任务\月光宝盒.txt"
            && script.source.path == "Usr/GameServer/Task/主线任务/月光宝盒.txt"
            && script.source.sha256
                == "e3550f4556ac75e6b20d3fb06b0272239478617e921552e848b48d1b2c0a281e"
            && script.source.bytes == 917
            && script.source_vm_parse_status == "source-vm-parseable"
            && script.source_vm_first_invalid_line.is_none())
        .then_some(script)
    }

    /// Resolve an exact selected task through the server-owned reset
    /// allowlist. Unlike general script handoffs this performs no trimming,
    /// slash normalization, or case folding.
    pub fn reset_script_for_task(
        &self,
        task_id: &str,
    ) -> Option<(&TaskResetCapability, &IrScript)> {
        let capability = self.reset_capabilities.get(task_id)?;
        let script = self
            .server_scripts
            .iter()
            .find(|script| script.id == capability.ir_id)?;
        Some((capability, script))
    }

    #[cfg(test)]
    pub fn reset_capability_count(&self) -> usize {
        self.reset_capabilities.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueYield {
    pub node_id: String,
    pub speaker: String,
    pub portrait: String,
    pub text: String,
    pub source_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceYield {
    pub node_id: String,
    pub speaker: String,
    pub portrait: String,
    pub text: String,
    pub choices: Vec<IrChoice>,
    pub source_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceTableRow {
    pub id: String,
    pub source_ordinal: i64,
    pub columns: [String; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceTableYield {
    pub node_id: String,
    pub title: String,
    pub rows: Vec<ChoiceTableRow>,
    pub source_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputYield {
    pub node_id: String,
    pub title: String,
    pub max_bytes: u16,
    pub password: bool,
    pub source_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffYield {
    pub command: String,
    pub target_runtime: String,
    pub target: String,
    pub normalized_target: String,
    pub resolution: String,
    pub source_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmYield {
    Dialogue(DialogueYield),
    Choice(ChoiceYield),
    /// `ShowChoice` toggles the independent KmChoice window and advances the
    /// VM immediately. The session delivers this as a non-blocking private
    /// presentation event.
    ChoiceTableShown(ChoiceTableYield),
    /// A later GetChoice/GetChoiceName instruction polls that window and is
    /// the actual blocking capability boundary.
    ChoiceTableWait(ChoiceTableYield),
    Input(InputYield),
    Handoff(HandoffYield),
    ScreenFade {
        target_level: u8,
        source_line: u32,
    },
    HostSuspended {
        kind: String,
        ticks: u32,
        source_line: u32,
    },
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostControl {
    Continue,
    Suspend { kind: String, ticks: u32 },
}

/// 飞升丹 scripts' gift boxes the remake no longer hands out (user 2026-11-19).
const REMOVED_ASCENSION_PACKS: [&str; 3] = ["飞升礼包", "三次飞升礼包", "四次飞升礼包"];
/// XLQY 3.0 completely removes 神器碎片/仙器碎片 from all legacy scripts and drops;
/// any legacy script attempting to grant them awards 强化宝石 instead.
pub(crate) const REMOVED_V3_SHARD_ITEMS: [&str; 4] = [
    xlqy3_shared::tr!("神器碎片"),
    xlqy3_shared::tr!("70级神器碎片"),
    xlqy3_shared::tr!("仙器碎片"),
    xlqy3_shared::tr!("70级仙器碎片"),
];
pub(crate) const SOURCE_SCREEN_FADE_MAX_LEVEL: u8 = 32;
pub(crate) const SOURCE_SCREEN_FADE_STEP_MS: u16 = 40;

/// One selected client's transient canvas brightness clock.
///
/// This is connection state, not character state. While no client script is
/// running, a dark canvas recovers one level after each complete 40 ms
/// activation interval. Starting a client script freezes that recovered level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceScreenFadeState {
    level: u8,
    recovery_started_at: Option<Instant>,
    last_completed_interaction_id: String,
    last_completed_fade_id: String,
}

impl Default for SourceScreenFadeState {
    fn default() -> Self {
        Self {
            level: SOURCE_SCREEN_FADE_MAX_LEVEL,
            recovery_started_at: None,
            last_completed_interaction_id: String::new(),
            last_completed_fade_id: String::new(),
        }
    }
}

impl SourceScreenFadeState {
    #[cfg(test)]
    pub(crate) fn from_level(level: u8) -> Result<Self> {
        anyhow::ensure!(
            level <= SOURCE_SCREEN_FADE_MAX_LEVEL,
            "source screen-fade level is outside 0..=32"
        );
        Ok(Self {
            level,
            ..Self::default()
        })
    }

    pub(crate) fn level_at(&self, now: Instant) -> u8 {
        let Some(started_at) = self.recovery_started_at else {
            return self.level;
        };
        let steps = now.saturating_duration_since(started_at).as_millis()
            / u128::from(SOURCE_SCREEN_FADE_STEP_MS);
        let recovered = u128::from(self.level).saturating_add(steps);
        recovered
            .min(u128::from(SOURCE_SCREEN_FADE_MAX_LEVEL))
            .try_into()
            .expect("bounded source screen-fade level")
    }

    fn freeze(&mut self, now: Instant) -> u8 {
        self.level = self.level_at(now);
        self.recovery_started_at = None;
        self.level
    }

    fn begin_recovery(&mut self, now: Instant) {
        self.recovery_started_at = (self.level < SOURCE_SCREEN_FADE_MAX_LEVEL).then_some(now);
    }

    fn set_level(&mut self, level: u8) {
        debug_assert!(level <= SOURCE_SCREEN_FADE_MAX_LEVEL);
        self.level = level;
        self.recovery_started_at = None;
    }

    fn remember_completion(&mut self, interaction_id: &str, fade_id: &str) {
        self.last_completed_interaction_id = interaction_id.to_string();
        self.last_completed_fade_id = fade_id.to_string();
    }

    pub(crate) fn is_completed_capability(&self, interaction_id: &str, fade_id: &str) -> bool {
        !fade_id.is_empty()
            && self.last_completed_interaction_id == interaction_id
            && self.last_completed_fade_id == fade_id
    }
}

#[derive(Debug, Clone)]
struct PendingScreenFade {
    interaction_id: String,
    fade_id: String,
    sequence: u64,
    from_level: u8,
    target_level: u8,
    deadline: Instant,
    acknowledged: bool,
}

#[derive(Debug, Clone)]
struct PendingDialogueNode {
    node_id: String,
    kind: DialogueNodeKind,
    input_max_bytes: u16,
    message: S2cMsg,
}

/// One authenticated player's capability-scoped source dialogue execution.
/// It owns a small clone of one compiled script; the 31 MB catalogue remains
/// server-only and is never serialized to a client.
#[derive(Clone)]
pub struct TaskDialogueSession {
    pub interaction_id: String,
    pub npc_id: String,
    vm: TaskVm,
    handoff_stack: Vec<(
        TaskVm,
        Option<String>,
        Option<String>,
        bool,
        Option<TaskItemProfile>,
        Option<TaskTravelProfile>,
    )>,
    pending: Option<PendingDialogueNode>,
    task_context: Option<String>,
    source_script_name: Option<String>,
    add_reward_log: bool,
    item_profile: TaskItemProfile,
    travel_profile: TaskTravelProfile,
    deferred_client_scripts: Vec<String>,
    item_use: Option<TaskItemUseContext>,
    /// The bag/quick slot that started an item session. Unlike `item_use` it
    /// survives `UseItem(0)` and the outer consume so a follow-up
    /// `\Task\特殊道具` script can find a quick-bar item (see item_origin.rs).
    item_origin: Option<Box<TaskItemUseContext>>,
    item_was_consumed: Option<bool>,
    requires_entity_target: bool,
    deleted_character_counts: HashMap<String, u32>,
    active_character_names: HashSet<String>,
    /// Selected `KmScript::m_SpcName`. `RenamePlayer` replaces this
    /// immediately so later `MsgLog` calls in the same source run use the new
    /// actor name while the authenticated owner still holds the old row key.
    script_actor_name: String,
    /// Per-execution replacement for the selected server's process-global
    /// `GmGroup` pointer. Failure clears this identity but does not reset the
    /// current script subject alias.
    script_guild_name: Option<String>,
    source_sleep_deadline: Option<Instant>,
    /// How often in a row a timer of this dialogue has failed.
    timer_failures: u32,
    screen_fade: SourceScreenFadeState,
    screen_fade_sequence: u64,
    pending_screen_fade: Option<PendingScreenFade>,
    client_script_running: bool,
    /// Gameplay wall clock captured by the authoritative world for this
    /// source interaction. Controlled E2E worlds can therefore exercise
    /// `CheckTime` and `DayOfWeek` without depending on the Mac's real clock.
    source_unix_ms: Option<u64>,
    /// Remake always-open treasure caves (`world::source_activity_minute::
    /// always_open`): normalized ids of the entry scripts whose `CheckTime`
    /// reports "inside the window" for this interaction.
    always_open_time_window_scripts: Vec<String>,
    /// Connection-local selected-client `KmScript::m_VarList` integers.
    ///
    /// `KmScript::Load` replaces the program but deliberately does not clear
    /// this table. It is therefore distinct from both a particular VM and the
    /// server character's durable `m_TaskVar`.
    client_variables: HashMap<String, i64>,
    /// Text cells of the same selected-client `m_VarList` for this source
    /// interaction (`KsVarList` is text; `client_variables` above is its
    /// integer projection kept for the connection API).
    client_text_variables: HashMap<String, String>,
    /// Selected server `GmScript->m_VarList` for this interaction.
    ///
    /// The Windows server owns exactly one `KsScript` whose variable list is
    /// never cleared: it is shared by every server script, every RunTask
    /// chain (a callee sees its caller's variables), NPC death scripts and all
    /// players, and it is never seeded from `m_TaskVar` (scripts must call
    /// GetTaskVar/GetTaskLog). When the authoritative world supplies its
    /// process-wide `SourceDeathScriptCatalogue`, every server activation
    /// loads that single table and stores it back, matching the original
    /// lifetime. Without that catalogue (isolated callers and tests) this
    /// interaction-local list is the residual approximation: it starts
    /// empty and is shared only within one source interaction.
    server_variables: SourceVarList,
    /// `TMainForm::OpenTreasure` sets `m_VarList[chest]` to 1 before Load and
    /// back to 0 after the script returns (GameMain.cpp:14085-14088).
    scoped_server_variable: Option<String>,
    scoped_server_variable_pending: bool,
    /// Connection-local Windows `KmDialog::m_ItemSel`. This is deliberately
    /// separate from both the VM variable table and durable task state.
    compact_selection: i64,
    /// 「兑换10个」 (exchange_batch.rs): the pending confirmation prompt it was
    /// appended to (site, the source confirm choice id).
    exchange_prompt: Option<(usize, String)>,
    /// The pending 藏仙 line that is followed by 兑换1个 / 兑换10个 (site).
    exchange_line: Option<usize>,
    /// The pending server 兑换1个 / 兑换10个 choice after that line (site).
    exchange_quantity: Option<usize>,
    /// A chosen 兑换10个 waiting for its RunTask handoff (site).
    exchange_requested: Option<usize>,
    /// Further runs of the running exchange script: (site, runs left, the
    /// item count held when the current run started).
    exchange_repeat: Option<(usize, u16, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TaskItemUseContext {
    container: ItemContainer,
    slot: u16,
    expected_item: ItemSlot,
    consume: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct TaskItemProfile {
    expires_at_day: i32,
    cash_shop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemGrant {
    pub name: String,
    pub quantity: u16,
    pub bound: bool,
    pub cash_shop: bool,
    pub expires_at_day: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskGlobalItemOwnerScope {
    /// `TMainForm::GiveItemToAll` walks admitted network links.
    AcceptedConnections,
    /// `GmFuncBuyItemForMap` walks the actor's current `KsMap::m_SpcList`.
    MapPlayers { map_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemRecipient {
    pub name: String,
    /// The source carry-list gate is evaluated at host-call time. A false
    /// value means the recipient gets only the exact full-list message.
    pub receive: bool,
    /// Whether `m_Link` existed at the same snapshot. Linkless managed
    /// recipients keep granted pickup nodes but lose private messages.
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemOperation {
    pub grant: Option<TaskGlobalItemGrant>,
    pub full_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemIntent {
    /// Exact source population and traversal order captured when the host
    /// executes. The initiating owner is retained even though its mutation is
    /// staged locally to avoid a self-channel wait.
    pub recipients: Vec<TaskGlobalItemRecipient>,
    pub grant: TaskGlobalItemGrant,
    pub actor_name: String,
    pub actor_audit: Option<TaskAuditIntent>,
    pub owner_scope: TaskGlobalItemOwnerScope,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct TaskTravelProfile {
    pending_map: Option<String>,
}

#[derive(Debug)]
pub struct DialogueAdvance {
    /// A source `Sleep` suspension intentionally emits no browser frame.
    /// Every ordinary dialogue, input, choice, and completion advance still
    /// carries exactly one typed node.
    pub message: Option<S2cMsg>,
    /// Private renderer events which must be delivered before `message`.
    /// Automatic fade recovery shares an advance with the terminal dialogue
    /// node but never blocks or acknowledges the VM.
    pub presentation_messages: Vec<S2cMsg>,
    pub complete: bool,
    pub mutated: bool,
    pub effects: TaskMutationEffects,
    pub(crate) world_actions: Vec<TaskWorldAction>,
    pub(crate) database_actions: Vec<TaskDatabaseAction>,
}

#[derive(Debug)]
pub(crate) enum ScreenFadeCompletion {
    Waiting,
    Duplicate,
    Advanced(DialogueAdvance),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskDatabaseAction {
    RestoreCharacter { name: String },
    RenamePlayer { new_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskRemoteRecallPolicy {
    RandomFate {
        actor_gender: xlqy3_shared::models::Gender,
    },
    NamedPlayer,
    NamedRedPlayer,
    TeamMember {
        party_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteRecallIntent {
    pub target_name: String,
    pub destination_map: String,
    pub destination_x: u16,
    pub destination_y: u16,
    pub interaction_id: String,
    pub unavailable_message: String,
    pub policy: TaskRemoteRecallPolicy,
}

/// One selected-server mutation applied to the exact-two live teammate.
///
/// The initiating VM can identify the target from an immutable snapshot but
/// never mutates another session's `PlayerState` directly. The authenticated
/// target owner revalidates the party/map relationship, applies these in
/// source order, and proposes one atomic multi-player save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskTeammateMutation {
    SetVariable {
        name: String,
        value: i32,
    },
    AddLog {
        name: String,
    },
    SetLog {
        name: String,
        value: i32,
    },
    DeleteLog {
        name: String,
    },
    /// Selected-server `SetPartnerBody`: replace the exact live teammate's
    /// body/clothes word and clear weapon/mount appearance after the target
    /// owner revalidates the directional partner gate.
    SetPartnerBody {
        appearance: u16,
    },
    /// Selected-server `AddPartnerFavor`: add favor using the target
    /// character's own flag state, not the initiating character's flags.
    AddPartnerFavor {
        value: i32,
    },
    /// Selected-server `MakePartner`: after the actor-side source gates, the
    /// exact-two live target owner is assigned back to the actor and both
    /// characters' favor is reset.
    MakePartner,
    /// Selected-server `FreePartner`: clear only an online globally resolved
    /// target that still names the actor. Unlike the team hosts, this has no
    /// party, same-map, sex, death, or leadership requirement.
    FreePartner,
    /// Selected-server `MakeMarry`: after the actor-side exact-two,
    /// opposite-sex, unmarried, and reciprocal-partner gates, mark the
    /// authenticated teammate owner as married in the same atomic save.
    MakeMarry,
    /// Selected-server `FreeMarry`: clear an online globally resolved target
    /// only while it still names the actor. The actor is cleared regardless,
    /// so this remote half is deliberately optional rather than required.
    FreeMarry,
    /// Selected-server `BecomeMaster`: after the actor-side exact-two and
    /// level/relationship gates, assign the authenticated low-level teammate's
    /// master back to the actor in the same required atomic save.
    BecomeMaster,
    /// What an apprentice gets for 出师, once in its life.
    PayApprentice {
        reward: ReleaseReward,
    },
    /// Selected-server `ReleaseMaster`: after the actor-side exact-two,
    /// graduation-level, and reciprocal master/apprentice gates, clear the
    /// authenticated apprentice's master in the same required atomic save.
    ReleaseMaster,
    /// Selected-server `AddTeamExp`: add signed experience to the exact live
    /// teammate through that character's authenticated owner.
    AddExperience {
        value: i32,
    },
    /// Selected-server `AddExpToTeam`: add signed experience to one living
    /// same-map member of an arbitrary-size party through that character's
    /// authenticated owner. The initiating actor is applied locally instead.
    AddPartyExperience {
        value: i32,
    },
    /// Selected-server `GiveTeamGold`: apply the source signed gold clamp to
    /// the exact live teammate through that character's authenticated owner.
    GiveGold {
        value: i32,
    },
    /// Selected-server `AddTeamFame`: apply the source signed nonnegative fame
    /// clamp to the exact live teammate through that character's owner.
    AddFame {
        value: i32,
    },
    /// Selected-server `TakeTeamItem`: consume the exact first qualifying
    /// carry-list node observed by the initiating VM. The target owner must
    /// re-run the ordered/date/quantity search and reject the whole command
    /// if that selected node changed before preparation.
    ConsumeCarryItem {
        expected: crate::world::SourceCarryItemSnapshot,
        quantity: u16,
    },
    /// Selected-server `GiveTeamItem`: adopt one fully materialized ordinary
    /// source item into the exact teammate's authoritative bag.
    GrantSourceItem {
        item: ItemSlot,
    },
    /// Selected-server `GiveTeamTaskItem`: adopt one fully materialized
    /// script-profiled item (including the implicit star zero).
    GrantTaskItem {
        item: ItemSlot,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteTeammateMutationIntent {
    pub target_name: String,
    pub actor_map: String,
    pub party_id: String,
    pub mutation: TaskTeammateMutation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteClientTeamVariableIntent {
    pub target_name: String,
    pub actor_map: String,
    pub party_id: String,
    pub name: String,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskAuditIntent {
    pub category: String,
    pub actor: String,
    pub text: String,
}

fn source_item_audit_text(
    name: &str,
    quantity: u16,
    audit: &crate::world::SourceItemAuditSnapshot,
) -> String {
    xlqy3_shared::tr!(
        "物品={name},数量={quantity},类别={},品质={},五行={},镶嵌={},属性={},强化={}",
        audit.item_class,
        audit.quality,
        audit.wu_xing as u8,
        audit.gem_count,
        audit.appearance_flags,
        audit.enchant,
    )
}

pub(crate) fn source_item_audit_from_slot(
    operation: &str,
    actor: &str,
    item: &ItemSlot,
) -> Option<TaskAuditIntent> {
    crate::items::source_item_loggable(item).then(|| {
        let audit = crate::world::SourceItemAuditSnapshot::from_item(item);
        TaskAuditIntent {
            category: operation.into(),
            actor: actor.into(),
            text: source_item_audit_text(&item.name, item.quantity, &audit),
        }
    })
}

fn source_item_audit_from_carry(
    operation: &str,
    actor: &str,
    item: &crate::world::SourceCarryItemSnapshot,
) -> Option<TaskAuditIntent> {
    item.audit.source_loggable().then(|| TaskAuditIntent {
        category: operation.into(),
        actor: actor.into(),
        text: source_item_audit_text(&item.name, item.quantity, &item.audit),
    })
}

/// One transient source `KmEffect` attached to the authenticated VM actor.
///
/// The same immutable record feeds the actor-private response and the
/// post-commit map publication so both clients construct the identical source
/// effect graph without granting the presentation any combat authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskActorEffectPresentation {
    pub cast_id: String,
    pub actor_name: String,
    pub skill_id: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
}

impl TaskActorEffectPresentation {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            cast_id: self.cast_id.clone(),
            geometry_seed: self.cast_id.clone(),
            actor_id: crate::world::player_entity_id(&self.actor_name),
            target_id: String::new(),
            skill_id: self.skill_id.clone(),
            level: 1,
            actor_x: self.x,
            actor_y: self.y,
            target_x: self.x,
            target_y: self.y,
            direction: self.direction,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            map_id: self.map_id.clone(),
            timer_carry: 0,
            duration_ms: 0,
        }
    }
}

/// One typed, ephemeral presentation broadcast to every connected subscriber
/// of the actor's current map after the enclosing transaction commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskMapPresentation {
    pub event_id: String,
    pub map_id: String,
    pub kind: xlqy3_shared::models::MapPresentationKind,
    pub definition_id: String,
}

impl TaskMapPresentation {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::MapPresentation {
            event_id: self.event_id.clone(),
            map_id: self.map_id.clone(),
            kind: self.kind,
            definition_id: self.definition_id.clone(),
        }
    }
}

/// One private selected-client task-window mutation released only after the
/// enclosing authoritative script transaction commits. The durable source
/// log remains unchanged by this presentation event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskVisibleTaskLogDeletion {
    pub event_id: String,
    pub task_id: String,
}

impl TaskVisibleTaskLogDeletion {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::VisibleTaskLogDeleted {
            event_id: self.event_id.clone(),
            task_id: self.task_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskPresentationEvent {
    SystemMessage(String),
    ActorEffect(TaskActorEffectPresentation),
    VisibleTaskLogDeletion(TaskVisibleTaskLogDeletion),
    Panel {
        kind: xlqy3_shared::models::TaskPanelKind,
        value: String,
        npc_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskWorldAction {
    /// Source `CreateGroup`: install the guild only after the actor save has
    /// crossed the authenticated command's durable boundary.
    GuildCreate {
        name: String,
        master: String,
        level: u8,
    },
    Spawn(crate::death_scripts::SourceSpawnIntent),
    /// Selected-server `Summon(path, level)`: replace the actor's one
    /// connection-transient owned summon only after the enclosing task/item
    /// command crosses its durable boundary.
    ReplaceSummon(crate::summons::SourceSummonIntent),
    DeleteNpcs {
        map_id: String,
        npc_name: String,
    },
    NpcAttackPlayer {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    HideNpc {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    RandomizeNearNpc {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    DropFloorItem {
        map_id: String,
        item: ItemSlot,
        x: u16,
        y: u16,
        owner: String,
    },
    /// Selected-server `SetTeamExp`: replace the volatile process-wide cap
    /// used to multiply the ordinary NPC contribution reward base.
    SetTeamExp {
        value: i32,
    },
    /// Selected-server `FreeNpc` / `LoadNpc`: clear every ordinary NPC on all
    /// source-filename matches, optionally rebuilding the retained catalogue.
    ResetMapNpcs {
        query: String,
        reload: bool,
    },
    SetMapPk {
        map_id: String,
        pk_mode: u8,
    },
    ActorEffect(TaskActorEffectPresentation),
    MapPresentation(TaskMapPresentation),
    WorldMessage {
        text: String,
        kind: xlqy3_shared::models::SystemLineKind,
    },
    /// A line of the system to one other player.
    TellPlayer {
        name: String,
        text: String,
    },
    /// Ordering boundary inside the positive `AddHonor` host. Actions before
    /// this marker publish after the owning save but before the task teleport;
    /// actions after it publish after the move. It must never reach `World`.
    TaskTravelBarrier,
    /// Selected-server `GiveItemToAll`: the actor's copy is staged locally,
    /// while every other accepted-link owner proposes a fresh item instance
    /// for the same atomic authenticated transaction.
    GlobalItem(TaskGlobalItemIntent),
    /// Must be intercepted by the authenticated command transaction before
    /// ordinary world actions publish. The target session owns the mutation
    /// and proposes its relocated state for one atomic multi-player save.
    RemoteRecall(TaskRemoteRecallIntent),
    /// Like `RemoteRecall`, this must be intercepted before ordinary world
    /// publication. The target session owns the durable task-state mutation.
    RemoteTeammateMutation(TaskRemoteTeammateMutationIntent),
    /// Preserve source audit ordering while deferring the decision until the
    /// remote relationship owner has accepted its half. The authenticated
    /// transaction replaces this marker with its audit rows only for an
    /// accepted target; it must never reach `World`.
    RemoteTeammateAudits {
        target_name: String,
        audits: Vec<TaskAuditIntent>,
    },
    /// Selected-client `SetTeamVar` is a `组队变量` command which the server
    /// forwards as one transient `TaskVar` packet. It changes only the exact
    /// live teammate's connection-local client script variables.
    RemoteClientTeamVariable(TaskRemoteClientTeamVariableIntent),
    AuditLog {
        category: String,
        actor: String,
        text: String,
    },
}

impl TaskWorldAction {
    pub fn announcement(text: impl Into<String>) -> Self {
        Self::WorldMessage {
            text: text.into(),
            kind: xlqy3_shared::models::SystemLineKind::Announcement,
        }
    }

    pub fn celebration(text: impl Into<String>) -> Self {
        Self::WorldMessage {
            text: text.into(),
            kind: xlqy3_shared::models::SystemLineKind::Celebration,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskCraftResultEffect {
    pub ok: bool,
    pub operation: String,
    pub output: String,
    pub consumed: Vec<String>,
    pub reason: String,
    pub gold: u64,
    pub numen: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskMutationEffects {
    pub inventory_changed: bool,
    pub gold_changed: bool,
    pub fame_changed: bool,
    pub honor_changed: bool,
    pub state_changed: bool,
    pub appearance_changed: bool,
    pub attributes_changed: bool,
    pub skills_changed: bool,
    pub leveled_up: bool,
    pub travel_changed: bool,
    pub system_messages: Vec<String>,
    pub(crate) presentations: Vec<TaskPresentationEvent>,
    pub craft_results: Vec<TaskCraftResultEffect>,
    /// `OpenEquipmentUpgrade` (欧冶子 我要升级装备) opened the one-step
    /// upgrade preview; the session sends it with the other effects.
    pub equipment_upgrade_opened: bool,
    /// Client `EnhanceItem()` (欧冶子 我想要进行装备强化): open the 生活技能
    /// window and, when non-empty, ask this 确定开始强化吗？ sentence.
    pub enhance_prompt: Option<String>,
    /// Ordered selected-server `NM_TASK_VAR` equivalents. The Windows server
    /// sends these writes to the selected client even when a later
    /// `DelTaskVar` removes the durable value in the same source activation.
    pub(crate) client_task_variable_updates: Vec<(String, i32)>,
}

impl TaskMutationEffects {
    fn merge(&mut self, other: Self) {
        self.inventory_changed |= other.inventory_changed;
        self.gold_changed |= other.gold_changed;
        self.fame_changed |= other.fame_changed;
        self.honor_changed |= other.honor_changed;
        self.state_changed |= other.state_changed;
        self.appearance_changed |= other.appearance_changed;
        self.attributes_changed |= other.attributes_changed;
        self.skills_changed |= other.skills_changed;
        self.leveled_up |= other.leveled_up;
        self.travel_changed |= other.travel_changed;
        self.system_messages.extend(other.system_messages);
        self.presentations.extend(other.presentations);
        self.craft_results.extend(other.craft_results);
        self.equipment_upgrade_opened |= other.equipment_upgrade_opened;
        if other.enhance_prompt.is_some() {
            self.enhance_prompt = other.enhance_prompt;
        }
        self.client_task_variable_updates
            .extend(other.client_task_variable_updates);
    }
}

#[derive(Default)]
struct TaskRuntime<'a> {
    objectives: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    items: Option<&'a crate::items::ItemCatalogue>,
    crafting: Option<&'a crate::crafting::CraftingCatalogue>,
    skills: Option<&'a crate::skills::SkillCatalogue>,
    ir: Option<&'a TaskIrCatalogue>,
    portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
    passability: Option<&'a crate::passability::PassabilityMap>,
    online_players: Option<&'a crate::world::SourceConnectionSnapshot>,
    maps: Option<&'a HashMap<String, crate::world::MapInstance>>,
    drops: Option<&'a mut crate::loot::SourceDropCatalogue>,
    flowers: Option<&'a crate::flowers::SourceFlowerCatalogue>,
    rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
}

impl TaskDialogueSession {
    fn script_requires_character_catalogue(script: &IrScript) -> bool {
        script.instructions.iter().any(|instruction| {
            instruction.source_vm_reachable
                && (matches!(
                    instruction.host_name.as_str(),
                    "FindPlayer" | "RenamePlayer" | "GetDelName" | "RestorePlayer"
                ) || (instruction.op == "script_handoff"
                    && instruction.target_runtime == "server"))
        })
    }

    pub fn new(script: &IrScript, npc_id: String, player: &PlayerState) -> Result<Self> {
        let mut vm = TaskVm::new(script)?;
        // The selected client seeds its `m_VarList` with every stored
        // 任务变量 text at login (client GameMain.cpp:954-962). A server VM
        // starts from the server's own `m_VarList`, loaded per activation.
        let client_variables = player
            .task_vars
            .iter()
            .map(|(name, value)| (name.clone(), i64::from(*value)))
            .collect::<HashMap<_, _>>();
        let mut client_text_variables = player.task_strings.clone();
        for (name, value) in &client_variables {
            client_text_variables.insert(name.clone(), value.to_string());
        }
        if script.runtime == "client" {
            *vm.variable_list_mut() =
                client_variable_list(&client_text_variables, &client_variables);
        }
        Ok(Self {
            interaction_id: Uuid::new_v4().to_string(),
            npc_id,
            vm,
            exchange_prompt: None,
            exchange_line: None,
            exchange_quantity: None,
            exchange_requested: None,
            exchange_repeat: None,
            handoff_stack: Vec::new(),
            pending: None,
            task_context: source_task_context(script),
            source_script_name: source_script_name(script),
            add_reward_log: source_reward_logging(script),
            item_profile: TaskItemProfile::default(),
            travel_profile: TaskTravelProfile::default(),
            deferred_client_scripts: Vec::new(),
            item_use: None,
            item_origin: None,
            item_was_consumed: None,
            requires_entity_target: true,
            deleted_character_counts: HashMap::new(),
            active_character_names: HashSet::new(),
            script_actor_name: player.name.clone(),
            script_guild_name: None,
            source_sleep_deadline: None,
            timer_failures: 0,
            screen_fade: SourceScreenFadeState::default(),
            screen_fade_sequence: 0,
            pending_screen_fade: None,
            client_script_running: false,
            source_unix_ms: None,
            always_open_time_window_scripts: Vec::new(),
            client_variables,
            client_text_variables: client_text_variables.into_inner(),
            server_variables: SourceVarList::default(),
            scoped_server_variable: None,
            scoped_server_variable_pending: false,
            compact_selection: 0,
        })
    }

    pub(crate) fn new_item_script(
        script: &IrScript,
        player: &PlayerState,
        use_intent: &crate::inventory::ItemScriptUse,
    ) -> Result<Self> {
        anyhow::ensure!(
            script.runtime == "server",
            "item use entry must be a server script"
        );
        let selected = task_item_slot(player, use_intent.container, use_intent.slot)?
            .as_ref()
            .ok_or_else(|| anyhow!("selected item disappeared before its source script"))?;
        anyhow::ensure!(
            selected == &use_intent.selected_item,
            "selected item changed before its source script"
        );
        let mut session = Self::new(
            script,
            format!("item/{}", use_intent.selected_item.name),
            player,
        )?;
        session.item_profile.expires_at_day = use_intent.selected_item.expires_at_day;
        session.item_use = Some(TaskItemUseContext {
            container: use_intent.container,
            slot: use_intent.slot,
            expected_item: use_intent.selected_item.clone(),
            consume: true,
        });
        session.item_origin = session.item_use.clone().map(Box::new);
        session.requires_entity_target = false;
        Ok(session)
    }

    /// Build a server-owned automatic/profile script that is not tied to an
    /// NPC interaction target. Login and timer scripts use the same VM and
    /// transactional response boundary, but must not be cancelled merely
    /// because no talkable map entity owns them.
    pub(crate) fn new_detached_script(
        script: &IrScript,
        source_id: String,
        player: &PlayerState,
    ) -> Result<Self> {
        let mut session = Self::new(script, source_id, player)?;
        session.requires_entity_target = false;
        Ok(session)
    }

    pub(crate) fn requires_entity_target(&self) -> bool {
        self.requires_entity_target
    }

    /// Arm 10-at-a-time batching for assistant 魔魄 auto-exchange when the
    /// player holds at least 10 魔魄 across bag and quick bar.
    pub(crate) fn enable_assistant_exchange_batch(&mut self, player: &PlayerState) {
        let Some(site) = exchange_batch::assistant_site(&self.vm.script.id) else {
            return;
        };
        let batch = exchange_batch::get(site);
        let runs = exchange_batch::runs(batch, player);
        self.exchange_repeat =
            (runs > 1).then(|| (site, runs - 1, exchange_batch::held(player, batch.item)));
    }

    /// Server-owned OpenTreasure scope, not a durable task-variable write and
    /// never seeded from a browser dialogue response. The caller must validate
    /// the chest and stage consumption of its exact carry-list key first.
    pub(crate) fn new_treasure_script(
        script: &IrScript,
        chest_name: &str,
        player: &PlayerState,
    ) -> Result<Self> {
        anyhow::ensure!(
            script.runtime == "server"
                && script.id == xlqy3_shared::tr!(fmt "task\\宝箱\\{chest_name}.txt")
                && script.virtual_path == xlqy3_shared::tr!(fmt "\\Task\\宝箱\\{chest_name}.txt")
                && script.source_vm_parse_status == "source-vm-parseable"
                && script.source_vm_first_invalid_line.is_none(),
            "invalid selected treasure script"
        );
        let mut session =
            Self::new_detached_script(script, format!("treasure/{chest_name}"), player)?;
        session.scoped_server_variable = Some(chest_name.into());
        session.scoped_server_variable_pending = true;
        Ok(session)
    }

    /// Whether continuing the pending dialogue can consume a global character
    /// catalogue snapshot.  Loading that snapshot scans every stored
    /// character, so it must be capability-driven rather than attached to
    /// every dialogue response.  A server handoff remains conservative because
    /// the callee is resolved by the catalogue while the command is executing.
    pub(crate) fn requires_character_catalogue_on_response(&self) -> bool {
        Self::script_requires_character_catalogue(&self.vm.script)
            || self
                .handoff_stack
                .iter()
                .any(|(vm, ..)| Self::script_requires_character_catalogue(&vm.script))
    }

    pub(crate) fn item_was_consumed(&self) -> Option<bool> {
        self.item_was_consumed
    }

    pub(crate) fn set_deleted_character_counts(&mut self, counts: HashMap<String, u32>) {
        self.deleted_character_counts = counts;
    }

    pub(crate) fn set_active_character_names(&mut self, names: HashSet<String>) {
        self.active_character_names = names;
    }

    pub(crate) fn apply_source_unix_ms(&mut self, unix_ms: u64) {
        self.source_unix_ms = Some(unix_ms);
    }

    /// Entry scripts (normalized ids, see
    /// `World::always_open_entry_scripts`) whose `CheckTime` is open.
    pub(crate) fn apply_always_open_time_window_scripts(&mut self, scripts: Vec<String>) {
        self.always_open_time_window_scripts = scripts;
    }

    fn script_time_windows_always_open(&self) -> bool {
        let id = self
            .vm
            .script
            .id
            .trim()
            .replace('/', "\\")
            .trim_start_matches('\\')
            .to_lowercase();
        self.always_open_time_window_scripts.contains(&id)
    }

    pub(crate) fn pending_message(&self) -> Option<S2cMsg> {
        self.pending.as_ref().map(|pending| pending.message.clone())
    }

    /// End a source dialogue because its authoritative world/session owner is
    /// no longer valid or an explicit session lifecycle (such as revive) has
    /// stopped the selected-client script. This is deliberately not
    /// representable as a browser `DialogueResponseKind`: source Talk and
    /// compact Select have no generic close action, so a client response must
    /// always match the pending widget's exact continuation contract.
    pub(crate) fn abort_for_authoritative_lifecycle(&mut self) -> Result<DialogueAdvance> {
        anyhow::ensure!(
            self.pending.is_some()
                || self.source_sleep_deadline.is_some()
                || self.pending_screen_fade.is_some()
                || self.client_script_running,
            "dialogue session has no active source lifecycle to abort"
        );
        self.pending = None;
        self.source_sleep_deadline = None;
        self.pending_screen_fade = None;
        Ok(self.end_node(
            false,
            TaskMutationEffects::default(),
            Vec::new(),
            Vec::new(),
        ))
    }

    /// The step a timer started has failed: every timer that is due waits,
    /// four times as long after each failure. False when the script has
    /// failed too often to go on.
    pub(crate) fn postpone_failed_timers(&mut self, now: Instant) -> bool {
        const FIRST_RETRY: Duration = Duration::from_millis(100);
        const TRIES: u32 = 5;
        self.timer_failures += 1;
        if self.timer_failures >= TRIES {
            return false;
        }
        let again = now + FIRST_RETRY * 4_u32.pow(self.timer_failures - 1);
        if let Some(deadline) = &mut self.source_sleep_deadline {
            *deadline = again.max(*deadline);
        }
        if let Some(fade) = &mut self.pending_screen_fade {
            fade.deadline = again.max(fade.deadline);
        }
        true
    }

    pub(crate) fn source_sleep_deadline(&self) -> Option<Instant> {
        self.source_sleep_deadline
    }

    pub(crate) fn screen_fade_deadline(&self) -> Option<Instant> {
        self.pending_screen_fade
            .as_ref()
            .filter(|pending| pending.acknowledged)
            .map(|pending| pending.deadline)
    }

    pub(crate) fn pending_screen_fade_message(&self) -> Option<S2cMsg> {
        self.pending_screen_fade
            .as_ref()
            .map(Self::blocking_screen_fade_message)
    }

    pub(crate) fn apply_connection_screen_fade(&mut self, state: &SourceScreenFadeState) {
        self.screen_fade.clone_from(state);
    }

    pub(crate) fn connection_screen_fade(&self) -> &SourceScreenFadeState {
        &self.screen_fade
    }

    /// Seed a newly loaded source script from the owning connection's global
    /// selected-client variable table. Loading a Windows script retains this
    /// table, including transient teammate packets and prior client `Let`s.
    pub(crate) fn apply_connection_client_variables(&mut self, variables: &HashMap<String, i64>) {
        self.client_variables.clone_from(variables);
        for (name, value) in variables {
            if source_atoi_i64(self.client_text_variables.get(name)) != Some(*value) {
                self.client_text_variables
                    .insert(name.clone(), value.to_string());
            }
        }
        let apply = |vm: &mut TaskVm| {
            if vm.script.runtime == "client" {
                for (name, value) in variables {
                    if vm.variables().get(name) != Some(value) {
                        vm.variable_list_mut().insert(name.clone(), *value);
                    }
                }
            }
        };
        apply(&mut self.vm);
        for (vm, ..) in &mut self.handoff_stack {
            apply(vm);
        }
    }

    pub(crate) fn connection_client_variables(&self) -> &HashMap<String, i64> {
        &self.client_variables
    }

    pub(crate) fn apply_connection_compact_selection(&mut self, selection: i64) {
        self.compact_selection = selection;
        let apply = |vm: &mut TaskVm| {
            if vm.script.runtime == "client" {
                vm.set_compact_selection(selection);
            }
        };
        apply(&mut self.vm);
        for (vm, ..) in &mut self.handoff_stack {
            apply(vm);
        }
    }

    pub(crate) fn connection_compact_selection(&self) -> i64 {
        self.compact_selection
    }

    /// Apply the selected server's `NM_TASK_VAR` packet to any suspended
    /// client VM owned by this web session and to the connection-global table
    /// used by later script loads. This packet never changes durable server
    /// task-variable state.
    pub(crate) fn apply_remote_client_task_variable(&mut self, name: &str, value: i32) {
        self.client_variables
            .insert(name.to_string(), i64::from(value));
        self.client_text_variables
            .insert(name.to_string(), value.to_string());
        let apply = |vm: &mut TaskVm| {
            if vm.script.runtime == "client" {
                vm.variable_list_mut()
                    .insert(name.to_string(), i64::from(value));
            }
        };
        apply(&mut self.vm);
        for (vm, ..) in &mut self.handoff_stack {
            apply(vm);
        }
    }

    fn finish_item_use(&mut self, player: &mut PlayerState) -> Result<bool> {
        let Some(item_use) = self.item_use.take() else {
            return Ok(false);
        };
        if !item_use.consume {
            self.item_was_consumed = Some(false);
            return Ok(false);
        }
        let removed_source_instance_id = {
            let slot = task_item_slot_mut(player, item_use.container, item_use.slot)?;
            let item = slot
                .as_mut()
                .ok_or_else(|| anyhow!("selected item disappeared during its source script"))?;
            anyhow::ensure!(
                same_task_item_identity(item, &item_use.expected_item) && item.quantity > 0,
                "selected item changed during its source script"
            );
            item.quantity -= 1;
            if item.quantity == 0 {
                let source_instance_id = item.source_instance_id;
                *slot = None;
                Some(source_instance_id)
            } else {
                None
            }
        };
        if let Some(source_instance_id) = removed_source_instance_id {
            player
                .inventory
                .note_source_item_removed(source_instance_id);
        }
        self.item_was_consumed = Some(true);
        Ok(true)
    }

    #[cfg(test)]
    pub fn start(&mut self, player: &mut PlayerState) -> Result<DialogueAdvance> {
        self.start_inner(player, TaskRuntime::default())
    }

    pub fn start_with_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
    ) -> Result<DialogueAdvance> {
        self.start_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                skills: Some(skills),
                ir: Some(ir),
                ..TaskRuntime::default()
            },
        )
    }

    #[cfg(test)]
    pub fn start_with_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.start_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: None,
                maps: Some(maps),
                portals: Some(portals),
                passability: None,
                drops: None,
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
        )
    }

    pub fn start_with_authoritative_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.start_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
        )
    }

    fn start_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
    ) -> Result<DialogueAdvance> {
        anyhow::ensure!(
            self.pending.is_none(),
            "dialogue session is already waiting"
        );
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        match self.next(player, runtime) {
            Ok(advance) => {
                self.timer_failures = 0;
                Ok(advance)
            }
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

    #[cfg(test)]
    pub fn respond(
        &mut self,
        interaction_id: &str,
        node_id: &str,
        kind: DialogueResponseKind,
        choice_id: &str,
        player: &mut PlayerState,
    ) -> Result<DialogueAdvance> {
        self.respond_inner(
            interaction_id,
            node_id,
            kind,
            choice_id,
            "",
            player,
            TaskRuntime::default(),
        )
    }

    #[cfg(test)]
    pub fn respond_with_runtime(
        &mut self,
        interaction_id: &str,
        node_id: &str,
        kind: DialogueResponseKind,
        choice_id: &str,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
    ) -> Result<DialogueAdvance> {
        self.respond_inner(
            interaction_id,
            node_id,
            kind,
            choice_id,
            "",
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                skills: Some(skills),
                ir: Some(ir),
                ..TaskRuntime::default()
            },
        )
    }

    #[cfg(test)]
    pub fn respond_with_world_runtime(
        &mut self,
        interaction_id: &str,
        node_id: &str,
        kind: DialogueResponseKind,
        choice_id: &str,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.respond_inner(
            interaction_id,
            node_id,
            kind,
            choice_id,
            "",
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: None,
                maps: Some(maps),
                portals: Some(portals),
                passability: None,
                drops: None,
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn respond_with_authoritative_world_runtime_input(
        &mut self,
        interaction_id: &str,
        node_id: &str,
        kind: DialogueResponseKind,
        choice_id: &str,
        input_value: &str,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.respond_inner(
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resume_source_sleep_with_authoritative_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.resume_source_sleep_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn acknowledge_screen_fade_with_authoritative_world_runtime(
        &mut self,
        interaction_id: &str,
        fade_id: &str,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<ScreenFadeCompletion> {
        self.acknowledge_screen_fade_inner(
            interaction_id,
            fade_id,
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resume_screen_fade_with_authoritative_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.resume_screen_fade_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    fn acknowledge_screen_fade_inner(
        &mut self,
        interaction_id: &str,
        fade_id: &str,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<ScreenFadeCompletion> {
        if self
            .screen_fade
            .is_completed_capability(interaction_id, fade_id)
        {
            return Ok(ScreenFadeCompletion::Duplicate);
        }
        let pending = self
            .pending_screen_fade
            .as_ref()
            .ok_or_else(|| anyhow!("dialogue session has no pending screen fade"))?;
        anyhow::ensure!(
            interaction_id == self.interaction_id
                && interaction_id == pending.interaction_id
                && fade_id == pending.fade_id,
            "screen-fade completion capability mismatch"
        );
        let deadline = pending.deadline;
        self.pending_screen_fade
            .as_mut()
            .expect("validated pending screen fade")
            .acknowledged = true;
        if now < deadline {
            return Ok(ScreenFadeCompletion::Waiting);
        }
        self.finish_screen_fade(player, runtime, now)
            .map(ScreenFadeCompletion::Advanced)
    }

    fn resume_screen_fade_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        let pending = self
            .pending_screen_fade
            .as_ref()
            .ok_or_else(|| anyhow!("dialogue session is not waiting for a screen fade"))?;
        anyhow::ensure!(
            pending.acknowledged,
            "screen-fade deadline cannot resume before client completion"
        );
        anyhow::ensure!(
            now >= pending.deadline,
            "screen-fade minimum deadline has not elapsed"
        );
        self.finish_screen_fade(player, runtime, now)
    }

    fn finish_screen_fade(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        let result = (|| {
            let pending = self
                .pending_screen_fade
                .take()
                .ok_or_else(|| anyhow!("dialogue session has no pending screen fade"))?;
            anyhow::ensure!(
                pending.acknowledged && now >= pending.deadline,
                "screen fade has not reached its authoritative continuation boundary"
            );
            self.screen_fade.set_level(pending.target_level);
            self.screen_fade
                .remember_completion(&pending.interaction_id, &pending.fade_id);
            self.next(player, runtime)
        })();
        match result {
            Ok(advance) => Ok(advance),
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

    fn next_screen_fade_sequence(&mut self) -> Result<u64> {
        self.screen_fade_sequence = self
            .screen_fade_sequence
            .checked_add(1)
            .ok_or_else(|| anyhow!("source screen-fade sequence exhausted"))?;
        Ok(self.screen_fade_sequence)
    }

    fn blocking_screen_fade_message(pending: &PendingScreenFade) -> S2cMsg {
        S2cMsg::ScreenFade {
            interaction_id: pending.interaction_id.clone(),
            fade_id: pending.fade_id.clone(),
            sequence: pending.sequence.to_string(),
            from_level: pending.from_level,
            target_level: pending.target_level,
            step_ms: SOURCE_SCREEN_FADE_STEP_MS,
            first_step_immediate: true,
            requires_completion: true,
        }
    }

    fn begin_blocking_screen_fade(
        &mut self,
        target_level: u8,
        source_line: u32,
        now: Instant,
    ) -> Result<Option<S2cMsg>> {
        anyhow::ensure!(
            target_level <= SOURCE_SCREEN_FADE_MAX_LEVEL,
            "source screen-fade target is outside 0..=32"
        );
        anyhow::ensure!(
            self.pending.is_none()
                && self.source_sleep_deadline.is_none()
                && self.pending_screen_fade.is_none(),
            "source screen fade overlaps another pending VM boundary"
        );
        let from_level = self.screen_fade.freeze(now);
        if from_level == target_level {
            return Ok(None);
        }
        let sequence = self.next_screen_fade_sequence()?;
        let fade_id = format!("{}:fade:{sequence}:line:{source_line}", self.interaction_id);
        let distance = u64::from(from_level.abs_diff(target_level));
        // The selected client mutates the first source brightness level in the
        // same activation that receives this capability. Only the remaining
        // levels are separated by the fixed 40 ms source cadence.
        let timed_steps = distance.saturating_sub(1);
        let pending = PendingScreenFade {
            interaction_id: self.interaction_id.clone(),
            fade_id,
            sequence,
            from_level,
            target_level,
            deadline: now
                + Duration::from_millis(
                    timed_steps.saturating_mul(u64::from(SOURCE_SCREEN_FADE_STEP_MS)),
                ),
            acknowledged: false,
        };
        let message = Self::blocking_screen_fade_message(&pending);
        self.pending_screen_fade = Some(pending);
        Ok(Some(message))
    }

    fn finish_client_script_screen_fade(&mut self, now: Instant) -> Option<S2cMsg> {
        if !self.client_script_running {
            return None;
        }
        self.client_script_running = false;
        let from_level = self.screen_fade.freeze(now);
        if from_level >= SOURCE_SCREEN_FADE_MAX_LEVEL {
            return None;
        }
        let sequence = self
            .next_screen_fade_sequence()
            .expect("bounded task-session screen-fade sequence");
        let fade_id = format!("{}:fade:{sequence}:recovery", self.interaction_id);
        self.screen_fade.begin_recovery(now);
        Some(S2cMsg::ScreenFade {
            interaction_id: self.interaction_id.clone(),
            fade_id,
            sequence: sequence.to_string(),
            from_level,
            target_level: SOURCE_SCREEN_FADE_MAX_LEVEL,
            step_ms: SOURCE_SCREEN_FADE_STEP_MS,
            first_step_immediate: false,
            requires_completion: false,
        })
    }

    fn resume_source_sleep_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        anyhow::ensure!(
            self.pending.is_none(),
            "source Sleep cannot overlap a browser dialogue node"
        );
        let deadline = self
            .source_sleep_deadline
            .ok_or_else(|| anyhow!("dialogue session is not waiting for source Sleep"))?;
        anyhow::ensure!(now >= deadline, "source Sleep deadline has not elapsed");
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        self.source_sleep_deadline = None;
        match self.next(player, runtime) {
            Ok(advance) => Ok(advance),
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

    fn respond_inner(
        &mut self,
        interaction_id: &str,
        node_id: &str,
        kind: DialogueResponseKind,
        choice_id: &str,
        input_value: &str,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
    ) -> Result<DialogueAdvance> {
        anyhow::ensure!(
            interaction_id == self.interaction_id,
            "dialogue interaction capability mismatch"
        );
        let pending = self
            .pending
            .as_ref()
            .ok_or_else(|| anyhow!("dialogue session has no pending node"))?;
        anyhow::ensure!(
            node_id == pending.node_id,
            "dialogue node capability mismatch"
        );

        let pending_kind = pending.kind;
        let input_max_bytes = pending.input_max_bytes;
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        let result = (|| {
            match pending_kind {
                DialogueNodeKind::Line => {
                    anyhow::ensure!(
                        kind == DialogueResponseKind::Continue
                            && choice_id.is_empty()
                            && input_value.is_empty(),
                        "dialogue line requires Continue without a choice"
                    );
                    if let Some(site) = self.exchange_line.take() {
                        // The VM continues only after the quantity choice.
                        self.exchange_quantity = Some(site);
                        return Ok(self.exchange_quantity_node(player));
                    }
                }
                DialogueNodeKind::Choice => {
                    anyhow::ensure!(
                        kind == DialogueResponseKind::Choose
                            && !choice_id.is_empty()
                            && input_value.is_empty(),
                        "dialogue prompt requires Choose with a choice id"
                    );
                    if let Some(site) = self.exchange_quantity.take() {
                        // The server quantity choice: the VM waits on none.
                        match choice_id {
                            exchange_batch::ONE_CHOICE_ID => {}
                            exchange_batch::TEN_CHOICE_ID => {
                                self.exchange_requested = Some(site);
                            }
                            _ => bail!("unknown exchange quantity choice"),
                        }
                    } else {
                        let mut source_choice = choice_id.to_string();
                        if let Some((site, confirm)) = self.exchange_prompt.take() {
                            if choice_id == exchange_batch::TEN_CHOICE_ID {
                                self.exchange_requested = Some(site);
                                source_choice = confirm;
                            }
                        }
                        self.vm.resume_choice(&source_choice)?;
                        self.compact_selection = self.vm.compact_selection();
                    }
                }
                DialogueNodeKind::ChoiceTable => {
                    anyhow::ensure!(
                        input_value.is_empty(),
                        "source table response cannot carry input text"
                    );
                    match kind {
                        DialogueResponseKind::Choose => {
                            anyhow::ensure!(
                                !choice_id.is_empty(),
                                "source table choice requires a row id"
                            );
                            self.vm.resume_table_choice(Some(choice_id))?;
                        }
                        DialogueResponseKind::Cancel => {
                            anyhow::ensure!(
                                choice_id.is_empty(),
                                "source table cancel cannot carry a row id"
                            );
                            self.vm.resume_table_choice(None)?;
                        }
                        _ => bail!("source table requires Choose or Cancel"),
                    }
                }
                DialogueNodeKind::Input => {
                    anyhow::ensure!(choice_id.is_empty(), "dialogue input cannot carry a choice");
                    match kind {
                        DialogueResponseKind::SubmitInput => {
                            validate_source_input(input_value, input_max_bytes)?;
                            self.vm.resume_input(input_value.to_string())?;
                        }
                        DialogueResponseKind::Cancel => {
                            anyhow::ensure!(
                                input_value.is_empty(),
                                "dialogue input cancel cannot carry text"
                            );
                            // Original InputValue cancel resumes GetInput with
                            // an empty string. Source scripts own the resulting
                            // branch and normally return without consuming the
                            // selected item or mutating durable state.
                            self.vm.resume_input(String::new())?;
                        }
                        _ => bail!("dialogue input requires SubmitInput or Cancel"),
                    }
                }
                _ => bail!("dialogue node cannot be resumed"),
            }
            self.pending = None;
            self.next(player, runtime)
        })();
        match result {
            Ok(advance) => Ok(advance),
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

    /// 「兑换10个」 after the 藏仙 line (exchange_batch.rs): a compact choice
    /// spoken by 主角 like the source `Select("主角","主角",...)`.
    fn exchange_quantity_node(&mut self, player: &PlayerState) -> DialogueAdvance {
        let node_id = "exchange/quantity".to_string();
        // The source speaker/portrait sentinel for the player (KmTalk).
        let me: &str = xlqy3_shared::tr!("主角");
        let presentation =
            source_dialogue_presentation(DialogueNodeKind::Choice, me, me, "", player);
        let message = S2cMsg::DialogueNode {
            interaction_id: self.interaction_id.clone(),
            node_id: node_id.clone(),
            npc_id: self.npc_id.clone(),
            kind: DialogueNodeKind::Choice,
            speaker: me.into(),
            portrait: me.into(),
            text: String::new(),
            choices: vec![exchange_batch::one_choice(), exchange_batch::ten_choice(2)],
            input_max_bytes: 0,
            requires_response: true,
            allow_cancel: false,
            password_input: false,
            presentation,
        };
        self.pending = Some(PendingDialogueNode {
            node_id,
            kind: DialogueNodeKind::Choice,
            input_max_bytes: 0,
            message: message.clone(),
        });
        DialogueAdvance {
            message: Some(message),
            presentation_messages: Vec::new(),
            complete: false,
            mutated: false,
            effects: TaskMutationEffects::default(),
            world_actions: Vec::new(),
            database_actions: Vec::new(),
        }
    }

    /// Run the VM to its next boundary. An error rolls back the process-wide
    /// server script state this activation touched (reward-claim records and
    /// the shared `m_VarList`) together with the caller's session/player
    /// checkpoint, so a failed claim never leaves "不能重复领取任务奖励".
    fn next(
        &mut self,
        player: &mut PlayerState,
        mut runtime: TaskRuntime<'_>,
    ) -> Result<DialogueAdvance> {
        let script_state_checkpoint = runtime
            .rewards
            .as_deref()
            .map(crate::death_scripts::SourceDeathScriptCatalogue::snapshot_state);
        // For the item ledger: which script gives and takes.
        player.end_step(None);
        let started = self.vm.script.virtual_path.clone();
        let before = item_ledger::now_by_script(self.ledger_detail(&started));
        let result = self.next_inner(player, &mut runtime);
        item_ledger::now_by_script(self.ledger_detail(&started));
        player.end_step(None);
        item_ledger::resume(before);
        if result.is_err() {
            if let (Some(rewards), Some(checkpoint)) =
                (runtime.rewards.as_deref_mut(), script_state_checkpoint)
            {
                rewards.restore_state(checkpoint);
            }
        }
        result
    }

    /// The script the run began with, the one it is in now, and whose it is.
    fn ledger_detail(&self, started: &str) -> String {
        let now = self.vm.script.virtual_path.as_str();
        let handed = if now == started { "" } else { now };
        let npc = crate::item_ledger::causes::npc(&self.npc_id);
        let parts = [started, handed, npc].map(|part| part.trim_matches(['\\', '/']));
        let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(" | ")
    }

    fn load_server_variables(
        &mut self,
        rewards: Option<&crate::death_scripts::SourceDeathScriptCatalogue>,
    ) {
        if let Some(rewards) = rewards {
            self.server_variables = SourceVarList::from_texts(rewards.source_variables().clone());
        }
        if self.scoped_server_variable_pending {
            self.scoped_server_variable_pending = false;
            if let Some(name) = self.scoped_server_variable.clone() {
                self.server_variables.insert(name, 1);
            }
        }
        *self.vm.variable_list_mut() = self.server_variables.clone();
    }

    fn store_server_variables(
        &mut self,
        rewards: Option<&mut crate::death_scripts::SourceDeathScriptCatalogue>,
    ) {
        self.server_variables.clone_from(self.vm.variable_list());
        if let Some(rewards) = rewards {
            rewards
                .source_variables_mut()
                .clone_from(self.server_variables.texts());
        }
    }

    fn finish_scoped_server_variable(
        &mut self,
        rewards: Option<&mut crate::death_scripts::SourceDeathScriptCatalogue>,
    ) {
        let Some(name) = self.scoped_server_variable.take() else {
            return;
        };
        self.server_variables.insert(name.clone(), 0);
        if let Some(rewards) = rewards {
            rewards.source_variables_mut().insert(name, "0".into());
        }
    }

    fn next_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: &mut TaskRuntime<'_>,
    ) -> Result<DialogueAdvance> {
        // Bounds a RunTask cycle; the original recursed natively until its
        // stack overflowed.
        let mut server_task_replacements = 0usize;
        let mut mutated = false;
        let mut effects = TaskMutationEffects::default();
        let mut world_actions = Vec::new();
        let mut database_actions = Vec::new();
        let mut presentation_messages = Vec::new();
        let message = loop {
            if self.vm.script.runtime == "client" && !self.client_script_running {
                self.screen_fade.freeze(Instant::now());
                self.client_script_running = true;
            }
            if self.vm.script.runtime == "server" {
                self.load_server_variables(runtime.rewards.as_deref());
            }
            let mut host = PlayerTaskHost::with_runtime(
                player,
                self.task_context.clone(),
                runtime.objectives,
                runtime.items,
                runtime.skills,
                runtime.portals,
                runtime.rewards.as_deref_mut(),
                self.source_script_name.clone(),
                self.add_reward_log,
                self.item_profile.clone(),
                self.travel_profile.clone(),
                self.item_use.clone(),
            );
            host.maps = runtime.maps;
            host.item_origin.clone_from(&self.item_origin);
            host.online_players = runtime.online_players;
            host.passability = runtime.passability;
            host.drops = runtime.drops.as_deref_mut();
            host.crafting = runtime.crafting;
            host.flowers = runtime.flowers;
            host.deleted_character_counts = Some(&self.deleted_character_counts);
            host.active_character_names = Some(&self.active_character_names);
            host.script_actor_name.clone_from(&self.script_actor_name);
            host.script_guild_name.clone_from(&self.script_guild_name);
            host.persist_current_time = self.vm.script.runtime == "server";
            host.source_unix_ms = self.source_unix_ms;
            host.time_windows_always_open = self.script_time_windows_always_open();
            if self.requires_entity_target {
                host.panel_npc_id.clone_from(&self.npc_id);
            } else {
                host.panel_npc_id.clear();
            }
            let yielded = self.vm.run_until_yield(&mut host)?;
            mutated |= host.mutated;
            let host_effects = std::mem::take(&mut host.effects);
            world_actions.append(&mut host.world_actions);
            database_actions.append(&mut host.database_actions);
            self.task_context = host.task_context.clone();
            self.add_reward_log = host.add_reward_log;
            self.item_profile = host.item_profile.clone();
            self.travel_profile = host.travel_profile.clone();
            self.item_use = host.item_use.clone();
            self.script_actor_name.clone_from(&host.script_actor_name);
            self.script_guild_name.clone_from(&host.script_guild_name);
            self.deferred_client_scripts
                .append(&mut host.deferred_client_scripts);
            drop(host);
            if self.vm.script.runtime == "server" {
                self.store_server_variables(runtime.rewards.as_deref_mut());
                for (name, value) in &host_effects.client_task_variable_updates {
                    self.apply_remote_client_task_variable(name, *value);
                }
            }
            effects.merge(host_effects);
            if self.vm.script.runtime == "client" {
                // The connection API carries integers only, so publish just
                // the cells whose text is an integer; text-only cells (such
                // as typed input) stay in `client_text_variables` instead of
                // being flattened to `atoi` == 0 for later loads.
                self.client_variables = self
                    .vm
                    .variables()
                    .iter()
                    .filter(|(name, value)| {
                        self.vm
                            .string_variables()
                            .get(*name)
                            .is_some_and(|text| *text == value.to_string())
                    })
                    .map(|(name, value)| (name.clone(), *value))
                    .collect();
                self.client_text_variables
                    .clone_from(self.vm.string_variables());
                self.compact_selection = self.vm.compact_selection();
            }
            match yielded {
                VmYield::Dialogue(line) => {
                    self.exchange_line = (self.vm.script.runtime == "client")
                        .then(|| {
                            exchange_batch::site(
                                &self.vm.script.id,
                                line.source_line,
                                exchange_batch::Anchor::Line,
                            )
                        })
                        .flatten();
                    // The compact choice box draws no text, so the source
                    // line stays a line and the quantity choice follows it.
                    let (kind, choices) = (DialogueNodeKind::Line, Vec::new());
                    let presentation = source_dialogue_presentation(
                        kind,
                        &line.speaker,
                        &line.portrait,
                        &line.text,
                        player,
                    );
                    let message = S2cMsg::DialogueNode {
                        interaction_id: self.interaction_id.clone(),
                        node_id: line.node_id.clone(),
                        npc_id: self.npc_id.clone(),
                        kind,
                        speaker: line.speaker,
                        portrait: line.portrait,
                        text: line.text,
                        choices,
                        input_max_bytes: 0,
                        requires_response: true,
                        allow_cancel: false,
                        password_input: false,
                        presentation,
                    };
                    self.pending = Some(PendingDialogueNode {
                        node_id: line.node_id,
                        kind,
                        input_max_bytes: 0,
                        message: message.clone(),
                    });
                    break message;
                }
                VmYield::Choice(prompt) => {
                    let presentation = source_dialogue_presentation(
                        DialogueNodeKind::Choice,
                        &prompt.speaker,
                        &prompt.portrait,
                        &prompt.text,
                        player,
                    );
                    let mut choices: Vec<DialogueChoice> = prompt
                        .choices
                        .into_iter()
                        .map(|choice| DialogueChoice {
                            id: choice.id,
                            label: choice.label,
                            columns: Vec::new(),
                            source_ordinal: i32::try_from(choice.source_ordinal)
                                .expect("compact source ordinal fits i32"),
                        })
                        .collect();
                    self.exchange_prompt = (self.vm.script.runtime == "client"
                        && (1..3).contains(&choices.len()))
                    .then(|| {
                        exchange_batch::site(
                            &self.vm.script.id,
                            prompt.source_line,
                            exchange_batch::Anchor::Prompt,
                        )
                    })
                    .flatten()
                    .map(|site| (site, choices[0].id.clone()));
                    if self.exchange_prompt.is_some() {
                        let ordinal = i32::try_from(choices.len() + 1).unwrap_or(3);
                        choices.push(exchange_batch::ten_choice(ordinal));
                    }
                    let message = S2cMsg::DialogueNode {
                        interaction_id: self.interaction_id.clone(),
                        node_id: prompt.node_id.clone(),
                        npc_id: self.npc_id.clone(),
                        kind: DialogueNodeKind::Choice,
                        speaker: prompt.speaker,
                        portrait: prompt.portrait,
                        text: prompt.text,
                        choices,
                        input_max_bytes: 0,
                        requires_response: true,
                        allow_cancel: false,
                        password_input: false,
                        presentation,
                    };
                    self.pending = Some(PendingDialogueNode {
                        node_id: prompt.node_id,
                        kind: DialogueNodeKind::Choice,
                        input_max_bytes: 0,
                        message: message.clone(),
                    });
                    break message;
                }
                VmYield::ChoiceTableShown(table) => {
                    let message =
                        choice_table_message(&self.interaction_id, &self.npc_id, table, false);
                    presentation_messages.push(message);
                    continue;
                }
                VmYield::ChoiceTableWait(table) => {
                    let node_id = table.node_id.clone();
                    let message =
                        choice_table_message(&self.interaction_id, &self.npc_id, table, true);
                    self.pending = Some(PendingDialogueNode {
                        node_id,
                        kind: DialogueNodeKind::ChoiceTable,
                        input_max_bytes: 0,
                        message: message.clone(),
                    });
                    break message;
                }
                VmYield::Input(input) => {
                    let message = S2cMsg::DialogueNode {
                        interaction_id: self.interaction_id.clone(),
                        node_id: input.node_id.clone(),
                        npc_id: self.npc_id.clone(),
                        kind: DialogueNodeKind::Input,
                        speaker: "主角".into(),
                        portrait: "主角".into(),
                        text: input.title,
                        choices: Vec::new(),
                        input_max_bytes: input.max_bytes,
                        requires_response: true,
                        allow_cancel: true,
                        password_input: input.password,
                        presentation: DialoguePresentation::default(),
                    };
                    self.pending = Some(PendingDialogueNode {
                        node_id: input.node_id,
                        kind: DialogueNodeKind::Input,
                        input_max_bytes: input.max_bytes,
                        message: message.clone(),
                    });
                    break message;
                }
                VmYield::ScreenFade {
                    target_level,
                    source_line,
                } => {
                    if let Some(message) =
                        self.begin_blocking_screen_fade(target_level, source_line, Instant::now())?
                    {
                        break message;
                    }
                    // Calling FadeIn at 32 or FadeOut at zero succeeds and
                    // continues in this same source activation.
                    continue;
                }
                VmYield::Complete => {
                    anyhow::ensure!(
                        self.travel_profile.pending_map.is_none(),
                        "source LoadMap completed without Stand"
                    );
                    if let Some((site, left, held_before)) = self.exchange_repeat.take() {
                        let batch = exchange_batch::get(site);
                        let held = exchange_batch::held(player, batch.item);
                        // Repeat only after a run that consumed an item: a
                        // source refusal (GetSpcTime, GetNpcNum, class) ends
                        // the batch as it ends the single exchange.
                        if self.vm.script.runtime == "server"
                            && exchange_batch::is_target(batch, &self.vm.script.id)
                            && held < held_before
                        {
                            let ir = runtime.ir.ok_or_else(|| {
                                anyhow!("source exchange batch requires the task IR catalogue")
                            })?;
                            let target = ir
                                .script(batch.target)
                                .ok_or_else(|| anyhow!("source exchange script is unavailable"))?;
                            // One 兑换10个 is one exchange action: the source
                            // SetSpcTime throttle applies after the batch.
                            player.effects.item_use_cooldown = 0;
                            self.vm = TaskVm::new(target)?;
                            self.task_context = source_task_context(target);
                            self.source_script_name = source_script_name(target);
                            self.add_reward_log = source_reward_logging(target);
                            self.exchange_repeat = (left > 1).then_some((site, left - 1, held));
                            continue;
                        }
                    }
                    if let Some((
                        caller,
                        context,
                        source_script_name,
                        add_reward_log,
                        item_profile,
                        travel_profile,
                    )) = self.handoff_stack.pop()
                    {
                        self.vm = caller;
                        if self.vm.script.runtime == "client" {
                            self.vm.set_compact_selection(self.compact_selection);
                        }
                        self.task_context = context;
                        self.source_script_name = source_script_name;
                        self.add_reward_log = add_reward_log;
                        if let Some(item_profile) = item_profile {
                            self.item_profile = item_profile;
                        }
                        if let Some(travel_profile) = travel_profile {
                            self.travel_profile = travel_profile;
                        }
                        continue;
                    }
                    if self.vm.script.runtime == "server" && self.item_use.is_some() {
                        if self.finish_item_use(player)? {
                            mutated = true;
                            effects.inventory_changed = true;
                        }
                    }
                    if !self.deferred_client_scripts.is_empty() {
                        let target_id = self.deferred_client_scripts.remove(0);
                        let ir = runtime.ir.ok_or_else(|| {
                            anyhow!("source RunScript requires the task IR catalogue")
                        })?;
                        let Some(target) = ir.script(&target_id) else {
                            // A missing client file is a source load no-op.
                            continue;
                        };
                        anyhow::ensure!(
                            target.runtime == "client",
                            "RunScript target is not client IR"
                        );
                        let mut client = TaskVm::new(target)?;
                        // KmScript::Load keeps the client's m_VarList.
                        *client.variable_list_mut() = client_variable_list(
                            &self.client_text_variables,
                            &self.client_variables,
                        );
                        client.set_compact_selection(self.compact_selection);
                        self.vm = client;
                        self.task_context = None;
                        self.source_script_name = None;
                        self.add_reward_log = false;
                        self.item_profile = TaskItemProfile::default();
                        self.travel_profile = TaskTravelProfile::default();
                        continue;
                    }
                    self.finish_scoped_server_variable(runtime.rewards.as_deref_mut());
                    let mut advance =
                        self.end_node(mutated, effects, world_actions, database_actions);
                    presentation_messages.extend(advance.presentation_messages);
                    advance.presentation_messages = presentation_messages;
                    return Ok(advance);
                }
                VmYield::Handoff(handoff) => {
                    if handoff.command.eq_ignore_ascii_case("RunScript")
                        && handoff.target_runtime == "client"
                    {
                        if handoff.resolution == "resolved" {
                            self.deferred_client_scripts
                                .push(handoff.normalized_target.clone());
                        }
                        // Server `GmFuncRunScript` only sends a client command;
                        // it does not replace or stop the running server VM.
                        continue;
                    }
                    anyhow::ensure!(
                        handoff.command.eq_ignore_ascii_case("RunTask")
                            && handoff.target_runtime == "server",
                        "source handoff {} to {} is not an executable server task",
                        handoff.command,
                        handoff.target
                    );
                    let caller_is_server = self.vm.script.runtime == "server";
                    // Source RecvRunScript: a client NM_RUN_SCRIPT naming an
                    // item-use script (`\物品\`) is never loaded; the client
                    // script keeps running (GameMain.cpp:8379).
                    if !caller_is_server
                        && (handoff.target.contains("\\物品\\")
                            || handoff.normalized_target.contains("\\物品\\"))
                    {
                        tracing::warn!(
                            script = %self.vm.script.virtual_path,
                            target = %handoff.target,
                            "client RunTask to an item script refused"
                        );
                        continue;
                    }
                    let target = if handoff.resolution == "resolved" {
                        let ir = runtime.ir.ok_or_else(|| {
                            anyhow!("source task handoff requires the task IR catalogue")
                        })?;
                        Some(
                            ir.script(&handoff.normalized_target)
                                .or_else(|| ir.script(&handoff.target))
                                .ok_or_else(|| {
                                    anyhow!("resolved source task handoff target is unavailable")
                                })?,
                        )
                    } else {
                        None
                    };
                    if target.is_some_and(is_removed_quiz_script) {
                        // The 知识问答 / 知识竞赛 quiz was removed on
                        // 2026-11-19 (文曲星 option 1 is the only reachable
                        // caller). Refuse politely; a server caller stops as
                        // for a missing task, a client caller keeps running.
                        effects.system_messages.push(QUIZ_REMOVED_NOTICE.into());
                        if caller_is_server {
                            self.vm.stop();
                        }
                        continue;
                    }
                    if target.is_some_and(is_removed_v3_divine_exchange_script) {
                        // XLQY 3.0 permanently removed 神器碎片 and every legacy
                        // NPC script that synthesizes or exchanges 神器/仙器 gear
                        // (藏仙, 多宝道人, 杭州城守将, 武曲星, 唐天极).
                        effects
                            .system_messages
                            .push(V3_DIVINE_EXCHANGE_REMOVED_NOTICE.into());
                        if caller_is_server {
                            self.vm.stop();
                        }
                        continue;
                    }
                    if target.is_some_and(gear_class::is_closed) {
                        effects.system_messages.push(gear_class::NOTICE.into());
                        if caller_is_server {
                            self.vm.stop();
                        }
                        continue;
                    }
                    let Some(target) = target else {
                        // Server GmFuncRunTask -> KsScript::Load calls
                        // StopRun before the missing file fails to open, so
                        // the server caller ends. A selected-client caller only
                        // sent NM_RUN_SCRIPT and keeps running.
                        tracing::warn!(
                            script = %self.vm.script.virtual_path,
                            target = %handoff.target,
                            "source RunTask target is not in the selected package"
                        );
                        if caller_is_server {
                            self.vm.stop();
                        }
                        continue;
                    };
                    anyhow::ensure!(
                        target.runtime == "server",
                        "task handoff target is not server IR"
                    );
                    if let Some(site) = self.exchange_requested.take() {
                        let batch = exchange_batch::get(site);
                        if !caller_is_server && exchange_batch::is_target(batch, &target.id) {
                            let runs = exchange_batch::runs(batch, player);
                            self.exchange_repeat = (runs > 1).then(|| {
                                (site, runs - 1, exchange_batch::held(player, batch.item))
                            });
                        }
                    }
                    let callee = TaskVm::new(target)?;
                    if caller_is_server {
                        // GameFunc.cpp:979-984: GmFuncRunTask calls
                        // GmScript->Load, which StopRun()s the caller (frees
                        // its program and call stack) and runs the callee in
                        // the same KsScript. When the callee returns, the
                        // caller's DoFunction sees m_pNode == NULL and ends:
                        // there is no return-to-caller. The shared m_VarList is
                        // kept (loaded per activation) and Load resets the
                        // task name / reward-log flag to the callee's.
                        server_task_replacements += 1;
                        anyhow::ensure!(
                            server_task_replacements <= 64,
                            "source RunTask replacement chain exceeded"
                        );
                        self.vm = callee;
                    } else {
                        // A selected-client caller keeps running after its
                        // NM_RUN_SCRIPT request, so it resumes when the server
                        // task completes.
                        anyhow::ensure!(
                            self.handoff_stack.len() < 16,
                            "task handoff depth exceeded"
                        );
                        let reset_item_profile = Some(std::mem::take(&mut self.item_profile));
                        let reset_travel_profile = Some(std::mem::take(&mut self.travel_profile));
                        let caller = std::mem::replace(&mut self.vm, callee);
                        self.handoff_stack.push((
                            caller,
                            self.task_context.clone(),
                            self.source_script_name.clone(),
                            self.add_reward_log,
                            reset_item_profile,
                            reset_travel_profile,
                        ));
                    }
                    self.task_context = source_task_context(target);
                    self.source_script_name = source_script_name(target);
                    self.add_reward_log = source_reward_logging(target);
                    continue;
                }
                VmYield::HostSuspended { kind, ticks, .. } => {
                    anyhow::ensure!(
                        kind == "Sleep",
                        "source host command suspended without adapter: {kind}"
                    );
                    anyhow::ensure!(
                        self.pending.is_none()
                            && self.source_sleep_deadline.is_none()
                            && self.pending_screen_fade.is_none(),
                        "source Sleep overlaps another pending VM boundary"
                    );
                    self.source_sleep_deadline = Some(
                        Instant::now() + Duration::from_millis(u64::from(ticks).saturating_mul(40)),
                    );
                    return Ok(DialogueAdvance {
                        message: None,
                        presentation_messages,
                        complete: false,
                        mutated,
                        effects,
                        world_actions,
                        database_actions,
                    });
                }
            }
        };
        Ok(DialogueAdvance {
            message: Some(message),
            presentation_messages,
            complete: false,
            mutated,
            effects,
            world_actions,
            database_actions,
        })
    }

    fn end_node(
        &mut self,
        mutated: bool,
        effects: TaskMutationEffects,
        world_actions: Vec<TaskWorldAction>,
        database_actions: Vec<TaskDatabaseAction>,
    ) -> DialogueAdvance {
        let presentation_messages = self
            .finish_client_script_screen_fade(Instant::now())
            .into_iter()
            .collect();
        DialogueAdvance {
            message: Some(S2cMsg::DialogueNode {
                interaction_id: self.interaction_id.clone(),
                node_id: "end".into(),
                npc_id: self.npc_id.clone(),
                kind: DialogueNodeKind::End,
                speaker: String::new(),
                portrait: String::new(),
                text: String::new(),
                choices: Vec::new(),
                input_max_bytes: 0,
                requires_response: false,
                allow_cancel: false,
                password_input: false,
                presentation: DialoguePresentation::default(),
            }),
            presentation_messages,
            complete: true,
            mutated,
            effects,
            world_actions,
            database_actions,
        }
    }
}

/// A selected-client `m_VarList` rebuilt from its text cells, with any newer
/// integer projection (connection packets) applied on top.
fn client_variable_list(
    texts: &HashMap<String, String>,
    integers: &HashMap<String, i64>,
) -> SourceVarList {
    let mut list = SourceVarList::from_texts(texts.clone());
    for (name, value) in integers {
        if list.get(name) != Some(value) {
            list.insert(name.clone(), *value);
        }
    }
    list
}

fn source_atoi_i64(text: Option<&String>) -> Option<i64> {
    text.map(|text| i64::from(source_atoi(text)))
}

fn choice_table_message(
    interaction_id: &str,
    npc_id: &str,
    table: ChoiceTableYield,
    requires_response: bool,
) -> S2cMsg {
    S2cMsg::DialogueNode {
        interaction_id: interaction_id.to_string(),
        node_id: table.node_id,
        npc_id: npc_id.to_string(),
        kind: DialogueNodeKind::ChoiceTable,
        speaker: String::new(),
        portrait: String::new(),
        text: table.title,
        choices: table
            .rows
            .into_iter()
            .map(|row| DialogueChoice {
                id: row.id,
                label: row.columns[0].clone(),
                columns: row.columns.into_iter().collect(),
                source_ordinal: i32::try_from(row.source_ordinal)
                    .expect("source table ordinal fits i32"),
            })
            .collect(),
        input_max_bytes: 0,
        requires_response,
        allow_cancel: true,
        password_input: false,
        presentation: DialoguePresentation::default(),
    }
}

fn normalized_source_virtual_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_string()
}

static DIALOGUE_HEAD_PATHS: OnceLock<HashSet<String>> = OnceLock::new();

#[cfg(test)]
fn load_test_dialogue_head_paths() -> HashSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/tasks/scripts.fbs");
    let raw = std::fs::read(&path).expect("read scripts.fbs for dialogue head paths");
    fbs::decode_dialogue_head_paths(&raw).expect("decode dialogue head paths from scripts.fbs")
}

#[cfg(not(test))]
fn load_test_dialogue_head_paths() -> HashSet<String> {
    HashSet::new()
}

fn source_dialogue_head_paths() -> &'static HashSet<String> {
    DIALOGUE_HEAD_PATHS.get_or_init(load_test_dialogue_head_paths)
}

fn source_dialogue_portrait_loaded(path: &str) -> bool {
    source_dialogue_head_paths().contains(&normalized_source_virtual_path(path).to_lowercase())
}

pub(crate) fn source_dialogue_presentation(
    kind: DialogueNodeKind,
    speaker: &str,
    portrait: &str,
    text: &str,
    player: &PlayerState,
) -> DialoguePresentation {
    if !matches!(kind, DialogueNodeKind::Line | DialogueNodeKind::Choice) {
        return DialoguePresentation::default();
    }

    let speaker_text = if speaker.starts_with("主角") {
        format!("{}：", player.name)
    } else {
        format!("{speaker}：")
    };
    let (portrait_kind, resolved_portrait, portrait_loaded) = if portrait.is_empty() {
        (DialoguePortraitKind::Absent, String::new(), false)
    } else if portrait.starts_with("主角") {
        let gender = match player.gender {
            Gender::Male => xlqy3_shared::tr!("男主角"),
            Gender::Female => xlqy3_shared::tr!("女主角"),
        };
        let resolved = xlqy3_shared::tr!("head/主角/{gender}/{:03}.img", player.portrait);
        let loaded = source_dialogue_portrait_loaded(&resolved);
        (DialoguePortraitKind::Protagonist, resolved, loaded)
    } else {
        let resolved = normalized_source_virtual_path(portrait);
        let loaded = source_dialogue_portrait_loaded(&resolved);
        (DialoguePortraitKind::Explicit, resolved, loaded)
    };
    let line_width = if portrait_loaded { 310 } else { 422 };
    let pages = if kind == DialogueNodeKind::Line {
        source_dialogue_pages(text, line_width)
    } else {
        Vec::new()
    };

    DialoguePresentation {
        portrait_kind,
        speaker_text,
        resolved_portrait,
        portrait_loaded,
        pages,
    }
}

fn source_dialogue_pages(text: &str, line_width: u16) -> Vec<DialoguePage> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(text);
    debug_assert!(!had_errors, "compiled source dialogue remains CP936");
    let bytes = encoded.as_ref();
    if bytes.is_empty() {
        return vec![DialoguePage {
            source_start: 0,
            source_end: 0,
            plain_text: String::new(),
            glyphs: Vec::new(),
        }];
    }
    let mut pages = Vec::new();
    let mut page_start = 0usize;

    while page_start < bytes.len() {
        let mut position = page_start;
        let mut x = 0u16;
        let mut line = 0u8;
        let mut color_rgb = 0x00ff_ffff;
        let mut plain_text = String::new();
        let mut glyphs = Vec::new();

        while position < bytes.len() {
            if bytes[position..].starts_with(b"<BR>") {
                position += 4;
                plain_text.push('\n');
                x = 0;
                line = line.saturating_add(1);
                if line >= 4 {
                    break;
                }
                continue;
            }
            if bytes[position..].starts_with(b"<color=") {
                if let Some((next, rgb)) = source_color_tag(bytes, position) {
                    position = next;
                    color_rgb = rgb;
                    continue;
                }
            }
            if bytes[position..].starts_with(b"</color>") {
                position += 8;
                color_rgb = 0x00ff_ffff;
                continue;
            }

            let source_offset = position;
            let byte = bytes[position];
            if (0xa1..=0xf7).contains(&byte)
                && position + 1 < bytes.len()
                && (0xa1..=0xfe).contains(&bytes[position + 1])
            {
                let low = bytes[position + 1];
                glyphs.push(DialogueGlyph {
                    source_offset: u16::try_from(source_offset)
                        .expect("source dialogue is capped at 499 bytes"),
                    x,
                    line,
                    advance: 12,
                    font_index: u16::from(byte - 0xa1) * 94 + u16::from(low - 0xa1),
                    color_rgb,
                });
                let (decoded, _) =
                    encoding_rs::GBK.decode_without_bom_handling(&bytes[position..position + 2]);
                plain_text.push_str(&decoded);
                position += 2;
                x += 12;
            } else if (32..=126).contains(&byte) {
                glyphs.push(DialogueGlyph {
                    source_offset: u16::try_from(source_offset)
                        .expect("source dialogue is capped at 499 bytes"),
                    x,
                    line,
                    advance: 6,
                    font_index: u16::from(byte) + 719,
                    color_rgb,
                });
                plain_text.push(char::from(byte));
                position += 1;
                x += 6;
            } else if byte < 32 {
                position += 1;
            } else {
                position = usize::min(position + 2, bytes.len());
                x += 12;
            }

            if x + 6 > line_width {
                x = 0;
                line = line.saturating_add(1);
                if line >= 4 {
                    break;
                }
            }
        }

        if position == page_start {
            break;
        }
        pages.push(DialoguePage {
            source_start: u16::try_from(page_start)
                .expect("source dialogue is capped at 499 bytes"),
            source_end: u16::try_from(position).expect("source dialogue is capped at 499 bytes"),
            plain_text,
            glyphs,
        });
        page_start = position;
    }
    pages
}

fn source_color_tag(bytes: &[u8], start: usize) -> Option<(usize, u32)> {
    let mut position = start.checked_add(7)?;
    let mut channels = [0u8; 3];
    for (index, channel) in channels.iter_mut().enumerate() {
        let delimiter = if index == 2 { b'>' } else { b',' };
        let field_start = position;
        while position < bytes.len()
            && bytes[position] != b','
            && bytes[position] != b'>'
            && position - field_start <= 5
        {
            position += 1;
        }
        if position >= bytes.len() || bytes[position] != delimiter {
            return None;
        }
        let value = std::str::from_utf8(&bytes[field_start..position])
            .ok()?
            .parse::<i32>()
            .unwrap_or(0)
            .clamp(0, 255) as u8;
        *channel = value;
        position += 1;
    }
    Some((
        position,
        (u32::from(channels[0]) << 16) | (u32::from(channels[1]) << 8) | u32::from(channels[2]),
    ))
}

fn task_item_slot(
    player: &PlayerState,
    container: ItemContainer,
    slot: u16,
) -> Result<&Option<ItemSlot>> {
    let slots = match container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => bail!("item script source container is not bag or quick"),
    };
    slots
        .get(usize::from(slot))
        .ok_or_else(|| anyhow!("item script source slot is outside the container"))
}

fn task_item_slot_mut(
    player: &mut PlayerState,
    container: ItemContainer,
    slot: u16,
) -> Result<&mut Option<ItemSlot>> {
    let slots = match container {
        ItemContainer::Bag => &mut player.inventory.bag,
        ItemContainer::Quick => &mut player.inventory.quick,
        _ => bail!("item script source container is not bag or quick"),
    };
    slots
        .get_mut(usize::from(slot))
        .ok_or_else(|| anyhow!("item script source slot is outside the container"))
}

fn same_task_item_identity(actual: &ItemSlot, expected: &ItemSlot) -> bool {
    let mut actual = actual.clone();
    actual.quantity = expected.quantity;
    actual == *expected
}

/// `GameMain.cpp::SpcRelive` re-sends this client script after a failure.
const SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID: &str = crate::session::SOURCE_PLAYER_DEATH_SCRIPT_ID;

enum RewardClaim {
    Untracked,
    Duplicate,
    Record(String),
}

struct PlayerTaskHost<'a> {
    player: &'a mut PlayerState,
    mutated: bool,
    effects: TaskMutationEffects,
    task_context: Option<String>,
    catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    items: Option<&'a crate::items::ItemCatalogue>,
    crafting: Option<&'a crate::crafting::CraftingCatalogue>,
    skills: Option<&'a crate::skills::SkillCatalogue>,
    portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
    passability: Option<&'a crate::passability::PassabilityMap>,
    online_players: Option<&'a crate::world::SourceConnectionSnapshot>,
    maps: Option<&'a HashMap<String, crate::world::MapInstance>>,
    drops: Option<&'a mut crate::loot::SourceDropCatalogue>,
    flowers: Option<&'a crate::flowers::SourceFlowerCatalogue>,
    rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
    source_script_name: Option<String>,
    add_reward_log: bool,
    item_profile: TaskItemProfile,
    travel_profile: TaskTravelProfile,
    item_use: Option<TaskItemUseContext>,
    item_origin: Option<Box<TaskItemUseContext>>,
    world_actions: Vec<TaskWorldAction>,
    database_actions: Vec<TaskDatabaseAction>,
    deleted_character_counts: Option<&'a HashMap<String, u32>>,
    active_character_names: Option<&'a HashSet<String>>,
    script_actor_name: String,
    script_guild_name: Option<String>,
    /// Server `GetCurrTime` also writes the character task-string store;
    /// the client host writes only its connection-local VM variable list.
    persist_current_time: bool,
    source_unix_ms: Option<u64>,
    /// Remake always-open treasure caves: `CheckTime` reports "inside".
    time_windows_always_open: bool,
    /// Most recent server `GetCurrTime` in this uninterrupted VM run. A
    /// following timed `SetTaskLog` binds this exact source key and instant to
    /// the durable presentation deadline, including same-step retries.
    current_time_anchor: Option<(String, i64)>,
    /// Exact actor bound by `TaskDialogueSession`; detached scripts leave it
    /// empty so only globally-authorized panels can open without an NPC.
    panel_npc_id: String,
    /// A `ClassUpgrade` succeeded in this VM run, so the ascension script's
    /// following `ResetFightPoint` re-applies the free rank-1 stage grant.
    ascended: bool,
    /// Server `SendRunScript` requests raised by a host command (for
    /// example a failed `SpcRelive`); the dialogue runs them after the
    /// current script ends, like a source `RunScript` handoff.
    deferred_client_scripts: Vec<String>,
}

impl<'a> PlayerTaskHost<'a> {
    fn source_now(&self) -> chrono::DateTime<chrono::Local> {
        self.source_unix_ms
            .map(crate::inventory::source_local_datetime_at)
            .unwrap_or_else(chrono::Local::now)
    }

    #[cfg(test)]
    fn new(player: &'a mut PlayerState) -> Self {
        Self::with_context(player, None, None)
    }

    #[cfg(test)]
    fn with_skills(player: &'a mut PlayerState, skills: &'a crate::skills::SkillCatalogue) -> Self {
        Self::with_runtime(
            player,
            None,
            None,
            None,
            Some(skills),
            None,
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        )
    }

    #[cfg(test)]
    fn with_context(
        player: &'a mut PlayerState,
        task_context: Option<String>,
        catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    ) -> Self {
        Self::with_runtime(
            player,
            task_context,
            catalogue,
            None,
            None,
            None,
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        )
    }

    fn with_runtime(
        player: &'a mut PlayerState,
        task_context: Option<String>,
        catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
        items: Option<&'a crate::items::ItemCatalogue>,
        skills: Option<&'a crate::skills::SkillCatalogue>,
        portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
        rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
        source_script_name: Option<String>,
        add_reward_log: bool,
        item_profile: TaskItemProfile,
        travel_profile: TaskTravelProfile,
        item_use: Option<TaskItemUseContext>,
    ) -> Self {
        let script_actor_name = player.name.clone();
        Self {
            player,
            mutated: false,
            effects: TaskMutationEffects::default(),
            task_context,
            catalogue,
            items,
            crafting: None,
            skills,
            portals,
            passability: None,
            online_players: None,
            maps: None,
            drops: None,
            flowers: None,
            rewards,
            source_script_name,
            add_reward_log,
            item_profile,
            travel_profile,
            item_use,
            item_origin: None,
            world_actions: Vec::new(),
            database_actions: Vec::new(),
            deleted_character_counts: None,
            active_character_names: None,
            script_actor_name,
            script_guild_name: None,
            persist_current_time: true,
            source_unix_ms: None,
            time_windows_always_open: false,
            current_time_anchor: None,
            panel_npc_id: String::new(),
            ascended: false,
            deferred_client_scripts: Vec::new(),
        }
    }

    fn relocate(&mut self, map_id: String, x: u16, y: u16) {
        self.player.map = map_id;
        self.player.x = x;
        self.player.y = y;
        crate::movement::reset_run(self.player);
        crate::session::clear_basic_attack(self.player);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.travel_changed = true;
    }

    /// Source `AddSpcItem` (GameMain.cpp:7832-7856) appends a script reward
    /// to `m_PickItem` and never fails: the client merges it into the bag or
    /// leaves it on the cursor when the bag is full. Use the same receive
    /// path so a full bag never rolls back the reward script and the quest
    /// still completes; tell the player where the item went.
    fn receive_script_reward_item(
        &mut self,
        items: &crate::items::ItemCatalogue,
        mut item: ItemSlot,
        command: &str,
    ) -> Result<()> {
        item.bound |= item_origin::opened_bought_package(self.item_origin.as_deref());
        let name = item.name.clone();
        let outcome =
            crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                .map_err(|error| anyhow!("{command} rejected: {error}"))?;
        if matches!(
            outcome,
            crate::inventory::SourceReceiveOutcome::Cursor { .. }
        ) {
            self.effects.system_messages.push(xlqy3_shared::tr!(
                "背包已满，{}已放在鼠标上，请整理背包",
                name
            ));
        }
        Ok(())
    }

    fn apply_selected_client_revive_command(&mut self, method: u8) -> Result<()> {
        if !self.player.dead {
            // Something else was faster, such as an instance that sends its
            // dead out alive: nothing is left to do, and the script goes on.
            return Ok(());
        }
        if method == crate::death::REVIVE_RETURN_CITY {
            let return_map = self.player.return_map.clone();
            let destination = if return_map.is_empty() || return_map.contains("比武场") {
                self.default_return_destination()?
            } else {
                let map_id = self
                    .portals
                    .and_then(|portals| portals.resolve_map_reference(&return_map))
                    .ok_or_else(|| {
                        anyhow!("selected revive command references unknown return map")
                    })?
                    .to_string();
                (map_id, self.player.return_x, self.player.return_y)
            };
            self.relocate(destination.0, destination.1, destination.2);
            let life_max = self.skills.map_or(self.player.life_max, |skills| {
                crate::effects::effective_player_stats(self.player, skills).life_max
            });
            crate::death::revive_returning_to_city(self.player, life_max);
            self.effects.state_changed = true;
            return Ok(());
        }

        let pk_mode = self.source_map_pk_mode(&self.player.map)?;
        let skills = self.skills.ok_or_else(|| {
            anyhow!("selected revive command requires the source skill catalogue")
        })?;
        let life_max = crate::effects::effective_player_stats(self.player, skills).life_max;
        match crate::death::revive_on_site_with_life_max(
            self.player,
            method,
            pk_mode,
            false,
            life_max,
        ) {
            Ok(success) => {
                self.mutated = true;
                self.effects.state_changed = true;
                self.effects.gold_changed = success.gold_spent > 0;
                Ok(())
            }
            // GameMain.cpp:20535-20573 `SpcRelive` re-sends
            // `\Talk\主角\主角死亡.txt` after each failure, so the dead player
            // gets the revive menu back when this script ends.
            Err(crate::death::ReviveFailure::NotEnoughGold) => {
                self.effects
                    .system_messages
                    .push(xlqy3_shared::tr!("金钱不足").into());
                self.deferred_client_scripts
                    .push(SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID.to_string());
                Ok(())
            }
            Err(crate::death::ReviveFailure::ArenaLimit) => {
                self.deferred_client_scripts
                    .push(SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID.to_string());
                self.effects
                    .system_messages
                    .push(xlqy3_shared::tr!("比武时最多原地复活3次").into());
                Ok(())
            }
            Err(error) => bail!("selected revive command failed: {error:?}"),
        }
    }

    fn stage_actor_effect(&mut self, skill_id: String) -> Result<()> {
        let skills = self
            .skills
            .ok_or_else(|| anyhow!("actor effect requires the source skill catalogue"))?;
        let Some(template) = skills.get_by_id(&skill_id) else {
            // The selected client keeps a short-lived invisible node when the
            // TXT is absent. It has no frame or sound to publish.
            return Ok(());
        };
        if !matches!(template.move_code, 0 | 1) {
            // KmEffect supports only EFFECT_ONCE/EFFECT_TIME. In particular
            // `效果/天气/001` is deleted on activation.
            return Ok(());
        }
        let presentation = TaskActorEffectPresentation {
            cast_id: rand::random::<u64>().to_string(),
            actor_name: self.player.name.clone(),
            skill_id,
            map_id: self.player.map.clone(),
            x: self.player.x,
            y: self.player.y,
            direction: self.player.move_direction,
        };
        self.effects
            .presentations
            .push(TaskPresentationEvent::ActorEffect(presentation.clone()));
        self.world_actions
            .push(TaskWorldAction::ActorEffect(presentation));
        Ok(())
    }

    fn stage_visible_task_log_deletion(&mut self, task_id: &str) {
        self.effects
            .presentations
            .push(TaskPresentationEvent::VisibleTaskLogDeletion(
                TaskVisibleTaskLogDeletion {
                    event_id: format!("task-log-delete/{}", rand::random::<u64>()),
                    task_id: task_id.to_string(),
                },
            ));
    }

    fn stage_map_presentation(
        &mut self,
        kind: xlqy3_shared::models::MapPresentationKind,
        definition_id: String,
    ) -> Result<()> {
        if self.player.map.trim().is_empty() {
            return Ok(());
        }
        let skills = self
            .skills
            .ok_or_else(|| anyhow!("map presentation requires the source skill catalogue"))?;
        let template = skills.get_by_id(&definition_id).ok_or_else(|| {
            anyhow!("map presentation references unknown source definition '{definition_id}'")
        })?;
        match kind {
            xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect => {
                anyhow::ensure!(
                    definition_id == "效果/结婚/005" && template.move_code == 1,
                    "unsupported selected map KmEffect '{definition_id}'"
                );
            }
            xlqy3_shared::models::MapPresentationKind::WeatherLayer => {
                anyhow::ensure!(
                    matches!(
                        definition_id.as_str(),
                        "效果/天气/001"
                            | "效果/天气/002"
                            | "效果/天气/003"
                            | "效果/天气/004"
                            | "效果/天气/005"
                            | "效果/天气/006"
                            | "效果/天气/007"
                            | "效果/天气/008"
                            | "效果/天气/009"
                            | "效果/天气/010"
                    ) && template.move_code == 2,
                    "unsupported selected weather definition '{definition_id}'"
                );
            }
            xlqy3_shared::models::MapPresentationKind::Unspecified => {
                bail!("unspecified task map presentation")
            }
        }
        self.world_actions
            .push(TaskWorldAction::MapPresentation(TaskMapPresentation {
                event_id: format!("task-map-presentation/{}", rand::random::<u64>()),
                map_id: self.player.map.clone(),
                kind,
                definition_id,
            }));
        Ok(())
    }

    fn set_source_body_appearance(&mut self, appearance: u16) {
        // ChangeBody/SetBody clear the source weapon and complete m_Mount
        // appearance word before broadcasting the replacement body.
        self.player.cloth_appearance = appearance;
        self.player.weapon_appearance = 0;
        self.player.mount_id = 0;
        self.player.mount_active = false;
        crate::effects::set_own_speed(self.player, crate::mounts::SOURCE_BASE_SPEED);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.appearance_changed = true;
    }

    fn revert_source_body(&mut self) -> Result<()> {
        let items = self
            .items
            .ok_or_else(|| anyhow!("RevertBody requires the source item catalogue"))?;

        // The Windows client handles the server's `变身还原` command by
        // clearing its appearance words, rebuilding them from equipment slots
        // 5/7/8, and sending NM_SPC_CHANGE. The Windows server then validates
        // that packet by rebuilding from its own equipped-item list. Do the
        // equivalent trusted rebuild directly.
        let cloth_appearance = self
            .player
            .inventory
            .equip
            .get(5)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u16> {
                anyhow::ensure!(
                    item.kind == 4,
                    "RevertBody clothes slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped clothes")?;
                u16::try_from(definition.equip_id)
                    .context("RevertBody clothes appearance outside source word")
            })
            .transpose()?
            .unwrap_or(0);
        let weapon_appearance = self
            .player
            .inventory
            .equip
            .get(7)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u16> {
                anyhow::ensure!(
                    item.kind == 6,
                    "RevertBody weapon slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped weapon")?;
                u16::try_from(definition.equip_id)
                    .context("RevertBody weapon appearance outside source word")
            })
            .transpose()?
            .unwrap_or(0);
        let mount_id = self
            .player
            .inventory
            .equip
            .get(8)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u8> {
                anyhow::ensure!(
                    item.kind == 7,
                    "RevertBody mount slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped mount")?;
                u8::try_from(definition.equip_id)
                    .context("RevertBody mount appearance outside source byte")
            })
            .transpose()?
            .unwrap_or(0);

        self.player.cloth_appearance = cloth_appearance;
        self.player.weapon_appearance = weapon_appearance;
        self.player.mount_id = mount_id;
        // ChangeBody cleared the client's high riding bit. ChangeEquip restores
        // the equipped low byte but does not remount the player.
        self.player.mount_active = false;
        crate::effects::set_own_speed(self.player, crate::mounts::SOURCE_BASE_SPEED);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.appearance_changed = true;
        Ok(())
    }

    fn plan_reward(&self, amounts: [i32; 4]) -> RewardClaim {
        if !self.add_reward_log {
            return RewardClaim::Untracked;
        }
        let (Some(task), Some(rewards)) =
            (self.source_script_name.as_deref(), self.rewards.as_deref())
        else {
            return RewardClaim::Untracked;
        };
        let key = crate::death_scripts::SourceDeathScriptCatalogue::task_reward_key(
            &self.player.name,
            task,
            amounts,
        );
        if rewards.has_task_reward(&key) {
            RewardClaim::Duplicate
        } else {
            RewardClaim::Record(key)
        }
    }

    // One synchronous VM instruction under the exclusive catalogue borrow.
    // A later script failure restores the whole activation in next().
    fn apply_reward(
        &mut self,
        amounts: Option<[i32; 4]>,
        grant: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let claim = amounts.map_or(RewardClaim::Untracked, |values| self.plan_reward(values));
        if matches!(claim, RewardClaim::Duplicate) {
            self.effects
                .system_messages
                .push(xlqy3_shared::tr!("不能重复领取任务奖励").into());
            return Ok(());
        }
        grant(self)?;
        if let RewardClaim::Record(key) = claim {
            let rewards = self.rewards.as_deref_mut().context("missing task reward log")?;
            anyhow::ensure!(rewards.record_task_reward_key(key), "duplicate task reward commit");
        }
        Ok(())
    }

    fn default_return_destination(&mut self) -> Result<(String, u16, u16)> {
        const SOURCE_BORN_PLACES: [(u16, u16); 4] = [
            (18_184, 5_944),
            (10_015, 11_534),
            (17_218, 11_741),
            (8_142, 7_777),
        ];
        let map_id = self
            .portals
            .and_then(|portals| portals.resolve_map_reference("杭州城"))
            .ok_or_else(|| anyhow!("source default return map is unavailable"))?
            .to_string();
        let (x, y) = SOURCE_BORN_PLACES[rand::thread_rng().gen_range(0..SOURCE_BORN_PLACES.len())];
        self.player.return_map = map_id.clone();
        self.player.return_x = x;
        self.player.return_y = y;
        Ok((map_id, x, y))
    }

    fn action_map_matches(&self, action_map: &str, map_id: &str) -> bool {
        action_map == map_id
            || self
                .portals
                .and_then(|portals| portals.resolve_source_map_name(action_map))
                == Some(map_id)
    }

    /// Read the live map mode plus this VM advance's private SetMapPk overlay.
    /// Windows mutates the map immediately, while the web server publishes the
    /// shared change only after the owning command commits. Later host calls
    /// in the same script must nevertheless observe the staged value.
    fn source_map_pk_mode(&self, map_id: &str) -> Result<u8> {
        if let Some(pk_mode) = self
            .world_actions
            .iter()
            .rev()
            .find_map(|action| match action {
                TaskWorldAction::SetMapPk {
                    map_id: action_map,
                    pk_mode,
                } if action_map == map_id => Some(*pk_mode),
                _ => None,
            })
        {
            return Ok(pk_mode);
        }
        self.maps
            .and_then(|maps| maps.get(map_id))
            .map(|map| map.pk_mode)
            .ok_or_else(|| anyhow!("map PK query requires a loaded authoritative map"))
    }

    /// Reproduce the selected server's unusual `RandomTransmit` traversal.
    /// `Num-- < 10` is evaluated only for connected characters, so a draw
    /// above nine skips exactly `draw - 9` entries and then the first eligible
    /// opposite-sex, unpartnered player wins. It is intentionally not a
    /// uniform draw over eligible players.
    fn source_random_transmit_destination(&self, draw: i32) -> Result<Option<(String, u16, u16)>> {
        let online = self.online_players.ok_or_else(|| {
            anyhow!("RandomTransmit requires the authoritative online-player snapshot")
        })?;
        anyhow::ensure!(
            draw >= 1 && usize::try_from(draw).is_ok_and(|draw| draw <= online.connection_count),
            "RandomTransmit draw is outside the source connection count"
        );
        let mut remaining = draw;
        for target in &online.players {
            let inspect = remaining < 10;
            remaining -= 1;
            if !inspect
                || target.gender == self.player.gender
                || !target.partner.is_empty()
                || !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                || self.source_map_pk_mode(&target.map)? >= 2
            {
                continue;
            }
            return Ok(Some((target.map.clone(), target.x, target.y)));
        }
        Ok(None)
    }

    /// Reproduce `RandomRecall`'s connection-count draw and post-decrement
    /// traversal. Unlike `RandomTransmit`, the eligible character is moved to
    /// the actor, so this returns only the target session identity.
    fn source_random_recall_target(&self, draw: i32) -> Result<Option<String>> {
        let online = self.online_players.ok_or_else(|| {
            anyhow!("RandomRecall requires the authoritative online-player snapshot")
        })?;
        anyhow::ensure!(
            draw >= 1 && usize::try_from(draw).is_ok_and(|draw| draw <= online.connection_count),
            "RandomRecall draw is outside the source connection count"
        );
        let mut remaining = draw;
        for target in &online.players {
            let inspect = remaining < 10;
            remaining -= 1;
            if !inspect
                || target.gender == self.player.gender
                || !target.partner.is_empty()
                || !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                || self.source_map_pk_mode(&target.map)? >= 2
            {
                continue;
            }
            return Ok(Some(target.name.clone()));
        }
        Ok(None)
    }

    /// Query the authoritative source NPC list plus this VM advance's staged
    /// spawn/delete intents. Windows applies those calls immediately; the web
    /// server delays public world mutation until the owning character save, so
    /// the private overlay preserves script-order observations without leaking
    /// uncommitted entities.
    fn source_npc_present(&self, map_id: &str, npc_name: &str, near_player: bool) -> Result<bool> {
        let maps = self
            .maps
            .ok_or_else(|| anyhow!("NPC query requires the authoritative world maps"))?;
        let mut present = maps.get(map_id).is_some_and(|map| {
            map.npcs.iter().any(|npc| {
                npc.template.name == npc_name
                    && (!near_player
                        || (npc.state != xlqy3_shared::models::EntityState::Dead
                            && npc.x.abs_diff(self.player.x) < 256
                            && npc.y.abs_diff(self.player.y) < 128))
            })
        });

        for action in &self.world_actions {
            match action {
                TaskWorldAction::DeleteNpcs {
                    map_id: action_map,
                    npc_name: action_name,
                } if self.action_map_matches(action_map, map_id) && action_name == npc_name => {
                    present = false;
                }
                TaskWorldAction::Spawn(intent)
                    if intent.count > 0 && intent.npc_name == npc_name =>
                {
                    use crate::death_scripts::SourceSpawnLocation;
                    match &intent.location {
                        SourceSpawnLocation::AroundPlayer {
                            map_id: action_map,
                            x,
                            y,
                        }
                        | SourceSpawnLocation::FixedMap {
                            map_id: action_map,
                            x,
                            y,
                        } if self.action_map_matches(action_map, map_id)
                            && (!near_player
                                || (x.abs_diff(self.player.x) < 256
                                    && y.abs_diff(self.player.y) < 128)) =>
                        {
                            present = true;
                        }
                        SourceSpawnLocation::RandomMap { map_id: action_map }
                            if self.action_map_matches(action_map, map_id) && !near_player =>
                        {
                            present = true;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(present)
    }

    fn mark_comb_item_mutated(&mut self) {
        self.mutated = true;
        self.effects.inventory_changed = true;
    }
}

/// `m_CombItem.GetHead()`: earliest-inserted craft item, not lowest slot.
fn source_comb_item(player: &PlayerState) -> Option<&xlqy3_shared::models::ItemSlot> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index].as_ref()
}

fn source_comb_item_mut(player: &mut PlayerState) -> Option<&mut xlqy3_shared::models::ItemSlot> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index].as_mut()
}

fn source_comb_item_definition<'a>(
    player: &PlayerState,
    items: Option<&'a crate::items::ItemCatalogue>,
) -> Result<Option<&'a crate::items::ItemDefinition>> {
    let Some(item) = source_comb_item(player) else {
        return Ok(None);
    };
    let items =
        items.ok_or_else(|| anyhow!("combination item host requires the source item catalogue"))?;
    Ok(Some(items.definition(&item.name).ok_or_else(|| {
        anyhow!(
            "combination item '{}' is absent from the source catalogue",
            item.name
        )
    })?))
}

fn source_pet_exp_threshold(item: &xlqy3_shared::models::ItemSlot) -> Result<i64> {
    let level = i64::from(item.pet_level);
    level
        .checked_mul(level)
        .and_then(|value| value.checked_mul(level))
        .and_then(|value| value.checked_mul(i64::from(item.item_class) + 1))
        .context("pet experience threshold overflow")
}

fn source_pet_item_kind(item: &xlqy3_shared::models::ItemSlot) -> bool {
    item.kind == 8
}

fn source_relive_pet_item(
    item: &mut xlqy3_shared::models::ItemSlot,
    percent: i32,
    items: &crate::items::ItemCatalogue,
) -> Result<bool> {
    if !source_pet_item_kind(item) || item.pet_life != 0 {
        return Ok(false);
    }
    let definition = items.definition(&item.name).ok_or_else(|| {
        anyhow!(
            "pet item '{}' is absent from the source catalogue",
            item.name
        )
    })?;
    let life_max = crate::crafting::source_pet_life_max(item, definition, items.pet_mount_rules());
    let life = i64::from(life_max)
        .checked_mul(i64::from(percent))
        .context("pet revival life overflow")?
        / 100;
    item.pet_life = i32::try_from(life).context("pet revival life outside source integer")?;
    Ok(true)
}

/// Reconstruct the instance fields changed by `TMainForm::LoadItemData` after
/// an item-script mutation. Static combat fields continue to come from the
/// catalogue at use time; kind and source-derived maximum wear are durable.
pub(crate) fn reload_source_comb_item(
    item: &mut xlqy3_shared::models::ItemSlot,
    definition: &crate::items::ItemDefinition,
) -> Result<()> {
    item.kind = definition.kind.source_id;

    // `KsItem::InitItemData` clears class/quality for food and later kinds,
    // then clears Wu Xing/appearance for gems and later kinds.
    if item.kind >= 11 {
        item.item_class = 0;
        item.quality = 0;
    }
    if item.kind >= crate::items::SOURCE_STACKABLE_KIND_MIN {
        item.wu_xing = xlqy3_shared::wu_xing::WuXing::None;
        item.appearance_flags = 0;
    }

    let score = item
        .item_class
        .checked_mul(5)
        .and_then(|value| value.checked_add(item.quality))
        .context("source combination item class/quality overflow")?;
    let base_wear = definition.stats.durability_max;
    let class_wear = score
        .checked_mul(base_wear)
        .context("source combination item wear overflow")?
        / 10;
    let mut wear_max = base_wear
        .checked_add(class_wear)
        .context("source combination item wear overflow")?;
    if item.bound {
        wear_max = wear_max
            .checked_add(wear_max / 10)
            .context("source bound-item wear overflow")?;
    }
    item.wear_max = wear_max;
    Ok(())
}

fn source_wu_xing(value: i64) -> Result<xlqy3_shared::wu_xing::WuXing> {
    let value = u8::try_from(value).context("source item Wu Xing outside u8")?;
    anyhow::ensure!(value <= 5, "source item Wu Xing outside 0..=5");
    Ok(xlqy3_shared::wu_xing::WuXing::from_u8(value + 1))
}

fn turn_source_wu_xing(value: xlqy3_shared::wu_xing::WuXing) -> xlqy3_shared::wu_xing::WuXing {
    use xlqy3_shared::wu_xing::WuXing;
    match value {
        WuXing::Metal => WuXing::Fire,
        WuXing::Wood => WuXing::Metal,
        WuXing::Water => WuXing::Earth,
        WuXing::Fire => WuXing::Water,
        WuXing::Earth => WuXing::Wood,
        WuXing::Unspecified | WuXing::None => WuXing::None,
    }
}

/// Selected deployment `Usr/GameServer/GameServer.inc` profession sections
/// consumed by `TMainForm::ResetSpcPoint`. The Windows character field uses
/// zero-based 释家/儒家/道家 values; the shared semantic enum deliberately does
/// not, so keep that translation explicit here.
fn source_profession_base_stats(
    profession: xlqy3_shared::models::Profession,
) -> (i32, i32, i32, i32) {
    use xlqy3_shared::models::Profession;

    match profession {
        Profession::None | Profession::Buddhist => (30, 20, 30, 10),
        Profession::Scholar => (10, 10, 10, 30),
        Profession::Taoist => (10, 15, 20, 20),
    }
}

fn source_profession_value(profession: xlqy3_shared::models::Profession) -> i64 {
    use xlqy3_shared::models::Profession;

    match profession {
        Profession::None | Profession::Buddhist => 0,
        Profession::Scholar => 1,
        Profession::Taoist => 2,
    }
}

fn profession_from_source(value: i64) -> Result<xlqy3_shared::models::Profession> {
    use xlqy3_shared::models::Profession;

    match value {
        0 => Ok(Profession::Buddhist),
        1 => Ok(Profession::Scholar),
        2 => Ok(Profession::Taoist),
        _ => bail!("SetProfession source value outside 0..=2"),
    }
}

fn source_reset_primary_points(player: &mut PlayerState, kind: i64) -> bool {
    let (strength, celerity, body, soul) = source_profession_base_stats(player.profession);
    let before = (
        player.base_pts,
        player.strength,
        player.celerity,
        player.body,
        player.soul,
    );

    match kind {
        0 => {
            player.strength = strength;
            player.celerity = celerity;
            player.body = body;
            player.soul = soul;
            player.base_pts =
                i32::from(player.level).wrapping_mul(5 + i32::from(player.asc_class as u8));
        }
        1 => {
            player.base_pts = player
                .base_pts
                .wrapping_add(player.strength.wrapping_sub(strength));
            player.strength = strength;
        }
        2 => {
            player.base_pts = player
                .base_pts
                .wrapping_add(player.celerity.wrapping_sub(celerity));
            player.celerity = celerity;
        }
        3 => {
            player.base_pts = player.base_pts.wrapping_add(player.body.wrapping_sub(body));
            player.body = body;
        }
        4 => {
            player.base_pts = player.base_pts.wrapping_add(player.soul.wrapping_sub(soul));
            player.soul = soul;
        }
        // The selected corpus contains only 0..=4. The original switch still
        // publishes SendSpcState for another value.
        _ => {}
    }

    before
        != (
            player.base_pts,
            player.strength,
            player.celerity,
            player.body,
            player.soul,
        )
}

/// The free, non-refundable rank every school and 生活 skill keeps
/// (docs/new-character-starter-pack.md, user decision 2026-11-20).
const FREE_SKILL_RANK: u8 = 1;

/// The fight points of a whole reset: level + 5 per 飞升.
pub(crate) fn source_fight_point_total(player: &PlayerState) -> i32 {
    i32::from(player.level).wrapping_add(i32::from(player.asc_class as u8).wrapping_mul(5))
}

fn source_reset_fight_points(
    player: &mut PlayerState,
    catalogue: Option<&crate::skills::SkillCatalogue>,
    kind: i32,
) -> Result<bool> {
    if kind == 0 {
        player.fight_pts = source_fight_point_total(player);
    }

    let mut published_skill = false;
    for skill in &mut player.skills {
        let catalogue = catalogue
            .ok_or_else(|| anyhow!("ResetFightPoint requires the source skill catalogue"))?;
        let (function, skill_kind) = catalogue
            .source_classification(skill)
            .ok_or_else(|| anyhow!("ResetFightPoint cannot classify skill '{}'", skill.name))?;
        if function == 19 || function == 20 || (kind != 0 && kind != skill_kind) {
            continue;
        }
        published_skill = true;
        // Remake divergence (user decision 2026-11-20): the free rank 1 every
        // character holds is never refundable. A reset leaves each skill at
        // rank 1 and a per-school reset refunds only the ranks above it; the
        // whole reset's source total (level + class × 5) already treats
        // rank 1 as unspent. The source cleared to rank 0 and refunded
        // every rank.
        if kind != 0 {
            player.fight_pts = player
                .fight_pts
                .wrapping_add(i32::from(skill.level.saturating_sub(FREE_SKILL_RANK)));
        }
        skill.level = FREE_SKILL_RANK;
    }

    crate::effects::clear_fight_reset_effect_arrays(player);
    Ok(published_skill)
}

pub(crate) fn source_task_context(script: &IrScript) -> Option<String> {
    if script.runtime != "server" {
        return None;
    }
    script
        .instructions
        .iter()
        .find(|instruction| instruction.host_name == "GetTaskLog")
        .and_then(|instruction| argument_task_log_name(instruction, 0).ok())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| source_script_name(script))
}

pub(crate) fn source_script_name(script: &IrScript) -> Option<String> {
    if script.runtime != "server" {
        return None;
    }
    script
        .virtual_path
        .rsplit(['\\', '/'])
        .next()
        .and_then(|name| {
            name.strip_suffix(".txt")
                .or_else(|| name.strip_suffix(".TXT"))
        })
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// 满级经验转元神 (design decision 3; 2026-11-23 decision 29): at the stage
/// cap a script AddExp changes no EXP, so the client derives no 你得到了N经验
/// line (source RecvSpcExp) and the reward would pass silently. Positive
/// awards there are announced with the converted amount and the remainder.
fn capped_exp_award(player: &PlayerState, value: i32) -> bool {
    value > 0 && player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class)
}

/// The SYSTEM line for a [`capped_exp_award`], after the conversion.
fn capped_exp_line(player: &PlayerState, value: i32) -> String {
    xlqy3_shared::tr!(
        "等级已达上限，{}经验转为元神储备（{}/{}）",
        value,
        player.welfare.cap_exp_remainder,
        xlqy3_shared::welfare::EXP_PER_NUMEN
    )
}

fn source_reward_logging(script: &IrScript) -> bool {
    script.runtime == "server" && !script.virtual_path.replace('/', "\\").contains("\\物品\\")
}

fn source_actor_party<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
) -> Option<&'a crate::party::SourcePartySnapshot> {
    online
        .parties
        .iter()
        .find(|party| party.members.iter().any(|name| name == actor_name))
}

/// Selected server `TMainForm::GetTeamMember`: exactly two roster entries,
/// then find the first non-actor name in the actor's current map player list.
fn source_server_team_member<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
    actor_map: &str,
) -> Option<&'a crate::world::SourceOnlinePlayerSnapshot> {
    if actor_map.is_empty() {
        return None;
    }
    source_actor_party(online, actor_name)
        .filter(|party| party.members.len() == 2)
        .and_then(|party| {
            party
                .members
                .iter()
                .find(|name| name.as_str() != actor_name)
        })
        .and_then(|member_name| {
            online
                .player_list
                .players
                .iter()
                .find(|candidate| candidate.name == *member_name && candidate.map == actor_map)
        })
}

/// Selected client `KmTeam::GetTeamMember`: exactly two roster entries, then
/// look up the other name in the connection's retained `GpMap->m_MpcList`.
fn source_client_team_member<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
) -> Result<Option<&'a crate::world::SourceClientPlayerSnapshot>> {
    let Some(member_name) = source_actor_party(online, actor_name)
        .filter(|party| party.members.len() == 2)
        .and_then(|party| {
            party
                .members
                .iter()
                .find(|name| name.as_str() != actor_name)
        })
    else {
        return Ok(None);
    };
    let client_players = online.client_players.as_ref().ok_or_else(|| {
        anyhow!("client teammate query requires the retained nearby-player snapshot")
    })?;
    Ok(client_players
        .iter()
        .find(|candidate| candidate.name == *member_name))
}

// Exact paths queried by the source-reachable FindFile calls in the selected
// talk2.big overlay. Their authoritative entries are map4/map/五行山/五行山东.obj
// (SHA-256 efe67e3e2c782af81700a0b447fb543836f0babb9b870e36935ee1a5de037433)
// and map3/map/华中/江陵府.obj
// (SHA-256 2b1754dbd7a172558179bd06ccf5f5f928204d951ae31c7eb4264807d88e3a3b).
// Unknown paths remain absent instead of gaining a general-purpose server
// filesystem probe.
const SELECTED_CLIENT_FIND_FILE_PATHS: [&str; 2] = [
    "\\Map\\\u{4e94}\u{884c}\u{5c71}\\\u{4e94}\u{884c}\u{5c71}\u{4e1c}.obj",
    "\\map\\\u{534e}\u{4e2d}\\\u{6c5f}\u{9675}\u{5e9c}.obj",
];

fn selected_client_file_exists(path: &str) -> bool {
    let normalized = path.replace('/', "\\");
    SELECTED_CLIENT_FIND_FILE_PATHS
        .iter()
        .any(|candidate| normalized.eq_ignore_ascii_case(candidate))
}

impl TaskIrHost for PlayerTaskHost<'_> {
    fn actor_without_teammates(&self) -> bool {
        // Without the authoritative roster GetTeamNum already fails closed.
        self.online_players.is_some_and(|online| {
            source_actor_party(online, &self.player.name).map_or(true, |party| {
                party
                    .members
                    .iter()
                    .all(|member| member == &self.player.name)
            })
        })
    }

    fn found(&self, asks: &IrInstruction, variables: &SourceVarList) -> Option<carried::Found> {
        let (name, minimum, _) = source_get_item_arguments(asks, variables).ok()?;
        let today = crate::inventory::source_local_day();
        carried::Found::of(self.player, &name, minimum, today)
    }

    fn tell(&mut self, line: String) {
        self.effects.system_messages.push(line);
    }

    fn invoke(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            "OpenShop" | "OpenStore" | "OpenTopTen" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "{} requires zero source arguments",
                    instruction.host_name
                );
                let kind = match instruction.host_name.as_str() {
                    "OpenShop" => xlqy3_shared::models::TaskPanelKind::Shop,
                    "OpenStore" => xlqy3_shared::models::TaskPanelKind::Store,
                    "OpenTopTen" => xlqy3_shared::models::TaskPanelKind::TopTen,
                    _ => unreachable!(),
                };
                self.effects
                    .presentations
                    .push(TaskPresentationEvent::Panel {
                        kind,
                        value: String::new(),
                        npc_id: self.panel_npc_id.clone(),
                    });
            }
            "Shop" | "ShowItemShop" => {
                let source_path = source_string_argument(instruction, 0)?;
                let prefix = if instruction.host_name == "Shop" {
                    "normal"
                } else {
                    "cash"
                };
                let normalized = source_path
                    .replace('\\', "/")
                    .trim_start_matches('/')
                    .trim_end_matches(".txt")
                    .to_string();
                let components: Vec<_> = normalized.split('/').collect();
                anyhow::ensure!(
                    components.len() == 3 && components[0].eq_ignore_ascii_case("shop"),
                    "{} requires one selected source shop path",
                    instruction.host_name
                );
                self.effects
                    .presentations
                    .push(TaskPresentationEvent::Panel {
                        kind: xlqy3_shared::models::TaskPanelKind::Shop,
                        value: format!("{prefix}/{}/{}", components[1], components[2]),
                        npc_id: self.panel_npc_id.clone(),
                    });
            }
            "Store" | "ShowTopTen" | "ShowEquip" | "ShowHelp" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "{} requires zero source arguments",
                    instruction.host_name
                );
                let kind = match instruction.host_name.as_str() {
                    "Store" => xlqy3_shared::models::TaskPanelKind::Store,
                    "ShowTopTen" => xlqy3_shared::models::TaskPanelKind::TopTen,
                    "ShowEquip" => xlqy3_shared::models::TaskPanelKind::Equipment,
                    "ShowHelp" => xlqy3_shared::models::TaskPanelKind::Help,
                    _ => unreachable!(),
                };
                self.effects
                    .presentations
                    .push(TaskPresentationEvent::Panel {
                        kind,
                        value: String::new(),
                        npc_id: self.panel_npc_id.clone(),
                    });
            }
            "SetGroupName" => {
                anyhow::ensure!(
                    !self.persist_current_time && instruction.arguments.len() == 1,
                    "SetGroupName is a one-variable client-runtime source host"
                );
                let variable = argument_variable(instruction, 0)?;
                let value = variables.text(variable).cloned().unwrap_or_default();
                self.mutated |= crate::task_state::set_source_string(
                    self.player,
                    xlqy3_shared::tr!("帮派"),
                    value,
                )?;
            }
            "CdKey" => {
                anyhow::ensure!(
                    !self.persist_current_time && instruction.arguments.len() == 1,
                    "CdKey is a one-variable client-runtime source host"
                );
                let variable = argument_variable(instruction, 0)?;
                let value = variables.text(variable).cloned().unwrap_or_default();
                validate_source_input(&value, 31)?;
                // The selected server delegated activation to a distinct login
                // service. This standalone migration has no configured CDKEY
                // authority, so it retains the exact negative response rather
                // than accepting or rewarding an unverifiable code.
                self.effects
                    .presentations
                    .push(TaskPresentationEvent::SystemMessage(xlqy3_shared::tr!(
                        fmt "CDKEY激活失败，{value}"
                    )));
            }
            "FindFile" => {
                anyhow::ensure!(
                    !self.persist_current_time && instruction.arguments.len() == 2,
                    "FindFile is a two-argument client-runtime selected-package query"
                );
                let source_path = source_string_argument(instruction, 0)?;
                let variable = argument_variable(instruction, 1)?;
                variables.insert(
                    variable.to_string(),
                    i64::from(selected_client_file_exists(source_path)),
                );
            }
            "ShowQuestion" => {
                anyhow::ensure!(
                    !self.persist_current_time && instruction.arguments.is_empty(),
                    "ShowQuestion is a zero-argument client-runtime question-window prelude"
                );
                // 文曲星's quiz prelude. The 知识问答 quiz was removed on
                // 2026-11-19: this stays a client no-op, and the following
                // RunTask into the quiz script is refused with a notice (see
                // REMOVED_QUIZ_TASKS).
            }
            "GetLevel" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.level),
                );
            }
            "GetAccountKind" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.account_kind),
                );
            }
            "GetMember" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.member_remaining_seconds > 356_i64 * 24 * 60 * 60),
                );
            }
            "GetSex" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.gender as u8),
                );
            }
            "GetProfession" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_profession_value(self.player.profession),
                );
            }
            "SetProfession" => {
                let value = source_scanned_integer_or(instruction, 0, 0);
                let profession = profession_from_source(value)?;
                if source_profession_value(self.player.profession) == value {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("要改变的职业不能和当前职业相同").into());
                    return Ok(HostControl::Continue);
                }

                let catalogue = self
                    .skills
                    .ok_or_else(|| anyhow!("SetProfession requires the source skill catalogue"))?;
                let mut retained = Vec::with_capacity(self.player.skills.len());
                for skill in &self.player.skills {
                    let is_life =
                        catalogue
                            .source_internal_name_is_life(skill)
                            .ok_or_else(|| {
                                anyhow!(
                                    "SetProfession cannot resolve source path for skill '{}'",
                                    skill.name
                                )
                            })?;
                    if is_life {
                        retained.push(skill.clone());
                    }
                }

                // TMainForm::SetSpcProfession assigns first, then
                // DeleteSpcSkill, SendSpcSkill, ResetSpcFightPoint(0), and
                // ResetSpcPoint(0). All legacy-name validation above happens
                // before the first mutation so an ambiguous migrated save
                // cannot be partially converted.
                self.player.profession = profession;
                self.player.skills = retained.into();
                self.player.quick_skill_ids = Default::default();
                source_reset_fight_points(self.player, self.skills, 0)?;
                source_reset_primary_points(self.player, 0);
                // Remake divergence (owner decision 2026-12-17): like 飞升, a
                // 转职 learns every skill of the new profession at rank 1
                // without spending the reset fight points. The source left
                // the list empty for the skill teacher.
                crate::starter_pack::skills::grant_stage(self.player, catalogue);

                self.mutated = true;
                // SendSpcSkill is unconditional, including an empty list, and
                // both reset functions finish with SendSpcState.
                self.effects.skills_changed = true;
                self.effects.attributes_changed = true;
                self.effects.state_changed = true;
            }
            "GetClassLevel" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.asc_class as u8),
                );
            }
            "GetClassType" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.asc_path as u8),
                );
            }
            "ClassType" => {
                if instruction.arguments.len() > 1 {
                    bail!("ClassType expects at most one source argument");
                }
                // The Windows host draws its 1..=2 default before attempting
                // GetParamInt. All four selected calls supply an exact value,
                // but retain the missing/malformed-input behavior here.
                let default_path = rand::thread_rng().gen_range(1..=2);
                let value = source_scanned_integer_or(instruction, 0, default_path);
                self.mutated |= crate::ascension::set_source_path(self.player, value)?;
                // SpcClassType always sends the local `仙魔` projection even
                // when assigning the existing path.
                self.effects.state_changed = true;
            }
            "ClassUpgrade" => match crate::ascension::source_upgrade(self.player)? {
                crate::ascension::SourceUpgradeOutcome::Rejected { message } => {
                    self.effects.system_messages.push(message.into());
                }
                crate::ascension::SourceUpgradeOutcome::Upgraded { rebuilt_state, .. } => {
                    self.mutated = true;
                    // The source always sends the new `飞升` class command.
                    // Fourth/fifth upgrades additionally call SendSpcState
                    // after their point and task-section mutation.
                    self.effects.state_changed = true;
                    self.effects.attributes_changed |= rebuilt_state;
                    // Remake divergence (user decision 2026-11-20): every
                    // skill of the new stage is learned at rank 1 for free.
                    self.ascended = true;
                    if let Some(skills) = self.skills {
                        crate::starter_pack::skills::grant_stage(self.player, skills);
                        self.effects.skills_changed = true;
                    }
                }
            },
            "GetMarry" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.married),
                );
            }
            "GetMenpai" => match instruction.arguments.len() {
                // The server registration returns the affiliation string.
                1 => {
                    variables.insert_text(
                        argument_variable(instruction, 0)?.to_string(),
                        self.player.menpai.clone(),
                    );
                }
                // The client registration has a different signature and
                // returns strcmp(requested, current) == 0 as a BOOL.
                2 => {
                    let requested = source_scanned_string_argument(instruction, 0, false)?;
                    variables.insert(
                        argument_variable(instruction, 1)?.to_string(),
                        i64::from(requested == self.player.menpai),
                    );
                }
                count => bail!("GetMenpai has unsupported source arity {count}"),
            },
            "GetFlower" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetFlower requires one variable"
                );
                variables.insert_text(
                    argument_variable(instruction, 0)?.to_string(),
                    self.player.flower.clone(),
                );
            }
            "GetMaster" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetMaster requires one variable"
                );
                variables.insert_text(
                    argument_variable(instruction, 0)?.to_string(),
                    self.player.master.clone(),
                );
            }
            "GetPrentice" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetPrentice requires one variable"
                );
                variables.insert_text(
                    argument_variable(instruction, 0)?.to_string(),
                    self.player.prentice.clone(),
                );
            }
            "SetFlower" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "SetFlower takes no arguments"
                );
                let flowers = self.flowers.ok_or_else(|| {
                    anyhow!("SetFlower requires the authoritative source flower catalogue")
                })?;
                // The Windows function draws the index before checking whether
                // a flower already exists, so retain that ordering as well.
                let chosen = flowers.random_name(&mut rand::thread_rng())?.to_string();
                if self.player.flower.is_empty() {
                    self.player.flower = chosen;
                    self.mutated = true;
                    self.effects.state_changed = true;
                    let suffix = match self.player.gender {
                        xlqy3_shared::models::Gender::Female => xlqy3_shared::tr!("仙子"),
                        xlqy3_shared::models::Gender::Male => xlqy3_shared::tr!("使者"),
                    };
                    self.world_actions.push(TaskWorldAction::celebration(
                        xlqy3_shared::tr!(
                            "『{}』的前世是『{}』{}",
                            self.player.name,
                            self.player.flower,
                            suffix
                        ),
                    ));
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你已经有花名了").into());
                }
            }
            "ClearFlower" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "ClearFlower takes no arguments"
                );
                if !self.player.flower.is_empty() {
                    self.player.flower.clear();
                    self.mutated = true;
                    self.effects.state_changed = true;
                }
            }
            "SetTeamFlower" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "SetTeamFlower is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "SetTeamFlower takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("SetTeamFlower requires the authoritative connection snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let flower = member.teammate_query.flower.clone();
                    if self.player.flower != flower {
                        self.player.flower = flower;
                        self.mutated = true;
                    }
                    // Windows always sends the actor's `花名` command after a
                    // successful lookup, even when the copied value is equal
                    // or empty. The current web state projection has no
                    // flower field, but retain the actor-only refresh boundary.
                    self.effects.state_changed = true;
                }
            }
            "GetPartner" => {
                let (encoded, _, had_errors) = encoding_rs::GBK.encode(&self.player.partner);
                anyhow::ensure!(
                    !had_errors,
                    "partner name '{}' is not representable in source CP936",
                    self.player.partner
                );
                // The server gives the length of the name; the client only
                // whether there is one (client Function.cpp:385-391), and the
                // people who deal with couples ask for exactly 1.
                let value = if self.persist_current_time {
                    i64::try_from(encoded.len())
                        .context("partner name length outside source integer")?
                } else {
                    i64::from(!encoded.is_empty())
                };
                variables.insert(argument_variable(instruction, 0)?.to_string(), value);
            }
            "GetFavor" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.favor),
                );
            }
            "GetFlagTime" => {
                let flag = argument_integer(instruction, 0, variables)?;
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    i64::from(crate::source_flags::get(self.player, flag)?),
                );
            }
            "GetHonor" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.honor_v2),
                );
            }
            "AddHonor" => {
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddHonor value outside source integer")?;
                // 3.0.8: scripts cannot decrease PK value (善缘果 wash-red removed);
                // red players must clear honor_v2 via daily tasks.
                if value < 0 {
                    self.effects.system_messages.push(
                        xlqy3_shared::tr!("善缘果等道具已无法消除PK值，请通过完成每日任务消除")
                            .into(),
                    );
                } else {
                    let rules = crate::social::PkRules::default();
                    let resulting_honor = self.player.honor_v2.saturating_add(value).max(0);
                    let prison = crate::social::AUTO_PRISON_ON_KILL
                        && value > 0
                        && rules.prison_pk_value > 0
                        && resulting_honor >= rules.prison_pk_value;
                    anyhow::ensure!(
                        !(prison
                            && !self.player.dead
                            && self
                                .world_actions
                                .iter()
                                .any(|action| matches!(action, TaskWorldAction::TaskTravelBarrier))),
                        "multiple positive AddHonor prison moves in one source advance are unsupported"
                    );
                    let prison_destination = if prison && !self.player.dead {
                        let portals = self.portals.ok_or_else(|| {
                            anyhow!("positive AddHonor requires the source map catalogue")
                        })?;
                        let map_id = portals
                            .resolve_script_map(crate::social::PRISON_MAP)
                            .ok_or_else(|| anyhow!("source prison map is unavailable"))?
                            .to_string();
                        let save_fight_map = self.source_map_pk_mode(&self.player.map)? == 1;
                        Some((map_id, save_fight_map))
                    } else {
                        None
                    };

                    let change = crate::social::add_honor(self.player, value, &rules);
                    self.mutated = true;
                    self.effects.honor_changed = true;

                    if let Some(hours) = change.prison_hours {
                        crate::social::apply_prison(self.player, hours);
                        self.effects.state_changed = true;

                        if let Some((map_id, save_fight_map)) = prison_destination {
                            if save_fight_map {
                                self.player.fight_map = self.player.map.clone();
                                self.player.fight_x = self.player.x;
                                self.player.fight_y = self.player.y;
                            }
                            self.world_actions.push(TaskWorldAction::TaskTravelBarrier);
                            self.relocate(map_id, crate::social::PRISON_X, crate::social::PRISON_Y);
                        }
                        self.world_actions.push(TaskWorldAction::announcement(
                            xlqy3_shared::tr!(
                                "『{}』因杀人过多被系统流放{}小时",
                                self.player.name,
                                hours
                            ),
                        ));
                    }
                }
            }
            "GetMapPk" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.source_map_pk_mode(&self.player.map)?),
                );
            }
            "GetPlayerNum" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GetPlayerNum is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 4,
                    "GetPlayerNum requires map, result, and two level bounds"
                );
                let map_query = source_scanned_string_argument(instruction, 0, false)?;
                let target = argument_variable(instruction, 1)?.to_string();
                let minimum = i32::try_from(source_scanned_integer_or(instruction, 2, 0))
                    .context("GetPlayerNum minimum level outside source integer")?;
                let maximum = i32::try_from(source_scanned_integer_or(instruction, 3, 0))
                    .context("GetPlayerNum maximum level outside source integer")?;
                let map_id = self
                    .portals
                    .ok_or_else(|| anyhow!("GetPlayerNum requires the source map catalogue"))?
                    .resolve_loaded_map_name(&map_query);
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetPlayerNum requires the authoritative online-player snapshot")
                })?;
                let count = map_id.map_or(0, |map_id| {
                    online
                        .players
                        .iter()
                        .filter(|candidate| {
                            let (map, level, dead) = if candidate.name == self.player.name {
                                (
                                    self.player.map.as_str(),
                                    self.player.level,
                                    self.player.dead,
                                )
                            } else {
                                (candidate.map.as_str(), candidate.level, candidate.dead)
                            };
                            map == map_id
                                && i32::from(level) >= minimum
                                && i32::from(level) <= maximum
                                && !dead
                        })
                        .count()
                });
                variables.insert(
                    target,
                    i64::try_from(count).context("GetPlayerNum count outside source integer")?,
                );
            }
            "GetTeamNum" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamNum requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamNum requires the authoritative connection snapshot")
                })?;
                if self.persist_current_time {
                    // Server reads the roster count before scanning the result
                    // variable and accepts any team size.
                    let count = source_actor_party(online, &self.player.name)
                        .map_or(0, |party| party.members.len());
                    let target = argument_variable(instruction, 0)?.to_string();
                    variables.insert(
                        target,
                        i64::try_from(count).context("GetTeamNum count outside source integer")?,
                    );
                } else {
                    // Client scans first and reports exactly two only when the
                    // other member is retained in GpMap->m_MpcList.
                    let target = argument_variable(instruction, 0)?.to_string();
                    let count =
                        i64::from(source_client_team_member(online, &self.player.name)?.is_some())
                            * 2;
                    variables.insert(target, count);
                }
            }
            "GetTeamSex" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamSex requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamSex requires the authoritative connection snapshot")
                })?;
                let gender = if self.persist_current_time {
                    source_server_team_member(online, &self.player.name, &self.player.map)
                        .map_or(0, |member| i64::from(member.gender as u8))
                } else {
                    source_client_team_member(online, &self.player.name)?
                        .map_or(0, |member| i64::from(member.gender))
                };
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, gender);
            }
            "GetTeamLevel" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamLevel requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamLevel requires the authoritative connection snapshot")
                })?;
                let level = if self.persist_current_time {
                    source_server_team_member(online, &self.player.name, &self.player.map)
                        .map_or(0, |member| i64::from(member.level))
                } else {
                    source_client_team_member(online, &self.player.name)?
                        .map_or(0, |member| i64::from(member.level))
                };
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, level);
            }
            "GetTeamProfession" => {
                anyhow::ensure!(
                    !self.persist_current_time,
                    "GetTeamProfession is registered only by the selected client VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamProfession requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamProfession requires the authoritative connection snapshot")
                })?;
                let profession = source_client_team_member(online, &self.player.name)?
                    .map_or(0, |member| i64::from(member.profession));
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, profession);
            }
            "GetTeamPartner" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamPartner requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamPartner requires the authoritative connection snapshot")
                })?;
                if self.persist_current_time {
                    // Server scans the result name before resolving the member
                    // and requires reciprocal partner strings.
                    let target = argument_variable(instruction, 0)?.to_string();
                    let value =
                        source_server_team_member(online, &self.player.name, &self.player.map)
                            .is_some_and(|member| {
                                member.partner == self.player.name
                                    && self.player.partner == member.name
                            });
                    variables.insert(target, i64::from(value));
                } else {
                    // Client checks only the actor's partner string.
                    let value = source_client_team_member(online, &self.player.name)?
                        .is_some_and(|member| self.player.partner == member.name);
                    let target = argument_variable(instruction, 0)?.to_string();
                    variables.insert(target, i64::from(value));
                }
            }
            "GetTeamClassLevel" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamClassLevel requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamClassLevel requires the authoritative connection snapshot")
                })?;
                let class = if self.persist_current_time {
                    source_server_team_member(online, &self.player.name, &self.player.map)
                        .map_or(0, |member| i64::from(member.asc_class as u8))
                } else {
                    source_client_team_member(online, &self.player.name)?
                        .map_or(0, |member| i64::from(member.asc_class))
                };
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, class);
            }
            "GetTeamFavor" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GetTeamFavor is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamFavor requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamFavor requires the authoritative connection snapshot")
                })?;
                let favor = source_server_team_member(online, &self.player.name, &self.player.map)
                    .map_or(0, |member| i64::from(member.favor));
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, favor);
            }
            "GetTeamFame" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GetTeamFame is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetTeamFame requires one result variable"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamFame requires the authoritative connection snapshot")
                })?;
                let fame = source_server_team_member(online, &self.player.name, &self.player.map)
                    .map_or(0, |member| i64::from(member.fame));
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, fame);
            }
            "GetFriendFavor" | "GetTeamFriendFavor" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one result variable",
                    instruction.host_name
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!(
                        "{} requires the authoritative connection snapshot",
                        instruction.host_name
                    )
                })?;
                let value = if self.persist_current_time {
                    let member =
                        source_server_team_member(online, &self.player.name, &self.player.map);
                    match (instruction.host_name.as_str(), member) {
                        ("GetFriendFavor", Some(member)) => {
                            crate::task_state::source_value(self.player, "好友列表", &member.name)
                        }
                        ("GetTeamFriendFavor", Some(member)) => member
                            .teammate_query
                            .friend_favors
                            .get(&self.player.name)
                            .copied()
                            .unwrap_or(0),
                        _ => 0,
                    }
                } else {
                    let member = source_client_team_member(online, &self.player.name)?;
                    match member {
                        None => 0,
                        Some(member) => {
                            let friends = online.client_friends.as_ref().ok_or_else(|| {
                                anyhow!(
                                    "{} requires the retained client friend-list snapshot",
                                    instruction.host_name
                                )
                            })?;
                            friends
                                .iter()
                                .find(|friend| friend.name == member.name)
                                .map_or(0, |friend| {
                                    if instruction.host_name == "GetFriendFavor" {
                                        friend.favor
                                    } else {
                                        friend.other_favor
                                    }
                                })
                        }
                    }
                };
                let target = argument_variable(instruction, 0)?.to_string();
                variables.insert(target, i64::from(value));
            }
            "GetTeamItem" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GetTeamItem is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 3,
                    "GetTeamItem requires an item name, minimum, and result variable"
                );
                // The Windows host scans the name and minimum before resolving
                // the exact-two teammate, but scans/writes the result only
                // inside the successful-member branch.
                let item_name = source_string_argument(instruction, 0)?;
                let minimum = i32::try_from(argument_integer(instruction, 1, variables)?)
                    .context("GetTeamItem minimum outside source integer")?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GetTeamItem requires the authoritative connection snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let today = crate::inventory::source_local_day();
                    let quantity = member
                        .teammate_query
                        .carry_items
                        .iter()
                        .filter(|item| {
                            item.name == item_name
                                && (item.expires_at_day == 0 || item.expires_at_day >= today)
                        })
                        .map(|item| i64::from(item.quantity))
                        .sum::<i64>();
                    let quantity = if quantity >= i64::from(minimum) {
                        quantity
                    } else {
                        0
                    };
                    let target = argument_variable(instruction, 2)?.to_string();
                    variables.insert(target, quantity);
                }
            }
            "GiveTeamItem" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GiveTeamItem is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    (1..=3).contains(&instruction.arguments.len()),
                    "GiveTeamItem requires an item name and optional quantity/binding"
                );
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let quantity = source_scanned_integer_or(instruction, 1, 1);
                anyhow::ensure!(
                    (1..=i64::from(u16::MAX)).contains(&quantity),
                    "GiveTeamItem requires a positive source quantity"
                );
                let bound = source_scanned_integer_or(instruction, 2, 1) != 0;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GiveTeamItem requires the authoritative process-player snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    let items = self.items.ok_or_else(|| {
                        anyhow!("GiveTeamItem requires the source item catalogue")
                    })?;
                    let mut item = items.new_source_slot(
                        &name,
                        u16::try_from(quantity).expect("validated teammate item quantity"),
                    )?;
                    item.bound = bound;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    let audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &member.name,
                        &item,
                    );
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                mutation: TaskTeammateMutation::GrantSourceItem { item },
                            },
                        ));
                    if let Some(audit) = audit {
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateAudits {
                                target_name: member.name.clone(),
                                audits: vec![audit],
                            });
                    }
                }
            }
            "GiveTeamTaskItem" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GiveTeamTaskItem is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    (1..=5).contains(&instruction.arguments.len()),
                    "GiveTeamTaskItem requires a name and optional item profile"
                );
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let item_class = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("GiveTeamTaskItem class outside source integer")?;
                let quality = i32::try_from(source_scanned_integer_or(instruction, 2, 0))
                    .context("GiveTeamTaskItem quality outside source integer")?;
                let appearance = u32::try_from(source_scanned_integer_or(instruction, 3, 0))
                    .context("GiveTeamTaskItem appearance outside source integer")?;
                let bound = source_scanned_integer_or(instruction, 4, 0) != 0;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GiveTeamTaskItem requires the authoritative process-player snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    let items = self.items.ok_or_else(|| {
                        anyhow!("GiveTeamTaskItem requires the source item catalogue")
                    })?;
                    let mut item = items
                        .new_task_reward_slot(&name, item_class, quality, appearance, bound, 0)?;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    let audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &member.name,
                        &item,
                    );
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                mutation: TaskTeammateMutation::GrantTaskItem { item },
                            },
                        ));
                    if let Some(audit) = audit {
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateAudits {
                                target_name: member.name.clone(),
                                audits: vec![audit],
                            });
                    }
                }
            }
            "TakeTeamItem" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "TakeTeamItem is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    (1..=2).contains(&instruction.arguments.len()),
                    "TakeTeamItem requires an item name and optional quantity"
                );
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let quantity = source_scanned_integer_or(instruction, 1, 1);
                anyhow::ensure!(
                    (1..=i64::from(u16::MAX)).contains(&quantity),
                    "TakeTeamItem requires a positive source quantity"
                );
                let quantity =
                    u16::try_from(quantity).expect("validated teammate consume quantity");
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("TakeTeamItem requires the authoritative process-player snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let today = crate::inventory::source_local_day();
                    let stacks = (member.teammate_query.carry_items.iter())
                        .filter(|item| {
                            item.name == name
                                && (item.expires_at_day == 0 || item.expires_at_day >= today)
                        })
                        .map(|item| carried::Stack {
                            place: item,
                            units: item.quantity,
                            expires_at_day: item.expires_at_day,
                            bound: item.bound,
                            worth: carried::Worth {
                                class: item.audit.item_class,
                                stars: item.audit.enchant,
                                gems: u32::from(item.audit.gem_count),
                                quality: item.audit.quality,
                                ..carried::Worth::default()
                            },
                        })
                        .collect();
                    // One change for each stack; they are accepted together
                    // or not at all.
                    for (expected, quantity) in carried::parts(stacks, quantity) {
                        let expected = expected.clone();
                        let party = source_actor_party(online, &self.player.name)
                            .expect("exact-two member lookup requires an actor party");
                        let audit = source_item_audit_from_carry(
                            xlqy3_shared::tr!("任务收回"),
                            &member.name,
                            &expected,
                        );
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateMutation(
                                TaskRemoteTeammateMutationIntent {
                                    target_name: member.name.clone(),
                                    actor_map: self.player.map.clone(),
                                    party_id: party.id.clone(),
                                    mutation: TaskTeammateMutation::ConsumeCarryItem {
                                        expected,
                                        quantity,
                                    },
                                },
                            ));
                        if let Some(audit) = audit {
                            self.world_actions
                                .push(TaskWorldAction::RemoteTeammateAudits {
                                    target_name: member.name.clone(),
                                    audits: vec![audit],
                                });
                        }
                    }
                }
            }
            "GetTeamTaskVar" | "GetTeamTaskLog" | "GetTeamKillNum" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source variable",
                    instruction.host_name
                );
                // All three selected-server functions use the source variable
                // name as both the teammate namespace key and result target.
                let target = argument_variable(instruction, 0)?.to_string();
                let online = self.online_players.ok_or_else(|| {
                    anyhow!(
                        "{} requires the authoritative connection snapshot",
                        instruction.host_name
                    )
                })?;
                let value = source_server_team_member(online, &self.player.name, &self.player.map)
                    .map_or(Ok(0), |member| match instruction.host_name.as_str() {
                        "GetTeamTaskVar" => Ok(member
                            .teammate_query
                            .task_variables
                            .get(&target)
                            .copied()
                            .unwrap_or(0)),
                        "GetTeamTaskLog" => Ok(member
                            .teammate_query
                            .task_logs
                            .get(&target)
                            .copied()
                            .unwrap_or(0)),
                        "GetTeamKillNum" => i32::try_from(
                            member
                                .teammate_query
                                .kill_counts
                                .get(&target)
                                .copied()
                                .unwrap_or(0),
                        )
                        .context("GetTeamKillNum value outside source integer"),
                        _ => unreachable!("matched teammate state host"),
                    })?;
                variables.insert(target, i64::from(value));
            }
            "SetTeamVar" if !self.persist_current_time => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "client SetTeamVar requires one source variable and one integer"
                );
                // The selected client scans the variable/value, formats the
                // value as decimal text, and sends `组队变量`. The server then
                // performs its own exact-two live-map lookup and forwards one
                // TaskVar packet without touching either durable task store.
                let name = argument_variable(instruction, 0)?.to_string();
                let value = i32::try_from(argument_integer(instruction, 1, variables)?)
                    .context("client SetTeamVar value outside source integer")?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("client SetTeamVar requires the authoritative connection snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    self.world_actions
                        .push(TaskWorldAction::RemoteClientTeamVariable(
                            TaskRemoteClientTeamVariableIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                name,
                                value,
                            },
                        ));
                }
            }
            "SetTeamVar" | "AddTeamLog" | "SetTeamLog" | "DeleTeamTaskLog" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                let expected_arguments = match instruction.host_name.as_str() {
                    "SetTeamVar" | "SetTeamLog" => 2,
                    "AddTeamLog" | "DeleTeamTaskLog" => 1,
                    _ => unreachable!("matched teammate mutation host"),
                };
                anyhow::ensure!(
                    instruction.arguments.len() == expected_arguments,
                    "{} requires {} source argument(s)",
                    instruction.host_name,
                    expected_arguments
                );
                // All four Windows hosts scan a variable name before member
                // lookup. The two setters then scan their integer value.
                let name = argument_variable(instruction, 0)?.to_string();
                let value = (expected_arguments == 2)
                    .then(|| {
                        i32::try_from(argument_integer(instruction, 1, variables)?)
                            .context("teammate mutation value outside source integer")
                    })
                    .transpose()?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!(
                        "{} requires the authoritative connection snapshot",
                        instruction.host_name
                    )
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    let mutation = match instruction.host_name.as_str() {
                        "SetTeamVar" => TaskTeammateMutation::SetVariable {
                            name,
                            value: value.expect("two-argument teammate variable setter"),
                        },
                        "AddTeamLog" => TaskTeammateMutation::AddLog { name },
                        "SetTeamLog" => TaskTeammateMutation::SetLog {
                            name,
                            value: value.expect("two-argument teammate log setter"),
                        },
                        "DeleTeamTaskLog" => {
                            // Only 结为情侣 and 结婚 call it, where both begin anew.
                            self.mutated |= crate::task_state::reopen(self.player, &name);
                            TaskTeammateMutation::DeleteLog { name }
                        }
                        _ => unreachable!("matched teammate mutation host"),
                    };
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                mutation,
                            },
                        ));
                }
            }
            "AddTeamExp" | "GiveTeamGold" | "AddTeamFame" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source integer",
                    instruction.host_name
                );
                // Each selected wrapper scans its value before calling the
                // same exact-two live-map GetTeamMember helper. The actor is
                // never rewarded by these hosts; scripts issue their own
                // AddExp/GiveGold/AddFame calls separately when required.
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("teammate reward outside source integer")?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!(
                        "{} requires the authoritative connection snapshot",
                        instruction.host_name
                    )
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    let mutation = match instruction.host_name.as_str() {
                        "AddTeamExp" => TaskTeammateMutation::AddExperience { value },
                        "GiveTeamGold" => TaskTeammateMutation::GiveGold { value },
                        "AddTeamFame" => TaskTeammateMutation::AddFame { value },
                        _ => unreachable!("matched teammate reward host"),
                    };
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                mutation,
                            },
                        ));
                }
            }
            "AddExpToTeam" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddExpToTeam is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddExpToTeam requires one source integer"
                );
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("party experience outside source integer")?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("AddExpToTeam requires the authoritative connection snapshot")
                })?;
                let Some(party) = source_actor_party(online, &self.player.name) else {
                    return Ok(HostControl::Continue);
                };
                if self.player.map.is_empty() {
                    return Ok(HostControl::Continue);
                }

                // The selected wrapper walks the complete roster in join
                // order, resolves each name only in GmSpc's current map, and
                // skips NPC_DIE. It includes the actor when that roster entry
                // resolves, unlike exact-teammate AddTeamExp.
                let actor_name = self.player.name.clone();
                let actor_map = self.player.map.clone();
                for member_name in &party.members {
                    if member_name == &actor_name {
                        if self.player.dead {
                            continue;
                        }
                        self.player
                            .exp
                            .checked_add(i64::from(value))
                            .ok_or_else(|| {
                                anyhow!("AddExpToTeam would overflow actor experience")
                            })?;
                        let capped = capped_exp_award(self.player, value);
                        let numen_before = self.player.numen;
                        let (leveled_up, _) =
                            xlqy3_shared::formulas::add_exp(self.player, i64::from(value));
                        self.mutated |= value != 0 || leveled_up;
                        // AddSpcExp publishes EXP even for a zero delta.
                        self.effects.state_changed = true;
                        self.effects.attributes_changed |=
                            leveled_up || self.player.numen != numen_before;
                        self.effects.leveled_up |= leveled_up;
                        if capped {
                            self.effects
                                .system_messages
                                .push(capped_exp_line(self.player, value));
                        }
                        continue;
                    }
                    let Some(member) = online.player_list.players.iter().find(|candidate| {
                        candidate.name == *member_name
                            && candidate.map == actor_map
                            && !candidate.dead
                    }) else {
                        continue;
                    };
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: actor_map.clone(),
                                party_id: party.id.clone(),
                                mutation: TaskTeammateMutation::AddPartyExperience { value },
                            },
                        ));
                }
            }
            "SetPartnerBody" | "AddPartnerFavor" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                // Both Windows hosts scan their complete argument list before
                // calling GetTeamMember. The body host then writes one 16-bit
                // combined appearance word; favor retains the signed source
                // integer until the target owner applies its own flags.
                let mutation = match instruction.host_name.as_str() {
                    "SetPartnerBody" => {
                        anyhow::ensure!(
                            instruction.arguments.len() == 2,
                            "SetPartnerBody requires body and cloth ids"
                        );
                        let body = argument_integer(instruction, 0, variables)?;
                        let cloth = argument_integer(instruction, 1, variables)?;
                        anyhow::ensure!(
                            (0..=255).contains(&body),
                            "SetPartnerBody body id is outside the source byte"
                        );
                        anyhow::ensure!(
                            (0..=255).contains(&cloth),
                            "SetPartnerBody cloth id is outside the source byte"
                        );
                        TaskTeammateMutation::SetPartnerBody {
                            appearance: ((body as u16) << 8) | cloth as u16,
                        }
                    }
                    "AddPartnerFavor" => {
                        anyhow::ensure!(
                            instruction.arguments.len() == 1,
                            "AddPartnerFavor requires one integer"
                        );
                        TaskTeammateMutation::AddPartnerFavor {
                            value: i32::try_from(argument_integer(instruction, 0, variables)?)
                                .context("AddPartnerFavor value outside source integer")?,
                        }
                    }
                    _ => unreachable!("matched partner mutation host"),
                };
                let online = self.online_players.ok_or_else(|| {
                    anyhow!(
                        "{} requires the authoritative connection snapshot",
                        instruction.host_name
                    )
                })?;
                // The source gate is intentionally one-directional:
                // Mpc->m_Partner must name the actor, while the actor's own
                // partner string is not inspected by either host.
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                        .filter(|member| member.partner == self.player.name)
                {
                    let party = source_actor_party(online, &self.player.name)
                        .expect("exact-two member lookup requires an actor party");
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: member.name.clone(),
                                actor_map: self.player.map.clone(),
                                party_id: party.id.clone(),
                                mutation,
                            },
                        ));
                }
            }
            "MakePartner" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "MakePartner is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "MakePartner takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("MakePartner requires the authoritative connection snapshot")
                })?;
                // Source order is GetTeamMember, opposite-sex check, then only
                // the actor's existing partner check. A target's existing
                // partner, marriage, death, and leadership are deliberately
                // not gates.
                if self.player.partner.is_empty() {
                    if let Some(member) =
                        source_server_team_member(online, &self.player.name, &self.player.map)
                            .filter(|member| member.gender != self.player.gender)
                    {
                        let party = source_actor_party(online, &self.player.name)
                            .expect("exact-two member lookup requires an actor party");
                        self.player.partner = member.name.clone();
                        self.player.favor = 0;
                        self.player.couple_consent = None;
                        self.mutated = true;
                        self.effects.state_changed = true;
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateMutation(
                                TaskRemoteTeammateMutationIntent {
                                    target_name: member.name.clone(),
                                    actor_map: self.player.map.clone(),
                                    party_id: party.id.clone(),
                                    mutation: TaskTeammateMutation::MakePartner,
                                },
                            ));
                        self.world_actions.push(TaskWorldAction::celebration(
                            xlqy3_shared::tr!(
                                "恭喜『{}』和『{}』成为情侣",
                                self.player.name,
                                member.name
                            ),
                        ));
                    }
                }
            }
            "FreePartner" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "FreePartner is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "FreePartner takes no arguments"
                );
                if self.player.married {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("结婚之后不能解除情侣").into());
                    return Ok(HostControl::Continue);
                }
                if self.player.partner.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有情侣不用解除").into());
                    return Ok(HostControl::Continue);
                }
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("FreePartner requires the authoritative connection snapshot")
                })?;
                let partner = self.player.partner.clone();
                // The Windows function announces from the actor's stored name
                // even when the target is offline or no longer reciprocal.
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!(
                        "『{}』和『{}』解除了情侣关系",
                        self.player.name,
                        partner
                    ),
                ));
                if online.players.iter().any(|candidate| {
                    candidate.name == partner && candidate.partner == self.player.name
                }) {
                    self.world_actions
                        .push(TaskWorldAction::RemoteTeammateMutation(
                            TaskRemoteTeammateMutationIntent {
                                target_name: partner.clone(),
                                actor_map: self.player.map.clone(),
                                // FreePartner resolves m_PlayerList globally;
                                // the empty party id identifies that distinct
                                // target-owner policy.
                                party_id: String::new(),
                                mutation: TaskTeammateMutation::FreePartner,
                            },
                        ));
                }
                self.player.partner.clear();
                self.player.favor = 0;
                self.mutated = true;
                self.effects.state_changed = true;
            }
            "MakeMarry" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "MakeMarry is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "MakeMarry takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("MakeMarry requires the authoritative connection snapshot")
                })?;
                // Preserve the Windows gate order exactly: GetTeamMember,
                // sex, actor marriage, actor reciprocity, target reciprocity.
                let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有组队").into());
                    return Ok(HostControl::Continue);
                };
                if member.gender == self.player.gender {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("性别相同不能结婚").into());
                    return Ok(HostControl::Continue);
                }
                if self.player.married {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你已经结过婚了").into());
                    return Ok(HostControl::Continue);
                }
                if self.player.partner != member.name || member.partner != self.player.name {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("不是情侣不能结婚").into());
                    return Ok(HostControl::Continue);
                }

                let party = source_actor_party(online, &self.player.name)
                    .expect("exact-two member lookup requires an actor party");
                let audit_text =
                    xlqy3_shared::tr!("『{}』和『{}』结婚", self.player.name, member.name);
                self.player.married = true;
                self.player.couple_consent = None;
                self.mutated = true;
                self.effects.state_changed = true;
                self.world_actions
                    .push(TaskWorldAction::RemoteTeammateMutation(
                        TaskRemoteTeammateMutationIntent {
                            target_name: member.name.clone(),
                            actor_map: self.player.map.clone(),
                            party_id: party.id.clone(),
                            mutation: TaskTeammateMutation::MakeMarry,
                        },
                    ));
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!(
                        "恭喜『{}』和『{}』结婚了，祝福他们携手仙侣，共谱奇缘。",
                        self.player.name,
                        member.name
                    ),
                ));
                self.world_actions
                    .push(TaskWorldAction::RemoteTeammateAudits {
                        target_name: member.name.clone(),
                        audits: vec![
                            TaskAuditIntent {
                                category: xlqy3_shared::tr!("社会关系").into(),
                                actor: self.player.name.clone(),
                                text: audit_text.clone(),
                            },
                            TaskAuditIntent {
                                category: xlqy3_shared::tr!("社会关系").into(),
                                actor: member.name.clone(),
                                text: audit_text,
                            },
                        ],
                    });
            }
            "FreeMarry" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "FreeMarry is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "FreeMarry takes no arguments"
                );
                if !self.player.married {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有结婚").into());
                    return Ok(HostControl::Continue);
                }
                if self.player.partner.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有配偶").into());
                    return Ok(HostControl::Continue);
                }
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("FreeMarry requires the authoritative connection snapshot")
                })?;
                let partner = self.player.partner.clone();
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!("『{}』和『{}』离婚了", self.player.name, partner),
                ));
                match online
                    .players
                    .iter()
                    .find(|candidate| candidate.name == partner)
                {
                    Some(member) if member.partner == self.player.name => {
                        let audit_text =
                            xlqy3_shared::tr!("『{}』和『{}』离婚", self.player.name, member.name);
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateMutation(
                                TaskRemoteTeammateMutationIntent {
                                    target_name: member.name.clone(),
                                    actor_map: self.player.map.clone(),
                                    // FreeMarry resolves m_PlayerList
                                    // globally, independent of team/map.
                                    party_id: String::new(),
                                    mutation: TaskTeammateMutation::FreeMarry,
                                },
                            ));
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateAudits {
                                target_name: member.name.clone(),
                                audits: vec![
                                    TaskAuditIntent {
                                        category: xlqy3_shared::tr!("社会关系").into(),
                                        actor: self.player.name.clone(),
                                        text: audit_text.clone(),
                                    },
                                    TaskAuditIntent {
                                        category: xlqy3_shared::tr!("社会关系").into(),
                                        actor: member.name.clone(),
                                        text: audit_text,
                                    },
                                ],
                            });
                    }
                    Some(_) => {
                        // An online but no-longer-reciprocal partner produces
                        // no social audit in the selected server.
                    }
                    None => {
                        self.world_actions.push(TaskWorldAction::AuditLog {
                            category: xlqy3_shared::tr!("社会关系").into(),
                            actor: self.player.name.clone(),
                            text: xlqy3_shared::tr!(
                                "『{}』和『{}』单方离婚",
                                self.player.name,
                                partner
                            ),
                        });
                    }
                }
                self.player.favor = 0;
                self.player.married = false;
                self.player.partner.clear();
                self.mutated = true;
                self.effects.state_changed = true;
            }
            "WeddingMsg" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "WeddingMsg is registered only by the selected server VM"
                );
                let venue = source_scanned_string_argument(instruction, 0, false)?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("WeddingMsg requires the authoritative connection snapshot")
                })?;
                if let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                {
                    self.world_actions.push(TaskWorldAction::celebration(
                        xlqy3_shared::tr!(
                            "{}和{}准备在{}举行婚礼，特发请柬，欢迎大家前来参加。",
                            self.player.name,
                            member.name,
                            venue
                        ),
                    ));
                }
            }
            "BecomeMaster" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "BecomeMaster is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "BecomeMaster takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("BecomeMaster requires the authoritative connection snapshot")
                })?;
                // Preserve the Windows gate order exactly: exact-two live
                // teammate, actor level, target level, actor master,
                // actor apprentice, target master, then target apprentice.
                let Some(member) =
                    source_server_team_member(online, &self.player.name, &self.player.map)
                else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有组队不能结为师徒").into());
                    return Ok(HostControl::Continue);
                };
                if self.player.level < 30 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("师傅的等级必须在30级以上").into());
                    return Ok(HostControl::Continue);
                }
                if member.level >= 30 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("徒弟的等级必须在30级以下").into());
                    return Ok(HostControl::Continue);
                }
                if !self.player.master.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你已经有师傅了").into());
                    return Ok(HostControl::Continue);
                }
                if !self.player.prentice.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你已经有徒弟了").into());
                    return Ok(HostControl::Continue);
                }
                if !member.master.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要收的徒弟有师傅了").into());
                    return Ok(HostControl::Continue);
                }
                if !member.prentice.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要收的徒弟有徒弟了").into());
                    return Ok(HostControl::Continue);
                }

                let party = source_actor_party(online, &self.player.name)
                    .expect("exact-two member lookup requires an actor party");
                self.player.prentice = member.name.clone();
                self.player.couple_consent = None;
                self.mutated = true;
                self.effects.state_changed = true;
                self.world_actions
                    .push(TaskWorldAction::RemoteTeammateMutation(
                        TaskRemoteTeammateMutationIntent {
                            target_name: member.name.clone(),
                            actor_map: self.player.map.clone(),
                            party_id: party.id.clone(),
                            mutation: TaskTeammateMutation::BecomeMaster,
                        },
                    ));
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!(
                        "恭喜『{}』拜『{}』为师",
                        member.name,
                        self.player.name
                    ),
                ));
            }
            "ReleaseMaster" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "ReleaseMaster is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "ReleaseMaster requires one result variable"
                );
                // GmFuncReleaseMaster scans the destination before entering
                // the relationship function, then always writes its BOOL.
                let target = argument_variable(instruction, 0)?.to_string();
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("ReleaseMaster requires the authoritative connection snapshot")
                })?;
                let member = source_server_team_member(online, &self.player.name, &self.player.map);
                let released = if let Some(member) = member {
                    if member.level < 30 {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("徒弟必须达到30级才能出师").into());
                        false
                    } else if self.player.prentice != member.name {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("他不是你的徒弟").into());
                        false
                    } else if member.master != self.player.name {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你不是他的师傅").into());
                        false
                    } else {
                        let party = source_actor_party(online, &self.player.name)
                            .expect("exact-two member lookup requires an actor party");
                        self.player.prentice.clear();
                        self.player.couple_consent = None;
                        self.mutated = true;
                        self.effects.state_changed = true;
                        self.world_actions
                            .push(TaskWorldAction::RemoteTeammateMutation(
                                TaskRemoteTeammateMutationIntent {
                                    target_name: member.name.clone(),
                                    actor_map: self.player.map.clone(),
                                    party_id: party.id.clone(),
                                    mutation: TaskTeammateMutation::ReleaseMaster,
                                },
                            ));
                        self.world_actions.push(TaskWorldAction::celebration(
                            xlqy3_shared::tr!(
                                "恭喜『{}』的徒弟『{}』正式出师",
                                self.player.name,
                                member.name
                            ),
                        ));
                        true
                    }
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("师徒必须组队后才能出师").into());
                    false
                };
                variables.insert(target, i64::from(released));
            }
            "KickMaster" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "KickMaster is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "KickMaster takes no arguments"
                );
                if self.player.master.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有拜过师傅").into());
                    return Ok(HostControl::Continue);
                }
                let master = self.player.master.clone();
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!("『{}』离开了『{}』的师门", self.player.name, master),
                ));
                // The selected Windows host deliberately clears only the
                // actor; it neither resolves nor repairs the master's row.
                self.player.master.clear();
                self.mutated = true;
                self.effects.state_changed = true;
            }
            "KickPrentice" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "KickPrentice is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "KickPrentice takes no arguments"
                );
                if self.player.prentice.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有收过徒弟").into());
                    return Ok(HostControl::Continue);
                }
                let prentice = self.player.prentice.clone();
                self.world_actions.push(TaskWorldAction::celebration(
                    xlqy3_shared::tr!(
                        "『{}』把徒弟『{}』赶出了师门",
                        self.player.name,
                        prentice
                    ),
                ));
                // Like KickMaster, this is intentionally one-sided.
                self.player.prentice.clear();
                self.mutated = true;
                self.effects.state_changed = true;
            }
            "SetTeamExp" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "SetTeamExp is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "SetTeamExp requires one selected source value"
                );
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("SetTeamExp value outside source integer")?;
                anyhow::ensure!(
                    matches!(value, 1 | 2 | 6),
                    "unsupported selected SetTeamExp value {value}"
                );
                self.world_actions
                    .push(TaskWorldAction::SetTeamExp { value });
            }
            "FreeNpc" | "LoadNpc" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source map query",
                    instruction.host_name
                );
                let query = source_scanned_string_argument(instruction, 0, false)?;
                anyhow::ensure!(
                    matches!(query.as_str(), "花雨洞二层" | "七星洞二层" | r"\比武场.map"),
                    "unsupported selected {} query '{}'",
                    instruction.host_name,
                    query
                );
                let portals = self.portals.ok_or_else(|| {
                    anyhow!(
                        "{} requires the source map catalogue",
                        instruction.host_name
                    )
                })?;
                anyhow::ensure!(
                    !portals.matching_loaded_map_names(&query).is_empty(),
                    "selected {} query '{}' has no loaded source map",
                    instruction.host_name,
                    query
                );
                self.world_actions.push(TaskWorldAction::ResetMapNpcs {
                    query,
                    reload: instruction.host_name == "LoadNpc",
                });
            }
            "SetMapPk" => {
                let query = source_scanned_string_argument(instruction, 0, false)?;
                let pk_mode = u8::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("SetMapPk mode outside selected source byte range")?;
                let map_id = self
                    .portals
                    .ok_or_else(|| anyhow!("SetMapPk requires the source map catalogue"))?
                    .resolve_loaded_map_name(&query)
                    .map(str::to_string);
                // The Windows host silently returns when GetMapByName fails.
                if let Some(map_id) = map_id {
                    self.world_actions
                        .push(TaskWorldAction::SetMapPk { map_id, pk_mode });
                }
            }
            "GotoTeamHead" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "GotoTeamHead takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GotoTeamHead requires the authoritative online-player snapshot")
                })?;
                let party = online
                    .parties
                    .iter()
                    .find(|party| party.members.iter().any(|name| name == &self.player.name));
                match party {
                    None => self
                        .effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有组队").into()),
                    Some(party) if party.leader == self.player.name => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你就是队长").into());
                    }
                    Some(party) => {
                        let leader = online
                            .players
                            .iter()
                            .find(|target| target.name == party.leader);
                        match leader {
                            Some(leader) => {
                                if !self
                                    .maps
                                    .is_some_and(|maps| maps.contains_key(&leader.map))
                                    || self.source_map_pk_mode(&leader.map)? >= 2
                                {
                                    self.effects
                                        .system_messages
                                        .push(xlqy3_shared::tr!("队长所在的地图不能传送").into());
                                } else if self
                                    .portals
                                    .ok_or_else(|| {
                                        anyhow!(
                                            "GotoTeamHead requires authoritative source map-file paths"
                                        )
                                    })?
                                    .source_recall_region_matches(&self.player.map, &leader.map)
                                {
                                    let (map, x, y) =
                                        (leader.map.clone(), leader.x, leader.y);
                                    self.relocate(map, x, y);
                                } else {
                                    self.effects
                                        .system_messages
                                        .push(xlqy3_shared::tr!("跨区域不能组队传送").into());
                                }
                            }
                            None => self
                                .effects
                                .system_messages
                                .push(xlqy3_shared::tr!("队长不在线").into()),
                        }
                    }
                }
            }
            "GotoPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoPlayer requires one source task-string variable"
                );
                let variable = argument_variable(instruction, 0)?;
                // GmFuncGotoPlayer scans `$Name` as a key in the durable
                // `任务变量` string section. A missing key becomes the empty
                // player name; the transient client VM table is not queried.
                let target_name = self
                    .player
                    .task_strings
                    .get(variable)
                    .cloned()
                    .unwrap_or_default();
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GotoPlayer requires the authoritative process-player snapshot")
                })?;
                // `GameMain::GotoPlayer` uses m_PlayerList, not LinkList.
                // This projection may therefore include disconnected,
                // parked characters while connection-only random
                // travel retains its existing traversal.
                let target = online
                    .player_list
                    .players
                    .iter()
                    .find(|target| target.name == target_name);
                let Some(target) = target else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要传送的角色不在线").into());
                    return Ok(HostControl::Continue);
                };
                // A retained character without a live map is the same
                // `Mpc && Mpc->m_Map` failure as an absent name. Do not ask
                // for its PK mode before preserving this source branch.
                if !self.maps.is_some_and(|maps| maps.contains_key(&target.map)) {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要传送的角色不在线").into());
                    return Ok(HostControl::Continue);
                }
                if self.source_map_pk_mode(&target.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("对方所在的地图不能传送").into());
                    return Ok(HostControl::Continue);
                }

                let passability = self.passability.ok_or_else(|| {
                    anyhow!("GotoPlayer requires the authoritative passability catalogue")
                })?;
                let destination = if passability.is_passable(
                    &target.map,
                    target.x,
                    target.y,
                    self.player.is_mounted(),
                ) {
                    (target.map.clone(), target.x, target.y)
                } else {
                    // SendSpcEnterMap emits this message before the default-map
                    // leave/re-entry. Use the presentation stream so the
                    // actor observes it before its typed Teleport/EnterMap.
                    self.effects
                        .presentations
                        .push(TaskPresentationEvent::SystemMessage(
                            xlqy3_shared::tr!("地图位置非法").into(),
                        ));
                    self.default_return_destination()?
                };
                // Preserve a same-map/self recall as a real source
                // leave/re-entry, and split any old-location AddEffect from
                // the destination publication.
                self.world_actions.push(TaskWorldAction::TaskTravelBarrier);
                self.relocate(destination.0, destination.1, destination.2);
            }
            "BothFly" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "BothFly takes no arguments"
                );
                if self.player.partner.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有情侣").into());
                } else {
                    let online = self.online_players.ok_or_else(|| {
                        anyhow!("BothFly requires the authoritative online-player snapshot")
                    })?;
                    let target = online
                        .players
                        .iter()
                        .find(|target| target.name == self.player.partner);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你的情侣没有在线").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("情侣所在的地图不能传送").into());
                        }
                        Some(target) => {
                            let (map, x, y) = (target.map.clone(), target.x, target.y);
                            self.relocate(map, x, y);
                        }
                    }
                }
            }
            "RandomTransmit" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomTransmit takes no arguments"
                );
                let connection_count = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!("RandomTransmit requires the authoritative online-player snapshot")
                    })?
                    .connection_count;
                let destination = if connection_count == 0 {
                    None
                } else {
                    let upper = i32::try_from(connection_count)
                        .context("source game-connection count exceeds signed integer")?;
                    let draw = rand::thread_rng().gen_range(1..=upper);
                    self.source_random_transmit_destination(draw)?
                };
                if let Some((map, x, y)) = destination {
                    self.relocate(map, x, y);
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有找到和你有缘分的人").into());
                }
            }
            "RandomRecall" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomRecall takes no arguments"
                );
                let connection_count = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!("RandomRecall requires the authoritative online-player snapshot")
                    })?
                    .connection_count;
                let target_name = if connection_count == 0 {
                    None
                } else {
                    let upper = i32::try_from(connection_count)
                        .context("source game-connection count exceeds signed integer")?;
                    let draw = rand::thread_rng().gen_range(1..=upper);
                    self.source_random_recall_target(draw)?
                };
                if let Some(target_name) = target_name {
                    self.world_actions.push(TaskWorldAction::RemoteRecall(
                        TaskRemoteRecallIntent {
                            target_name,
                            destination_map: self.player.map.clone(),
                            destination_x: self.player.x,
                            destination_y: self.player.y,
                            interaction_id: self
                                .source_script_name
                                .clone()
                                .or_else(|| self.task_context.clone())
                                .unwrap_or_else(|| "RandomRecall".into()),
                            unavailable_message: xlqy3_shared::tr!("没有找到和你有缘分的人").into(),
                            policy: TaskRemoteRecallPolicy::RandomFate {
                                actor_gender: self.player.gender,
                            },
                        },
                    ));
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有找到和你有缘分的人").into());
                }
            }
            "RecallPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RecallPlayer requires one source task-string variable"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    // GmFuncRecallPlayer first scans `$Name`, then resolves
                    // that key from the character's durable `任务变量`
                    // string section. The client SetTaskStr host writes this
                    // value immediately before handing off to the server.
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "RecallPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要召唤的角色不在线").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图不能召唤").into());
                        }
                        Some(target) if target.on_sale => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在摆摊的角色").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在流放的角色").into()),
                        Some(target) if target.name == self.player.name => {
                            // The Windows host allows recalling oneself and
                            // still executes SendSpcLeaveMap/EnterMap.
                            let map = self.player.map.clone();
                            let (x, y) = (self.player.x, self.player.y);
                            self.relocate(map, x, y);
                        }
                        Some(target) => {
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name.clone(),
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallPlayer".into()),
                                    unavailable_message: xlqy3_shared::tr!("你要召唤的角色不在线")
                                        .into(),
                                    policy: TaskRemoteRecallPolicy::NamedPlayer,
                                },
                            ));
                        }
                    }
                }
            }
            "GotoRedPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoRedPlayer requires one source task-string variable"
                );
                if crate::social::is_red_v2(self.player) || crate::social::is_feud_locked(self.player)
                {
                    self.effects.system_messages.push(
                        xlqy3_shared::tr!("红名或仇杀锁定期间无法使用红名传送符").into(),
                    );
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "GotoRedPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要追踪的红名角色不在线").into()),
                        Some(target) if target.honor < crate::social::RED_NAME_VALUE => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("对方不是红名，无法传送").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("对方正在流放中，无法传送").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图无法传送").into());
                        }
                        Some(target) => {
                            self.relocate(target.map.clone(), target.x, target.y);
                        }
                    }
                }
            }
            "RecallRedPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RecallRedPlayer requires one source task-string variable"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "RecallRedPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要召唤的角色不在线").into()),
                        Some(target) if target.honor < crate::social::RED_NAME_VALUE => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤白名的角色").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在流放的角色").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图不能召唤").into());
                        }
                        Some(target) if target.name == self.player.name => {
                            let map = self.player.map.clone();
                            let (x, y) = (self.player.x, self.player.y);
                            self.relocate(map, x, y);
                        }
                        Some(target) => {
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name.clone(),
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallRedPlayer".into()),
                                    unavailable_message: xlqy3_shared::tr!("你要召唤的角色不在线")
                                        .into(),
                                    policy: TaskRemoteRecallPolicy::NamedRedPlayer,
                                },
                            ));
                        }
                    }
                }
            }
            "RecallTeamMember" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RecallTeamMember takes no arguments"
                );
                let party = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!(
                            "RecallTeamMember requires the authoritative online-player snapshot"
                        )
                    })?
                    .parties
                    .iter()
                    .find(|party| party.members.iter().any(|name| name == &self.player.name))
                    .cloned();
                match party {
                    None => self
                        .effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有组队").into()),
                    Some(party) if party.leader != self.player.name => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你不是队长").into());
                    }
                    Some(_) if self.source_map_pk_mode(&self.player.map)? >= 2 => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                    }
                    Some(party) => {
                        let portals = self.portals.ok_or_else(|| {
                            anyhow!("RecallTeamMember requires authoritative source map-file paths")
                        })?;
                        for member_name in &party.members {
                            if member_name == &self.player.name {
                                continue;
                            }
                            let target = self
                                .online_players
                                .expect("validated team-recall online snapshot")
                                .players
                                .iter()
                                .find(|target| target.name == *member_name)
                                .cloned();
                            let Some(target) = target else {
                                // The Windows loop silently skips offline
                                // roster entries.
                                continue;
                            };
                            if !portals.source_recall_region_matches(&self.player.map, &target.map)
                            {
                                continue;
                            }
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name,
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallTeamMember".into()),
                                    unavailable_message: String::new(),
                                    policy: TaskRemoteRecallPolicy::TeamMember {
                                        party_id: party.id.clone(),
                                    },
                                },
                            ));
                        }
                    }
                }
            }
            "RandomSpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomSpcPos takes no arguments"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能随机传送").into());
                } else {
                    let position = self
                        .passability
                        .ok_or_else(|| {
                            anyhow!("RandomSpcPos requires authoritative source collision data")
                        })?
                        .random_player_position(&self.player.map, &mut rand::thread_rng())
                        .ok_or_else(|| {
                            anyhow!(
                                "RandomSpcPos could not find a source-valid point on '{}'",
                                self.player.map
                            )
                        })?;
                    let map_id = self.player.map.clone();
                    self.relocate(map_id, position.x, position.y);
                    self.player.move_direction = position.direction;
                }
            }
            "GetNpcNum" => {
                let (npc_name, target) = source_near_npc_arguments(instruction)?;
                let value = self.source_npc_present(&self.player.map, &npc_name, true)?;
                variables.insert(target, i64::from(value));
            }
            "CheckNpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "CheckNpcPos requires a name and result variable"
                );
                let npc_name = source_scanned_string_argument(instruction, 0, false)?;
                let target = argument_variable(instruction, 1)?.to_string();
                let maps = self
                    .maps
                    .ok_or_else(|| anyhow!("CheckNpcPos requires authoritative world maps"))?;
                // KmObjList::FindDispName stops at the first exact display
                // name. The client function then applies only its strict
                // 800-by-600 position rectangle; it does not inspect death or
                // action state and does not continue to later duplicates.
                let value = maps
                    .get(&self.player.map)
                    .and_then(|map| map.npcs.iter().find(|npc| npc.template.name == npc_name))
                    .is_some_and(|npc| {
                        npc.x.abs_diff(self.player.x) < 800 && npc.y.abs_diff(self.player.y) < 600
                    });
                variables.insert(target, i64::from(value));
            }
            "GetNpc" => {
                let npc_name = source_scanned_string_argument(instruction, 0, false)?;
                let target = argument_variable(instruction, 1)?.to_string();
                let value = self.source_npc_present(&self.player.map, &npc_name, false)?;
                variables.insert(target, i64::from(value));
            }
            "GetMapNpc" => {
                let map_query = source_scanned_string_argument(instruction, 0, false)?;
                let npc_name = source_scanned_string_argument(instruction, 1, false)?;
                let target = argument_variable(instruction, 2)?.to_string();
                let map_id = self
                    .portals
                    .ok_or_else(|| anyhow!("GetMapNpc requires the source map catalogue"))?
                    .resolve_source_map_name(&map_query);
                let value = match map_id {
                    Some(map_id) => self.source_npc_present(map_id, &npc_name, false)?,
                    None => false,
                };
                variables.insert(target, i64::from(value));
            }
            "SpcInTrap" => {
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("SpcInTrap requires the source map-interaction catalogue")
                })?;
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(portals.contains_trap(
                        &self.player.map,
                        self.player.x,
                        self.player.y,
                    )),
                );
            }
            "NpcAttack" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "NpcAttack requires one source NPC name"
                );
                // `GetParamStr` scans only quoted text. The one selected call
                // written as `NpcAttack($魔界守门犬)` therefore reaches NUL and
                // performs no lookup in the Windows client.
                let npc_name = instruction.arguments[0]
                    .string()
                    .map_or_else(String::new, |value| {
                        value.split('"').next().unwrap_or(value).to_string()
                    });
                if !npc_name.is_empty() {
                    self.world_actions.push(TaskWorldAction::NpcAttackPlayer {
                        map_id: self.player.map.clone(),
                        npc_name,
                        player_name: self.player.name.clone(),
                    });
                }
            }
            "HideNpc" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "HideNpc requires one source NPC name"
                );
                self.world_actions.push(TaskWorldAction::HideNpc {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                    player_name: self.player.name.clone(),
                });
            }
            "RandomNpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RandomNpcPos requires one source NPC name"
                );
                self.world_actions.push(TaskWorldAction::RandomizeNearNpc {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                    player_name: self.player.name.clone(),
                });
            }
            "GetBodyChange" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.cloth_appearance >> 8),
                );
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    i64::from(self.player.cloth_appearance & 0xff),
                );
            }
            "ChangeBody" => {
                let body = argument_integer(instruction, 0, variables)?;
                let maximum = argument_integer(instruction, 1, variables)?;
                anyhow::ensure!(
                    (0..=255).contains(&body),
                    "ChangeBody body id is outside the source byte"
                );
                anyhow::ensure!(
                    (1..=255).contains(&maximum),
                    "ChangeBody cloth maximum is outside 1..=255"
                );
                let cloth = rand::thread_rng().gen_range(1..=maximum);
                self.set_source_body_appearance(((body as u16) << 8) | cloth as u16);
            }
            "SetBody" => {
                let body = argument_integer(instruction, 0, variables)?;
                let cloth = argument_integer(instruction, 1, variables)?;
                anyhow::ensure!(
                    (0..=255).contains(&body),
                    "SetBody body id is outside the source byte"
                );
                anyhow::ensure!(
                    (0..=255).contains(&cloth),
                    "SetBody cloth id is outside the source byte"
                );
                self.set_source_body_appearance(((body as u16) << 8) | cloth as u16);
            }
            "RevertBody" => self.revert_source_body()?,
            "GetItemNum" => {
                // The scripts only ask to see whether what they give fits, with
                // limits for the original 40-slot bag (`Equip.cpp:154`):
                // `$Num > 38` means "fewer than two free slots". They get the
                // number a 40-slot bag with as many free slots would show.
                let bag = &self.player.inventory.bag;
                let free = bag.iter().filter(|slot| slot.is_none()).count();
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::try_from(Inventory::BAG_PAGE_SLOTS.saturating_sub(free))
                        .context("carried item count outside source integer")?,
                );
            }
            "GetCombItemNum" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::try_from(self.player.inventory.craft.iter().flatten().count())
                        .context("combination item count outside source integer")?,
                );
            }
            "GetPetFaith" | "GetPetLevel" | "CmpPetLevel" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is a server-runtime source host",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one result variable",
                    instruction.host_name
                );
                let target = argument_variable(instruction, 0)?.to_string();
                let Some(item) = source_comb_item(self.player) else {
                    // The C++ wrappers leave the result VM variable untouched
                    // when m_CombItem is empty.
                    return Ok(HostControl::Continue);
                };
                let value = match instruction.host_name.as_str() {
                    "GetPetFaith" => i64::from(item.pet_faith),
                    "GetPetLevel" => i64::from(item.pet_level),
                    "CmpPetLevel" => i64::from(self.player.level) - i64::from(item.pet_level),
                    _ => unreachable!("matched pet query host"),
                };
                variables.insert(target, value);
            }
            "GetCombItemKind" => {
                if let Some(item) = source_comb_item(self.player) {
                    variables.insert(
                        argument_variable(instruction, 0)?.to_string(),
                        i64::from(item.kind),
                    );
                }
            }
            "GetItemName" => {
                let value = source_comb_item(self.player)
                    .map_or_else(String::new, |item| item.name.clone());
                variables.insert_text(argument_variable(instruction, 0)?.to_string(), value);
            }
            "GetItemClass" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.item_class)),
                );
            }
            "GetItemQuality" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.quality)),
                );
            }
            "GetItemMaster" => {
                if let Some(item) = source_comb_item(self.player) {
                    variables.insert(
                        argument_variable(instruction, 0)?.to_string(),
                        i64::from(item.bound),
                    );
                }
            }
            "GetItemStar" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.enchant)),
                );
            }
            "GetItemAppe" => {
                let flag = i32::try_from(argument_integer(instruction, 1, variables)?)
                    .context("GetItemAppe flag outside source integer")?
                    as u32;
                let present = source_comb_item(self.player)
                    .is_some_and(|item| item.appearance_flags & flag != 0);
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(present),
                );
            }
            "GetGold" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::try_from(self.player.gold)
                        .context("player gold outside source integer")?,
                );
            }
            "GetFame" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.fame),
                );
            }
            "GetNumen" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.numen),
                );
            }
            "GetPoint" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetPoint requires one result variable"
                );
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.treasure_points),
                );
            }
            "AddPoint" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddPoint requires one source integer"
                );
                let delta = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddPoint value outside source integer")?;
                let before = self.player.treasure_points;
                self.player.treasure_points = before.wrapping_add(delta);
                self.mutated |= self.player.treasure_points != before;
                let text = if delta > 0 {
                    xlqy3_shared::tr!(
                        "获得积分：{delta}，目前积分：{}",
                        self.player.treasure_points
                    )
                } else if delta < 0 {
                    xlqy3_shared::tr!(
                        "消耗积分：{}，目前积分：{}",
                        delta.wrapping_neg(),
                        self.player.treasure_points
                    )
                } else {
                    xlqy3_shared::tr!("目前积分：{}", self.player.treasure_points)
                };
                self.effects.system_messages.push(text);
            }
            "GetQuestPoint" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetQuestPoint requires one result variable"
                );
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.quest_points),
                );
            }
            "AddQuestPoint" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddQuestPoint requires one source integer"
                );
                let delta = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddQuestPoint value outside source integer")?;
                let before = self.player.quest_points;
                let text = adjust_quest_points(self.player, delta);
                self.mutated |= self.player.quest_points != before;
                self.effects.system_messages.push(text);
            }
            "GetLivePoint" => {
                let catalogue = self
                    .skills
                    .ok_or_else(|| anyhow!("GetLivePoint requires the source skill catalogue"))?;
                let mut total = self.player.live_pts;
                for skill in &self.player.skills {
                    let (_, kind) = catalogue.source_classification(skill).ok_or_else(|| {
                        anyhow!("GetLivePoint cannot classify skill '{}'", skill.name)
                    })?;
                    // `TotalPoint` adds a learned skill's level to
                    // `m_TotalPoint[m_Kind - 1]`; the source query reads slot
                    // three, so only exact kind-4 life/catch skills count.
                    // CHAR-02: the free 生活 ranks are not spent points.
                    if kind == 4 {
                        let paid = catalogue
                            .template_for_entry(skill)
                            .map_or(i32::from(skill.level), |template| {
                                crate::skills::paid_source_rank(template, skill.level)
                            });
                        total = total.wrapping_add(paid);
                    }
                }
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(total),
                );
            }
            "GetSpcTime" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetSpcTime requires one result variable"
                );
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.effects.item_use_cooldown),
                );
            }
            "SetSpcTime" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "SetSpcTime requires one source integer"
                );
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("SetSpcTime value outside source integer")?;
                if self.player.effects.item_use_cooldown != value {
                    // `KsSpc::m_Timer` is shared by task throttles, item use,
                    // shops, team requests, and question deadlines. It is
                    // decremented on the global one-second player timer and
                    // deliberately omitted from character persistence.
                    self.player.effects.item_use_cooldown = value;
                    self.mutated = true;
                }
            }
            "GetItem" => {
                let (name, minimum, target) = source_get_item_arguments(instruction, variables)?;
                let today = crate::inventory::source_local_day();
                // Intentional fix (item_origin.rs): source FindCarryItem only
                // scans the backpack, so a quick-bar 土地卷轴 failed here.
                let quick = item_origin::quick_origin_slot(
                    self.player,
                    self.item_origin.as_deref(),
                    &name,
                    minimum,
                    today,
                )
                .and_then(|index| self.player.inventory.quick[index].as_ref())
                .map(|item| i64::from(item.quantity));
                let value =
                    quick.unwrap_or_else(|| carried::held(self.player, &name, minimum, today));
                variables.insert(target, value);
            }
            "GetSkill" => {
                let name = argument_name_or_string(instruction, 0)?;
                let target = instruction
                    .arguments
                    .get(1)
                    .and_then(IrArgument::variable)
                    .unwrap_or(name);
                variables.insert(
                    target.to_string(),
                    i64::from(self.player.skills.iter().any(|skill| skill.name == name)),
                );
            }
            "GetSkillLevel" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "GetSkillLevel requires a skill name and result variable"
                );
                let name = argument_name_or_string(instruction, 0)?;
                let level = self
                    .player
                    .skills
                    .iter()
                    .find(|skill| skill.name == name)
                    .map_or(0, |skill| i64::from(skill.level));
                variables.insert(argument_variable(instruction, 1)?.to_string(), level);
            }
            "GetTaskLog" => {
                // Client talk scripts pass the literal task-log title, while
                // selected server scripts use a `$` variable token. Fourteen
                // production calls append a comparison, for example
                // `GetTaskLog($秋风鸿雁 == 1)`; the original host still reads
                // only the variable token rather than evaluating the suffix.
                let name = argument_task_log_name(instruction, 0)?;
                let target = instruction
                    .arguments
                    .get(1)
                    .and_then(IrArgument::variable)
                    .unwrap_or(name);
                let value = crate::task_state::source_log(self.player, name);
                variables.insert(target.to_string(), i64::from(value));
            }
            "GetTaskVar" => {
                let name = argument_name_or_string(instruction, 0)?;
                let target = instruction
                    .arguments
                    .get(1)
                    .and_then(IrArgument::variable)
                    .unwrap_or(name);
                let value = self.player.task_vars.get(name).copied().unwrap_or(0);
                variables.insert(target.to_string(), i64::from(value));
            }
            "SetTaskStr" => {
                anyhow::ensure!(
                    !self.persist_current_time,
                    "SetTaskStr is a client-runtime source host"
                );
                let name = argument_variable(instruction, 0)?;
                let value = variables.text(name).cloned().unwrap_or_default();
                if source_valid_task_string_value(&value) {
                    self.mutated |= crate::task_state::set_source_string(self.player, name, value)?;
                } else {
                    // The selected client sends RunTask immediately after its
                    // `任务变量` command. A rejected value therefore retains
                    // the old durable string but does not stop the handoff.
                    self.effects
                        .presentations
                        .push(TaskPresentationEvent::SystemMessage(
                            xlqy3_shared::tr!("输入文字不合法").into(),
                        ));
                }
            }
            "FindPlayer" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "FindPlayer is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "FindPlayer requires one task-string key and one result variable"
                );
                let source_name = argument_variable(instruction, 0)?;
                let character_name = self
                    .player
                    .task_strings
                    .get(source_name)
                    .map_or("", String::as_str);
                let result = if !source_valid_task_string_value(character_name) {
                    2
                } else if self
                    .active_character_names
                    .ok_or_else(|| {
                        anyhow!("FindPlayer requires the global active-character snapshot")
                    })?
                    .contains(character_name)
                {
                    1
                } else {
                    0
                };
                variables.insert(argument_variable(instruction, 1)?.to_string(), result);
            }
            "RenamePlayer" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "RenamePlayer is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RenamePlayer requires one task-string key"
                );
                let source_name = argument_variable(instruction, 0)?;
                let new_name = self
                    .player
                    .task_strings
                    .get(source_name)
                    .cloned()
                    .unwrap_or_default();
                self.database_actions
                    .push(TaskDatabaseAction::RenamePlayer {
                        new_name: new_name.clone(),
                    });
                self.script_actor_name = new_name;
            }
            "GetSpcGroup" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GetSpcGroup is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GetSpcGroup requires one result variable"
                );
                let target = argument_variable(instruction, 0)?;
                let guild = self
                    .online_players
                    .ok_or_else(|| anyhow!("GetSpcGroup requires the immutable world snapshot"))?
                    .guilds
                    .get(&self.player.guild_name)
                    .filter(|_| !self.player.guild_name.is_empty());
                if let Some(guild) = guild {
                    self.script_guild_name = Some(guild.name.clone());
                    self.script_actor_name.clone_from(&guild.name);
                    variables.insert(target.to_string(), 1);
                } else {
                    self.script_guild_name = None;
                    variables.insert(target.to_string(), 0);
                }
            }
            "CheckGroupName" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "CheckGroupName is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "CheckGroupName requires name and result variables"
                );
                let name_key = argument_variable(instruction, 0)?;
                let result_key = argument_variable(instruction, 1)?;
                let name = self
                    .player
                    .task_strings
                    .get(name_key)
                    .map(String::as_str)
                    .unwrap_or_default();
                let reason = source_group_name_error(name, self.player, self.online_players);
                if let Some(reason) = reason {
                    self.effects.system_messages.push(reason);
                    variables.insert(result_key.to_string(), 0);
                } else {
                    variables.insert(result_key.to_string(), 1);
                }
            }
            "BuyItemAward" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "BuyItemAward is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 3,
                    "BuyItemAward requires exp, numen, and gold arguments"
                );
                let exp = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("BuyItemAward EXP outside source integer")?;
                let numen = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("BuyItemAward numen outside source integer")?;
                let gold = i32::try_from(source_scanned_integer_or(instruction, 2, 0))
                    .context("BuyItemAward gold outside source integer")?;
                let changed = apply_source_buy_item_award(self.player, exp, numen, gold);
                self.mutated |= changed;
                self.effects.state_changed |= changed;
                self.effects.gold_changed |= gold != 0;
            }
            "CreateGroup" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "CreateGroup is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "CreateGroup requires a name variable"
                );
                let name_key = argument_variable(instruction, 0)?;
                let name = self
                    .player
                    .task_strings
                    .get(name_key)
                    .cloned()
                    .unwrap_or_default();
                if let Some(reason) =
                    source_group_name_error(&name, self.player, self.online_players)
                {
                    self.effects.system_messages.push(reason);
                    return Ok(HostControl::Continue);
                }
                self.player.guild_name = name.clone();
                self.player.guild_place = "帮主".into();
                self.script_guild_name = Some(name.clone());
                self.mutated = true;
                self.effects.state_changed = true;
                self.world_actions.push(TaskWorldAction::GuildCreate {
                    name,
                    master: self.player.name.clone(),
                    level: 1,
                });
            }
            "GetDelName" => {
                let source_name = argument_variable(instruction, 0)?;
                let character_name = self
                    .player
                    .task_strings
                    .get(source_name)
                    .map_or("", String::as_str);
                let deleted = self
                    .deleted_character_counts
                    .and_then(|counts| counts.get(character_name))
                    .copied()
                    == Some(1);
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    i64::from(deleted),
                );
            }
            "RestorePlayer" => {
                let source_name = argument_variable(instruction, 0)?;
                let character_name = self
                    .player
                    .task_strings
                    .get(source_name)
                    .cloned()
                    .unwrap_or_default();
                self.database_actions
                    .push(TaskDatabaseAction::RestoreCharacter {
                        name: character_name,
                    });
            }
            "GetTaskValue" => {
                let (section, key, scanner_exhausted) = source_task_value_key(instruction)?;
                let target = if scanner_exhausted {
                    ""
                } else {
                    argument_variable(instruction, 2)?
                };
                variables.insert(
                    target.to_string(),
                    i64::from(crate::task_state::source_value(self.player, &section, &key)),
                );
            }
            "SetTaskValue" => {
                let (section, key, scanner_exhausted) = source_task_value_key(instruction)?;
                let value = if scanner_exhausted {
                    0
                } else {
                    let value = argument_integer(instruction, 2, variables)?;
                    i32::try_from(value).context("SetTaskValue value outside source integer")?
                };
                self.mutated |=
                    crate::task_state::set_source_value(self.player, &section, &key, value)?;
            }
            "AddTaskValue" => {
                let (section, key, scanner_exhausted) = source_task_value_key(instruction)?;
                let delta = if scanner_exhausted {
                    0
                } else {
                    let value = argument_integer(instruction, 2, variables)?;
                    i32::try_from(value).context("AddTaskValue delta outside source integer")?
                };
                self.mutated |=
                    crate::task_state::adjust_source_value(self.player, &section, &key, delta)?;
            }
            "DelTaskValue" => {
                let (section, key, _) = source_task_value_key(instruction)?;
                self.mutated |=
                    crate::task_state::delete_source_value(self.player, &section, &key)?;
            }
            "SetTaskVar" => {
                let (name, value) = source_task_value_arguments(instruction, variables)?;
                let name = name.as_str();
                let value = i32::try_from(value).context("SetTaskVar value outside i32")?;
                crate::task_state::set_source_var(self.player, name, value)?;
                let completion_steps = self
                    .catalogue
                    .and_then(|catalogue| catalogue.completion_steps(name));
                // The selected scripts start several chained tasks with only
                // `SetTaskVar($Task, 1)`; they do not also write 任务记录 or
                // call AddTaskLog. When the exact variable name is a compiled
                // task definition, materialize its canonical lifecycle at the
                // current source-log step. Do not reopen terminal records or
                // infer arbitrary variables as tasks.
                if value > 0
                    && completion_steps.is_some_and(|completion| completion > 0)
                    && !self.player.task_state.records.contains_key(name)
                {
                    let step = crate::task_state::source_log(self.player, name);
                    crate::task_state::activate_from_source(self.player, name, name, step, false)?;
                    self.task_context = Some(name.to_string());
                }
                // Some selected source dialogues activate the next task and
                // then write a terminal value to the previous task variable.
                // In that exact ordering `AddTaskLog` has already moved the
                // session context to the successor.  Complete only the still
                // active, different task whose value crosses its final source
                // section.  A same-task write remains ordinary script state:
                // 柳家大院 writes 3 while handing over 凤烛, then continues at
                // source-log step 1 until the ghost has been defeated.
                if completion_steps.is_some_and(|completion| completion > 0 && value > completion)
                    && self
                        .task_context
                        .as_deref()
                        .is_some_and(|task_id| task_id != name)
                    && self
                        .player
                        .task_state
                        .records
                        .get(name)
                        .is_some_and(|record| {
                            record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                        })
                {
                    crate::task_state::complete(self.player, name)?;
                }
                if let (Some(catalogue), Some(task_id)) =
                    (self.catalogue, self.task_context.as_deref())
                {
                    let task_is_active =
                        self.player
                            .task_state
                            .records
                            .get(task_id)
                            .is_some_and(|record| {
                                record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                            });
                    if task_is_active {
                        catalogue.register_source_requirement(
                            self.player,
                            task_id,
                            xlqy3_shared::models::TaskObjectiveKind::Scripted,
                            name,
                            u32::try_from(value.max(0)).unwrap_or(0),
                        )?;
                    }
                }
                // Server GmFuncSetTaskVar (GameFunc.cpp:1407-1415) writes only
                // `m_TaskVar` and sends NM_TASK_VAR; the running script's
                // `m_VarList` keeps its old value until a later GetTaskVar.
                // The selected client's GmFuncSetTaskVar does set its own list.
                if !self.persist_current_time {
                    variables.insert(name.to_string(), i64::from(value));
                }
                self.effects
                    .client_task_variable_updates
                    .push((name.to_string(), value));
                self.mutated = true;
            }
            // Client Function.cpp GmFuncCountTaskVar touches only the client
            // script's own m_VarList (clamped at 0), never stored task state.
            "CountTaskVar" if !self.persist_current_time => {
                let name = argument_variable(instruction, 0)?;
                let delta = argument_integer(instruction, 1, variables)?;
                let current = *variables.get(name).unwrap_or(&0);
                variables.insert(name.to_string(), (current + delta).max(0));
            }
            "AddTaskVar" | "CountTaskVar" => {
                let name = argument_variable(instruction, 0)?;
                let delta = argument_integer(instruction, 1, variables)?;
                let delta = i32::try_from(delta).context("task variable delta outside i32")?;
                let value = crate::task_state::adjust_source_var(
                    self.player,
                    name,
                    delta,
                    instruction.host_name == "CountTaskVar",
                )?;
                if let (Some(catalogue), Some(task_id)) =
                    (self.catalogue, self.task_context.as_deref())
                {
                    let task_is_active =
                        self.player
                            .task_state
                            .records
                            .get(task_id)
                            .is_some_and(|record| {
                                record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                            });
                    if task_is_active {
                        catalogue.register_source_requirement(
                            self.player,
                            task_id,
                            xlqy3_shared::models::TaskObjectiveKind::Scripted,
                            name,
                            u32::try_from(value.max(0)).unwrap_or(0),
                        )?;
                    }
                }
                // GameFunc.cpp:1417-1441: only GmFuncCountTaskVar copies the
                // stored result into the running script's `m_VarList`.
                if instruction.host_name == "CountTaskVar" {
                    variables.insert(name.to_string(), i64::from(value));
                }
                self.effects
                    .client_task_variable_updates
                    .push((name.to_string(), value));
                self.mutated = true;
            }
            "CountTempVar" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "CountTempVar requires one temporary variable and one integer"
                );
                let name = argument_variable(instruction, 0)?;
                let current = i32::try_from(*variables.get(name).unwrap_or(&0))
                    .context("temporary variable outside source integer")?;
                let delta = i32::try_from(argument_integer(instruction, 1, variables)?)
                    .context("temporary variable delta outside source integer")?;
                // The selected Win32 server performs this in a signed
                // 32-bit `int`, then clamps only negative results to zero.
                let value = current.wrapping_add(delta).max(0);
                variables.insert(name.to_string(), i64::from(value));
            }
            "SetTaskLog" => {
                let (name, value) = source_task_value_arguments(instruction, variables)?;
                let name = name.as_str();
                let value = i32::try_from(value).context("SetTaskLog value outside i32")?;
                crate::task_state::set_source_log(self.player, name, value)?;
                if let (Some(catalogue), Some((source_key, started_at))) =
                    (self.catalogue, self.current_time_anchor.take())
                {
                    catalogue.start_timer_at(self.player, name, value, &source_key, started_at)?;
                }
                if self
                    .catalogue
                    .and_then(|catalogue| catalogue.completion_steps(name))
                    .is_some_and(|completion| completion > 0 && value >= completion)
                    && self
                        .player
                        .task_state
                        .records
                        .get(name)
                        .is_some_and(|record| {
                            record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                        })
                {
                    crate::task_state::complete(self.player, name)?;
                }
                // GmFuncSetTaskLog (GameFunc.cpp:1450-1458) writes only the
                // stored 任务记录 and never the running script's `m_VarList`.
                self.mutated = true;
            }
            "DeleTaskLog" => {
                let name = argument_name_or_string(instruction, 0)?;
                crate::task_state::delete_source_log(self.player, name)?;
                self.mutated = true;
            }
            "DelTaskLog" => {
                // GetParamVar scans for '$'. Quoted/raw arguments therefore
                // yield the empty default and cannot match the script name.
                let name = instruction
                    .arguments
                    .first()
                    .and_then(IrArgument::variable)
                    .unwrap_or("");
                if self.source_script_name.as_deref() == Some(name) {
                    self.add_reward_log = false;
                }
            }
            "ClearTaskLog" => {
                couple_rewards::forget_tasks(self.player)?;
                if let Some(rewards) = self.rewards.as_deref_mut() {
                    rewards.clear_task_rewards_for_player(&self.player.name);
                }
                self.mutated = true;
            }
            "AddTaskLog" => {
                let name = argument_name_or_string(instruction, 0)?;
                // 新手指导员 adds 【启缘篇】 whenever 初入仙侣 is 0, also for a
                // character who already finished it. A finished task stays
                // finished; failing here would end the player's connection.
                if !crate::task_state::is_completed(self.player, name) {
                    // The selected server only writes 0 where nothing stands. 施老头
                    // and 董瓜 start the quest in their reward script and add
                    // it afterwards: a step that is already there stays, or
                    // the finished hunt would begin again instead of paying.
                    let step = crate::task_state::source_log(self.player, name);
                    crate::task_state::activate_from_source(self.player, name, name, step, false)?;
                    self.task_context = Some(name.to_string());
                    self.mutated = true;
                }
            }
            "DelTaskVar" => {
                let name = argument_name_or_string(instruction, 0)?;
                self.mutated |= crate::task_state::delete_source_var(self.player, name)?;
                // The selected 古迹驱鬼 reward script is the only shipped
                // daily-loop reward that omits its final
                // `DeleTaskLog($古迹驱鬼)`. Its neighbouring source scripts
                // all erase the accepted task after the same SetTaskVar /
                // DelTaskVar sequence. Preserve the script's rewards and
                // counters while completing that one missing source-log
                // transition explicitly; do not generalize quoted
                // DelTaskVar into task-log deletion for other scripts.
                if self.source_script_name.as_deref() == Some(xlqy3_shared::tr!("古迹驱鬼奖励"))
                    && name == "古迹驱鬼"
                {
                    self.mutated |= crate::task_state::delete_source_log(self.player, name)?;
                }
                // The shipped 豹众为寇 reward script clears 白豹 and 黑豹,
                // but omits the other two declared objectives before deleting
                // the task variable. Repair only that exact completion edge so
                // 影豹 / 花斑豹 do not leak into later tasks or reconnects.
                if self.source_script_name.as_deref() == Some(xlqy3_shared::tr!("豹众为寇奖励"))
                    && name == "豹众为寇"
                {
                    for target in ["影豹", "花斑豹"] {
                        self.mutated |=
                            crate::task_objectives::delete_kill_count(self.player, target)?;
                    }
                }
                // 行者之路 gates five source counters, but its shipped reward
                // deletes 血刀猪妖 / 食人妖女 instead of the declared 白猪妖 /
                // 黑猪妖 / 黑狼妖 objectives. Complete only those three missing
                // deletions at this exact reward edge; preserve both the two
                // source deletions and every unrelated counter.
                if self.source_script_name.as_deref() == Some(xlqy3_shared::tr!("行者之路奖励"))
                    && name == "行者之路"
                {
                    for target in ["白猪妖", "黑猪妖", "黑狼妖"] {
                        self.mutated |=
                            crate::task_objectives::delete_kill_count(self.player, target)?;
                    }
                }
                variables.remove(name);
            }
            "GetKillNum" => {
                let name = argument_name_or_string(instruction, 0)?;
                variables.insert(
                    name.to_string(),
                    i64::from(crate::task_objectives::source_kill_count(self.player, name)),
                );
            }
            "SetKillNpc" | "SetKillNum" => {
                let name = argument_name_or_string(instruction, 0)?;
                let value = argument_integer(instruction, 1, variables)?;
                let value = u32::try_from(value.max(0)).context("kill count outside u32")?;
                let task_id = self
                    .task_context
                    .clone()
                    .ok_or_else(|| anyhow!("kill tracker has no active source task context"))?;
                let catalogue = self.catalogue.ok_or_else(|| {
                    anyhow!("kill tracker requires the source objective catalogue")
                })?;
                if !catalogue.register_source_kill(self.player, &task_id, name, value)? {
                    bail!("source kill tracker is not declared by the active task step");
                }
                variables.insert(name.to_string(), i64::from(value));
                self.mutated = true;
            }
            "DelKillNpc" => {
                let name = argument_name_or_string(instruction, 0)?;
                self.mutated |= match self.catalogue {
                    Some(catalogue) => catalogue.finish_kill_count(
                        self.player,
                        self.source_script_name.as_deref(),
                        name,
                    )?,
                    None => crate::task_objectives::delete_kill_count(self.player, name)?,
                };
            }
            "ResetKillNum" => {
                let name = argument_variable(instruction, 0)?;
                self.mutated |= crate::task_objectives::reset_kill_count(self.player, name)?;
                variables.insert(name.to_string(), 0);
            }
            "LoadMap" => {
                if self.player.honor_v2 > 20
                    && crate::source_flags::active(self.player, crate::source_flags::PUNISH)
                {
                    self.travel_profile.pending_map = None;
                    return Ok(HostControl::Continue);
                }
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("LoadMap requires the authoritative source map catalogue")
                })?;
                let source_path = source_string_argument(instruction, 0)?;
                let map_id = portals.resolve_script_map(source_path).ok_or_else(|| {
                    anyhow!("LoadMap references unknown source map '{source_path}'")
                })?;
                self.travel_profile.pending_map = Some(map_id.to_string());
            }
            "Stand" => {
                if self.player.honor_v2 > 20
                    && crate::source_flags::active(self.player, crate::source_flags::PUNISH)
                {
                    self.travel_profile.pending_map = None;
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("流放时不能传送").into());
                    let portals = self.portals.ok_or_else(|| {
                        anyhow!("Stand exile return requires the source map catalogue")
                    })?;
                    if !self.player.dead && self.source_map_pk_mode(&self.player.map)? == 1 {
                        self.player.fight_map = self.player.map.clone();
                        self.player.fight_x = self.player.x;
                        self.player.fight_y = self.player.y;
                    }
                    let return_map = self.player.return_map.clone();
                    let destination = if return_map.is_empty() || return_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = portals
                            .resolve_map_reference(&return_map)
                            .ok_or_else(|| anyhow!("Stand exile return references unknown map"))?
                            .to_string();
                        (map_id, self.player.return_x, self.player.return_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                    return Ok(HostControl::Continue);
                }
                let map_id = self
                    .travel_profile
                    .pending_map
                    .take()
                    .ok_or_else(|| anyhow!("Stand has no preceding source LoadMap"))?;
                let x = u16::try_from(argument_integer(instruction, 0, variables)?)
                    .context("Stand x outside source coordinate range")?;
                let y = u16::try_from(argument_integer(instruction, 1, variables)?)
                    .context("Stand y outside source coordinate range")?;
                let direction = u8::try_from(argument_integer(instruction, 2, variables)?)
                    .context("Stand direction outside u8")?;
                anyhow::ensure!(direction <= 7, "Stand direction outside source range");

                self.player.move_direction = direction;
                self.relocate(map_id, x, y);
            }
            "SaveReturnMap" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "SaveReturnMap takes no arguments"
                );
                // The client wrapper sends the server command `住店`. Its
                // server handler checks the durable punishment flag first,
                // then reads the selected map INI's static `Pk` value rather
                // than the map's mutable live PK mode. Both outcomes are
                // silent; the following client-script line still renders its
                // source confirmation text.
                if !crate::source_flags::active(self.player, crate::source_flags::PUNISH) {
                    let portals = self.portals.ok_or_else(|| {
                        anyhow!("SaveReturnMap requires the source map catalogue")
                    })?;
                    if portals.pk_mode(&self.player.map) == 0 {
                        let destination = (self.player.map.clone(), self.player.x, self.player.y);
                        let changed = (
                            self.player.return_map.as_str(),
                            self.player.return_x,
                            self.player.return_y,
                        ) != (destination.0.as_str(), destination.1, destination.2);
                        self.player.return_map = destination.0;
                        self.player.return_x = destination.1;
                        self.player.return_y = destination.2;
                        self.mutated |= changed;
                    }
                }
            }
            "ReturnCity" => {
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("ReturnCity requires the authoritative source map catalogue")
                })?;
                if !self.player.dead && self.source_map_pk_mode(&self.player.map)? == 1 {
                    self.player.fight_map = self.player.map.clone();
                    self.player.fight_x = self.player.x;
                    self.player.fight_y = self.player.y;
                }
                let return_map = self.player.return_map.clone();
                let destination = if return_map.is_empty() || return_map.contains("比武场") {
                    self.default_return_destination()?
                } else {
                    let map_id = portals
                        .resolve_map_reference(&return_map)
                        .ok_or_else(|| anyhow!("ReturnCity references unknown return map"))?
                        .to_string();
                    (map_id, self.player.return_x, self.player.return_y)
                };
                self.relocate(destination.0, destination.1, destination.2);
            }
            "ReturnBack" => {
                let fight_map = self.player.fight_map.clone();
                if !fight_map.is_empty() {
                    let destination = if fight_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = self
                            .portals
                            .and_then(|portals| portals.resolve_map_reference(&fight_map))
                            .ok_or_else(|| anyhow!("ReturnBack references unknown fight map"))?
                            .to_string();
                        (map_id, self.player.fight_x, self.player.fight_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                }
            }
            "SaveFixedMap" => {
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("当前地图不能定位").into());
                } else {
                    self.player.fixed_map = self.player.map.clone();
                    self.player.fixed_x = self.player.x;
                    self.player.fixed_y = self.player.y;
                    self.mutated = true;
                    self.effects.state_changed = true;
                }
            }
            "GotoFixedMap" => {
                let fixed_map = self.player.fixed_map.clone();
                if fixed_map.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有定位地图不能传送").into());
                } else {
                    let destination = if fixed_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = self
                            .portals
                            .and_then(|portals| portals.resolve_map_reference(&fixed_map))
                            .ok_or_else(|| anyhow!("GotoFixedMap references unknown fixed map"))?
                            .to_string();
                        (map_id, self.player.fixed_x, self.player.fixed_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                }
            }
            "GotoNpc" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoNpc requires one source task-string variable"
                );
                let variable = argument_variable(instruction, 0)?;
                let npc_name = self
                    .player
                    .task_strings
                    .get(variable)
                    .cloned()
                    .unwrap_or_default();
                let anchor = self
                    .maps
                    .ok_or_else(|| anyhow!("GotoNpc requires the authoritative map snapshot"))?
                    .get(&self.player.map)
                    .and_then(|map| first_source_map_npc_anchor(map, &npc_name));
                let Some((x, y)) = anchor else {
                    self.effects
                        .presentations
                        .push(TaskPresentationEvent::SystemMessage(
                            xlqy3_shared::tr!("你要寻找的NPC不存在").into(),
                        ));
                    return Ok(HostControl::Continue);
                };

                let passability = self.passability.ok_or_else(|| {
                    anyhow!("GotoNpc requires the authoritative passability catalogue")
                })?;
                let destination =
                    if passability.is_passable(&self.player.map, x, y, self.player.is_mounted()) {
                        (self.player.map.clone(), x, y)
                    } else {
                        self.effects
                            .presentations
                            .push(TaskPresentationEvent::SystemMessage(
                                xlqy3_shared::tr!("地图位置非法").into(),
                            ));
                        self.default_return_destination()?
                    };
                // GotoNpc retains direction but still performs a source
                // leave/re-enter even when destination.map is unchanged.
                self.world_actions.push(TaskWorldAction::TaskTravelBarrier);
                self.relocate(destination.0, destination.1, destination.2);
            }
            "AddNpc" => {
                let npc_name = source_string_argument(instruction, 0)?.to_string();
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::AroundPlayer {
                            map_id: self.player.map.clone(),
                            x: self.player.x,
                            y: self.player.y,
                        },
                    },
                ));
            }
            "Summon" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "Summon is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "Summon requires one skill path and one source integer"
                );
                let source_path = source_scanned_string_argument(instruction, 0, false)?;
                let (encoded, _, had_errors) = encoding_rs::GBK.encode(&source_path);
                anyhow::ensure!(
                    !had_errors && encoded.len() <= 70,
                    "Summon skill path exceeds the source 70-byte scanner buffer"
                );
                // GmSummon initializes Level=1 before GetParamInt scans it.
                let level = i32::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("Summon skill level outside source integer")?;
                let catalogue = self
                    .skills
                    .ok_or_else(|| anyhow!("Summon requires the source skill catalogue"))?;
                anyhow::ensure!(
                    !catalogue.summons.is_empty(),
                    "Summon requires the selected source summon catalogue"
                );
                let intent = catalogue.summons.resolve_intent(
                    &self.player.name,
                    self.player.level,
                    &self.player.map,
                    self.player.x,
                    self.player.y,
                    self.player.move_direction,
                    &source_path,
                    level,
                )?;
                self.world_actions
                    .push(TaskWorldAction::ReplaceSummon(intent));
            }
            "AddPosNpc" => {
                let npc_name = source_string_argument(instruction, 0)?.to_string();
                let x = u16::try_from(argument_integer(instruction, 1, variables)?)
                    .context("AddPosNpc x outside source coordinate range")?;
                let y = u16::try_from(argument_integer(instruction, 2, variables)?)
                    .context("AddPosNpc y outside source coordinate range")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                            map_id: self.player.map.clone(),
                            x,
                            y,
                        },
                    },
                ));
            }
            "AddMapNpc" => {
                let map_id = source_string_argument(instruction, 0)?.to_string();
                let npc_name = source_string_argument(instruction, 1)?.to_string();
                let count =
                    u32::try_from(argument_integer_or(instruction, 2, variables, 1)?.max(0))
                        .context("AddMapNpc count outside u32")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count,
                        location: crate::death_scripts::SourceSpawnLocation::RandomMap { map_id },
                    },
                ));
            }
            "AddMapNpcPos" => {
                let map_id = source_string_argument(instruction, 0)?.to_string();
                let npc_name = source_string_argument(instruction, 1)?.to_string();
                let x = u16::try_from(argument_integer_or(instruction, 2, variables, 320)?)
                    .context("AddMapNpcPos x outside source coordinate range")?;
                let y = u16::try_from(argument_integer_or(instruction, 3, variables, 240)?)
                    .context("AddMapNpcPos y outside source coordinate range")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                            map_id,
                            x,
                            y,
                        },
                    },
                ));
            }
            "DeleteNpc" => {
                self.world_actions.push(TaskWorldAction::DeleteNpcs {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                });
            }
            "DelMapNpc" => {
                self.world_actions.push(TaskWorldAction::DeleteNpcs {
                    map_id: source_string_argument(instruction, 0)?.to_string(),
                    npc_name: source_string_argument(instruction, 1)?.to_string(),
                });
            }
            "SetItemName" => {
                let name = source_string_argument(instruction, 0)?;
                if let Some(current) = source_comb_item(self.player) {
                    let items = self
                        .items
                        .ok_or_else(|| anyhow!("SetItemName requires the source item catalogue"))?;
                    let definition = items
                        .definition(name)
                        .ok_or_else(|| anyhow!("SetItemName references unknown item '{name}'"))?;
                    if let Some(current) = items.definition(&current.name) {
                        gear_class::ensure_same_class(current, definition)?;
                    }
                    let item = source_comb_item_mut(self.player).expect("checked combination item");
                    item.name = name.to_string();
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "AddItemClass" => {
                let delta = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("AddItemClass value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    let next = item
                        .item_class
                        .checked_add(delta)
                        .context("AddItemClass overflow")?;
                    if next <= 3 {
                        item.item_class = next;
                        reload_source_comb_item(item, definition)?;
                        self.mark_comb_item_mutated();
                    }
                }
            }
            "AddPetFaith" | "SetPetFaith" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source integer",
                    instruction.host_name
                );
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("pet faith outside source integer")?;
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_faith = if instruction.host_name == "SetPetFaith" {
                    value
                } else {
                    item.pet_faith.wrapping_add(value)
                };
                let definition = self
                    .items
                    .ok_or_else(|| anyhow!("pet faith mutation requires the source catalogue"))?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "AddPetExp" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddPetExp is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddPetExp requires one source integer"
                );
                let value = i64::from(
                    i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                        .context("pet experience outside source integer")?,
                );
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_exp = item
                    .pet_exp
                    .checked_add(value)
                    .context("pet experience overflow")?;
                while item.pet_exp >= source_pet_exp_threshold(item)? {
                    item.pet_level = item
                        .pet_level
                        .checked_add(1)
                        .context("pet level overflow")?;
                    if item.pet_faith < 150 {
                        item.pet_faith += 1;
                    }
                }
                let definition = self
                    .items
                    .ok_or_else(|| {
                        anyhow!("pet experience mutation requires the source catalogue")
                    })?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "SetPetLevel" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "SetPetLevel is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "SetPetLevel requires one source integer"
                );
                let value = source_scanned_integer_or(instruction, 0, 0);
                let level = u8::try_from(value).context("pet level outside source byte")?;
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_level = level;
                item.pet_exp = source_pet_exp_threshold(item)?;
                let definition = self
                    .items
                    .ok_or_else(|| anyhow!("pet level mutation requires the source catalogue"))?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "RelivePet" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "RelivePet is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RelivePet requires one source integer"
                );
                let percent = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("pet revival percentage outside source integer")?;
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("RelivePet requires the source item catalogue"))?;
                let mut revived = false;
                for index in self.player.inventory.source_ordered_bag_indices() {
                    if let Some(item) = self
                        .player
                        .inventory
                        .bag
                        .get_mut(index)
                        .and_then(Option::as_mut)
                    {
                        revived |= source_relive_pet_item(item, percent, items)?;
                    }
                }
                for index in self.player.inventory.source_ordered_quick_indices() {
                    if let Some(item) = self
                        .player
                        .inventory
                        .quick
                        .get_mut(index)
                        .and_then(Option::as_mut)
                    {
                        revived |= source_relive_pet_item(item, percent, items)?;
                    }
                }
                for item in self.player.inventory.equip.iter_mut().flatten() {
                    revived |= source_relive_pet_item(item, percent, items)?;
                }
                if revived {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            "SetItemClass" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("SetItemClass value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.item_class = value;
                    if item.kind == 8 {
                        let level = i64::from(item.pet_level);
                        item.pet_exp = level
                            .checked_mul(level)
                            .and_then(|value| value.checked_mul(level))
                            .and_then(|value| value.checked_mul(i64::from(item.item_class) + 1))
                            .context("SetItemClass pet experience overflow")?;
                    }
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemQuality" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("SetItemQuality value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.quality = value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemMaster" => {
                let value = argument_integer(instruction, 0, variables)? != 0;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.bound = value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "AddItemAppe" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("AddItemAppe value outside source integer")?
                    as u32;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.appearance_flags |= value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemWuXing" => {
                let value = source_wu_xing(argument_integer(instruction, 0, variables)?)?;
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = value;
                    self.mark_comb_item_mutated();
                }
            }
            "RandItemWuXing" => {
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = source_wu_xing(rand::thread_rng().gen_range(1..=5))?;
                    self.mark_comb_item_mutated();
                }
            }
            "TurnItemWuXing" => {
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = turn_source_wu_xing(item.wu_xing);
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemDate" => {
                let days = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("SetItemDate value outside i32")?;
                anyhow::ensure!(days >= 0, "SetItemDate cannot use a negative duration");
                self.item_profile.expires_at_day = if days == 0 {
                    0
                } else {
                    crate::inventory::source_local_day()
                        .checked_add(days)
                        .ok_or_else(|| anyhow!("SetItemDate would overflow the source date"))?
                };
            }
            "AddItemDate" => {
                let threshold = source_scanned_string_argument(instruction, 0, false)?;
                let days = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("AddItemDate value outside source integer")?;
                let now = chrono::Local::now().naive_local();
                let old = if self.player.task_state.source_day == 0 {
                    // RecvCharData supplies this exact fallback when Task/日期
                    // is absent or shorter than eight bytes.
                    chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
                        .expect("valid source fallback date")
                        .and_time(chrono::NaiveTime::MIN)
                } else {
                    crate::inventory::date_from_day_number(self.player.task_state.source_day)
                        .map(|date| date.and_time(chrono::NaiveTime::MIN))
                        .unwrap_or(now)
                };
                let then = source_date_time_or(&threshold, now);
                if old < then {
                    let shifted =
                        crate::inventory::shift_source_item_dates(&mut self.player.inventory, days)
                            .map_err(|error| anyhow!("AddItemDate rejected: {error}"))?;
                    if shifted != 0 {
                        self.mutated = true;
                        self.effects.inventory_changed = true;
                    }
                }
            }
            "SetItemFlag" => {
                self.item_profile.cash_shop =
                    argument_integer_or(instruction, 0, variables, 0)? != 0;
            }
            "DropItem" => {
                let section = source_scanned_string_argument(instruction, 0, false)?;
                let maps = self
                    .maps
                    .ok_or_else(|| anyhow!("DropItem requires the authoritative world maps"))?;
                if !maps.contains_key(&self.player.map) {
                    // `SpcDropItem` returns before looking up the section when
                    // the character has no current `KsMap`.
                    return Ok(HostControl::Continue);
                }
                let drops = self
                    .drops
                    .as_deref_mut()
                    .ok_or_else(|| anyhow!("DropItem requires the source drop catalogue"))?;
                if !drops.has_player_section(&section) {
                    // `SpcDropItem` returns silently when `DropItem.txt` has no
                    // exact section with this name.
                    return Ok(HostControl::Continue);
                }
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("DropItem requires the source item catalogue"))?;
                let mut rng = rand::thread_rng();
                let Some(item_name) = drops.roll_player(&section, &mut rng) else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有物品").into());
                    return Ok(HostControl::Continue);
                };
                let effective_item_name = if REMOVED_V3_SHARD_ITEMS.contains(&item_name.as_str()) {
                    xlqy3_shared::tr!("强化宝石")
                } else {
                    item_name.as_str()
                };
                let item = items.new_player_script_drop_slot(effective_item_name, &mut rng)?;
                // `SpcDropItem` (GameServer GameMain.cpp:5743-5753) appends to
                // an empty `m_PickItem` and sends `NM_SPC_GET_ITEM`; the client's
                // `RecvSpcGetItem` (GameClient GameMain.cpp:2355-2376) merges it
                // into the carry bag, else places it in a free slot, and only a
                // full bag leaves it on the cursor (or destroys it while the
                // assistant runs). Never hand an opened 药包 straight to the
                // cursor. A non-empty `m_PickItem` (a held or hidden pick node)
                // drops the item at the player's feet instead.
                if self.player.inventory.cursor.is_none()
                    && self.player.inventory.pending_pick_items.is_empty()
                {
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("DropItem receipt rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                } else {
                    let x = (i32::from(self.player.x) + rng.gen_range(-64..=64))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let y = (i32::from(self.player.y) + rng.gen_range(-32..=32))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    self.world_actions.push(TaskWorldAction::DropFloorItem {
                        map_id: self.player.map.clone(),
                        item,
                        x,
                        y,
                        owner: self.player.name.clone(),
                    });
                }
            }
            "GiveItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                // User decision 2026-11-19 ("飞升礼包都干掉"): the 飞升丹 scripts keep
                // their next 飞升丹 / 强化宝石 grants but no longer hand out the
                // 飞升礼包 boxes (their 经验丹 grants are removed at load since
                // 2026-11-22, `ascension_exp_pills`).
                if !REMOVED_ASCENSION_PACKS.contains(&name) {
                    let effective_name = if REMOVED_V3_SHARD_ITEMS.contains(&name) {
                        xlqy3_shared::tr!("强化宝石")
                    } else {
                        name
                    };
                    let quantity =
                        u16::try_from(argument_integer_or(instruction, 1, variables, 1)?)
                            .context("GiveItem quantity outside u16")?;
                    let mut item = items.new_source_slot(effective_name, quantity)?;
                    item.bound = argument_integer_or(instruction, 2, variables, 0)? != 0;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    self.receive_script_reward_item(items, item, "GiveItem")?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            "GiveItemToAll" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GiveItemToAll is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    (1..=3).contains(&instruction.arguments.len()),
                    "GiveItemToAll requires one to three source arguments"
                );
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveItemToAll requires the source item catalogue"))?;
                let online = self
                    .online_players
                    .ok_or_else(|| anyhow!("GiveItemToAll requires the accepted-link snapshot"))?;
                // GmFuncGiveItemToAll initializes Num=1 and Bind=1 before
                // replaying the shared scanner. Name[100] is nevertheless
                // filled by GetParamStr(Name, 20), so only 19 CP936 bytes are
                // copied and the remaining arguments continue from that same
                // capped cursor.
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let quantity = i32::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("GiveItemToAll quantity outside source integer")?;
                anyhow::ensure!(
                    (1..=i32::from(crate::items::SOURCE_STACK_LIMIT)).contains(&quantity),
                    "unsupported selected GiveItemToAll quantity {quantity}"
                );
                let quantity =
                    u16::try_from(quantity).expect("validated source global item quantity");
                let bound = source_scanned_integer_or(instruction, 2, 1) != 0;
                // Validate the selected identity even if no admitted
                // connection happens to exist at this instant.
                items
                    .definition(&name)
                    .ok_or_else(|| anyhow!("GiveItemToAll references unknown item '{name}'"))?;

                let recipients = online
                    .players
                    .iter()
                    .map(|player| TaskGlobalItemRecipient {
                        name: player.name.clone(),
                        receive: true,
                        connected: true,
                    })
                    .collect::<Vec<_>>();
                let grant = TaskGlobalItemGrant {
                    name: name.clone(),
                    quantity,
                    bound,
                    cash_shop: self.item_profile.cash_shop,
                    expires_at_day: self.item_profile.expires_at_day,
                };
                let mut actor_audit = None;
                if recipients
                    .iter()
                    .any(|recipient| recipient.name == self.player.name)
                {
                    let mut item = items.new_source_slot(&name, quantity)?;
                    item.bound = bound;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("GiveItemToAll actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::AcceptedConnections,
                    }));
            }
            "AddItemToGroup" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddItemToGroup is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "AddItemToGroup requires map and item arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("AddItemToGroup requires the immutable world snapshot")
                })?;
                // The wrapper scans both capped strings through one source
                // cursor before calling TMainForm::AddItemToGroup.
                let scanned = source_capped_strings(instruction, &[20, 20])?;
                let map_query = scanned.first().cloned().unwrap_or_default();
                let item_name = scanned.get(1).cloned().unwrap_or_default();
                let Some(map_id) = self
                    .portals
                    .ok_or_else(|| anyhow!("AddItemToGroup requires the source map catalogue"))?
                    .resolve_loaded_map_name(&map_query)
                    .map(str::to_string)
                else {
                    // GetMapByName returns null and the source host is silent.
                    return Ok(HostControl::Continue);
                };
                let Some(guild_name) = self.script_guild_name.as_deref() else {
                    // GmGroup is null when GetSpcGroup did not retain a guild.
                    return Ok(HostControl::Continue);
                };
                let guild = online.guilds.get(guild_name).ok_or_else(|| {
                    anyhow!("AddItemToGroup retained guild '{guild_name}' disappeared")
                })?;
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("AddItemToGroup requires the source item catalogue"))?;
                items.definition(&item_name).ok_or_else(|| {
                    anyhow!("AddItemToGroup references unknown item '{item_name}'")
                })?;
                let map_players = online.map_players.get(&map_id).cloned().unwrap_or_default();
                let map_names: HashSet<&str> = map_players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect();
                let connected_names: HashSet<&str> = online
                    .players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect();
                // Windows walks KmSecNode insertion order, then performs an
                // exact map-list name lookup. Do not derive this from the
                // HashMap-backed member-place projection.
                let recipients = guild
                    .members
                    .iter()
                    .filter(|name| map_names.contains(name.as_str()))
                    .map(|name| TaskGlobalItemRecipient {
                        name: name.clone(),
                        receive: true,
                        connected: connected_names.contains(name.as_str()),
                    })
                    .collect::<Vec<_>>();
                if recipients.is_empty() {
                    return Ok(HostControl::Continue);
                }
                let grant = TaskGlobalItemGrant {
                    name: item_name.clone(),
                    quantity: 1,
                    bound: true,
                    cash_shop: self.item_profile.cash_shop,
                    // SetItemDate(0) explicitly clears the source date.
                    expires_at_day: 0,
                };
                let mut actor_audit = None;
                if recipients
                    .iter()
                    .any(|recipient| recipient.name == self.player.name)
                {
                    let mut item = items.new_source_slot(&item_name, 1)?;
                    item.bound = true;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("AddItemToGroup actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::MapPlayers { map_id },
                    }));
            }
            "BuyItemForMap" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "BuyItemForMap is registered only by the selected server VM"
                );
                let maps = self.maps.ok_or_else(|| {
                    anyhow!("BuyItemForMap requires the authoritative world maps")
                })?;
                if !maps.contains_key(&self.player.map) {
                    // The source returns before scanning when `GmSpc->m_Map`
                    // is null.
                    return Ok(HostControl::Continue);
                }
                anyhow::ensure!(
                    instruction.arguments.len() == 3,
                    "BuyItemForMap requires the exact three selected arguments"
                );
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("BuyItemForMap requires the source item catalogue"))?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("BuyItemForMap requires the source map-player snapshot")
                })?;
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let cost = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("BuyItemForMap cost outside source integer")?;
                let quantity = i32::try_from(source_scanned_integer_or(instruction, 2, 1))
                    .context("BuyItemForMap quantity outside source integer")?;
                anyhow::ensure!(
                    matches!(name.as_str(), "红包" | "喜糖" | "喜球")
                        && cost == 30
                        && quantity == 1,
                    "unsupported selected BuyItemForMap call ({name:?}, {cost}, {quantity})"
                );
                items
                    .definition(&name)
                    .ok_or_else(|| anyhow!("BuyItemForMap references unknown item '{name}'"))?;

                let map_players = online
                    .map_players
                    .get(&self.player.map)
                    .cloned()
                    .unwrap_or_default();
                anyhow::ensure!(
                    map_players
                        .iter()
                        .any(|recipient| recipient.name == self.player.name),
                    "BuyItemForMap actor is absent from the source map-player list"
                );
                let connected = online
                    .players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect::<HashSet<_>>();
                let recipients = map_players
                    .iter()
                    .map(|recipient| TaskGlobalItemRecipient {
                        name: recipient.name.clone(),
                        receive: recipient.teammate_query.carry_items.len() < Inventory::BAG_SLOTS,
                        connected: connected.contains(recipient.name.as_str()),
                    })
                    .collect::<Vec<_>>();
                let recipient_count = i32::try_from(recipients.len())
                    .context("BuyItemForMap player count outside source integer")?;
                let required = cost.wrapping_mul(quantity).wrapping_mul(recipient_count);
                anyhow::ensure!(
                    required >= 0,
                    "unsupported selected BuyItemForMap negative total {required}"
                );
                let required = u64::try_from(required).expect("validated map item cost");
                if self.player.gold < required {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你带的钱不够").into());
                    return Ok(HostControl::Continue);
                }

                let before_gold = self.player.gold;
                self.player.gold -= required;
                self.mutated |= self.player.gold != before_gold;
                // `AddSpcGold` publishes its packet even for a zero delta.
                self.effects.gold_changed = true;

                let grant = TaskGlobalItemGrant {
                    name: name.clone(),
                    quantity: u16::try_from(quantity).expect("selected map item quantity"),
                    bound: true,
                    cash_shop: false,
                    expires_at_day: 0,
                };
                let actor_recipient = recipients
                    .iter()
                    .find(|recipient| recipient.name == self.player.name)
                    .expect("validated map item actor");
                let mut actor_audit = None;
                if actor_recipient.receive {
                    anyhow::ensure!(
                        self.player.inventory.bag.iter().flatten().count() < Inventory::BAG_SLOTS,
                        "BuyItemForMap actor carry count changed during one VM advance"
                    );
                    let mut item = items.new_source_slot(&name, grant.quantity)?;
                    item.bound = true;
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("BuyItemForMap actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("物品栏已满").into());
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::MapPlayers {
                            map_id: self.player.map.clone(),
                        },
                    }));
            }
            "AddManageTime" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddManageTime is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddManageTime requires one source hour value"
                );
                let hours = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddManageTime value outside source integer")?;
                anyhow::ensure!(
                    matches!(hours, 1 | 24),
                    "unsupported selected AddManageTime value {hours}"
                );
                // 3.0 has no 离线托管: the item says so and stays in the bag.
                if let Some(item_use) = self.item_use.as_mut() {
                    item_use.consume = false;
                }
                self.effects.system_messages.push(
                    xlqy3_shared::tr!("离线托管已取消，这个物品不能再使用").into(),
                );
            }
            "GiveAwardItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveAwardItem requires the source item catalogue"))?;
                // GmFuncGiveAwardItem initializes these scanner defaults
                // before reading the selected source arguments. Its fourth
                // shipped argument is deliberately ignored.
                let interval = i32::try_from(source_scanned_integer_or(instruction, 0, 3_600))
                    .context("GiveAwardItem interval outside source integer")?;
                let name = source_scanned_string_argument(instruction, 1, false)?;
                let quantity_per_interval =
                    i32::try_from(source_scanned_integer_or(instruction, 2, 1))
                        .context("GiveAwardItem quantity outside source integer")?;
                anyhow::ensure!(
                    interval > 0 && quantity_per_interval > 0,
                    "GiveAwardItem requires positive interval and quantity"
                );

                let online = self
                    .player
                    .online_time_secs
                    .wrapping_sub(self.player.award_time_secs);
                let mut complete_intervals = online / interval;
                let maximum_intervals = 100 / quantity_per_interval;
                if complete_intervals > maximum_intervals {
                    complete_intervals = maximum_intervals;
                }
                if complete_intervals > 0 {
                    let quantity = complete_intervals
                        .checked_mul(quantity_per_interval)
                        .ok_or_else(|| anyhow!("GiveAwardItem quantity overflow"))?;
                    let mut item = items.new_source_slot(
                        &name,
                        u16::try_from(quantity)
                            .context("GiveAwardItem quantity outside web inventory")?,
                    )?;
                    item.bound = true;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    self.receive_script_reward_item(items, item, "GiveAwardItem")?;
                    self.player.award_time_secs = self
                        .player
                        .award_time_secs
                        .wrapping_add(complete_intervals.wrapping_mul(interval));
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.effects.system_messages.push(xlqy3_shared::tr!(
                    "自从上次领奖后，你共在线{}小时{}分钟",
                    online / 3_600,
                    (online % 3_600) / 60
                ));
            }
            "GiveTaskItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveTaskItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                let item_class = i32::try_from(argument_integer_or(instruction, 1, variables, 0)?)
                    .context("GiveTaskItem class outside i32")?;
                let quality = i32::try_from(argument_integer_or(instruction, 2, variables, 0)?)
                    .context("GiveTaskItem quality outside i32")?;
                let appearance = u32::try_from(argument_integer_or(instruction, 3, variables, 0)?)
                    .context("GiveTaskItem appearance outside u32")?;
                let bound = argument_integer_or(instruction, 4, variables, 0)? != 0;
                let star = u8::try_from(argument_integer_or(instruction, 5, variables, 0)?)
                    .context("GiveTaskItem star outside u8")?;
                let mut item = items
                    .new_task_reward_slot(name, item_class, quality, appearance, bound, star)?;
                apply_task_item_profile(&mut item, &self.item_profile);
                self.receive_script_reward_item(items, item, "GiveTaskItem")?;
                self.mutated = true;
                self.effects.inventory_changed = true;
            }
            "AddEquipItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("AddEquipItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                let mut item = items.new_source_slot(name, 1)?;
                item.bound = argument_integer_or(instruction, 1, variables, 0)? != 0;
                let slot = crate::equipment::default_slot_for_kind(item.kind)
                    .ok_or_else(|| anyhow!("AddEquipItem references a non-equipment item"))?;
                let destination = self
                    .player
                    .inventory
                    .equip
                    .get_mut(usize::from(slot))
                    .ok_or_else(|| anyhow!("AddEquipItem destination slot is unavailable"))?;
                anyhow::ensure!(
                    destination.is_none(),
                    "AddEquipItem destination slot is occupied"
                );
                *destination = Some(item);
                self.mutated = true;
                self.effects.inventory_changed = true;
                self.effects.attributes_changed = true;
            }
            // 鉴定符: nothing is ever unidentified in 3.0.
            "CheckItem" => {}
            "RepairItem" => {
                // GetParamInt has a zero default. The free-symbol scripts pass
                // one; the paid scroll/symbol scripts omit the argument.
                let free = source_scanned_integer_or(instruction, 0, 0) != 0;
                let items = self.items.ok_or_else(|| {
                    anyhow!(
                        "{} requires the source item catalogue",
                        instruction.host_name
                    )
                })?;
                let outcome = crate::item_services::repair_all_by_script(self.player, items, free)
                .map_err(|error| anyhow!("{} rejected: {error}", instruction.host_name))?;
                if outcome.changed > 0 {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    self.effects.gold_changed |= outcome.spent > 0;
                }
                // RepairAllItem marks NewState before its affordability test;
                // this may deliberately publish an unchanged rebuilt state.
                self.effects.attributes_changed |= outcome.equipment_changed;
            }
            ouyezi_upgrade::OPEN_HOST => {
                self.effects.equipment_upgrade_opened = true;
            }
            ouyezi_enhance::PROMPT_HOST => {
                let items = self.items.ok_or_else(|| {
                    anyhow!("PromptEnhanceItem requires the source item catalogue")
                })?;
                let crafting = self.crafting.ok_or_else(|| {
                    anyhow!("PromptEnhanceItem requires the source crafting catalogue")
                })?;
                let prompt = crafting.enhance_source_equipment_prompt(&*self.player, items)?;
                self.effects.enhance_prompt =
                    Some(prompt.map(|prompt| prompt.sentence()).unwrap_or_default());
            }
            "EnhanceItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("EnhanceItem requires the source item catalogue"))?;
                let crafting = self
                    .crafting
                    .ok_or_else(|| anyhow!("EnhanceItem requires the source crafting catalogue"))?;
                let outcome = crafting.enhance_source_equipment(
                    self.player,
                    items,
                    crate::inventory::source_local_day(),
                    &mut rand::thread_rng(),
                )?;
                if outcome.changed {
                    let mut consumed = vec![xlqy3_shared::tr!("强化宝石×{}", outcome.gem_quantity)];
                    if outcome.luck_charm_consumed {
                        consumed.push(xlqy3_shared::tr!("强化幸运符×1").into());
                    }
                    if outcome.protection_charm_consumed {
                        consumed.push(xlqy3_shared::tr!("强化灵符×1").into());
                    }
                    if outcome.star_guard_consumed {
                        consumed.push(format!("{}×1", crate::crafting::STAR_GUARD_ITEM));
                    }
                    self.effects.craft_results.push(TaskCraftResultEffect {
                        ok: outcome.success == Some(true),
                        operation: "装备强化".into(),
                        output: outcome.item_name.clone(),
                        consumed,
                        reason: if outcome.success == Some(true) {
                            "enhanced".into()
                        } else {
                            "enhancement-failed".into()
                        },
                        gold: self.player.gold,
                        numen: self.player.numen,
                    });
                }
                self.effects.system_messages.extend(outcome.messages);
                if let Some(succeeded) = outcome.success {
                    let stars = (outcome.star_before, outcome.star_after);
                    let item = &outcome.item_name;
                    crate::player_log::upgrade(
                        self.player,
                        item,
                        succeeded,
                        stars,
                        outcome.gold_spent,
                    );
                }
                if outcome.changed {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    self.effects.gold_changed |= outcome.gold_spent > 0;
                    self.effects.state_changed |= outcome.numen_spent != 0;
                }
                if let Some(text) = outcome.audit_detail {
                    self.world_actions.push(TaskWorldAction::AuditLog {
                        category: "装备强化".into(),
                        actor: self.player.name.clone(),
                        text,
                    });
                }
            }
            "UseItem" => {
                let value = source_use_item_value(instruction, variables)?;
                // `m_UseItem` starts as the selected source pointer. Zero
                // clears it and permanently cancels outer consumption;
                // positive values only synchronize an immediate Windows
                // client and never restore a pointer that was cleared.
                if value == 0 {
                    if let Some(item_use) = self.item_use.as_mut() {
                        item_use.consume = false;
                    }
                }
            }
            eight_immortals::WHICH_WEEK
            | eight_immortals::BEGIN
            | eight_immortals::HAND_IN
            | eight_immortals::GIVE_RING
            | eight_immortals::REPLACE
            | eight_immortals::EVER_DONE => return self.eight_immortals(instruction, variables),
            crate::daily_limits::ASK | crate::daily_limits::CLAIM => {
                self.ask_daily(instruction, variables)?;
            }
            quest_pieces::REPLACE => self.replace_quest_piece(instruction)?,
            couple_rewards::PAY_ONCE => self.pay_couple_reward_once(instruction, variables)?,
            couple_rewards::HAD_RING => self.had_wedding_ring(variables),
            couple_consent::ASK => self.ask_couple(instruction, variables)?,
            couple_consent::GIVE => self.agree_as_couple(instruction, variables)?,
            couple_consent::BOTH_AGREE => self.both_of_couple_agree(instruction, variables)?,
            masters::PAY => self.pay_release(instruction)?,
            divorce::WARN => self.warn_of_divorce(instruction, variables)?,
            two_person_quests::TELL => self.tell_two_person_quest(instruction)?,
            two_person_quests::TELL_WHO => self.tell_who_of_the_two(instruction)?,
            soul_exp::FIND_SOUL => {
                let mut find = instruction.clone();
                find.host_name = "GetItem".into();
                let control = self.invoke(&find, variables)?;
                if self.refuse_daily_soul() {
                    let (_, _, target) = source_get_item_arguments(&find, variables)?;
                    variables.insert(target, 0);
                }
                return Ok(control);
            }
            soul_exp::TAKE_SOUL => {
                let mut take = instruction.clone();
                take.host_name = "TakeItem".into();
                let control = self.invoke(&take, variables)?;
                self.reward_daily_soul()?;
                return Ok(control);
            }
            "TakeItem" => {
                let name = source_string_argument(instruction, 0)?;
                // The selected Windows host reads this field with
                // KsScript::GetParamInt, which scans the numeric prefix even
                // when a source typo leaves a trailing quote.  The original
                // 杭州画舫 reward contains exactly `TakeItem("柳府腰牌",1")`.
                // All selected TakeItem quantities are literal source values,
                // so replay the host scanner instead of requiring typed IR.
                let quantity = u16::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("TakeItem quantity outside u16")?;
                let today = crate::inventory::source_local_day();
                // Intentional fix (item_origin.rs): take the exact quick-bar
                // stack the item session started from before the source
                // backpack-only search.
                if let Some(index) = item_origin::quick_origin_slot(
                    self.player,
                    self.item_origin.as_deref(),
                    &name,
                    u64::from(quantity),
                    today,
                ) {
                    if self.item_use.as_ref().is_some_and(|item_use| {
                        item_use.consume
                            && item_use.container == ItemContainer::Quick
                            && usize::from(item_use.slot) == index
                    }) {
                        return Ok(HostControl::Continue);
                    }
                    let slot = &mut self.player.inventory.quick[index];
                    let item = slot.as_mut().expect("located quick origin item");
                    item.quantity -= quantity;
                    if item.quantity == 0 {
                        let source_instance_id = item.source_instance_id;
                        *slot = None;
                        self.player
                            .inventory
                            .note_source_item_removed(source_instance_id);
                    }
                    crate::player_log::handed_over(self.player, &name, quantity);
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    return Ok(HostControl::Continue);
                }
                // The caller takes one of the stack that is being used.
                if quantity == 1
                    && self.item_use.as_ref().is_some_and(|used| {
                        used.consume
                            && used.container == ItemContainer::Bag
                            && used.expected_item.name == name
                    })
                {
                    return Ok(HostControl::Continue);
                }
                if carried::take(self.player, &name, quantity, today) {
                    crate::player_log::handed_over(self.player, &name, quantity);
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            "GiveGold" | "AddGold" | "TakeGold" => {
                let source_value =
                    i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                        .context("source gold reward outside i32")?;
                let amounts = match instruction.host_name.as_str() {
                    "GiveGold" => Some([0, 0, source_value, 0]),
                    "AddGold" if source_value > 0 => Some([0, 0, source_value, 0]),
                    _ => None,
                };
                self.apply_reward(amounts, |host| {
                    let value = if instruction.host_name == "TakeGold" {
                        -i64::from(source_value)
                    } else {
                        i64::from(source_value)
                    };
                    if crate::gold::add_gold(&mut host.player.gold, i128::from(value)) != 0 {
                        host.mutated = true;
                        host.effects.gold_changed = true;
                    }
                    Ok(())
                })?;
            }
            "AddExp" => {
                let value = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("AddExp value outside source integer")?;
                self.apply_reward(Some([value, 0, 0, 0]), |host| {
                    host.player
                        .exp
                        .checked_add(i64::from(value))
                        .ok_or_else(|| anyhow!("AddExp would overflow player experience"))?;
                    let capped = capped_exp_award(host.player, value);
                    let numen_before = host.player.numen;
                    let (leveled_up, _) =
                        xlqy3_shared::formulas::add_exp(host.player, i64::from(value));
                    if value != 0 || leveled_up {
                        host.mutated = true;
                        host.effects.state_changed = true;
                        // Minted 满级经验转元神 元神 rides S2cAttrUpdate.
                        host.effects.attributes_changed |=
                            leveled_up || host.player.numen != numen_before;
                        host.effects.leveled_up |= leveled_up;
                    }
                    if capped {
                        host.effects
                            .system_messages
                            .push(capped_exp_line(host.player, value));
                    }
                    Ok(())
                })?;
            }
            "AddNumen" => {
                let value = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("AddNumen value outside i32")?;
                self.apply_reward(Some([0, value, 0, 0]), |host| {
                    let after = host.player.numen.saturating_add(value).max(0);
                    if after != host.player.numen {
                        host.player.numen = after;
                        host.mutated = true;
                        host.effects.state_changed = true;
                        // Numen is carried by S2cAttrUpdate rather than the
                        // general S2cStateUpdate.  Mark it as an attribute
                        // mutation so a task reward becomes visible to the
                        // typed client immediately, not only after reconnect.
                        host.effects.attributes_changed = true;
                    }
                    Ok(())
                })?;
            }
            "AddFame" => {
                let value = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("AddFame value outside i32")?;
                self.apply_reward(Some([0, 0, 0, value]), |host| {
                    let after = host.player.fame.saturating_add(value).max(0);
                    if after != host.player.fame {
                        host.player.fame = after;
                        host.mutated = true;
                        host.effects.fame_changed = true;
                    }
                    Ok(())
                })?;
            }
            "AddFavor" => {
                let value = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("AddFavor value outside i32")?;
                let value = crate::source_flags::favor(self.player, value);
                if value > 0 {
                    let after = self.player.favor.saturating_add(value);
                    if after != self.player.favor {
                        self.player.favor = after;
                        self.mutated = true;
                        self.effects.state_changed = true;
                    }
                }
            }
            "AddLife" | "AddThew" | "AddMana" => {
                let percent = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("resource percentage outside source integer")?;
                let skills = self.skills.ok_or_else(|| {
                    anyhow!(
                        "{} requires the source skill catalogue",
                        instruction.host_name
                    )
                })?;
                let effective = crate::effects::effective_player_stats(self.player, skills);
                let (current, maximum) = match instruction.host_name.as_str() {
                    "AddLife" => (self.player.life, effective.life_max),
                    "AddThew" => (self.player.thew, effective.thew_max),
                    "AddMana" => (self.player.mana, effective.mana_max),
                    _ => unreachable!(),
                };
                let delta = maximum.wrapping_mul(percent) / 100;
                let after = crate::effects::source_add_resource(current, delta, maximum);
                if after != current {
                    match instruction.host_name.as_str() {
                        "AddLife" => self.player.life = after,
                        "AddThew" => self.player.thew = after,
                        "AddMana" => self.player.mana = after,
                        _ => unreachable!(),
                    }
                    self.mutated = true;
                    self.effects.state_changed = true;
                }
            }
            "GetRecover" => {
                let kind = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("GetRecover kind outside source integer")?;
                let value = crate::recovery::get(self.player, kind)
                    .ok_or_else(|| anyhow!("GetRecover kind {kind} is outside source array"))?;
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(value),
                );
            }
            "AddRecover" => {
                let kind = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddRecover kind outside source integer")?;
                let value = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("AddRecover value outside source integer")?;
                if let Some(changed) = crate::recovery::add(self.player, kind, value) {
                    self.mutated |= changed;
                    // AddSpcRecover sends the named reserve command for every
                    // valid kind, including a zero adjustment.
                    self.effects.state_changed = true;
                }
            }
            "ReliveSpc" => {
                let skills = self
                    .skills
                    .ok_or_else(|| anyhow!("ReliveSpc requires the source skill catalogue"))?;
                let life_max = crate::effects::effective_player_stats(self.player, skills).life_max;
                if crate::death::revive_from_source_script_with_life_max(self.player, life_max) {
                    self.mutated = true;
                    self.effects.state_changed = true;
                }
            }
            "AddLiveExp" => {
                let name = source_scanned_string_argument(instruction, 0, true)?;
                // `GetParamInt` scans the remaining source text rather than
                // inspecting the token type, so the shipped quoted `"1000"`
                // compensation values are ordinary integers to Windows.
                let value = if instruction
                    .arguments
                    .first()
                    .is_some_and(|argument| argument.string().is_some())
                {
                    source_scanned_integer_or(instruction, 1, 0)
                } else {
                    // An unquoted first parameter exhausts GetParamStr's
                    // cursor; every following parameter then keeps default 0.
                    0
                };
                let value =
                    i32::try_from(value).context("AddLiveExp value outside source integer")?;
                let mut matched = false;
                let mut changed = false;
                for skill in &mut self.player.skills {
                    if skill.name == name {
                        matched = true;
                        let after = skill.exp.wrapping_add(value);
                        changed |= after != skill.exp;
                        skill.exp = after;
                    }
                }
                self.mutated |= changed;
                // Windows sends NM_EQUIP_SKILL for every exact-name match,
                // including an addition of zero.
                self.effects.skills_changed |= matched;
            }
            "ResetLivePoint" => {
                let name = source_scanned_string_argument(instruction, 0, true)?;
                let has_exact_name = self.player.skills.iter().any(|skill| skill.name == name);
                let eligible = if has_exact_name {
                    let catalogue = self.skills.ok_or_else(|| {
                        anyhow!("ResetLivePoint requires the source skill catalogue")
                    })?;
                    let skill = self
                        .player
                        .skills
                        .iter()
                        .find(|skill| skill.name == name)
                        .expect("exact-name presence checked above");
                    let (function, _) = catalogue
                        .source_classification(skill)
                        .ok_or_else(|| anyhow!("ResetLivePoint cannot classify skill '{name}'"))?;
                    function == 19 || function == 20
                } else {
                    false
                };
                let mut matched = false;
                if eligible {
                    for skill in &mut self.player.skills {
                        if skill.name == name {
                            matched = true;
                            // Remake divergence (CHAR-03, user decision
                            // 2026-11-20; rank 5 for gathering since 2026-12-13): the free
                            // rank is never refundable, so the skill stays at
                            // it and only the ranks above come back. The source
                            // refunded every rank and cleared it to 0.
                            let free = crate::skills::free_life_skill_rank(&skill.skill_id);
                            self.player.live_pts = self
                                .player
                                .live_pts
                                .wrapping_add(i32::from(skill.level.saturating_sub(free)));
                            skill.level = skill.level.min(free);
                            skill.exp = 0;
                        }
                    }
                }
                // SendSpcState always rebuilds the complete runtime state;
                // keep that recomputation inside the atomic player update
                // even when the requested display name did not match.
                self.mutated = true;
                self.effects.skills_changed |= matched;
                // ResetSpcLivePoint always calls TotalPoint + SendSpcState,
                // even when GetParamStr returned an empty name or no skill
                // matched it.
                self.effects.attributes_changed = true;
                self.effects.state_changed = true;
            }
            "ResetPoint" => {
                if instruction.arguments.len() > 1 {
                    bail!("ResetPoint expects at most one source argument");
                }
                let kind = source_scanned_integer_or(instruction, 0, 0);
                self.mutated |= source_reset_primary_points(self.player, kind);
                self.effects.attributes_changed = true;
                self.effects.state_changed = true;
            }
            "ResetFightPoint" => {
                let kind = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("ResetFightPoint kind outside source integer")?;
                let mut published_skill =
                    source_reset_fight_points(self.player, self.skills, kind)?;
                // The source ascension scripts reset every combat skill
                // right after ClassUpgrade; the free stage grant (user
                // decision 2026-11-20) then adds any missing skill at rank 1
                // without spending the refunded fight points.
                if self.ascended {
                    if let Some(skills) = self.skills {
                        crate::starter_pack::skills::grant_stage(self.player, skills);
                        published_skill = true;
                    }
                }
                // The final SendSpcState always runs GetSpcState.  Treat that
                // source-side runtime rebuild as an atomic player mutation so
                // the session copy and World::online cannot diverge on a
                // nominally no-op reset.
                self.mutated = true;
                // LoadFile + NM_EQUIP_SKILL occurs for every eligible entry,
                // including an already-zero level.  The final SendSpcState is
                // unconditional, and clearing effects requires a fresh stat
                // projection on the web client.
                self.effects.skills_changed |= published_skill;
                self.effects.attributes_changed = true;
                self.effects.state_changed = true;
            }
            "UpdateState" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "UpdateState expects no source arguments"
                );
                // SendSpcState calls GetSpcState before sending the complete
                // projection, so retain the recomputation/persistence boundary
                // even if no durable field happens to differ.
                self.mutated = true;
                self.effects.attributes_changed = true;
                self.effects.state_changed = true;
            }
            "SetFlagTime" | "AddFlagTime" => {
                let flag = argument_integer(instruction, 0, variables)?;
                let seconds = argument_integer(instruction, 1, variables)?;
                let change = crate::source_flags::add(self.player, flag, seconds)?;
                if change.changed {
                    self.mutated = true;
                    self.effects.state_changed = true;
                    self.effects.attributes_changed |= change.attributes_changed;
                }
            }
            "AddSkill" => {
                let skills = self
                    .skills
                    .ok_or_else(|| anyhow!("AddSkill requires the source skill catalogue"))?;
                let source = source_string_argument(instruction, 0)?;
                let id = normalized_skill_id(source);
                let template = skills
                    .player_template_for_source_reference(&id)
                    .ok_or_else(|| {
                        anyhow!("AddSkill references unknown source skill '{source}'")
                    })?;
                if !self
                    .player
                    .skills
                    .iter()
                    .any(|skill| skill.skill_id == template.id)
                {
                    match crate::skills::learn_skill(self.player, template) {
                        Ok(()) => {
                            self.mutated = true;
                            self.effects.skills_changed = true;
                            self.effects.attributes_changed = true;
                            // Source AddSpcSkill (GameMain.cpp:13755-13757).
                            self.effects.system_messages.push(
                                xlqy3_shared::tr!("你学会了『{}』技能", template.name).into(),
                            );
                        }
                        // `AddSpcSkill` silently does nothing when the skill's
                        // source profession does not match the actor.
                        Err(error) if error == "Profession requirement not met" => {}
                        Err(error) => return Err(anyhow!(error)),
                    }
                }
            }
            "Random" => {
                let target = argument_variable(instruction, 0)?;
                let maximum = argument_integer_or(instruction, 1, variables, 0)?;
                anyhow::ensure!(
                    maximum > 0 && maximum <= i64::from(i32::MAX),
                    "Random maximum is outside source range"
                );
                variables.insert(
                    target.to_string(),
                    rand::thread_rng().gen_range(1..=maximum),
                );
            }
            "CompString" => {
                let source = argument_variable(instruction, 0)?;
                let left = variables.text(source).map_or("", String::as_str);
                let right = source_scanned_string_argument(instruction, 1, false)?;
                variables.insert(
                    argument_variable(instruction, 2)?.to_string(),
                    source_strcmp(left, &right)?,
                );
            }
            "CompPlace" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "CompPlace is a server-runtime source host"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "CompPlace requires one place string and one result variable"
                );
                let place = source_capped_strings(instruction, &[20])?
                    .into_iter()
                    .next()
                    .expect("one requested source place buffer");
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    source_strcmp(&place, &self.player.guild_place)?,
                );
            }
            "GetCurrTime" => {
                let target = argument_variable(instruction, 0)?.to_string();
                let now = self.source_now();
                let value = source_datetime_string(now.naive_local());
                variables.insert_text(target.clone(), value.clone());
                if self.persist_current_time {
                    self.mutated |=
                        crate::task_state::set_source_string(self.player, &target, value)?;
                    self.current_time_anchor = Some((target, now.timestamp()));
                }
            }
            "GetPassTime" => {
                let source = argument_variable(instruction, 0)?;
                let now = self.source_now().naive_local();
                let elapsed = if self.persist_current_time {
                    self.player
                        .task_strings
                        .get(source)
                        .map_or(0, |raw| source_elapsed_seconds(now, raw))
                } else {
                    source_elapsed_seconds(
                        now,
                        variables.text(source).map_or("2005-1-1", String::as_str),
                    )
                };
                variables.insert(argument_variable(instruction, 1)?.to_string(), elapsed);
            }
            "CompTime" => {
                let now = self.source_now().naive_local();
                let raw = source_scanned_string_argument(instruction, 0, false)?;
                let current = source_time_value(now.time());
                let then = source_clock_value(raw.as_str()).unwrap_or(current);
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    source_ordering(current.cmp(&then)),
                );
            }
            "CheckTime" if self.time_windows_always_open => {
                variables.insert(argument_variable(instruction, 2)?.to_string(), 1);
            }
            "CheckTime" => {
                let now = self.source_now().naive_local();
                let current = source_time_value(now.time());
                let start =
                    source_clock_value(&source_scanned_string_argument(instruction, 0, false)?)
                        .unwrap_or(current);
                let end =
                    source_clock_value(&source_scanned_string_argument(instruction, 1, false)?)
                        .unwrap_or(current);
                variables.insert(
                    argument_variable(instruction, 2)?.to_string(),
                    i64::from(current >= start && current <= end),
                );
            }
            "CheckDate" => {
                let now = self.source_now().naive_local();
                let start = source_date_or(
                    &source_scanned_string_argument(instruction, 0, false)?,
                    now.date(),
                );
                let end = source_date_or(
                    &source_scanned_string_argument(instruction, 1, false)?,
                    now.date(),
                );
                variables.insert(
                    argument_variable(instruction, 2)?.to_string(),
                    i64::from(now.date() >= start && now.date() <= end),
                );
            }
            "CompDateTime" => {
                let now = self.source_now().naive_local();
                let raw = source_scanned_string_argument(instruction, 0, false)?;
                let then = source_date_time_or(raw.as_str(), now);
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    source_ordering(now.cmp(&then)),
                );
            }
            "DayOfWeek" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.source_now().weekday().number_from_monday()),
                );
            }
            "OnlineTime" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "OnlineTime takes no arguments"
                );
                self.effects.system_messages.push(xlqy3_shared::tr!(
                    "你的总在线时间为：{}小时{}分钟",
                    self.player.online_time_secs / 3_600,
                    (self.player.online_time_secs % 3_600) / 60
                ));
            }
            "SendTaskVar" => {
                let name = argument_variable(instruction, 0)?;
                let value = i32::try_from(*variables.get(name).unwrap_or(&0))
                    .context("SendTaskVar value outside source integer")?;
                self.mutated |= crate::task_state::set_source_var(self.player, name, value)?;
            }
            "SendMsgToSpc" => {
                self.effects
                    .system_messages
                    .push(source_scanned_string_argument(instruction, 0, false)?);
            }
            "SendMsgToWorld" => {
                let format = source_scanned_string_argument(instruction, 0, false)?;
                self.world_actions.push(TaskWorldAction::celebration(
                    format.replacen("%s", &self.script_actor_name, 1),
                ));
            }
            "SendCommand" => {
                if !self.persist_current_time {
                    anyhow::ensure!(
                        instruction.arguments.len() == 2,
                        "client SendCommand requires two source arguments"
                    );
                    let command = source_scanned_string_argument(instruction, 0, false)?;
                    let parameter = source_scanned_string_argument(instruction, 1, false)?;
                    if matches!(command.as_str(), "复活" | "¸´»î") {
                        let method = parameter
                            .parse::<u8>()
                            .context("selected client revive method is not a source byte")?;
                        anyhow::ensure!(
                            matches!(
                                method,
                                crate::death::REVIVE_RETURN_CITY
                                    | crate::death::REVIVE_ONSITE_WEAK
                                    | crate::death::REVIVE_ONSITE_FULL
                            ),
                            "selected client revive method is unsupported"
                        );
                        self.apply_selected_client_revive_command(method)?;
                        return Ok(HostControl::Continue);
                    }
                    anyhow::ensure!(
                        parameter.is_empty(),
                        "selected client panel parameter must be empty"
                    );
                    // The client forwards these to the server's RelivePet /
                    // TamePet (GameMain.cpp:9079-9088), which act on carried pets.
                    let service = match command.as_str() {
                        "复活宠物" | "¸´»î³èÎï" => {
                            crate::pets::services::relive_carried_pets(self.player, self.items)?
                        }
                        "驯服宠物" | "Ñ±·þ³èÎï" => {
                            crate::pets::services::tame_carried_pets(self.player)
                        }
                        _ => anyhow::bail!("unsupported selected client SendCommand '{command}'"),
                    };
                    if service.changed {
                        self.mutated = true;
                        self.effects.inventory_changed = true;
                        self.effects.gold_changed |= service.gold_spent > 0;
                    }
                    self.effects
                        .system_messages
                        .extend(service.messages.into_iter().map(String::from));
                } else {
                    anyhow::ensure!(
                        instruction.arguments.len() == 2,
                        "selected SendCommand requires command and parameter"
                    );
                    let source_command = source_scanned_string_argument(instruction, 0, false)?;
                    let source_parameter = source_scanned_string_argument(instruction, 1, false)?;
                    let (command, parameter) = source_send_command_parameters(&instruction.raw);
                    anyhow::ensure!(
                        command == source_command.as_bytes()[..source_command.len().min(19)],
                        "selected SendCommand command cursor shape changed"
                    );
                    anyhow::ensure!(
                        parameter == source_parameter.as_bytes()[..source_parameter.len().min(19)],
                        "selected SendCommand parameter cursor shape changed"
                    );

                    match source_command.as_str() {
                        "删除任务" => {
                            const VALID_TASK_IDS: [&str; 3] =
                                [xlqy3_shared::tr!("夺取蜂王浆"), "寻找乐谱", "寻找虎骨"];
                            const TRUNCATED_TASK_IDS: [&str; 2] =
                                ["【八仙】贪婪的叛僧", "【八仙】手足情深"];
                            if let Some(task_id) = VALID_TASK_IDS
                                .iter()
                                .copied()
                                .find(|task_id| task_id.as_bytes() == parameter)
                            {
                                self.stage_visible_task_log_deletion(task_id);
                            } else {
                                anyhow::ensure!(
                                    TRUNCATED_TASK_IDS.contains(&source_parameter.as_str())
                                        && source_parameter.as_bytes().len() > 19,
                                    "unsupported selected task-log deletion parameter"
                                );
                                // The 19-byte legacy parameter ends mid-character,
                                // cannot match an INI section, and therefore hides
                                // no task from the selected client.
                            }
                        }
                        "知识问答" => {
                            anyhow::ensure!(
                                source_parameter.is_empty() && parameter.is_empty(),
                                "selected knowledge command requires an empty parameter"
                            );
                            // The selected client has no matching receive branch;
                            // this packet is an exact presentation no-op. It is
                            // kept after the 2026-11-19 quiz removal so held
                            // 百问券 / 开心券 items stay inert instead of failing.
                        }
                        other => bail!("unsupported selected SendCommand '{other}'"),
                    }
                }
            }
            "SendMsgToMap" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "selected SendMsgToMap requires its one malformed source argument"
                );
                let source_argument = source_scanned_string_argument(instruction, 0, false)?;
                let (map_query, message_format) =
                    source_send_msg_to_map_parameters(&instruction.raw);
                let source_bytes = source_argument.as_bytes();
                anyhow::ensure!(
                    source_bytes.len() > 19
                        && map_query == source_bytes[..19]
                        && message_format == b")",
                    "selected SendMsgToMap cursor shape changed"
                );
                // The Windows adapter calls GetParamStr twice even though all
                // ten selected scripts pass one quoted argument. Its 20-byte
                // MapName buffer consumes only the first 19 source bytes; the
                // second scan skips the same argument's closing quote and
                // reads `)` as the format. No loaded source map contains that
                // congratulatory byte prefix, so GetMapByName returns null
                // and the host is an exact silent no-op.
            }
            "MsgLog" => {
                self.world_actions.push(TaskWorldAction::AuditLog {
                    category: source_scanned_string_argument(instruction, 0, false)?,
                    actor: self.script_actor_name.clone(),
                    text: source_scanned_string_argument(instruction, 1, true)?,
                });
            }
            "Sleep" => {
                anyhow::ensure!(
                    !self.persist_current_time,
                    "Sleep is registered only by the selected client VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "Sleep requires one source activation count"
                );
                let ticks = source_scanned_integer_or(instruction, 0, 0).max(1);
                let ticks =
                    u32::try_from(ticks).context("Sleep count outside source timer range")?;
                return Ok(HostControl::Suspend {
                    kind: "Sleep".into(),
                    ticks,
                });
            }
            "AddEffect" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddEffect requires one closed source effect path"
                );
                let source_path = source_scanned_string_argument(instruction, 0, false)?;
                let skill_id = normalized_skill_id(&source_path);
                self.stage_actor_effect(skill_id)?;
            }
            "AddEffectToMap" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddEffectToMap requires one closed source effect path"
                );
                let definition_id =
                    normalized_skill_id(&source_scanned_string_argument(instruction, 0, false)?);
                self.stage_map_presentation(
                    xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect,
                    definition_id,
                )?;
            }
            "SendCommandToMap" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "SendCommandToMap requires command and parameter"
                );
                let command = source_scanned_string_argument(instruction, 0, false)?;
                anyhow::ensure!(
                    command == "天气效果",
                    "unsupported selected map command '{command}'"
                );
                let definition_id =
                    normalized_skill_id(&source_scanned_string_argument(instruction, 1, false)?);
                self.stage_map_presentation(
                    xlqy3_shared::models::MapPresentationKind::WeatherLayer,
                    definition_id,
                )?;
            }
            "AddFirework" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddFirework requires one source integer maximum"
                );
                let maximum = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("AddFirework maximum outside source int range")?
                    .max(1);
                // GmRandom(1, Max) clamps a reversed range to one and selects
                // one inclusive result before SendSpcEffect fans it out.
                let selected = rand::thread_rng().gen_range(1..=maximum);
                self.stage_actor_effect(xlqy3_shared::tr!(fmt "效果/烟花/{selected:03}"))?;
            }
            // Client-runtime fades are intercepted by TaskVm and suspend on a
            // typed private presentation capability. Reaching this host means
            // the selected server runtime, whose two functions are exact
            // zero-argument compatibility no-ops.
            "FadeIn" | "FadeOut" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "{} requires zero source arguments",
                    instruction.host_name
                );
            }
            other => bail!(
                "unimplemented authoritative task host {other} at source line {}",
                instruction.source_line
            ),
        }
        Ok(HostControl::Continue)
    }
}

fn apply_task_item_profile(item: &mut xlqy3_shared::models::ItemSlot, profile: &TaskItemProfile) {
    // AddSpcItem/AddSpcTaskItem copy the server's current cash-shop flag and
    // expiry date before loading item data. Pet initialization then clears
    // only the date; it retains the provenance flag.
    item.cash_shop = profile.cash_shop;
    item.expires_at_day = if item.kind == 8 {
        0
    } else {
        profile.expires_at_day
    };
}

fn argument_name_or_string(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .string()
        .or_else(|| argument.variable())
        .or_else(|| source_quoted_text(&argument.raw))
        .ok_or_else(|| anyhow!("{} argument {} is not a name", instruction.host_name, index))
}

/// `KsScript::GetParamStr` looks for the next quote and does not mind what
/// stands before it: `GetItem(("尸骨",7,$sg)`, `AddTaskLog($"寻找皇宇飞")`.
fn source_quoted_text(raw: &str) -> Option<&str> {
    let (_, text) = raw.split_once('"')?;
    let (text, _) = text.split_once('"')?;
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
fn argument_source_variable_name(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .variable()
        .or_else(|| source_raw_variable_name(&argument.raw))
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} does not contain a source variable",
                instruction.host_name,
                index
            )
        })
}

fn argument_task_log_name(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .string()
        .or_else(|| argument.variable())
        .or_else(|| source_raw_variable_name(&argument.raw))
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} does not contain a task-log name",
                instruction.host_name,
                index
            )
        })
}

/// Match the selected `KsScript::GetVar` boundary for a raw IR argument. The
/// source scans to `$`, then stops at ASCII syntax/whitespace. Non-ASCII task
/// names (including the selected full-width brackets) remain one token.
fn source_raw_variable_name(raw: &str) -> Option<&str> {
    let tail = raw.split_once('$')?.1;
    let end = tail
        .char_indices()
        .find_map(|(index, character)| {
            (character.is_ascii_whitespace()
                || matches!(character, '=' | '!' | '<' | '>' | ',' | '(' | ')'))
            .then_some(index)
        })
        .unwrap_or(tail.len());
    (end > 0).then_some(&tail[..end])
}

/// Shown when a script reaches the removed 知识问答 / 知识竞赛 quiz.
pub(crate) const QUIZ_REMOVED_NOTICE: &str = xlqy3_shared::tr!("知识问答活动已取消");

/// Shown when a player reaches any legacy NPC script that synthesizes/exchanges
/// 神器碎片, 仙器装备, or 神器装备 (藏仙, 多宝道人, 杭州城守将, 武曲星, 唐天极).
pub(crate) const V3_DIVINE_EXCHANGE_REMOVED_NOTICE: &str =
    xlqy3_shared::tr!("旧版碎片与神器兑换已关闭，高阶装备与神器仅通过野外打怪与首领掉落获得");

const REMOVED_V3_DIVINE_EXCHANGE_SCRIPTS: [&str; 36] = [
    // 藏仙 (杭州城 & 江陵府): 60/70 级神器碎片合成神器 & 60→70 级神器提升
    xlqy3_shared::tr!(r"task\宝洞\头盔奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\戒指奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\护手奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\武器奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\衣服奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\鞋子奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\饰品奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70头盔奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70戒指奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70护手奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70武器奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70衣服奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70鞋子奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70饰品奖励.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器装备.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器启缘钻戒.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器完美钻戒.txt"),
    // 多宝道人 (杭州城): 元神+钱合成神器/仙器碎片 & 70 级仙器碎片换 70 级仙器
    xlqy3_shared::tr!(r"task\活动\兑换神器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\兑换70级神器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\兑换70级仙器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\删除\兑换仙器.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙头盔.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙戒指.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙护手.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙武器.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙衣服.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙鞋子.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙饰品.txt"),
    // 杭州城守将: 邪灵元魄换 100 级神器
    xlqy3_shared::tr!(r"task\活动\100神头盔.txt"),
    xlqy3_shared::tr!(r"task\活动\100神戒指.txt"),
    xlqy3_shared::tr!(r"task\活动\100神护手.txt"),
    xlqy3_shared::tr!(r"task\活动\100神武器.txt"),
    xlqy3_shared::tr!(r"task\活动\100神衣服.txt"),
    xlqy3_shared::tr!(r"task\活动\100神鞋子.txt"),
    xlqy3_shared::tr!(r"task\活动\100神饰品.txt"),
    // 武曲星 (90→100 级神器提升)
    xlqy3_shared::tr!(r"task\活动\100级提升.txt"),
];

pub(crate) fn is_removed_v3_divine_exchange_script_id(id: &str) -> bool {
    let norm = id.trim_start_matches('\\');
    REMOVED_V3_DIVINE_EXCHANGE_SCRIPTS
        .iter()
        .any(|blocked| norm.eq_ignore_ascii_case(blocked))
        || norm.eq_ignore_ascii_case(xlqy3_shared::tr!(r"task\活动\去除绑定.txt"))
}

pub(crate) fn is_removed_v3_divine_exchange_script(script: &IrScript) -> bool {
    is_removed_v3_divine_exchange_script_id(&script.id)
}

/// Source hosts that only the removed quiz used (`m_QuestNum`, `m_RightNum`,
/// `m_QuestGame`, the quiz fee/rewards and question issue). Their host
/// implementations were deleted with the quiz.
const REMOVED_QUIZ_HOSTS: [&str; 14] = [
    "SendQuestion",
    "SendQuestionToAll",
    "GetQuestNum",
    "AddQuestNum",
    "SetQuestNum",
    "GetRightNum",
    "SetRightNum",
    "GetQuestGame",
    "SetQuestGame",
    "CheckQuestGold",
    "TakeQuestGold",
    "GiveQuestExp",
    "GiveQuestNumen",
    "GiveQuestGold",
];

/// A server task of the removed quiz: the round, contest round and reward
/// scripts all call at least one quiz-only host. They stay in the selected
/// task IR as source data but are never run.
fn is_removed_quiz_script(script: &IrScript) -> bool {
    script
        .instructions
        .iter()
        .any(|instruction| REMOVED_QUIZ_HOSTS.contains(&instruction.host_name.as_str()))
}

/// Durable 文采 (`m_QuestPoint`), still earned and spent outside the removed
/// quiz (e.g. 文曲星's 文采 exchange and the 元宵灯谜 答题纸).
fn adjust_quest_points(player: &mut PlayerState, delta: i32) -> String {
    player.quest_points = player.quest_points.wrapping_add(delta).clamp(0, 1_000);
    if delta > 0 {
        xlqy3_shared::tr!("增加{}文采，目前总文采：{}", delta, player.quest_points)
    } else if delta < 0 {
        xlqy3_shared::tr!(
            "减少{}文采，目前总文采：{}",
            delta.wrapping_neg(),
            player.quest_points
        )
    } else {
        xlqy3_shared::tr!("目前总文采：{}", player.quest_points)
    }
}

fn argument_variable(instruction: &IrInstruction, index: usize) -> Result<&str> {
    instruction
        .arguments
        .get(index)
        .and_then(IrArgument::variable)
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} is not a variable",
                instruction.host_name,
                index
            )
        })
}

fn argument_integer(
    instruction: &IrInstruction,
    index: usize,
    variables: &HashMap<String, i64>,
) -> Result<i64> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    if let Some(value) = argument.integer() {
        return Ok(value);
    }
    if let Some(variable) = argument.variable() {
        return Ok(*variables.get(variable).unwrap_or(&0));
    }
    bail!(
        "{} argument {} is not numeric",
        instruction.host_name,
        index
    )
}

fn argument_integer_or(
    instruction: &IrInstruction,
    index: usize,
    variables: &HashMap<String, i64>,
    default: i64,
) -> Result<i64> {
    if instruction.arguments.get(index).is_none() {
        return Ok(default);
    }
    argument_integer(instruction, index, variables)
}

/// `GmFuncSetTaskVar` / `GmFuncSetTaskLog` (GameFunc.cpp:1407-1459) read
/// `GetParamVar` then `GetParamInt` from one cursor: the variable name ends
/// at the first non-`IsChar` byte and the integer scan skips to the next
/// digit. The selected `SetTaskVar($爱财如命==7)` (爱财如命一.txt:10-11)
/// therefore writes 7, which the IR keeps as a single raw argument.
fn source_task_value_arguments(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<(String, i64)> {
    if let Some(name) = instruction.arguments.first().and_then(IrArgument::variable) {
        return Ok((
            name.to_string(),
            argument_integer(instruction, 1, variables)?,
        ));
    }
    let raw = match instruction.arguments.as_slice() {
        [argument] if argument.kind == "raw" => argument.raw.as_str(),
        _ => bail!("{} argument 0 is not a variable", instruction.host_name),
    };
    let (_, after_sign) = raw.split_once('$').ok_or_else(|| {
        anyhow!(
            "{} raw argument has no source variable",
            instruction.host_name
        )
    })?;
    let is_source_char =
        |value: char| value.is_ascii_alphanumeric() || !value.is_ascii() || "\\./".contains(value);
    let name: String = after_sign
        .chars()
        .take_while(|value| is_source_char(*value))
        .collect();
    anyhow::ensure!(
        !name.is_empty(),
        "{} raw argument has an empty source variable",
        instruction.host_name
    );
    let numeric: String = after_sign[name.len()..]
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    Ok((name, numeric.parse::<i64>().unwrap_or(0)))
}

/// Replay `KsScript::GetParamInt`: skip bytes until the first ASCII digit or
/// sign, copy the consecutive digit/sign run, then use StrToIntDef(..., 0).
/// This intentionally treats quoted decimal text as numeric source input.
fn source_scanned_integer_or(instruction: &IrInstruction, index: usize, default: i64) -> i64 {
    let Some(argument) = instruction.arguments.get(index) else {
        return default;
    };
    let numeric: String = argument
        .raw
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    numeric.parse::<i64>().unwrap_or(0)
}

fn source_use_item_value(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<i64> {
    if instruction
        .arguments
        .first()
        .is_some_and(|argument| argument.integer().is_some() || argument.variable().is_some())
    {
        return argument_integer(instruction, 0, variables);
    }

    // The selected `优质树苗` source uses full-width punctuation and passes a
    // stray string before the value. `KsScript::GetParamInt` scans forward to
    // the first signed decimal sequence, so retain that observable typo.
    let after_open = instruction
        .raw
        .split_once('(')
        .map(|(_, value)| value)
        .unwrap_or(instruction.raw.as_str());
    let numeric: String = after_open
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    Ok(numeric.parse::<i64>().unwrap_or(0))
}

fn source_string_argument(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    if let Some(value) = argument.string() {
        // The selected scanner stops at the closing quote even when a source
        // typo omits the following comma (for example `"铜镜"1`). The IR
        // retains that slice as `malformed-string`; recover only the exact
        // quoted prefix that the Windows `GetStr` routine consumes.
        return Ok(value.split('"').next().unwrap_or(value));
    }
    source_quoted_text(&argument.raw).ok_or_else(|| {
        anyhow!(
            "{} argument {} is not a source string",
            instruction.host_name,
            index
        )
    })
}

/// Replay consecutive selected-client `KmScript::GetParamStr` calls against
/// one shared CP936 cursor. A capped field advances one byte even if that byte
/// is still inside the quoted source field, matching `KmScript::GetStr`.
fn source_capped_strings(
    instruction: &IrInstruction,
    parameter_sizes: &[usize],
) -> Result<Vec<String>> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(&instruction.raw);
    anyhow::ensure!(
        !had_errors,
        "{} source line is not representable in CP936",
        instruction.host_name
    );
    let bytes = encoded.as_ref();
    let mut position = instruction
        .raw
        .find('(')
        .map(|index| {
            let (prefix, _, _) = encoding_rs::GBK.encode(&instruction.raw[..=index]);
            prefix.len()
        })
        .unwrap_or(0);
    let mut values = Vec::with_capacity(parameter_sizes.len());
    for parameter_size in parameter_sizes {
        anyhow::ensure!(
            *parameter_size > 1,
            "source string buffer must retain payload and NUL"
        );
        while position < bytes.len() && bytes[position] != b'"' {
            position += 1;
        }
        if position >= bytes.len() {
            values.push(String::new());
            continue;
        }
        position += 1;
        let start = position;
        let mut remaining = parameter_size - 1;
        while position < bytes.len() && bytes[position] != b'"' {
            position += 1;
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
        // A cap can cut the final double-byte character in half (欧冶子's
        // "60级装备升级至70级装备" keeps 18 bytes plus the lead byte of 装).
        // The Windows label is display-only and GetChoice returns the row
        // index, so drop only that dangling lead byte instead of aborting.
        let field = &bytes[start..position];
        let value = encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(field)
            .or_else(|| {
                let (_, prefix) = field.split_last()?;
                encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(prefix)
            })
            .ok_or_else(|| anyhow!("{} capped source field split CP936", instruction.host_name))?;
        values.push(value.into_owned());
        position = position.saturating_add(1);
    }
    Ok(values)
}

fn source_choice_table_rows(
    script_id: &str,
    source_line: u32,
    sequence: u64,
    rows: &[[String; 3]],
) -> Vec<ChoiceTableRow> {
    rows.iter()
        .enumerate()
        .map(|(index, columns)| ChoiceTableRow {
            id: format!(
                "source-choice-table-row:{script_id}:{source_line}:{sequence}:{}",
                index + 1
            ),
            source_ordinal: i64::try_from(index + 1).expect("source table choice ordinal fits i64"),
            columns: columns.clone(),
        })
        .collect()
}

/// Replay the selected `GetParamStr` cursor behavior for the section/key pair
/// used by Get/Add/Set/DelTaskValue. Six shipped calls omit both quote pairs;
/// the first scan reaches NUL, so every later parameter scan also yields its
/// default rather than consuming the independently-tokenized IR arguments.
fn source_task_value_key(instruction: &IrInstruction) -> Result<(String, String, bool)> {
    let Some(section_argument) = instruction.arguments.first() else {
        bail!("{} section argument is missing", instruction.host_name);
    };
    let section = if section_argument.string().is_some() {
        source_string_argument(instruction, 0)?.to_string()
    } else if section_argument.kind == "raw" {
        return Ok((String::new(), String::new(), true));
    } else {
        bail!(
            "{} section argument is not a source string",
            instruction.host_name
        );
    };

    let Some(key_argument) = instruction.arguments.get(1) else {
        bail!("{} key argument is missing", instruction.host_name);
    };
    let key = if key_argument.string().is_some() {
        source_string_argument(instruction, 1)?.to_string()
    } else if key_argument.kind == "raw" {
        return Ok((section, String::new(), true));
    } else {
        bail!(
            "{} key argument is not a source string",
            instruction.host_name
        );
    };
    Ok((section, key, false))
}

fn source_scanned_string_argument(
    instruction: &IrInstruction,
    index: usize,
    missing_is_empty: bool,
) -> Result<String> {
    let Some(argument) = instruction.arguments.get(index) else {
        if missing_is_empty {
            return Ok(String::new());
        }
        bail!("{} argument {} is missing", instruction.host_name, index);
    };
    if let Some(value) = argument.string() {
        return Ok(value.split('"').next().unwrap_or(value).to_string());
    }
    // `KsScript::GetStr` scans forward for an opening quote. The selected
    // unquoted message typos therefore reach NUL and return an empty buffer;
    // they do not send the raw token retained by the IR diagnostic.
    if argument.kind == "raw" {
        return Ok(String::new());
    }
    bail!(
        "{} argument {} is not a source string",
        instruction.host_name,
        index
    )
}

/// Replay the two byte-oriented `GetParamStr` calls in the selected
/// `GmFuncSendMsgToMap`. The source script is UTF-8 and the legacy scanner
/// operates on its raw bytes, so the 19-byte map buffer may end mid-character.
fn source_send_msg_to_map_parameters(raw: &str) -> (Vec<u8>, Vec<u8>) {
    fn scan(raw: &[u8], cursor: &mut usize, maximum: usize) -> Vec<u8> {
        while *cursor < raw.len() && raw[*cursor] != b'"' {
            *cursor += 1;
        }
        if *cursor < raw.len() {
            *cursor += 1;
        }
        let start = *cursor;
        let mut copied = 0usize;
        while *cursor < raw.len() && raw[*cursor] != b'"' && copied < maximum {
            *cursor += 1;
            copied += 1;
        }
        let value = raw[start..start + copied].to_vec();
        if *cursor < raw.len() && raw[*cursor] == b'"' {
            *cursor += 1;
        }
        value
    }

    let bytes = raw.as_bytes();
    let mut cursor = 0usize;
    let map_query = scan(bytes, &mut cursor, 19);
    let message_format = scan(bytes, &mut cursor, 79);
    (map_query, message_format)
}

/// Replay the two `GetParamStr(..., 20)` calls in the selected server
/// `GmFuncSendCommand`. Both buffers copy at most 19 raw UTF-8 source bytes
/// from one shared cursor, so a long Chinese parameter can end mid-codepoint.
fn source_send_command_parameters(raw: &str) -> (Vec<u8>, Vec<u8>) {
    fn scan(raw: &[u8], cursor: &mut usize) -> Vec<u8> {
        while *cursor < raw.len() && raw[*cursor] != b'"' {
            *cursor += 1;
        }
        if *cursor < raw.len() {
            *cursor += 1;
        }
        let start = *cursor;
        let mut copied = 0usize;
        while *cursor < raw.len() && raw[*cursor] != b'"' && copied < 19 {
            *cursor += 1;
            copied += 1;
        }
        let value = raw[start..start + copied].to_vec();
        if *cursor < raw.len() && raw[*cursor] == b'"' {
            *cursor += 1;
        }
        value
    }

    let bytes = raw.as_bytes();
    let mut cursor = 0usize;
    let command = scan(bytes, &mut cursor);
    let parameter = scan(bytes, &mut cursor);
    (command, parameter)
}

/// `GetNpcNum` first scans a quoted string and then a `$` variable from the
/// same cursor. Six shipped 七夕 calls omit the quotes, so the first scan
/// reaches NUL and the second scan also yields the empty variable name. The
/// independently tokenized `$cy` must not receive the result.
fn source_near_npc_arguments(instruction: &IrInstruction) -> Result<(String, String)> {
    if instruction
        .arguments
        .first()
        .is_some_and(|argument| argument.kind == "raw")
    {
        return Ok((String::new(), String::new()));
    }
    Ok((
        source_scanned_string_argument(instruction, 0, false)?,
        argument_variable(instruction, 1)?.to_string(),
    ))
}

const SOURCE_DAY_NANOS: u64 = 86_400_000_000_000;

fn source_clock_value(raw: &str) -> Option<u64> {
    let mut parts = raw.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    let second = parts.next().map_or(Some(0), |value| value.parse().ok())?;
    if parts.next().is_some() || minute > 59 || second > 59 {
        return None;
    }
    if hour == 24 {
        return (minute == 0 && second == 0).then_some(SOURCE_DAY_NANOS);
    }
    if hour > 23 {
        return None;
    }
    Some(u64::from(hour * 3_600 + minute * 60 + second) * 1_000_000_000)
}

fn source_time_value(time: chrono::NaiveTime) -> u64 {
    u64::from(time.num_seconds_from_midnight()) * 1_000_000_000 + u64::from(time.nanosecond())
}

fn source_time(raw: &str) -> Option<chrono::NaiveTime> {
    let mut parts = raw.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    let second = parts.next().map_or(Some(0), |value| value.parse().ok())?;
    if parts.next().is_some() {
        return None;
    }
    chrono::NaiveTime::from_hms_opt(hour, minute, second)
}

fn source_date_or(raw: &str, fallback: chrono::NaiveDate) -> chrono::NaiveDate {
    source_date(raw).unwrap_or(fallback)
}

fn source_date(raw: &str) -> Option<chrono::NaiveDate> {
    let mut parts = raw.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    chrono::NaiveDate::from_ymd_opt(year, month, day)
}

fn source_date_time_or(raw: &str, fallback: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    let parsed = if let Some((date, time)) = raw.split_once(' ') {
        source_date(date).zip(source_time(time))
    } else {
        source_date(raw).map(|date| (date, chrono::NaiveTime::MIN))
    };
    parsed.map_or(fallback, |(date, time)| date.and_time(time))
}

fn source_ordering(ordering: std::cmp::Ordering) -> i64 {
    match ordering {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

fn source_datetime_string(value: chrono::NaiveDateTime) -> String {
    // The selected scripts immediately feed this value back into the same
    // Delphi parser. A stable source-compatible local representation avoids
    // depending on the host OS locale while retaining second precision.
    value.format("%Y-%-m-%-d %-H:%M:%S").to_string()
}

fn source_elapsed_seconds(now: chrono::NaiveDateTime, raw: &str) -> i64 {
    let then = source_date_time_or(raw, now);
    let seconds = now.signed_duration_since(then).num_seconds();
    if seconds == i64::MIN {
        i64::MAX
    } else {
        seconds.abs()
    }
}

fn source_strcmp(left: &str, right: &str) -> Result<i64> {
    let (left, _, left_errors) = encoding_rs::GBK.encode(left);
    let (right, _, right_errors) = encoding_rs::GBK.encode(right);
    anyhow::ensure!(
        !left_errors && !right_errors,
        "CompString input is not representable in source CP936"
    );
    let maximum = left.len().max(right.len());
    for index in 0..=maximum {
        let lhs = left.get(index).copied().unwrap_or(0);
        let rhs = right.get(index).copied().unwrap_or(0);
        if lhs != rhs {
            return Ok(i64::from(lhs) - i64::from(rhs));
        }
    }
    Ok(0)
}

fn validate_source_input(value: &str, max_bytes: u16) -> Result<()> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(value);
    anyhow::ensure!(!had_errors, "source input is not representable in CP936");
    anyhow::ensure!(
        encoded.len() <= usize::from(max_bytes),
        "source input exceeds the {max_bytes}-byte CP936 limit"
    );
    Ok(())
}

/// Exact selected-server `IsValidName` byte classes used by the client
/// `SetTaskStr` -> `任务变量` command.
///
/// The browser input boundary already guarantees CP936 representation and the
/// source byte limit. This second command boundary is intentionally narrower:
/// ASCII letters/digits or GB2312 ideograph pairs B0A1..F7FE, excluding D7FC.
pub(crate) fn source_valid_task_string_value(value: &str) -> bool {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(value);
    if had_errors {
        return false;
    }
    let bytes = encoded.as_ref();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() {
            index += 1;
            continue;
        }
        let Some(&trail) = bytes.get(index + 1) else {
            return false;
        };
        if !(0xb0..=0xf7).contains(&byte)
            || !(0xa1..=0xfe).contains(&trail)
            || (byte == 0xd7 && trail == 0xfc)
        {
            return false;
        }
        index += 2;
    }
    true
}

fn source_group_name_error(
    name: &str,
    player: &PlayerState,
    online: Option<&crate::world::SourceConnectionSnapshot>,
) -> Option<String> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(name);
    let bytes = encoded.len();
    if bytes < 4 {
        return Some(xlqy3_shared::tr!("帮派名称太短").into());
    }
    if bytes > 10 {
        return Some(xlqy3_shared::tr!("帮派名称太长").into());
    }
    if !player.guild_name.is_empty() {
        return Some(xlqy3_shared::tr!("你已经在帮派里了").into());
    }
    // The source abuse-list term check is dropped for guild names, as for
    // character names (user decisions S10 and 2026-11-17).
    if had_errors || !source_valid_task_string_value(name) {
        return Some(xlqy3_shared::tr!("帮派名称不合法").into());
    }
    if online.is_some_and(|snapshot| snapshot.guilds.contains_key(name)) {
        return Some(xlqy3_shared::tr!("帮派名称已经存在").into());
    }
    None
}

/// Apply the selected `BuyItemAward(exp,numen,gold)` arithmetic after the
/// cash-shop producer has staged `m_KillNum`. The source wrapper clears the
/// continuation before awarding, so an attempt cannot be replayed.
pub(crate) fn apply_source_buy_item_award(
    player: &mut PlayerState,
    exp: i32,
    numen: i32,
    gold: i32,
) -> bool {
    let units = player.source_cash_award_units;
    player.source_cash_award_units = 0;
    if units == 0 {
        return false;
    }
    let exp_value = exp.wrapping_mul(units);
    let numen_value = numen.wrapping_mul(units);
    let gold_value = gold.wrapping_mul(units);
    let before_exp = player.exp;
    let before_numen = player.numen;
    let before_gold = player.gold;
    let (leveled_up, _) = xlqy3_shared::formulas::add_exp(player, i64::from(exp_value));
    player.numen = player.numen.saturating_add(numen_value).max(0);
    crate::gold::add_gold(&mut player.gold, i128::from(gold_value));
    before_exp != player.exp
        || before_numen != player.numen
        || before_gold != player.gold
        || leveled_up
}

fn first_source_map_npc_anchor(
    map: &crate::world::MapInstance,
    display_name: &str,
) -> Option<(u16, u16)> {
    use xlqy3_shared::models::EntityKind;

    map.npcs
        .iter()
        .find(|npc| {
            npc.owner_name.is_empty()
                && !matches!(
                    npc.entity_kind,
                    EntityKind::Player | EntityKind::Pet | EntityKind::Summon
                )
                && npc.template.name == display_name
        })
        .map(|npc| (npc.x, npc.y))
}

fn source_get_item_arguments(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<(String, u64, String)> {
    let name = source_string_argument(instruction, 0)?.to_string();
    // `KsScript::GetParamVar` (KsScript.cpp:596-616) scans forward to the
    // first `$` without regard to quotes, so the selected
    // `GetItem("封印的元神",1,"$fyys")` (千里江陵.txt:5, 曲径通幽.txt:3)
    // still writes `$fyys`. The client `KmScript::GetVar` scans the same way.
    let target = instruction
        .arguments
        .iter()
        .rev()
        .find_map(|argument| {
            argument.variable().or_else(|| {
                let text = match argument.kind.as_str() {
                    "string" => argument.string()?,
                    // `GetItem("金河图",1"$jht")` in 王难姑.txt.
                    "raw" => argument.raw.trim_end_matches('"'),
                    _ => return None,
                };
                let (_, name) = text.split_once('$')?;
                (!name.is_empty()).then_some(name)
            })
        })
        .ok_or_else(|| anyhow!("GetItem has no result variable"))?
        .to_string();
    let minimum = if instruction.arguments.len() >= 3 {
        if instruction.arguments[1].string().is_some() {
            // `KsScript::GetParamInt` does not mind the quotes of
            // `GetItem("破碗","1",$tmp)`, nor does the client's scanner.
            source_scanned_integer_or(instruction, 1, 0)
        } else {
            argument_integer(instruction, 1, variables)?
        }
    } else {
        // `KsScript::GetParamInt` scans forward from the closing quote and
        // therefore accepts the selected `GetItem("铜镜"1,$铜镜)` typo.
        let Some(first_quote) = instruction.raw.find('"') else {
            bail!("GetItem source has no opening quote");
        };
        let remainder = &instruction.raw[first_quote + 1..];
        let Some(second_quote) = remainder.find('"') else {
            bail!("GetItem source has no closing quote");
        };
        let after = &remainder[second_quote + 1..];
        let numeric: String = after
            .chars()
            .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
            .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
            .collect();
        numeric.parse::<i64>().unwrap_or(0)
    };
    Ok((name, u64::try_from(minimum.max(0))?, target))
}

fn normalized_skill_id(source: &str) -> String {
    let normalized = source.trim().replace('\\', "/");
    let normalized = normalized.trim_start_matches('/');
    let normalized = normalized
        .strip_prefix("Skill/")
        .or_else(|| normalized.strip_prefix("skill/"))
        .unwrap_or(normalized);
    normalized
        .strip_suffix(".txt")
        .or_else(|| normalized.strip_suffix(".TXT"))
        .unwrap_or(normalized)
        .to_string()
}

/// Authenticated server adapter for source host commands.
pub trait TaskIrHost {
    fn invoke(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl>;

    /// Single-player desktop: true when the authoritative party roster gives
    /// the script actor no teammate, so source team-size entry gates are
    /// resolved for a solo player (see `solo_team_gate`). Hosts without an
    /// authoritative roster keep the source behaviour.
    fn actor_without_teammates(&self) -> bool {
        false
    }

    /// What a `GetItem` finds, when there is more of it in the 百宝囊 or
    /// behind the item lock.
    fn found(&self, _asks: &IrInstruction, _variables: &SourceVarList) -> Option<carried::Found> {
        None
    }

    /// One more line for the player, behind what the script told him.
    fn tell(&mut self, _line: String) {}
}

/// Selected `KsVarList`: every script variable is one text cell.
///
/// `SetInteger` stores `itoa(value)`, `GetInteger` returns `atoi(text)` and
/// `SetString`/`GetString` use the same cell (KsVarList.cpp:12-75). The
/// integer view dereferences as a map so integer hosts read `atoi(text)`; a
/// text write (InputValue, GetChoiceName, GetCurrTime, ...) therefore also
/// changes what `If $X`, `SendTaskVar` and every integer host observe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceVarList {
    integers: HashMap<String, i64>,
    texts: HashMap<String, String>,
}

impl std::ops::Deref for SourceVarList {
    type Target = HashMap<String, i64>;

    fn deref(&self) -> &Self::Target {
        &self.integers
    }
}

impl SourceVarList {
    /// Rebuild a list from its canonical text cells.
    pub fn from_texts(texts: HashMap<String, String>) -> Self {
        let integers = texts
            .iter()
            .map(|(name, text)| (name.clone(), i64::from(source_atoi(text))))
            .collect();
        Self { integers, texts }
    }

    /// `KsVarList::SetInteger`.
    pub fn insert(&mut self, name: String, value: i64) -> Option<i64> {
        self.texts.insert(name.clone(), value.to_string());
        self.integers.insert(name, value)
    }

    /// `KsVarList::SetString`.
    pub fn insert_text(&mut self, name: String, text: String) -> Option<String> {
        self.integers
            .insert(name.clone(), i64::from(source_atoi(&text)));
        self.texts.insert(name, text)
    }

    /// `KsVarList::GetString` without materializing the default node.
    pub fn text(&self, name: &str) -> Option<&String> {
        self.texts.get(name)
    }

    pub fn remove(&mut self, name: &str) -> Option<i64> {
        self.texts.remove(name);
        self.integers.remove(name)
    }

    pub fn texts(&self) -> &HashMap<String, String> {
        &self.texts
    }

    pub fn integers(&self) -> &HashMap<String, i64> {
        &self.integers
    }
}

/// Borland `atoi`, as used by `KsVarList::GetInteger`: optional leading
/// white space and sign, then decimal digits up to the first non-digit, with
/// 32-bit wrapping arithmetic. Text without a numeric prefix is zero.
pub(crate) fn source_atoi(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && matches!(bytes[index], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
    {
        index += 1;
    }
    let mut negative = false;
    if index < bytes.len() && matches!(bytes[index], b'+' | b'-') {
        negative = bytes[index] == b'-';
        index += 1;
    }
    let mut value = 0i32;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        value = value
            .wrapping_mul(10)
            .wrapping_add(i32::from(bytes[index] - b'0'));
        index += 1;
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

#[derive(Clone)]
pub struct TaskVm {
    script: IrScript,
    pc: usize,
    call_stack: Vec<usize>,
    variables: SourceVarList,
    /// Windows `KmDialog::m_ItemSel`: connection-local, initially zero, and
    /// retained after the compact Select closes and GetSelection reads it.
    compact_selection: i64,
    waiting_compact_choices: Vec<IrChoice>,
    table_choice_ordinal: i64,
    table_choice_name: String,
    table_choice_ready: bool,
    waiting_table_rows: Vec<ChoiceTableRow>,
    waiting_input: bool,
    pending_input: Option<String>,
    legacy_choice_title: String,
    legacy_choice_rows: Vec<[String; 3]>,
    legacy_choice_node_id: String,
    legacy_choice_source_line: u32,
    legacy_choice_sequence: u64,
    /// Whether this script may resolve team-size gates for a solo player:
    /// it reads `GetTeamNum` and never needs a concrete teammate.
    solo_team_gates_allowed: bool,
    /// Variables currently holding a solo actor's `GetTeamNum` result.
    solo_team_count_variables: HashSet<String>,
    refusals: carried::Refusals,
    /// The next line of the talk, before the script goes on.
    says_next: Option<DialogueYield>,
}

impl TaskVm {
    pub fn new(script: &IrScript) -> Result<Self> {
        let script = source_loaded_program(script);
        let solo_team_gates_allowed = solo_team_gate::script_allows_solo_team_gates(&script);
        // KsScript::RunProc scans for the entry Proc and silently does nothing
        // when it is absent (including when it lies after a truncating line).
        let pc = match script.procedure_indices.get(&script.entry_procedure) {
            Some(entry) => entry + 1,
            None => {
                tracing::warn!(
                    script = %script.virtual_path,
                    procedure = %script.entry_procedure,
                    "KsScript: entry procedure is not loaded; script does nothing"
                );
                script.instructions.len()
            }
        };
        Ok(Self {
            script,
            pc,
            call_stack: Vec::new(),
            variables: SourceVarList::default(),
            compact_selection: 0,
            waiting_compact_choices: Vec::new(),
            table_choice_ordinal: 0,
            table_choice_name: String::new(),
            table_choice_ready: false,
            waiting_table_rows: Vec::new(),
            waiting_input: false,
            pending_input: None,
            legacy_choice_title: String::new(),
            legacy_choice_rows: Vec::new(),
            legacy_choice_node_id: String::new(),
            legacy_choice_source_line: 0,
            legacy_choice_sequence: 0,
            solo_team_gates_allowed,
            solo_team_count_variables: HashSet::new(),
            refusals: carried::Refusals::default(),
            says_next: None,
        })
    }

    /// Integer (`atoi`) view of the script variable list.
    pub fn variables(&self) -> &HashMap<String, i64> {
        self.variables.integers()
    }

    /// Text cells of the script variable list.
    pub fn string_variables(&self) -> &HashMap<String, String> {
        self.variables.texts()
    }

    pub fn variable_list(&self) -> &SourceVarList {
        &self.variables
    }

    pub fn variable_list_mut(&mut self) -> &mut SourceVarList {
        &mut self.variables
    }

    /// Single-player desktop: resolve the current `If` for a solo actor when
    /// it is a source team-size gate over a solo `GetTeamNum` result.
    fn solo_team_gate(&self, taken: bool) -> Option<solo_team_gate::SoloTeamGate> {
        if self.solo_team_count_variables.is_empty() {
            return None;
        }
        let instruction = self.script.instructions.get(self.pc)?;
        [&instruction.left, &instruction.right]
            .into_iter()
            .filter(|operand| operand.kind == "variable")
            .filter(|operand| self.solo_team_count_variables.contains(&operand.name))
            .find_map(|operand| {
                solo_team_gate::resolve(&self.script.instructions, self.pc, &operand.name, taken)
            })
    }

    /// `KsScript::StopRun`: the loaded program no longer runs.
    fn stop(&mut self) {
        self.call_stack.clear();
        self.pc = self.script.instructions.len();
    }

    pub fn compact_selection(&self) -> i64 {
        self.compact_selection
    }

    pub fn set_compact_selection(&mut self, selection: i64) {
        self.compact_selection = selection;
    }

    pub fn resume_choice(&mut self, choice_id: &str) -> Result<()> {
        let selected = self
            .waiting_compact_choices
            .iter()
            .find(|choice| choice.id == choice_id)
            .cloned()
            .ok_or_else(|| anyhow!("choice ID is not valid for the pending source prompt"))?;
        self.compact_selection = selected.source_ordinal;
        self.waiting_compact_choices.clear();
        Ok(())
    }

    pub fn resume_table_choice(&mut self, choice_id: Option<&str>) -> Result<()> {
        anyhow::ensure!(
            !self.waiting_table_rows.is_empty(),
            "source table choice is not waiting for a result"
        );
        if let Some(choice_id) = choice_id {
            let selected = self
                .waiting_table_rows
                .iter()
                .find(|row| row.id == choice_id)
                .cloned()
                .ok_or_else(|| anyhow!("choice ID is not valid for the pending source table"))?;
            self.table_choice_ordinal = selected.source_ordinal;
            self.table_choice_name = selected.columns[0].clone();
        } else {
            self.table_choice_ordinal = 0;
            self.table_choice_name.clear();
        }
        self.table_choice_ready = true;
        self.waiting_table_rows.clear();
        Ok(())
    }

    pub fn resume_input(&mut self, value: String) -> Result<()> {
        anyhow::ensure!(
            self.waiting_input && self.pending_input.is_none(),
            "source input is not waiting for a submitted value"
        );
        self.waiting_input = false;
        self.pending_input = Some(value);
        Ok(())
    }

    pub fn run_until_yield<H: TaskIrHost>(&mut self, host: &mut H) -> Result<VmYield> {
        if !self.waiting_compact_choices.is_empty() {
            bail!("source prompt requires a validated choice before resume");
        }
        if !self.waiting_table_rows.is_empty() {
            bail!("source table choice requires a validated result before resume");
        }
        if self.waiting_input {
            bail!("source input requires a validated value before resume");
        }
        if let Some(line) = self.says_next.take() {
            return Ok(VmYield::Dialogue(line));
        }
        loop {
            let Some(instruction) = self.script.instructions.get(self.pc) else {
                return Ok(VmYield::Complete);
            };
            match instruction.op.as_str() {
                "proc" | "label" | "comment" => self.pc += 1,
                "end_if" => {
                    self.refusals.branch_ends();
                    self.pc += 1;
                }
                "let" => {
                    let target = operand_variable(&instruction.target)?;
                    let value = operand_value(&instruction.value, &self.variables)?;
                    self.solo_team_count_variables.remove(target);
                    self.refusals.forget(target);
                    self.variables.insert(target.to_string(), value);
                    self.pc += 1;
                }
                "if" => {
                    let mut taken = if source_if::needs_raw_replay(instruction) {
                        // Replay the Windows scanners on the raw line(s); see
                        // task_ir/source_if.rs for the KsScript / KmScript cites.
                        let client = self.script.runtime == "client";
                        let replayed =
                            source_if::replay(&self.script.instructions, self.pc, client)?;
                        let value = |operand: &source_if::RawIfOperand| match operand {
                            source_if::RawIfOperand::Absent => 0,
                            source_if::RawIfOperand::Integer(value) => *value,
                            source_if::RawIfOperand::Variable(name) => {
                                *self.variables.get(name).unwrap_or(&0)
                            }
                        };
                        compare(
                            value(&replayed.left),
                            value(&replayed.right),
                            replayed.operator,
                        )?
                    } else {
                        let left = operand_value(&instruction.left, &self.variables)?;
                        let right = operand_value(&instruction.right, &self.variables)?;
                        compare(left, right, &instruction.operator.normalized)?
                    };
                    if let Some(gate) = self.solo_team_gate(taken) {
                        tracing::debug!(
                            script = %self.script.virtual_path,
                            line = instruction.source_line,
                            ?gate,
                            "single-player: solo actor passes source team-size gate"
                        );
                        taken = matches!(gate, solo_team_gate::SoloTeamGate::PositiveGranted);
                    }
                    if taken {
                        self.refusals.branch(instruction);
                        self.pc += 1;
                    } else if let Some(end_if) = instruction
                        .jump_target
                        .or_else(|| matching_end_if(&self.script.instructions, self.pc))
                    {
                        // KsScript::DoIf resumes at the EndIf node itself,
                        // which the interpreter then steps over.
                        self.pc = end_if + 1;
                    } else {
                        // KsScript.cpp:172-174 logs and runs the next line.
                        tracing::warn!(
                            script = %self.script.virtual_path,
                            line = instruction.source_line,
                            "KsScript::No Matched EndIf"
                        );
                        self.pc += 1;
                    }
                }
                "call" => {
                    let target = operand_text(&instruction.target);
                    if let Some(destination) = self.script.procedure_indices.get(target).copied() {
                        self.call_stack.push(self.pc + 1);
                        self.pc = destination + 1;
                    } else {
                        // KsScript.cpp:266 logs and runs the next line.
                        tracing::warn!(
                            script = %self.script.virtual_path,
                            line = instruction.source_line,
                            procedure = %target,
                            "KsScript::No Matched Proc"
                        );
                        self.pc += 1;
                    }
                }
                "goto" => {
                    let target = operand_text(&instruction.target);
                    if let Some(destination) = self.script.label_indices.get(target).copied() {
                        self.pc = destination + 1;
                    } else {
                        // KsScript.cpp:214 logs and runs the next line.
                        tracing::warn!(
                            script = %self.script.virtual_path,
                            line = instruction.source_line,
                            label = %target,
                            "KsScript::No Matched Goto Label"
                        );
                        self.pc += 1;
                    }
                }
                "return" => {
                    // KsScript::DoReturn moves to the next EndProc node, which
                    // then pops the call stack. Without a later EndProc it
                    // logs and runs the next line (KsScript.cpp:229-230).
                    self.refusals.branch_ends();
                    if let Some(end_proc) = self.script.instructions[self.pc + 1..]
                        .iter()
                        .position(|candidate| candidate.op == "end_proc")
                    {
                        self.pc += 1 + end_proc;
                    } else {
                        tracing::warn!(
                            script = %self.script.virtual_path,
                            line = instruction.source_line,
                            "KsScript::No Matched EndProc"
                        );
                        self.pc += 1;
                    }
                }
                "end_proc" => {
                    if let Some(destination) = self.call_stack.pop() {
                        self.pc = destination;
                    } else {
                        return Ok(VmYield::Complete);
                    }
                }
                "dialogue" => {
                    self.pc += 1;
                    let line = DialogueYield {
                        node_id: instruction.id.clone(),
                        speaker: instruction.speaker.clone(),
                        portrait: instruction.portrait.clone(),
                        text: couple_consent::spoken(&instruction.text, &self.variables),
                        source_line: instruction.source_line,
                    };
                    self.says_next = self.refusals.line().map(|text| DialogueYield {
                        node_id: format!("{}/waiting", line.node_id),
                        // The source speaker/portrait sentinel for the player.
                        speaker: xlqy3_shared::tr!("主角").into(),
                        portrait: xlqy3_shared::tr!("主角").into(),
                        text,
                        source_line: 0,
                    });
                    return Ok(VmYield::Dialogue(line));
                }
                "choice_prompt" => {
                    self.waiting_compact_choices = instruction.choices.clone();
                    self.pc += 1;
                    return Ok(VmYield::Choice(ChoiceYield {
                        node_id: instruction.id.clone(),
                        speaker: instruction.speaker.clone(),
                        portrait: instruction.portrait.clone(),
                        text: instruction.text.clone(),
                        choices: instruction.choices.clone(),
                        source_line: instruction.source_line,
                    }));
                }
                "read_choice" => {
                    let target = operand_variable(&instruction.target)?;
                    self.solo_team_count_variables.remove(target);
                    self.variables
                        .insert(target.to_string(), self.compact_selection);
                    self.pc += 1;
                }
                "script_handoff" => {
                    self.pc += 1;
                    return Ok(VmYield::Handoff(HandoffYield {
                        command: instruction.host_name.clone(),
                        target_runtime: instruction.target_runtime.clone(),
                        target: operand_text(&instruction.target).to_string(),
                        normalized_target: instruction.normalized_target.clone(),
                        resolution: instruction.resolution.clone(),
                        source_line: instruction.source_line,
                    }));
                }
                "host_call" => {
                    if !self.solo_team_count_variables.is_empty() {
                        // Any host may overwrite a variable argument; the
                        // solo marker then no longer describes its value.
                        for argument in &instruction.arguments {
                            if let Some(name) = argument.variable() {
                                self.solo_team_count_variables.remove(name);
                            }
                        }
                    }
                    if self.script.runtime == "client"
                        && matches!(instruction.host_name.as_str(), "FadeIn" | "FadeOut")
                    {
                        anyhow::ensure!(
                            instruction.arguments.is_empty(),
                            "{} requires zero source arguments",
                            instruction.host_name
                        );
                        let target_level = if instruction.host_name == "FadeIn" {
                            SOURCE_SCREEN_FADE_MAX_LEVEL
                        } else {
                            0
                        };
                        self.pc += 1;
                        return Ok(VmYield::ScreenFade {
                            target_level,
                            source_line: instruction.source_line,
                        });
                    }
                    match instruction.host_name.as_str() {
                        "ChoiceTitle" => {
                            self.legacy_choice_title =
                                source_capped_strings(instruction, &[50])?[0].clone();
                            self.legacy_choice_rows.clear();
                            self.pc += 1;
                            continue;
                        }
                        "AddChoice" => {
                            let columns = source_capped_strings(instruction, &[20, 20, 20])?;
                            self.legacy_choice_rows.push([
                                columns[0].clone(),
                                columns[1].clone(),
                                columns[2].clone(),
                            ]);
                            self.pc += 1;
                            continue;
                        }
                        "ShowChoice" => {
                            self.legacy_choice_sequence = self
                                .legacy_choice_sequence
                                .checked_add(1)
                                .ok_or_else(|| anyhow!("source table choice sequence overflow"))?;
                            self.legacy_choice_node_id = format!(
                                "source-choice-table:{}:{}:{}",
                                self.script.id,
                                instruction.source_line,
                                self.legacy_choice_sequence,
                            );
                            self.legacy_choice_source_line = instruction.source_line;
                            let rows = source_choice_table_rows(
                                &self.script.id,
                                instruction.source_line,
                                self.legacy_choice_sequence,
                                &self.legacy_choice_rows,
                            );
                            self.table_choice_ready = false;
                            self.pc += 1;
                            return Ok(VmYield::ChoiceTableShown(ChoiceTableYield {
                                node_id: self.legacy_choice_node_id.clone(),
                                title: self.legacy_choice_title.clone(),
                                rows,
                                source_line: instruction.source_line,
                            }));
                        }
                        "GetChoice" => {
                            if !self.table_choice_ready {
                                anyhow::ensure!(
                                    !self.legacy_choice_node_id.is_empty(),
                                    "GetChoice has no shown source table"
                                );
                                let rows = source_choice_table_rows(
                                    &self.script.id,
                                    self.legacy_choice_source_line,
                                    self.legacy_choice_sequence,
                                    &self.legacy_choice_rows,
                                );
                                self.waiting_table_rows = rows.clone();
                                return Ok(VmYield::ChoiceTableWait(ChoiceTableYield {
                                    node_id: self.legacy_choice_node_id.clone(),
                                    title: self.legacy_choice_title.clone(),
                                    rows,
                                    source_line: instruction.source_line,
                                }));
                            }
                            let target = argument_variable(instruction, 0)?;
                            self.variables
                                .insert(target.to_string(), self.table_choice_ordinal);
                            self.pc += 1;
                            continue;
                        }
                        "GetChoiceName" => {
                            if !self.table_choice_ready {
                                anyhow::ensure!(
                                    !self.legacy_choice_node_id.is_empty(),
                                    "GetChoiceName has no shown source table"
                                );
                                let rows = source_choice_table_rows(
                                    &self.script.id,
                                    self.legacy_choice_source_line,
                                    self.legacy_choice_sequence,
                                    &self.legacy_choice_rows,
                                );
                                self.waiting_table_rows = rows.clone();
                                return Ok(VmYield::ChoiceTableWait(ChoiceTableYield {
                                    node_id: self.legacy_choice_node_id.clone(),
                                    title: self.legacy_choice_title.clone(),
                                    rows,
                                    source_line: instruction.source_line,
                                }));
                            }
                            let target = argument_variable(instruction, 0)?;
                            self.variables
                                .insert_text(target.to_string(), self.table_choice_name.clone());
                            self.pc += 1;
                            continue;
                        }
                        "InputValue" | "InputPassword" => {
                            let title = source_scanned_string_argument(instruction, 0, false)?;
                            let password = instruction.host_name == "InputPassword";
                            let max_bytes = if password {
                                16
                            } else {
                                argument_integer_or(instruction, 1, &self.variables, 9)?
                            };
                            let max_bytes = u16::try_from(max_bytes)
                                .context("source input maximum length outside source word")?;
                            anyhow::ensure!(
                                max_bytes > 0,
                                "source input maximum length must be positive"
                            );
                            self.waiting_input = true;
                            self.pc += 1;
                            return Ok(VmYield::Input(InputYield {
                                node_id: format!(
                                    "source-input:{}:{}",
                                    self.script.id, instruction.source_line
                                ),
                                title,
                                max_bytes,
                                password,
                                source_line: instruction.source_line,
                            }));
                        }
                        "GetInput" => {
                            let target = argument_variable(instruction, 0)?;
                            let value = self
                                .pending_input
                                .take()
                                .ok_or_else(|| anyhow!("GetInput has no validated source input"))?;
                            self.variables.insert_text(target.to_string(), value);
                            self.pc += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let found = (instruction.host_name == "GetItem")
                        .then(|| host.found(instruction, &self.variables))
                        .flatten();
                    let control = host.invoke(instruction, &mut self.variables)?;
                    self.refusals.called(instruction, found);
                    if instruction.host_name == "SendMsgToSpc" {
                        if let Some(line) = self.refusals.line() {
                            host.tell(line);
                        }
                    }
                    if self.solo_team_gates_allowed
                        && solo_team_gate::is_get_team_num(instruction)
                        && host.actor_without_teammates()
                    {
                        let target = argument_variable(instruction, 0)?;
                        self.solo_team_count_variables.insert(target.to_string());
                    }
                    self.pc += 1;
                    match control {
                        HostControl::Continue => {}
                        HostControl::Suspend { kind, ticks } => {
                            return Ok(VmYield::HostSuspended {
                                kind,
                                ticks,
                                source_line: instruction.source_line,
                            });
                        }
                    }
                }
                "unsupported" => {
                    if self.script.source_vm_parse_status == "source-vm-truncated"
                        && self.script.source_vm_first_invalid_line == Some(instruction.source_line)
                    {
                        // KsScript::Parse logs this line, stops building the
                        // linked instruction list, and still executes the
                        // already parsed prefix. Reaching the diagnostic in IR
                        // is therefore the source program's natural end.
                        return Ok(VmYield::Complete);
                    }
                    bail!(
                        "unsupported source instruction {} at {}:{} ({})",
                        instruction.token,
                        self.script.virtual_path,
                        instruction.source_line,
                        instruction.reason
                    );
                }
                other => bail!(
                    "unknown task IR operation {other} at {}:{}",
                    self.script.virtual_path,
                    instruction.source_line
                ),
            }
        }
    }
}

fn operand_text(operand: &IrOperand) -> &str {
    if !operand.name.is_empty() {
        &operand.name
    } else {
        &operand.raw
    }
}

fn operand_variable(operand: &IrOperand) -> Result<&str> {
    if operand.kind == "variable" && !operand.name.is_empty() {
        Ok(&operand.name)
    } else {
        bail!("source instruction is missing a variable target")
    }
}

fn operand_value(operand: &IrOperand, variables: &SourceVarList) -> Result<i64> {
    match operand.kind.as_str() {
        "integer" => Ok(operand.value),
        "variable" => Ok(*variables.get(&operand.name).unwrap_or(&0)),
        _ => bail!("invalid source operand {}", operand.raw),
    }
}

fn compare(left: i64, right: i64, operator: &str) -> Result<bool> {
    Ok(match operator {
        "==" => left == right,
        "!=" => left != right,
        ">=" => left >= right,
        "<=" => left <= right,
        ">" => left > right,
        "<" => left < right,
        _ => bail!("unsupported normalized source operator {operator}"),
    })
}

/// KsScript::DoIf's forward EndIf scan over the loaded program only.
fn matching_end_if(instructions: &[IrInstruction], start: usize) -> Option<usize> {
    let mut nested = 0usize;
    for (index, instruction) in instructions.iter().enumerate().skip(start + 1) {
        match instruction.op.as_str() {
            "if" => nested += 1,
            "end_if" if nested == 0 => return Some(index),
            "end_if" => nested -= 1,
            _ => {}
        }
    }
    None
}

/// The program `KsScript::Load` actually builds from one compiled source.
///
/// KsScript::Parse (KsScript.cpp:300-302) logs the first line no parser
/// accepts and returns, so that line and every later line are never linked
/// into `m_StrList`. The compiled IR keeps those rows (marked unreachable) for
/// diagnostics; the VM must not see them, otherwise an unmatched `If` would
/// jump to an EndIf that the original never loaded and run its body.
fn source_loaded_program(script: &IrScript) -> IrScript {
    let Some(first_invalid_line) = script
        .source_vm_first_invalid_line
        .filter(|_| script.source_vm_parse_status == "source-vm-truncated")
    else {
        return script.clone();
    };
    let end = script
        .instructions
        .iter()
        .position(|instruction| instruction.source_line >= first_invalid_line)
        .unwrap_or(script.instructions.len());
    let mut loaded = script.clone();
    loaded.instructions.truncate(end);
    loaded.procedure_indices.retain(|_, index| *index < end);
    loaded.label_indices.retain(|_, index| *index < end);
    loaded
}

#[cfg(test)]
mod tests;
