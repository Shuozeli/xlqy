use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_team(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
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
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
