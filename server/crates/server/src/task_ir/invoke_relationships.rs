use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_relationships(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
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
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
