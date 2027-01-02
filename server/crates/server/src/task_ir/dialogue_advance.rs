use super::*;

impl TaskDialogueSession {
    pub(super) fn respond_inner(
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
    pub(super) fn exchange_quantity_node(&mut self, player: &PlayerState) -> DialogueAdvance {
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
    pub(super) fn next(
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
    pub(super) fn ledger_detail(&self, started: &str) -> String {
        let now = self.vm.script.virtual_path.as_str();
        let handed = if now == started { "" } else { now };
        let npc = crate::item_ledger::causes::npc(&self.npc_id);
        let parts = [started, handed, npc].map(|part| part.trim_matches(['\\', '/']));
        let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(" | ")
    }

    pub(super) fn load_server_variables(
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

    pub(super) fn store_server_variables(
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

    pub(super) fn finish_scoped_server_variable(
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

    pub(super) fn next_inner(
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

    pub(super) fn end_node(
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

