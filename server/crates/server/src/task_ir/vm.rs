use super::*;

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
    pub(super) integers: HashMap<String, i64>,
    pub(super) texts: HashMap<String, String>,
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
    pub(super) script: IrScript,
    pub(super) pc: usize,
    pub(super) call_stack: Vec<usize>,
    pub(super) variables: SourceVarList,
    /// Windows `KmDialog::m_ItemSel`: connection-local, initially zero, and
    /// retained after the compact Select closes and GetSelection reads it.
    pub(super) compact_selection: i64,
    pub(super) waiting_compact_choices: Vec<IrChoice>,
    pub(super) table_choice_ordinal: i64,
    pub(super) table_choice_name: String,
    pub(super) table_choice_ready: bool,
    pub(super) waiting_table_rows: Vec<ChoiceTableRow>,
    pub(super) waiting_input: bool,
    pub(super) pending_input: Option<String>,
    pub(super) legacy_choice_title: String,
    pub(super) legacy_choice_rows: Vec<[String; 3]>,
    pub(super) legacy_choice_node_id: String,
    pub(super) legacy_choice_source_line: u32,
    pub(super) legacy_choice_sequence: u64,
    /// Whether this script may resolve team-size gates for a solo player:
    /// it reads `GetTeamNum` and never needs a concrete teammate.
    pub(super) solo_team_gates_allowed: bool,
    /// Variables currently holding a solo actor's `GetTeamNum` result.
    pub(super) solo_team_count_variables: HashSet<String>,
    pub(super) refusals: carried::Refusals,
    /// The next line of the talk, before the script goes on.
    pub(super) says_next: Option<DialogueYield>,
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
    pub(super) fn solo_team_gate(&self, taken: bool) -> Option<solo_team_gate::SoloTeamGate> {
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
    pub(super) fn stop(&mut self) {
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

pub(super) fn operand_text(operand: &IrOperand) -> &str {
    if !operand.name.is_empty() {
        &operand.name
    } else {
        &operand.raw
    }
}

pub(super) fn operand_variable(operand: &IrOperand) -> Result<&str> {
    if operand.kind == "variable" && !operand.name.is_empty() {
        Ok(&operand.name)
    } else {
        bail!("source instruction is missing a variable target")
    }
}

pub(super) fn operand_value(operand: &IrOperand, variables: &SourceVarList) -> Result<i64> {
    match operand.kind.as_str() {
        "integer" => Ok(operand.value),
        "variable" => Ok(*variables.get(&operand.name).unwrap_or(&0)),
        _ => bail!("invalid source operand {}", operand.raw),
    }
}

pub(super) fn compare(left: i64, right: i64, operator: &str) -> Result<bool> {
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
pub(super) fn matching_end_if(instructions: &[IrInstruction], start: usize) -> Option<usize> {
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
pub(super) fn source_loaded_program(script: &IrScript) -> IrScript {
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

