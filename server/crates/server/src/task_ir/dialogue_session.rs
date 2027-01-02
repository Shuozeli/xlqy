use super::*;

/// 飞升丹 scripts' gift boxes the remake no longer hands out (user 2026-11-19).
pub(super) const REMOVED_ASCENSION_PACKS: [&str; 3] = ["飞升礼包", "三次飞升礼包", "四次飞升礼包"];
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
    pub(super) level: u8,
    pub(super) recovery_started_at: Option<Instant>,
    pub(super) last_completed_interaction_id: String,
    pub(super) last_completed_fade_id: String,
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

    pub(super) fn freeze(&mut self, now: Instant) -> u8 {
        self.level = self.level_at(now);
        self.recovery_started_at = None;
        self.level
    }

    pub(super) fn begin_recovery(&mut self, now: Instant) {
        self.recovery_started_at = (self.level < SOURCE_SCREEN_FADE_MAX_LEVEL).then_some(now);
    }

    pub(super) fn set_level(&mut self, level: u8) {
        debug_assert!(level <= SOURCE_SCREEN_FADE_MAX_LEVEL);
        self.level = level;
        self.recovery_started_at = None;
    }

    pub(super) fn remember_completion(&mut self, interaction_id: &str, fade_id: &str) {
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
pub(super) struct PendingScreenFade {
    pub(super) interaction_id: String,
    pub(super) fade_id: String,
    pub(super) sequence: u64,
    pub(super) from_level: u8,
    pub(super) target_level: u8,
    pub(super) deadline: Instant,
    pub(super) acknowledged: bool,
}

#[derive(Debug, Clone)]
pub(super) struct PendingDialogueNode {
    pub(super) node_id: String,
    pub(super) kind: DialogueNodeKind,
    pub(super) input_max_bytes: u16,
    pub(super) message: S2cMsg,
}

/// One authenticated player's capability-scoped source dialogue execution.
/// It owns a small clone of one compiled script; the 31 MB catalogue remains
/// server-only and is never serialized to a client.
#[derive(Clone)]
pub struct TaskDialogueSession {
    pub interaction_id: String,
    pub npc_id: String,
    pub(super) vm: TaskVm,
    pub(super) handoff_stack: Vec<(
        TaskVm,
        Option<String>,
        Option<String>,
        bool,
        Option<TaskItemProfile>,
        Option<TaskTravelProfile>,
    )>,
    pub(super) pending: Option<PendingDialogueNode>,
    pub(super) task_context: Option<String>,
    pub(super) source_script_name: Option<String>,
    pub(super) add_reward_log: bool,
    pub(super) item_profile: TaskItemProfile,
    pub(super) travel_profile: TaskTravelProfile,
    pub(super) deferred_client_scripts: Vec<String>,
    pub(super) item_use: Option<TaskItemUseContext>,
    /// The bag/quick slot that started an item session. Unlike `item_use` it
    /// survives `UseItem(0)` and the outer consume so a follow-up
    /// `\Task\特殊道具` script can find a quick-bar item (see item_origin.rs).
    pub(super) item_origin: Option<Box<TaskItemUseContext>>,
    pub(super) item_was_consumed: Option<bool>,
    pub(super) requires_entity_target: bool,
    pub(super) deleted_character_counts: HashMap<String, u32>,
    pub(super) active_character_names: HashSet<String>,
    /// Selected `KmScript::m_SpcName`. `RenamePlayer` replaces this
    /// immediately so later `MsgLog` calls in the same source run use the new
    /// actor name while the authenticated owner still holds the old row key.
    pub(super) script_actor_name: String,
    /// Per-execution replacement for the selected server's process-global
    /// `GmGroup` pointer. Failure clears this identity but does not reset the
    /// current script subject alias.
    pub(super) script_guild_name: Option<String>,
    pub(super) source_sleep_deadline: Option<Instant>,
    /// How often in a row a timer of this dialogue has failed.
    pub(super) timer_failures: u32,
    pub(super) screen_fade: SourceScreenFadeState,
    pub(super) screen_fade_sequence: u64,
    pub(super) pending_screen_fade: Option<PendingScreenFade>,
    pub(super) client_script_running: bool,
    /// Gameplay wall clock captured by the authoritative world for this
    /// source interaction. Controlled E2E worlds can therefore exercise
    /// `CheckTime` and `DayOfWeek` without depending on the Mac's real clock.
    pub(super) source_unix_ms: Option<u64>,
    /// Remake always-open treasure caves (`world::source_activity_minute::
    /// always_open`): normalized ids of the entry scripts whose `CheckTime`
    /// reports "inside the window" for this interaction.
    pub(super) always_open_time_window_scripts: Vec<String>,
    /// Connection-local selected-client `KmScript::m_VarList` integers.
    ///
    /// `KmScript::Load` replaces the program but deliberately does not clear
    /// this table. It is therefore distinct from both a particular VM and the
    /// server character's durable `m_TaskVar`.
    pub(super) client_variables: HashMap<String, i64>,
    /// Text cells of the same selected-client `m_VarList` for this source
    /// interaction (`KsVarList` is text; `client_variables` above is its
    /// integer projection kept for the connection API).
    pub(super) client_text_variables: HashMap<String, String>,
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
    pub(super) server_variables: SourceVarList,
    /// `TMainForm::OpenTreasure` sets `m_VarList[chest]` to 1 before Load and
    /// back to 0 after the script returns (GameMain.cpp:14085-14088).
    pub(super) scoped_server_variable: Option<String>,
    pub(super) scoped_server_variable_pending: bool,
    /// Connection-local Windows `KmDialog::m_ItemSel`. This is deliberately
    /// separate from both the VM variable table and durable task state.
    pub(super) compact_selection: i64,
    /// 「兑换10个」 (exchange_batch.rs): the pending confirmation prompt it was
    /// appended to (site, the source confirm choice id).
    pub(super) exchange_prompt: Option<(usize, String)>,
    /// The pending 藏仙 line that is followed by 兑换1个 / 兑换10个 (site).
    pub(super) exchange_line: Option<usize>,
    /// The pending server 兑换1个 / 兑换10个 choice after that line (site).
    pub(super) exchange_quantity: Option<usize>,
    /// A chosen 兑换10个 waiting for its RunTask handoff (site).
    pub(super) exchange_requested: Option<usize>,
    /// Further runs of the running exchange script: (site, runs left, the
    /// item count held when the current run started).
    pub(super) exchange_repeat: Option<(usize, u16, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TaskItemUseContext {
    pub(super) container: ItemContainer,
    pub(super) slot: u16,
    pub(super) expected_item: ItemSlot,
    pub(super) consume: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct TaskItemProfile {
    pub(super) expires_at_day: i32,
    pub(super) cash_shop: bool,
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


impl TaskDialogueSession {
    pub(super) fn script_requires_character_catalogue(script: &IrScript) -> bool {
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

    pub(super) fn script_time_windows_always_open(&self) -> bool {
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

    pub(super) fn finish_item_use(&mut self, player: &mut PlayerState) -> Result<bool> {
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

    pub(super) fn start_inner(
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

}
