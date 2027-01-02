use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_vars_logs(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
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
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
