use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_stats_system(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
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
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
