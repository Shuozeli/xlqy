use super::*;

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
    pub(super) reset_capabilities: HashMap<String, TaskResetCapability>,
    /// Ordered, validated projection of the selected client's TaskNPC.ini.
    #[serde(skip)]
    pub(super) query_rows: Vec<TaskQueryRow>,
    /// Task id -> source `[层次]` parent nodes of the task-log tree.
    #[serde(skip)]
    pub(super) task_hierarchies: HashMap<String, Vec<String>>,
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

pub(super) fn default_reachable() -> bool {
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
        let (catalogue, _audit, dialogue_heads) = fbs::decode_catalogue(&raw)
            .with_context(|| format!("decode compiled script IR {}", path.display()))?;
        let _ = DIALOGUE_HEAD_PATHS.set(dialogue_heads);
        Ok(catalogue)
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

