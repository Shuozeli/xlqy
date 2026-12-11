//! Source-backed NPC death-script catalogue and deterministic server VM.
//!
//! The selected Windows server executes `KsScript` after ordinary/task drops
//! for every highest-damage contributor.  Conversion keeps its flat
//! instruction stream so malformed block scans and call/return order remain
//! observable without trusting generated JavaScript or Lua.

use anyhow::{ensure, Context, Result};
use chrono::{Datelike, Local, TimeZone, Timelike};
use rand::Rng;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use xlqy3_shared::formulas::add_exp;
use xlqy3_shared::models::{PlayerState, S2cMsg};

/// One system line a death script queues for a player, in script order.
///
/// Items a script gives are not lines here: `GiveItem` records a source item
/// receipt, and the owner session prints its RecvSpcGetItem line when it
/// drains receipts, exactly once wherever the item lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScriptLine {
    /// `SendMsgToSpc` text.
    System(String),
}

impl ScriptLine {
    pub(crate) fn into_message(self) -> S2cMsg {
        match self {
            Self::System(text) => xlqy3_shared::chat_channel::system_text(text),
        }
    }
}

const SOURCE_VM_STEP_LIMIT: usize = 20_000;

const SUPPORTED_HOST_COMMANDS: &[&str] = &[
    "AddExp",
    "AddExpToTeam",
    "AddFame",
    "AddFlagTime",
    "AddItemToGroup",
    "AddMapNpc",
    "AddNpc",
    "AddNumen",
    "CheckTime",
    "CountTempVar",
    "DayOfWeek",
    "DelTaskLog",
    "GetClassLevel",
    "GetFlagTime",
    "GetItem",
    "GetKillNum",
    "GetLevel",
    "GetSpcGroup",
    "GetTaskLog",
    "GetTaskValue",
    "GetTeamNum",
    "GiveItem",
    "GiveItemToAll",
    "MsgLog",
    "Random",
    "SendMsgToSpc",
    "SendMsgToWorld",
    "SetItemDate",
    "SetItemFlag",
    "SetTaskLog",
    "SetTaskValue",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceScriptState {
    /// Selected server `GmScript->m_VarList`: one process-wide text table
    /// (`KsVarList`, `itoa`/`atoi`) shared by NPC death scripts and every
    /// server-runtime task VM. It is never cleared by `KsScript::Load`.
    variables: HashMap<String, String>,
    reward_log: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceScriptItem {
    pub name: String,
    pub quantity: u16,
    pub bound: bool,
    /// Source global `m_IbItemFlag`; ITEM-002 persists it on the item instance.
    pub ib_flag: i32,
    /// Source `m_ItemDate`; ITEM-002 persists the resolved expiry day.
    pub expires_after_days: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourcePlayerOperation {
    AddExp(i64),
    AddNumen(i32),
    AddFame(i32),
    AddFlagTime {
        flag: i32,
        seconds: i32,
    },
    GiveItem(SourceScriptItem),
    SetTaskVar {
        key: String,
        value: i32,
    },
    SetTaskValue {
        section: String,
        key: String,
        value: i32,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceMutationApplication {
    pub leveled_up: bool,
    pub added_items: Vec<SourceScriptItem>,
}

pub(crate) fn apply_player_operations(
    player: &mut PlayerState,
    operations: &[SourcePlayerOperation],
    items: &crate::items::ItemCatalogue,
    today: i32,
) -> SourceMutationApplication {
    let mut applied = SourceMutationApplication::default();
    for operation in operations {
        match operation {
            SourcePlayerOperation::AddExp(value) => {
                let (leveled, _) = add_exp(player, *value);
                applied.leveled_up |= leveled;
            }
            SourcePlayerOperation::AddNumen(value) => {
                player.progress.numen = player.progress.numen.saturating_add(*value).max(0);
            }
            SourcePlayerOperation::AddFame(value) => {
                player.standing.fame = player.standing.fame.saturating_add(*value).max(0);
            }
            SourcePlayerOperation::AddFlagTime { flag, seconds } => {
                // The converter validates every selected script host/index;
                // fail closed if a future unvalidated script reaches here.
                crate::source_flags::add(player, i64::from(*flag), i64::from(*seconds))
                    .expect("validated source death-script flag operation");
            }
            SourcePlayerOperation::GiveItem(item) => {
                let granted =
                    items
                        .new_source_slot(&item.name, item.quantity)
                        .ok()
                        .map(|mut slot| {
                            slot.bound = item.bound;
                            slot.cash_shop = item.ib_flag != 0;
                            if slot.kind != 8 && item.expires_after_days > 0 {
                                slot.expires_at_day = today.saturating_add(item.expires_after_days);
                            }
                            slot
                        });
                if granted.is_some_and(|slot| {
                    crate::inventory::receive_source_item(&mut player.inventory, items, slot)
                        .is_ok()
                }) {
                    applied.added_items.push(item.clone());
                }
            }
            SourcePlayerOperation::SetTaskVar { key, value } => {
                player.quests.task_vars.insert(key.clone(), *value);
            }
            SourcePlayerOperation::SetTaskValue {
                section,
                key,
                value,
            } => {
                crate::task_state::set_source_value(player, section, key, *value)
                    .expect("validated source death-script task-value mutation");
            }
        }
    }
    applied
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceSpawnLocation {
    AroundPlayer { map_id: String, x: u16, y: u16 },
    RandomMap { map_id: String },
    FixedMap { map_id: String, x: u16, y: u16 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceSpawnIntent {
    pub npc_name: String,
    pub count: u32,
    pub location: SourceSpawnLocation,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SourceDeathOutcome {
    pub operations: HashMap<String, Vec<SourcePlayerOperation>>,
    /// System lines for one player, in script order: `SendMsgToSpc` text and
    /// the tagged item-receipt line of each item a script gives.
    pub direct_messages: HashMap<String, Vec<ScriptLine>>,
    pub world_messages: Vec<String>,
    pub spawns: Vec<SourceSpawnIntent>,
    pub logs: Vec<(String, String, String)>,
    pub runtime_errors: Vec<String>,
}

impl SourceDeathOutcome {
    pub fn merge(&mut self, other: Self) {
        for (player, operations) in other.operations {
            self.operations
                .entry(player)
                .or_default()
                .extend(operations);
        }
        for (player, messages) in other.direct_messages {
            self.direct_messages
                .entry(player)
                .or_default()
                .extend(messages);
        }
        self.world_messages.extend(other.world_messages);
        self.spawns.extend(other.spawns);
        self.logs.extend(other.logs);
        self.runtime_errors.extend(other.runtime_errors);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceScriptClock {
    /// Delphi `DayOfTheWeek`: Monday=1 through Sunday=7.
    pub weekday: u32,
    pub seconds_since_midnight: u32,
}

impl SourceScriptClock {
    pub fn local_now() -> Self {
        let now = Local::now();
        Self {
            weekday: now.weekday().number_from_monday(),
            seconds_since_midnight: now.num_seconds_from_midnight(),
        }
    }

    pub fn from_unix_ms(unix_ms: u64) -> Self {
        let unix_ms = i64::try_from(unix_ms).unwrap_or(i64::MAX);
        let now = Local
            .timestamp_millis_opt(unix_ms)
            .single()
            .unwrap_or_else(Local::now);
        Self {
            weekday: now.weekday().number_from_monday(),
            seconds_since_midnight: now.num_seconds_from_midnight(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SourceScriptEnvironment {
    pub party_members: Vec<String>,
    pub online_names: Vec<String>,
    pub guild_name: Option<String>,
    pub guild_members: Vec<String>,
    pub clock: Option<SourceScriptClock>,
    /// Remake rule: the kill happened on a permanently open treasure-cave
    /// map (`world::source_activity_minute::always_open`), so every
    /// `CheckTime` reports "inside the window".
    pub time_windows_always_open: bool,
}

#[derive(Debug, Deserialize)]
struct SourceDeathRoot {
    schema_version: u32,
    summary: SourceDeathSummary,
    supported_host_commands: Vec<String>,
    scripts: Vec<SourceScript>,
}

#[derive(Debug, Deserialize)]
struct SourceDeathSummary {
    unique_reference_count: usize,
    resolved_script_count: usize,
    missing_script_count: usize,
    parse_error_count: usize,
    host_command_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
struct SourceScript {
    requested_path: String,
    #[serde(default)]
    requested_aliases: Vec<String>,
    resolved: bool,
    parse_errors: Vec<serde_json::Value>,
    instructions: Vec<SourceInstruction>,
}

#[derive(Debug, Clone, Deserialize)]
struct SourceInstruction {
    source_line: usize,
    #[serde(rename = "raw")]
    _raw: String,
    #[serde(flatten)]
    kind: SourceInstructionKind,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum SourceInstructionKind {
    Proc {
        name: String,
    },
    EndProc,
    Call {
        name: String,
    },
    Let {
        variable: String,
        value: i32,
    },
    If {
        left: SourceOperand,
        operator: String,
        right: SourceOperand,
    },
    EndIf,
    Goto {
        name: String,
    },
    Label {
        name: String,
    },
    Return,
    Comment,
    Function {
        name: String,
        args: Vec<SourceArgument>,
    },
}

#[derive(Debug, Clone, Deserialize)]
struct SourceOperand {
    kind: String,
    value: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
struct SourceArgument {
    kind: String,
    value: serde_json::Value,
}

#[derive(Debug, Default)]
pub(crate) struct SourceDeathScriptCatalogue {
    scripts: HashMap<String, SourceScript>,
    state: SourceScriptState,
    resolved_count: usize,
    missing_count: usize,
}

impl SourceDeathScriptCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join("monsters/source_death_scripts.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read source death scripts from {}", path.display()))?;
        let root: SourceDeathRoot = serde_json::from_str(&raw)
            .with_context(|| format!("parse source death scripts from {}", path.display()))?;
        ensure!(
            root.schema_version == 1,
            "unsupported source death-script schema"
        );
        ensure!(
            root.summary.parse_error_count == 0,
            "source death scripts contain parse errors"
        );
        let expected: Vec<String> = SUPPORTED_HOST_COMMANDS
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        ensure!(
            root.supported_host_commands == expected,
            "death-script host registry mismatch"
        );
        ensure!(
            root.summary.host_command_count == SUPPORTED_HOST_COMMANDS.len(),
            "death-script host command count mismatch"
        );
        ensure!(
            root.summary.unique_reference_count == root.scripts.len(),
            "death-script reference count mismatch"
        );

        let mut scripts = HashMap::new();
        for script in root.scripts {
            ensure!(
                script.parse_errors.is_empty(),
                "parsed death script retains errors"
            );
            let mut aliases = script.requested_aliases.clone();
            aliases.push(script.requested_path.clone());
            for alias in aliases {
                let key = normalize_script_path(&alias);
                if let Some(previous) = scripts.insert(key, script.clone()) {
                    ensure!(
                        previous.requested_path == script.requested_path,
                        "conflicting death-script alias"
                    );
                }
            }
        }
        ensure!(
            root.summary.resolved_script_count + root.summary.missing_script_count
                == root.summary.unique_reference_count,
            "death-script resolution summary mismatch"
        );
        Ok(Self {
            scripts,
            state: SourceScriptState::default(),
            resolved_count: root.summary.resolved_script_count,
            missing_count: root.summary.missing_script_count,
        })
    }

    pub fn resolved_count(&self) -> usize {
        self.resolved_count
    }

    pub fn missing_count(&self) -> usize {
        self.missing_count
    }

    #[cfg(test)]
    pub fn is_resolved(&self, path: &str) -> bool {
        self.scripts
            .get(&normalize_script_path(path))
            .is_some_and(|script| script.resolved)
    }

    /// Every NPC display name a death script can spawn (`AddNpc`,
    /// `AddMapNpc`), read exactly as the runtime host reads it.
    #[cfg(test)]
    pub(crate) fn spawned_npc_names(&self) -> std::collections::BTreeSet<String> {
        self.scripts
            .values()
            .flat_map(|script| &script.instructions)
            .filter_map(|instruction| match &instruction.kind {
                SourceInstructionKind::Function { name, args } if name == "AddNpc" => {
                    Some(string_arg(args, 0))
                }
                SourceInstructionKind::Function { name, args } if name == "AddMapNpc" => {
                    Some(string_arg(args, 1))
                }
                _ => None,
            })
            .filter(|name| !name.is_empty())
            .collect()
    }

    pub fn snapshot_state(&self) -> SourceScriptState {
        self.state.clone()
    }

    pub fn restore_state(&mut self, state: SourceScriptState) {
        self.state = state;
    }

    /// The process-wide selected server script variable table. Server-runtime
    /// task VMs load it before each activation and store it back afterwards,
    /// so a `RunTask` callee, a later server script and an NPC death script
    /// all observe the same `m_VarList` the Windows server kept in one
    /// `KsScript` instance.
    pub(crate) fn source_variables(&self) -> &HashMap<String, String> {
        &self.state.variables
    }

    pub(crate) fn source_variables_mut(&mut self) -> &mut HashMap<String, String> {
        &mut self.state.variables
    }

    /// Selected `TMainForm::AddTaskLog` duplicate-reward key. The Windows
    /// list is process-wide and shared by ordinary task and NPC death scripts.
    pub(crate) fn record_task_reward(
        &mut self,
        player_name: &str,
        task_name: &str,
        exp: i32,
        numen: i32,
        gold: i32,
        fame: i32,
    ) -> bool {
        let key =
            format!("{player_name}\u{0}{task_name}\u{0}{exp}\u{0}{numen}\u{0}{gold}\u{0}{fame}");
        self.state.reward_log.insert(key)
    }

    /// Source `ClearTaskLog` removes every global reward node whose serialized
    /// name contains the current character name (`strstr`, not prefix match).
    pub(crate) fn clear_task_rewards_for_player(&mut self, player_name: &str) -> bool {
        let before = self.state.reward_log.len();
        self.state
            .reward_log
            .retain(|record| !record.contains(player_name));
        self.state.reward_log.len() != before
    }

    /// Source global timer clears the process-wide list every 86,400 ticks.
    pub(crate) fn clear_task_rewards(&mut self) {
        self.state.reward_log.clear();
    }

    #[cfg(test)]
    pub(crate) fn task_reward_count(&self) -> usize {
        self.state.reward_log.len()
    }

    pub fn execute(
        &mut self,
        script_path: &str,
        npc_name: &str,
        owner_name: &str,
        players: &mut HashMap<String, PlayerState>,
        environment: &SourceScriptEnvironment,
        items: &crate::items::ItemCatalogue,
        today: i32,
        rng: &mut impl Rng,
    ) -> SourceDeathOutcome {
        let Some(script) = self
            .scripts
            .get(&normalize_script_path(script_path))
            .cloned()
        else {
            return SourceDeathOutcome::default();
        };
        if !script.resolved {
            return SourceDeathOutcome::default();
        }
        self.state
            .variables
            .insert(npc_name.to_string(), "1".into());
        let mut runtime = SourceRuntime {
            catalogue: self,
            script: &script,
            owner_name,
            players,
            environment,
            items,
            today,
            rng,
            outcome: SourceDeathOutcome::default(),
            add_task_log: true,
            task_name: source_task_name(&script.requested_path),
            format_name: owner_name.to_string(),
            active_group: None,
            item_days: 0,
            item_flag: 0,
        };
        runtime.run();
        runtime
            .catalogue
            .state
            .variables
            .insert(npc_name.to_string(), "0".into());
        runtime.outcome
    }
}

/// INTENTIONAL DIVERGENCE FROM THE ORIGINAL (user decision, 2026-11-15).
///
/// The original `Task/宝洞/七星洞白怪死亡脚本.txt` only grants 魔魄 inside
/// `CheckTime("20:00","22:00")` / `CheckTime("13:00","14:00")`. The user asked
/// for the 七星洞二层 regular white monsters (暗翼蝠王/冥毒魅儿/魔龙蜕/幽冥火蟾精)
/// to grant 魔魄 at all times, so every `CheckTime` inside exactly this script
/// reports "inside the window". The converted source instructions in
/// `data/monsters/source_death_scripts.json` stay byte-for-byte original, and
/// everything else the script does (`GetClassLevel < 4`, `GiveItem("魔魄",1,0)`)
/// is unchanged. No other script (bosses, green monsters, 花雨洞二层
/// `白怪死亡脚本.txt`, ...) is affected by this list; the later always-open
/// treasure-cave rule (user decision 2026-11-19,
/// [`SourceScriptEnvironment::time_windows_always_open`]) opens every
/// `CheckTime` of a kill on 七星洞二层/花雨洞二层 while the event calendar
/// flags them `always_open`.
const ALWAYS_OPEN_TIME_WINDOW_DEATH_SCRIPTS: &[&str] = &[r"\Task\宝洞\七星洞白怪死亡脚本.txt"];

fn death_script_time_window_always_open(script_path: &str) -> bool {
    let normalized = normalize_script_path(script_path);
    ALWAYS_OPEN_TIME_WINDOW_DEATH_SCRIPTS
        .iter()
        .any(|path| normalize_script_path(path) == normalized)
}

fn normalize_script_path(path: &str) -> String {
    path.trim()
        .replace('/', "\\")
        .trim_start_matches('\\')
        .to_lowercase()
}

fn source_task_name(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let file = normalized.rsplit('/').next().unwrap_or(&normalized);
    file.strip_suffix(".txt")
        .or_else(|| file.strip_suffix(".TXT"))
        .unwrap_or(file)
        .to_string()
}

fn task_log_key(name: &str) -> String {
    format!("task_{name}")
}

struct SourceRuntime<'a, R> {
    catalogue: &'a mut SourceDeathScriptCatalogue,
    script: &'a SourceScript,
    owner_name: &'a str,
    players: &'a mut HashMap<String, PlayerState>,
    environment: &'a SourceScriptEnvironment,
    items: &'a crate::items::ItemCatalogue,
    today: i32,
    rng: &'a mut R,
    outcome: SourceDeathOutcome,
    add_task_log: bool,
    task_name: String,
    format_name: String,
    active_group: Option<String>,
    item_days: i32,
    item_flag: i32,
}

impl<R: Rng> SourceRuntime<'_, R> {
    fn run(&mut self) {
        let Some(mut pc) = self.find_proc("Main") else {
            return;
        };
        let mut calls = Vec::new();
        let mut steps = 0_usize;
        while pc < self.script.instructions.len() && steps < SOURCE_VM_STEP_LIMIT {
            steps += 1;
            let instruction = &self.script.instructions[pc];
            match &instruction.kind {
                SourceInstructionKind::Proc { .. }
                | SourceInstructionKind::EndIf
                | SourceInstructionKind::Label { .. }
                | SourceInstructionKind::Comment => pc += 1,
                SourceInstructionKind::EndProc => match calls.pop() {
                    Some(next) => pc = next,
                    None => break,
                },
                SourceInstructionKind::Call { name } => match self.find_proc(name) {
                    Some(target) => {
                        calls.push(pc + 1);
                        pc = target;
                    }
                    None => pc += 1,
                },
                SourceInstructionKind::Let { variable, value } => {
                    self.set_var(variable, *value);
                    pc += 1;
                }
                SourceInstructionKind::If {
                    left,
                    operator,
                    right,
                } => {
                    if compare(self.operand(left), operator, self.operand(right)) {
                        pc += 1;
                    } else {
                        pc = self.false_if_target(pc).unwrap_or(pc + 1);
                    }
                }
                SourceInstructionKind::Goto { name } => {
                    pc = self.find_label(name).unwrap_or(pc + 1);
                }
                SourceInstructionKind::Return => {
                    pc = self.find_end_proc(pc).unwrap_or(pc + 1);
                }
                SourceInstructionKind::Function { name, args } => {
                    self.host(name, args, instruction.source_line);
                    pc += 1;
                }
            }
        }
        if steps >= SOURCE_VM_STEP_LIMIT {
            self.outcome.runtime_errors.push(format!(
                "{} exceeded {} VM steps",
                self.script.requested_path, SOURCE_VM_STEP_LIMIT
            ));
        }
    }

    fn find_proc(&self, name: &str) -> Option<usize> {
        self.script.instructions.iter().position(|instruction| {
            matches!(&instruction.kind, SourceInstructionKind::Proc { name: candidate } if candidate == name)
        })
    }

    fn find_label(&self, name: &str) -> Option<usize> {
        self.script.instructions.iter().position(|instruction| {
            matches!(&instruction.kind, SourceInstructionKind::Label { name: candidate } if candidate == name)
        })
    }

    fn find_end_proc(&self, pc: usize) -> Option<usize> {
        self.script.instructions[pc + 1..]
            .iter()
            .position(|instruction| matches!(instruction.kind, SourceInstructionKind::EndProc))
            .map(|offset| pc + 1 + offset)
    }

    fn false_if_target(&self, pc: usize) -> Option<usize> {
        let mut nested = 0_usize;
        for (index, instruction) in self.script.instructions.iter().enumerate().skip(pc + 1) {
            match instruction.kind {
                SourceInstructionKind::If { .. } => nested += 1,
                SourceInstructionKind::EndIf if nested == 0 => return Some(index),
                SourceInstructionKind::EndIf => nested -= 1,
                _ => {}
            }
        }
        None
    }

    fn operand(&self, operand: &SourceOperand) -> i32 {
        if operand.kind == "var" {
            operand.value.as_str().map_or(0, |name| self.get_var(name))
        } else {
            operand.value.as_i64().unwrap_or(0) as i32
        }
    }

    fn get_var(&self, name: &str) -> i32 {
        self.catalogue
            .state
            .variables
            .get(name)
            .map_or(0, |text| crate::task_ir::source_atoi(text))
    }

    fn set_var(&mut self, name: &str, value: i32) {
        self.catalogue
            .state
            .variables
            .insert(name.to_string(), value.to_string());
    }

    fn owner(&self) -> Option<&PlayerState> {
        self.players.get(self.owner_name)
    }

    fn emit(&mut self, target: &str, operation: SourcePlayerOperation) {
        let Some(player) = self.players.get_mut(target) else {
            return;
        };
        let applied = apply_player_operations(
            player,
            std::slice::from_ref(&operation),
            self.items,
            self.today,
        );
        if matches!(operation, SourcePlayerOperation::GiveItem(_)) && applied.added_items.is_empty()
        {
            return;
        }
        self.outcome
            .operations
            .entry(target.to_string())
            .or_default()
            .push(operation);
    }

    fn add_task_reward(&mut self, exp: i32, numen: i32, fame: i32) -> bool {
        if !self.add_task_log {
            return true;
        }
        self.catalogue
            .record_task_reward(&self.format_name, &self.task_name, exp, numen, 0, fame)
    }

    fn item(&self, name: String, quantity: i32, bound: i32) -> SourceScriptItem {
        SourceScriptItem {
            name,
            quantity: quantity.max(0).min(i32::from(u16::MAX)) as u16,
            bound: bound != 0,
            ib_flag: self.item_flag,
            expires_after_days: self.item_days,
        }
    }

    fn host(&mut self, name: &str, args: &[SourceArgument], source_line: usize) {
        match name {
            "AddExp" => {
                let value = int_arg(args, 0);
                if self.add_task_reward(value, 0, 0) {
                    self.emit(
                        self.owner_name,
                        SourcePlayerOperation::AddExp(i64::from(value)),
                    );
                }
            }
            "AddNumen" => {
                let value = int_arg(args, 0);
                if self.add_task_reward(0, value, 0) {
                    self.emit(self.owner_name, SourcePlayerOperation::AddNumen(value));
                }
            }
            "AddFame" => {
                let value = int_arg(args, 0);
                if self.add_task_reward(0, 0, value) {
                    self.emit(self.owner_name, SourcePlayerOperation::AddFame(value));
                }
            }
            "GiveItem" => {
                let item = self.item(string_arg(args, 0), int_arg(args, 1), int_arg(args, 2));
                self.emit(self.owner_name, SourcePlayerOperation::GiveItem(item));
            }
            "Random" => {
                let maximum = int_arg(args, 1).max(1);
                let value = self.rng.gen_range(1..=maximum);
                self.set_var(var_arg(args, 0), value);
            }
            "GetTeamNum" => {
                let count = if self.environment.party_members.is_empty() {
                    0
                } else {
                    self.environment.party_members.len() as i32
                };
                self.set_var(var_arg(args, 0), count);
            }
            "AddExpToTeam" => {
                let value = i64::from(int_arg(args, 0));
                let owner_map = self
                    .owner()
                    .map(|player| player.location.map.clone())
                    .unwrap_or_default();
                for target in self.environment.party_members.clone() {
                    let eligible = self.players.get(&target).is_some_and(|player| {
                        player.location.map == owner_map && !player.actor.dead
                    });
                    if eligible {
                        self.emit(&target, SourcePlayerOperation::AddExp(value));
                    }
                }
            }
            "DelTaskLog" => {
                if self.task_name == var_arg(args, 0) {
                    self.add_task_log = false;
                }
            }
            "CheckTime" => {
                if self.environment.time_windows_always_open
                    || death_script_time_window_always_open(&self.script.requested_path)
                {
                    self.set_var(var_arg(args, 2), 1);
                    return;
                }
                let clock = self
                    .environment
                    .clock
                    .unwrap_or_else(SourceScriptClock::local_now);
                let start =
                    parse_source_time(&string_arg(args, 0)).unwrap_or(clock.seconds_since_midnight);
                let end =
                    parse_source_time(&string_arg(args, 1)).unwrap_or(clock.seconds_since_midnight);
                self.set_var(
                    var_arg(args, 2),
                    i32::from(
                        clock.seconds_since_midnight >= start
                            && clock.seconds_since_midnight <= end,
                    ),
                );
            }
            "SetItemDate" => self.item_days = int_arg(args, 0),
            "SetItemFlag" => self.item_flag = int_arg(args, 0),
            "SendMsgToWorld" => {
                self.outcome.world_messages.push(format_source_message(
                    &string_arg(args, 0),
                    &self.format_name,
                ));
            }
            "SendMsgToSpc" => {
                self.outcome
                    .direct_messages
                    .entry(self.owner_name.to_string())
                    .or_default()
                    .push(ScriptLine::System(string_arg(args, 0)));
            }
            "MsgLog" => self.outcome.logs.push((
                string_arg(args, 0),
                self.format_name.clone(),
                string_arg(args, 1),
            )),
            "GetClassLevel" => {
                let value = self
                    .owner()
                    .map_or(0, |player| player.profile.asc_class as i32);
                self.set_var(var_arg(args, 0), value);
            }
            "GetLevel" => {
                let value = self
                    .owner()
                    .map_or(0, |player| i32::from(player.progress.level));
                self.set_var(var_arg(args, 0), value);
            }
            "GetTaskLog" => {
                let name = var_arg(args, 0);
                let value = self
                    .owner()
                    .and_then(|player| player.quests.task_vars.get(&task_log_key(name)))
                    .copied()
                    .unwrap_or(0);
                self.set_var(name, value);
            }
            "SetTaskLog" => {
                let name = var_arg(args, 0);
                self.emit(
                    self.owner_name,
                    SourcePlayerOperation::SetTaskVar {
                        key: task_log_key(name),
                        value: int_arg(args, 1),
                    },
                );
            }
            "GetItem" => {
                let item_name = string_arg(args, 0);
                let needed = int_arg(args, 1).max(0) as u16;
                let value = self.owner().map_or(0, |player| {
                    player
                        .inventory
                        .source_ordered_bag_indices()
                        .into_iter()
                        .find_map(|index| {
                            player.inventory.bag[index].as_ref().and_then(|item| {
                                (item.name == item_name && item.quantity >= needed)
                                    .then_some(i32::from(item.quantity))
                            })
                        })
                        .unwrap_or(0)
                });
                self.set_var(var_arg(args, 2), value);
            }
            "AddFlagTime" => {
                self.emit(
                    self.owner_name,
                    SourcePlayerOperation::AddFlagTime {
                        flag: int_arg(args, 0),
                        seconds: int_arg(args, 1),
                    },
                );
            }
            "GetFlagTime" => {
                let value = self
                    .owner()
                    .and_then(|player| {
                        crate::source_flags::get(player, i64::from(int_arg(args, 0))).ok()
                    })
                    .unwrap_or(0);
                self.set_var(var_arg(args, 1), value);
            }
            "CountTempVar" => {
                let variable = var_arg(args, 0);
                let value = self
                    .get_var(variable)
                    .saturating_add(int_arg(args, 1))
                    .max(0);
                self.set_var(variable, value);
            }
            "DayOfWeek" => {
                let clock = self
                    .environment
                    .clock
                    .unwrap_or_else(SourceScriptClock::local_now);
                self.set_var(var_arg(args, 0), clock.weekday as i32);
            }
            "GetTaskValue" => {
                let section = string_arg(args, 0);
                let key = string_arg(args, 1);
                let value = self.owner().map_or(0, |player| {
                    crate::task_state::source_value(player, &section, &key)
                });
                self.set_var(var_arg(args, 2), value);
            }
            "SetTaskValue" => self.emit(
                self.owner_name,
                SourcePlayerOperation::SetTaskValue {
                    section: string_arg(args, 0),
                    key: string_arg(args, 1),
                    value: int_arg(args, 2),
                },
            ),
            "GetKillNum" => {
                let name = var_arg(args, 0);
                let value = self
                    .owner()
                    .and_then(|player| player.quests.task_vars.get(&format!("kill_{name}")))
                    .copied()
                    .unwrap_or(0);
                self.set_var(name, value);
            }
            "GiveItemToAll" => {
                let item = self.item(string_arg(args, 0), int_arg(args, 1), int_arg(args, 2));
                for target in self.environment.online_names.clone() {
                    self.emit(&target, SourcePlayerOperation::GiveItem(item.clone()));
                }
            }
            "GetSpcGroup" => {
                let value = if let Some(group) = &self.environment.guild_name {
                    self.active_group = Some(group.clone());
                    self.format_name.clone_from(group);
                    1
                } else {
                    self.active_group = None;
                    0
                };
                self.set_var(var_arg(args, 0), value);
            }
            "AddItemToGroup" => {
                if self.active_group == self.environment.guild_name {
                    let map_name = string_arg(args, 0)
                        .trim_start_matches('\\')
                        .trim_end_matches(".map")
                        .to_string();
                    let item = self.item(string_arg(args, 1), 1, 1);
                    for target in self.environment.guild_members.clone() {
                        if self
                            .players
                            .get(&target)
                            .is_some_and(|player| player.location.map == map_name)
                        {
                            self.emit(&target, SourcePlayerOperation::GiveItem(item.clone()));
                        }
                    }
                }
            }
            "AddNpc" => {
                if let Some(owner) = self.owner() {
                    self.outcome.spawns.push(SourceSpawnIntent {
                        npc_name: string_arg(args, 0),
                        count: 1,
                        location: SourceSpawnLocation::AroundPlayer {
                            map_id: owner.location.map.clone(),
                            x: owner.location.x,
                            y: owner.location.y,
                        },
                    });
                }
            }
            "AddMapNpc" => self.outcome.spawns.push(SourceSpawnIntent {
                npc_name: string_arg(args, 1),
                count: int_arg(args, 2).max(0) as u32,
                location: SourceSpawnLocation::RandomMap {
                    map_id: string_arg(args, 0),
                },
            }),
            unknown => self.outcome.runtime_errors.push(format!(
                "{}:{} unsupported host command {}",
                self.script.requested_path, source_line, unknown
            )),
        }
    }
}

fn compare(left: i32, operator: &str, right: i32) -> bool {
    match operator {
        "!=" => left != right,
        ">=" => left >= right,
        ">" | ">>" => left > right,
        "<=" => left <= right,
        "<" | "<<" => left < right,
        _ => left == right,
    }
}

fn int_arg(args: &[SourceArgument], index: usize) -> i32 {
    args.get(index)
        .and_then(|argument| argument.value.as_i64())
        .unwrap_or(0) as i32
}

fn string_arg(args: &[SourceArgument], index: usize) -> String {
    args.get(index)
        .and_then(|argument| argument.value.as_str())
        .unwrap_or("")
        .to_string()
}

fn var_arg(args: &[SourceArgument], index: usize) -> &str {
    args.get(index)
        .and_then(|argument| (argument.kind == "var").then_some(argument))
        .and_then(|argument| argument.value.as_str())
        .unwrap_or("")
}

fn parse_source_time(value: &str) -> Option<u32> {
    let (hours, minutes) = value.split_once(':')?;
    let hours: u32 = hours.parse().ok()?;
    let minutes: u32 = minutes.parse().ok()?;
    (hours <= 24 && minutes < 60 && !(hours == 24 && minutes != 0))
        .then_some(hours * 3600 + minutes * 60)
}

fn format_source_message(template: &str, name: &str) -> String {
    template.replacen("%s", name, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    /// The text of each system line a script queued for one player.
    fn line_texts(lines: &[ScriptLine]) -> Vec<String> {
        lines
            .iter()
            .map(|line| match line.clone().into_message() {
                S2cMsg::Chat { text, .. } => text,
                other => panic!("not a system line: {other:?}"),
            })
            .collect()
    }

    fn production_data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn production_catalogue_covers_every_effective_reference() {
        let catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        assert_eq!(catalogue.resolved_count(), 101);
        assert_eq!(catalogue.missing_count(), 25);
        assert!(catalogue.is_resolved("\\Task\\活动\\万恶聚灵死亡脚本.txt"));
        assert!(!catalogue.is_resolved("\\Task\\活动\\七彩水母死亡脚本.txt"));
    }

    #[test]
    fn real_boss_script_executes_source_rewards_and_message() {
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let mut player = PlayerState::default();
        player.name = "测试者".into();
        player.location.map = "测试地图".into();
        player.progress.level = 1;
        let initial_exp = player.progress.exp;
        let initial_numen = player.progress.numen;
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["测试者".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 12 * 3600,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
        let outcome = catalogue.execute(
            "\\Task\\活动\\万恶聚灵死亡脚本.txt",
            "万恶聚灵",
            "测试者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );
        let player = &players["测试者"];
        assert_eq!(player.progress.exp, initial_exp + 100_000);
        assert_eq!(player.progress.numen, initial_numen + 100);
        assert!(player
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "聚灵宝盒" && item.bound && item.cash_shop));
        assert_eq!(outcome.world_messages.len(), 1);
        assert!(outcome.world_messages[0].contains("测试者"));
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn real_daily_death_script_uses_the_shared_sectioned_task_store() {
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let mut player = PlayerState::default();
        player.name = "测试者".into();
        player.progress.level = 1;
        let initial_exp = player.progress.exp;
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let mut rng = rand::rngs::SmallRng::seed_from_u64(17);

        let first = catalogue.execute(
            "\\Task\\活动\\石牛精死亡脚本.txt",
            "石牛精",
            "测试者",
            &mut players,
            &SourceScriptEnvironment::default(),
            &items,
            20_000,
            &mut rng,
        );
        assert!(first.runtime_errors.is_empty());
        assert_eq!(
            crate::task_state::source_value(&players["测试者"], "Day", "实力大考验"),
            1
        );
        assert_eq!(players["测试者"].progress.exp, initial_exp + 200_000);

        let second = catalogue.execute(
            "\\Task\\活动\\石牛精死亡脚本.txt",
            "石牛精",
            "测试者",
            &mut players,
            &SourceScriptEnvironment::default(),
            &items,
            20_000,
            &mut rng,
        );
        assert!(second.runtime_errors.is_empty());
        assert_eq!(players["测试者"].progress.exp, initial_exp + 200_000);
        assert!(line_texts(&second.direct_messages["测试者"])[0].contains("明天再来"));
    }

    #[test]
    fn global_counter_spawns_the_real_source_boss_at_threshold() {
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        catalogue
            .state
            .variables
            .insert("竹林沼泽死亡".into(), "299".into());
        let mut player = PlayerState::default();
        player.name = "测试者".into();
        player.location.map = "竹林沼泽".into();
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["测试者".into()],
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(9);
        let outcome = catalogue.execute(
            "\\Task\\活动\\竹林沼泽死亡脚本.txt",
            "沼泽毒蛙",
            "测试者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );
        assert_eq!(outcome.spawns.len(), 1);
        assert_eq!(outcome.spawns[0].npc_name, "九尾狐祖");
        assert_eq!(catalogue.state.variables["竹林沼泽死亡"], "0");
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn new_year_death_script_grants_every_accepted_connection_without_losing_pickups() {
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        catalogue
            .state
            .variables
            .insert("怪物数量".into(), "299".into());
        catalogue
            .state
            .variables
            .insert("全民奖励".into(), "0".into());

        let mut actor = PlayerState {
            name: "元旦击杀者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 1,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut target = PlayerState {
            name: "先接入玩家".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 1,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        for (index, destination) in target.inventory.bag.iter_mut().enumerate() {
            let mut item = items.new_source_slot("菊之柬", 1).unwrap();
            item.expires_at_day = 20_000 + index as i32;
            *destination = Some(item);
        }
        let mut visible_pickup = items.new_source_slot("菊之柬", 1).unwrap();
        visible_pickup.expires_at_day = 30_000;
        target.inventory.cursor = Some(visible_pickup);
        target.inventory.normalize_source_item_order();
        let old_visible_pickup_id = target.inventory.cursor.as_ref().unwrap().source_instance_id;
        let managed = PlayerState {
            name: "无连接托管者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 1,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut players = HashMap::from([
            (target.name.clone(), target),
            (actor.name.clone(), actor.clone()),
            (managed.name.clone(), managed),
        ]);
        let environment = SourceScriptEnvironment {
            // This is the exact accepted-link snapshot supplied by combat;
            // the managed process player remains present in `players` but is
            // intentionally absent from the source connection traversal.
            online_names: vec!["先接入玩家".into(), "元旦击杀者".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 14 * 3600 + 30 * 60,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(29);
        let outcome = catalogue.execute(
            "\\Task\\活动\\元旦小怪死亡脚本.txt",
            "鬼王近卫头目",
            "元旦击杀者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        actor = players.remove("元旦击杀者").unwrap();
        assert!(actor
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "元旦贺礼" && item.quantity == 1 && item.bound));
        let target = players.remove("先接入玩家").unwrap();
        assert_eq!(
            target.inventory.cursor.as_ref().map(|item| (
                item.name.as_str(),
                item.quantity,
                item.bound,
            )),
            Some(("元旦贺礼", 1, true)),
        );
        assert_eq!(
            target
                .inventory
                .pending_pick_items
                .iter()
                .map(|item| item.source_instance_id)
                .collect::<Vec<_>>(),
            [old_visible_pickup_id],
            "a later NM_SPC_GET_ITEM hides but never loses the older server pickup node",
        );
        assert!(!players["无连接托管者"]
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "元旦贺礼"));
        assert!(outcome
            .world_messages
            .iter()
            .any(|message| message == "因玩家击杀鬼王妖兵有功特发放元旦贺礼！"));
        assert_eq!(catalogue.state.variables["全民奖励"], "1");
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn trial_white_monster_script_rewards_a_solo_third_ascension_player() {
        // Arrange
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let mut player = PlayerState::default();
        player.name = "试炼挂机甲".into();
        player.location.map = "试炼幻境".into();
        player.progress.level = 90;
        player.profile.asc_class = xlqy3_shared::models::AscClass::Third;
        let initial_numen = player.progress.numen;
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["试炼挂机甲".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 17 * 3600,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(31);

        // Act
        let outcome = catalogue.execute(
            "\\Task\\活动\\试炼白怪脚本.txt",
            "神犬",
            "试炼挂机甲",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        assert_eq!(players["试炼挂机甲"].progress.numen, initial_numen + 2);
        assert_eq!(
            outcome.operations["试炼挂机甲"],
            [
                SourcePlayerOperation::AddExp(1_000),
                SourcePlayerOperation::AddNumen(2),
            ]
        );
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn treasure_cave_monster_grants_magic_soul_inside_the_source_activity_window() {
        // Arrange
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let player = PlayerState {
            name: "七星挂机甲".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "七星洞二层".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::Third,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["七星挂机甲".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 20 * 3600 + 30 * 60,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(37);

        // Act
        let outcome = catalogue.execute(
            "\\Task\\宝洞\\七星洞白怪死亡脚本.txt",
            "暗翼蝠王",
            "七星挂机甲",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        assert!(players["七星挂机甲"]
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "魔魄" && item.quantity == 1 && !item.bound));
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn every_source_treasure_cave_white_monster_grants_one_unbound_magic_soul() {
        // Arrange
        let data = production_data_dir();
        let items = crate::items::ItemCatalogue::load(&data).unwrap();
        let cases = [
            (
                r"\Task\宝洞\七星洞白怪死亡脚本.txt",
                13 * 3_600 + 30 * 60,
                ["暗翼蝠王", "冥毒魅儿", "魔龙蜕", "幽冥火蟾精"],
            ),
            (
                r"\Task\宝洞\白怪死亡脚本.txt",
                20 * 3_600 + 30 * 60,
                ["骷髅武士", "媚影狐妖", "牛头卫士", "羊头卫士"],
            ),
        ];

        for (script, seconds_since_midnight, monsters) in cases {
            for monster in monsters {
                let player = PlayerState {
                    name: "魔魄测试者".into(),
                    location: xlqy3_shared::models::PlayerLocation {
                        map: "宝洞".into(),
                        ..Default::default()
                    },
                    progress: xlqy3_shared::models::PlayerProgress {
                        level: 90,
                        ..Default::default()
                    },
                    profile: xlqy3_shared::models::PlayerProfile {
                        asc_class: xlqy3_shared::models::AscClass::Third,
                        ..Default::default()
                    },
                    ..PlayerState::default()
                };
                let mut players = HashMap::from([(player.name.clone(), player)]);
                let environment = SourceScriptEnvironment {
                    online_names: vec!["魔魄测试者".into()],
                    clock: Some(SourceScriptClock {
                        weekday: 1,
                        seconds_since_midnight,
                    }),
                    ..SourceScriptEnvironment::default()
                };
                let mut catalogue = SourceDeathScriptCatalogue::load(&data).unwrap();
                let mut rng = rand::rngs::SmallRng::seed_from_u64(37);

                // Act
                let outcome = catalogue.execute(
                    script,
                    monster,
                    "魔魄测试者",
                    &mut players,
                    &environment,
                    &items,
                    20_000,
                    &mut rng,
                );

                // Assert
                let magic_souls = players["魔魄测试者"]
                    .inventory
                    .bag
                    .iter()
                    .flatten()
                    .filter(|item| item.name == "魔魄")
                    .map(|item| u32::from(item.quantity))
                    .sum::<u32>();
                assert_eq!(magic_souls, 1, "{monster} did not grant exactly one 魔魄");
                assert!(players["魔魄测试者"]
                    .inventory
                    .bag
                    .iter()
                    .flatten()
                    .filter(|item| item.name == "魔魄")
                    .all(|item| !item.bound));
                assert!(players["魔魄测试者"]
                    .inventory
                    .source_item_receipts
                    .iter()
                    .any(|receipt| receipt.name == "魔魄" && receipt.quantity == 1));
                assert!(
                    outcome.runtime_errors.is_empty(),
                    "{monster}: {:?}",
                    outcome.runtime_errors
                );
            }
        }
    }

    /// Kills `monster` under `script` at the given clock and ascension and
    /// returns the total 魔魄 quantity, whether any 魔魄 is bound, and the outcome.
    fn kill_white_monster_at(
        script: &str,
        monster: &str,
        seconds_since_midnight: u32,
        asc_class: xlqy3_shared::models::AscClass,
    ) -> (u32, bool, SourceDeathOutcome) {
        let data = production_data_dir();
        let items = crate::items::ItemCatalogue::load(&data).unwrap();
        let player = PlayerState {
            name: "全天魔魄测试者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "宝洞".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: asc_class,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["全天魔魄测试者".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut catalogue = SourceDeathScriptCatalogue::load(&data).unwrap();
        let mut rng = rand::rngs::SmallRng::seed_from_u64(37);
        let outcome = catalogue.execute(
            script,
            monster,
            "全天魔魄测试者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );
        let souls: Vec<_> = players["全天魔魄测试者"]
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == "魔魄")
            .cloned()
            .collect();
        let quantity = souls.iter().map(|item| u32::from(item.quantity)).sum();
        let any_bound = souls.iter().any(|item| item.bound);
        (quantity, any_bound, outcome)
    }

    #[test]
    fn qixing_white_monster_grants_one_unbound_magic_soul_outside_the_source_window() {
        // Intentional user-requested divergence: 七星洞二层 white monsters
        // grant 魔魄 at all times (see ALWAYS_OPEN_TIME_WINDOW_DEATH_SCRIPTS).
        for monster in ["暗翼蝠王", "冥毒魅儿", "魔龙蜕", "幽冥火蟾精"] {
            // Arrange
            let ten_o_clock = 10 * 3_600;

            // Act
            let (quantity, any_bound, outcome) = kill_white_monster_at(
                r"\Task\宝洞\七星洞白怪死亡脚本.txt",
                monster,
                ten_o_clock,
                xlqy3_shared::models::AscClass::Third,
            );

            // Assert
            assert_eq!(quantity, 1, "{monster} did not grant exactly one 魔魄");
            assert!(!any_bound, "{monster} granted a bound 魔魄");
            assert!(!outcome
                .direct_messages
                .values()
                .flat_map(|messages| line_texts(messages))
                .any(|message| message == "活动尚未开始或已经结束"));
            assert!(
                outcome.runtime_errors.is_empty(),
                "{:?}",
                outcome.runtime_errors
            );
        }
    }

    #[test]
    fn qixing_white_monster_still_grants_nothing_to_fourth_ascension_outside_the_window() {
        // Arrange
        let ten_o_clock = 10 * 3_600;

        // Act
        let (quantity, _, outcome) = kill_white_monster_at(
            r"\Task\宝洞\七星洞白怪死亡脚本.txt",
            "暗翼蝠王",
            ten_o_clock,
            xlqy3_shared::models::AscClass::Fourth,
        );

        // Assert
        assert_eq!(quantity, 0);
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn huayu_white_monster_still_grants_nothing_outside_the_source_evening_window() {
        // Arrange
        let ten_o_clock = 10 * 3_600;

        // Act
        let (quantity, _, outcome) = kill_white_monster_at(
            r"\Task\宝洞\白怪死亡脚本.txt",
            "骷髅武士",
            ten_o_clock,
            xlqy3_shared::models::AscClass::Third,
        );

        // Assert
        assert_eq!(quantity, 0);
        assert!(line_texts(&outcome.direct_messages["全天魔魄测试者"])
            .iter()
            .any(|message| message == "活动时间还没开始或已经结束"));
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn qixing_white_monster_magic_soul_keeps_the_source_ascension_gate_at_every_hour() {
        // Arrange
        let data = production_data_dir();
        let items = crate::items::ItemCatalogue::load(&data).unwrap();
        let cases = [
            (12 * 3_600, xlqy3_shared::models::AscClass::Fourth),
            (13 * 3_600 + 30 * 60, xlqy3_shared::models::AscClass::Fourth),
            (22 * 3_600 + 1, xlqy3_shared::models::AscClass::Fifth),
        ];

        for (seconds_since_midnight, asc_class) in cases {
            let player = PlayerState {
                name: "限制测试者".into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: "七星洞二层".into(),
                    ..Default::default()
                },
                progress: xlqy3_shared::models::PlayerProgress {
                    level: 90,
                    ..Default::default()
                },
                profile: xlqy3_shared::models::PlayerProfile {
                    asc_class: asc_class,
                    ..Default::default()
                },
                ..PlayerState::default()
            };
            let mut players = HashMap::from([(player.name.clone(), player)]);
            let environment = SourceScriptEnvironment {
                online_names: vec!["限制测试者".into()],
                clock: Some(SourceScriptClock {
                    weekday: 1,
                    seconds_since_midnight,
                }),
                ..SourceScriptEnvironment::default()
            };
            let mut catalogue = SourceDeathScriptCatalogue::load(&data).unwrap();
            let mut rng = rand::rngs::SmallRng::seed_from_u64(37);

            // Act
            let outcome = catalogue.execute(
                r"\Task\宝洞\七星洞白怪死亡脚本.txt",
                "暗翼蝠王",
                "限制测试者",
                &mut players,
                &environment,
                &items,
                20_000,
                &mut rng,
            );

            // Assert
            assert!(!players["限制测试者"]
                .inventory
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == "魔魄"));
            assert!(outcome.runtime_errors.is_empty());
        }
    }

    #[test]
    fn skeleton_general_magic_soul_kill_respawns_the_boss_and_grants_one_unbound_soul() {
        // Arrange
        let data = production_data_dir();
        let items = crate::items::ItemCatalogue::load(&data).unwrap();
        let mut player = PlayerState {
            name: "战将测试者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "花雨洞二层".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::Third,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.quests.task_vars.insert("骷髅战将".into(), 1);
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["战将测试者".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 13 * 3_600 + 30 * 60,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut catalogue = SourceDeathScriptCatalogue::load(&data).unwrap();
        let mut rng = rand::rngs::SmallRng::seed_from_u64(39);

        // Act
        let outcome = catalogue.execute(
            r"\Task\宝洞\骷髅战将.txt",
            "骷髅战将",
            "战将测试者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        assert!(players["战将测试者"]
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "魔魄" && item.quantity == 1 && !item.bound));
        // The item line comes from the receipt the owner session drains.
        let receipts: Vec<_> = players["战将测试者"]
            .inventory
            .source_item_receipts
            .iter()
            .map(|receipt| (receipt.name.as_str(), receipt.quantity))
            .collect();
        assert_eq!(receipts, [("魔魄", 1)]);
        assert!(outcome.direct_messages.get("战将测试者").is_none());
        assert_eq!(
            outcome.spawns,
            [SourceSpawnIntent {
                npc_name: "骷髅战将".into(),
                count: 1,
                location: SourceSpawnLocation::RandomMap {
                    map_id: "花雨洞二层".into(),
                },
            }]
        );
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn skeleton_general_magic_soul_kill_is_closed_outside_the_source_hour() {
        // Arrange
        let data = production_data_dir();
        let items = crate::items::ItemCatalogue::load(&data).unwrap();
        let mut player = PlayerState {
            name: "战将限时者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "花雨洞二层".into(),
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.quests.task_vars.insert("骷髅战将".into(), 1);
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["战将限时者".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 14 * 3_600 + 1,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut catalogue = SourceDeathScriptCatalogue::load(&data).unwrap();
        let mut rng = rand::rngs::SmallRng::seed_from_u64(40);

        // Act
        let outcome = catalogue.execute(
            r"\Task\宝洞\骷髅战将.txt",
            "骷髅战将",
            "战将限时者",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        assert!(!players["战将限时者"]
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "魔魄"));
        assert!(outcome.spawns.is_empty());
        assert_eq!(
            line_texts(&outcome.direct_messages["战将限时者"]),
            ["活动时间还没开始或已经结束"]
        );
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn ancient_beast_solo_kill_grants_the_complete_source_reward_bundle() {
        // Arrange
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let player = PlayerState {
            name: "试炼挂机甲".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "试炼幻境".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::Third,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let initial_numen = player.progress.numen;
        let initial_fame = player.standing.fame;
        let mut players = HashMap::from([(player.name.clone(), player)]);
        let environment = SourceScriptEnvironment {
            online_names: vec!["试炼挂机甲".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 20 * 3600 + 30 * 60,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(41);

        // Act
        let outcome = catalogue.execute(
            "\\Task\\活动\\远古神兽.txt",
            "远古神兽",
            "试炼挂机甲",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        let player = &players["试炼挂机甲"];
        assert_eq!(
            outcome.operations["试炼挂机甲"]
                .iter()
                .filter_map(|operation| match operation {
                    SourcePlayerOperation::AddExp(value) => Some(*value),
                    _ => None,
                })
                .sum::<i64>(),
            500_000,
        );
        // Source 元神 50, plus the 500,000 EXP the capped character cannot
        // take converted at 100,000 EXP per 元神 (满级经验转元神).
        assert_eq!(player.progress.numen, initial_numen + 50 + 5);
        assert_eq!(player.standing.fame, initial_fame + 10);
        for expected in ["土宝箱钥匙", "试炼石"] {
            assert!(player
                .inventory
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == expected && item.quantity == 1 && item.bound));
        }
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn ancient_beast_team_kill_grants_one_million_to_the_killer_and_team_exp() {
        // Arrange
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let owner = PlayerState {
            name: "试炼挂机甲".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "试炼幻境".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::Third,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let teammate = PlayerState {
            name: "试炼队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "试炼幻境".into(),
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 90,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: xlqy3_shared::models::AscClass::Third,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut players = HashMap::from([
            (owner.name.clone(), owner),
            (teammate.name.clone(), teammate),
        ]);
        let environment = SourceScriptEnvironment {
            party_members: vec!["试炼挂机甲".into(), "试炼队友".into()],
            online_names: vec!["试炼挂机甲".into(), "试炼队友".into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 20 * 3600 + 30 * 60,
            }),
            ..SourceScriptEnvironment::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(43);

        // Act
        let outcome = catalogue.execute(
            "\\Task\\活动\\远古神兽.txt",
            "远古神兽",
            "试炼挂机甲",
            &mut players,
            &environment,
            &items,
            20_000,
            &mut rng,
        );

        // Assert
        let granted_exp = |name: &str| {
            outcome.operations[name]
                .iter()
                .filter_map(|operation| match operation {
                    SourcePlayerOperation::AddExp(value) => Some(*value),
                    _ => None,
                })
                .sum::<i64>()
        };
        assert_eq!(granted_exp("试炼挂机甲"), 1_000_000);
        assert_eq!(granted_exp("试炼队友"), 200_000);
        assert!(players["试炼挂机甲"]
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "试炼石" && item.bound));
        assert!(outcome.runtime_errors.is_empty());
    }

    #[test]
    fn missing_selected_build_script_is_the_source_noop() {
        let mut catalogue = SourceDeathScriptCatalogue::load(&production_data_dir()).unwrap();
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let mut player = PlayerState::default();
        player.name = "测试者".into();
        let mut players = HashMap::from([(player.name.clone(), player.clone())]);
        let mut rng = rand::rngs::SmallRng::seed_from_u64(1);
        let outcome = catalogue.execute(
            "\\Task\\活动\\七彩水母死亡脚本.txt",
            "七彩水母",
            "测试者",
            &mut players,
            &SourceScriptEnvironment::default(),
            &items,
            20_000,
            &mut rng,
        );
        assert!(outcome.operations.is_empty());
        assert_eq!(players["测试者"].progress.exp, player.progress.exp);
    }

    #[test]
    fn script_grant_persists_binding_cash_shop_and_expiry() {
        let items = crate::items::ItemCatalogue::load(&production_data_dir()).unwrap();
        let mut player = PlayerState::default();
        let operation = SourcePlayerOperation::GiveItem(SourceScriptItem {
            name: "小还丹".into(),
            quantity: 2,
            bound: true,
            ib_flag: 1,
            expires_after_days: 30,
        });
        let applied = apply_player_operations(&mut player, &[operation], &items, 20_000);
        assert_eq!(applied.added_items.len(), 1);
        let item = player.inventory.bag[0].as_ref().unwrap();
        assert_eq!(item.name, "小还丹");
        assert_eq!(item.quantity, 2);
        assert!(item.bound);
        assert!(item.cash_shop);
        assert_eq!(item.expires_at_day, 20_030);
    }
}
