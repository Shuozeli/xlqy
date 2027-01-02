use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_ui_player(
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
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
