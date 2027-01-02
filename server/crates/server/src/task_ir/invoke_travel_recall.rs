use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_travel_recall(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            "FreeNpc" | "LoadNpc" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source map query",
                    instruction.host_name
                );
                let query = source_scanned_string_argument(instruction, 0, false)?;
                anyhow::ensure!(
                    matches!(query.as_str(), "花雨洞二层" | "七星洞二层" | r"\比武场.map"),
                    "unsupported selected {} query '{}'",
                    instruction.host_name,
                    query
                );
                let portals = self.portals.ok_or_else(|| {
                    anyhow!(
                        "{} requires the source map catalogue",
                        instruction.host_name
                    )
                })?;
                anyhow::ensure!(
                    !portals.matching_loaded_map_names(&query).is_empty(),
                    "selected {} query '{}' has no loaded source map",
                    instruction.host_name,
                    query
                );
                self.world_actions.push(TaskWorldAction::ResetMapNpcs {
                    query,
                    reload: instruction.host_name == "LoadNpc",
                });
            }
            "SetMapPk" => {
                let query = source_scanned_string_argument(instruction, 0, false)?;
                let pk_mode = u8::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("SetMapPk mode outside selected source byte range")?;
                let map_id = self
                    .portals
                    .ok_or_else(|| anyhow!("SetMapPk requires the source map catalogue"))?
                    .resolve_loaded_map_name(&query)
                    .map(str::to_string);
                // The Windows host silently returns when GetMapByName fails.
                if let Some(map_id) = map_id {
                    self.world_actions
                        .push(TaskWorldAction::SetMapPk { map_id, pk_mode });
                }
            }
            "GotoTeamHead" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "GotoTeamHead takes no arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GotoTeamHead requires the authoritative online-player snapshot")
                })?;
                let party = online
                    .parties
                    .iter()
                    .find(|party| party.members.iter().any(|name| name == &self.player.name));
                match party {
                    None => self
                        .effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有组队").into()),
                    Some(party) if party.leader == self.player.name => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你就是队长").into());
                    }
                    Some(party) => {
                        let leader = online
                            .players
                            .iter()
                            .find(|target| target.name == party.leader);
                        match leader {
                            Some(leader) => {
                                if !self
                                    .maps
                                    .is_some_and(|maps| maps.contains_key(&leader.map))
                                    || self.source_map_pk_mode(&leader.map)? >= 2
                                {
                                    self.effects
                                        .system_messages
                                        .push(xlqy3_shared::tr!("队长所在的地图不能传送").into());
                                } else if self
                                    .portals
                                    .ok_or_else(|| {
                                        anyhow!(
                                            "GotoTeamHead requires authoritative source map-file paths"
                                        )
                                    })?
                                    .source_recall_region_matches(&self.player.map, &leader.map)
                                {
                                    let (map, x, y) =
                                        (leader.map.clone(), leader.x, leader.y);
                                    self.relocate(map, x, y);
                                } else {
                                    self.effects
                                        .system_messages
                                        .push(xlqy3_shared::tr!("跨区域不能组队传送").into());
                                }
                            }
                            None => self
                                .effects
                                .system_messages
                                .push(xlqy3_shared::tr!("队长不在线").into()),
                        }
                    }
                }
            }
            "GotoPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoPlayer requires one source task-string variable"
                );
                let variable = argument_variable(instruction, 0)?;
                // GmFuncGotoPlayer scans `$Name` as a key in the durable
                // `任务变量` string section. A missing key becomes the empty
                // player name; the transient client VM table is not queried.
                let target_name = self
                    .player
                    .task_strings
                    .get(variable)
                    .cloned()
                    .unwrap_or_default();
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("GotoPlayer requires the authoritative process-player snapshot")
                })?;
                // `GameMain::GotoPlayer` uses m_PlayerList, not LinkList.
                // This projection may therefore include disconnected,
                // parked characters while connection-only random
                // travel retains its existing traversal.
                let target = online
                    .player_list
                    .players
                    .iter()
                    .find(|target| target.name == target_name);
                let Some(target) = target else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要传送的角色不在线").into());
                    return Ok(HostControl::Continue);
                };
                // A retained character without a live map is the same
                // `Mpc && Mpc->m_Map` failure as an absent name. Do not ask
                // for its PK mode before preserving this source branch.
                if !self.maps.is_some_and(|maps| maps.contains_key(&target.map)) {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你要传送的角色不在线").into());
                    return Ok(HostControl::Continue);
                }
                if self.source_map_pk_mode(&target.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("对方所在的地图不能传送").into());
                    return Ok(HostControl::Continue);
                }

                let passability = self.passability.ok_or_else(|| {
                    anyhow!("GotoPlayer requires the authoritative passability catalogue")
                })?;
                let destination = if passability.is_passable(
                    &target.map,
                    target.x,
                    target.y,
                    self.player.is_mounted(),
                ) {
                    (target.map.clone(), target.x, target.y)
                } else {
                    // SendSpcEnterMap emits this message before the default-map
                    // leave/re-entry. Use the presentation stream so the
                    // actor observes it before its typed Teleport/EnterMap.
                    self.effects
                        .presentations
                        .push(TaskPresentationEvent::SystemMessage(
                            xlqy3_shared::tr!("地图位置非法").into(),
                        ));
                    self.default_return_destination()?
                };
                // Preserve a same-map/self recall as a real source
                // leave/re-entry, and split any old-location AddEffect from
                // the destination publication.
                self.world_actions.push(TaskWorldAction::TaskTravelBarrier);
                self.relocate(destination.0, destination.1, destination.2);
            }
            "BothFly" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "BothFly takes no arguments"
                );
                if self.player.partner.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你还没有情侣").into());
                } else {
                    let online = self.online_players.ok_or_else(|| {
                        anyhow!("BothFly requires the authoritative online-player snapshot")
                    })?;
                    let target = online
                        .players
                        .iter()
                        .find(|target| target.name == self.player.partner);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你的情侣没有在线").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("情侣所在的地图不能传送").into());
                        }
                        Some(target) => {
                            let (map, x, y) = (target.map.clone(), target.x, target.y);
                            self.relocate(map, x, y);
                        }
                    }
                }
            }
            "RandomTransmit" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomTransmit takes no arguments"
                );
                let connection_count = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!("RandomTransmit requires the authoritative online-player snapshot")
                    })?
                    .connection_count;
                let destination = if connection_count == 0 {
                    None
                } else {
                    let upper = i32::try_from(connection_count)
                        .context("source game-connection count exceeds signed integer")?;
                    let draw = rand::thread_rng().gen_range(1..=upper);
                    self.source_random_transmit_destination(draw)?
                };
                if let Some((map, x, y)) = destination {
                    self.relocate(map, x, y);
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有找到和你有缘分的人").into());
                }
            }
            "RandomRecall" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomRecall takes no arguments"
                );
                let connection_count = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!("RandomRecall requires the authoritative online-player snapshot")
                    })?
                    .connection_count;
                let target_name = if connection_count == 0 {
                    None
                } else {
                    let upper = i32::try_from(connection_count)
                        .context("source game-connection count exceeds signed integer")?;
                    let draw = rand::thread_rng().gen_range(1..=upper);
                    self.source_random_recall_target(draw)?
                };
                if let Some(target_name) = target_name {
                    self.world_actions.push(TaskWorldAction::RemoteRecall(
                        TaskRemoteRecallIntent {
                            target_name,
                            destination_map: self.player.map.clone(),
                            destination_x: self.player.x,
                            destination_y: self.player.y,
                            interaction_id: self
                                .source_script_name
                                .clone()
                                .or_else(|| self.task_context.clone())
                                .unwrap_or_else(|| "RandomRecall".into()),
                            unavailable_message: xlqy3_shared::tr!("没有找到和你有缘分的人").into(),
                            policy: TaskRemoteRecallPolicy::RandomFate {
                                actor_gender: self.player.gender,
                            },
                        },
                    ));
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有找到和你有缘分的人").into());
                }
            }
            "RecallPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RecallPlayer requires one source task-string variable"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    // GmFuncRecallPlayer first scans `$Name`, then resolves
                    // that key from the character's durable `任务变量`
                    // string section. The client SetTaskStr host writes this
                    // value immediately before handing off to the server.
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "RecallPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要召唤的角色不在线").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图不能召唤").into());
                        }
                        Some(target) if target.on_sale => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在摆摊的角色").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在流放的角色").into()),
                        Some(target) if target.name == self.player.name => {
                            // The Windows host allows recalling oneself and
                            // still executes SendSpcLeaveMap/EnterMap.
                            let map = self.player.map.clone();
                            let (x, y) = (self.player.x, self.player.y);
                            self.relocate(map, x, y);
                        }
                        Some(target) => {
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name.clone(),
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallPlayer".into()),
                                    unavailable_message: xlqy3_shared::tr!("你要召唤的角色不在线")
                                        .into(),
                                    policy: TaskRemoteRecallPolicy::NamedPlayer,
                                },
                            ));
                        }
                    }
                }
            }
            "GotoRedPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoRedPlayer requires one source task-string variable"
                );
                if crate::social::is_red_v2(self.player) || crate::social::is_feud_locked(self.player)
                {
                    self.effects.system_messages.push(
                        xlqy3_shared::tr!("红名或仇杀锁定期间无法使用红名传送符").into(),
                    );
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "GotoRedPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要追踪的红名角色不在线").into()),
                        Some(target) if target.honor < crate::social::RED_NAME_VALUE => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("对方不是红名，无法传送").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("对方正在流放中，无法传送").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图无法传送").into());
                        }
                        Some(target) => {
                            self.relocate(target.map.clone(), target.x, target.y);
                        }
                    }
                }
            }
            "RecallRedPlayer" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RecallRedPlayer requires one source task-string variable"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                } else {
                    let variable = argument_variable(instruction, 0)?;
                    let target_name = self
                        .player
                        .task_strings
                        .get(variable)
                        .cloned()
                        .unwrap_or_default();
                    let target = self
                        .online_players
                        .ok_or_else(|| {
                            anyhow!(
                                "RecallRedPlayer requires the authoritative online-player snapshot"
                            )
                        })?
                        .players
                        .iter()
                        .find(|target| target.name == target_name);
                    match target {
                        None => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你要召唤的角色不在线").into()),
                        Some(target) if target.honor < crate::social::RED_NAME_VALUE => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤白名的角色").into()),
                        Some(target) if target.punished => self
                            .effects
                            .system_messages
                            .push(xlqy3_shared::tr!("不能召唤正在流放的角色").into()),
                        Some(target)
                            if !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                                || self.source_map_pk_mode(&target.map)? >= 2 =>
                        {
                            self.effects
                                .system_messages
                                .push(xlqy3_shared::tr!("对方所在的地图不能召唤").into());
                        }
                        Some(target) if target.name == self.player.name => {
                            let map = self.player.map.clone();
                            let (x, y) = (self.player.x, self.player.y);
                            self.relocate(map, x, y);
                        }
                        Some(target) => {
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name.clone(),
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallRedPlayer".into()),
                                    unavailable_message: xlqy3_shared::tr!("你要召唤的角色不在线")
                                        .into(),
                                    policy: TaskRemoteRecallPolicy::NamedRedPlayer,
                                },
                            ));
                        }
                    }
                }
            }
            "RecallTeamMember" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RecallTeamMember takes no arguments"
                );
                let party = self
                    .online_players
                    .ok_or_else(|| {
                        anyhow!(
                            "RecallTeamMember requires the authoritative online-player snapshot"
                        )
                    })?
                    .parties
                    .iter()
                    .find(|party| party.members.iter().any(|name| name == &self.player.name))
                    .cloned();
                match party {
                    None => self
                        .effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你没有组队").into()),
                    Some(party) if party.leader != self.player.name => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你不是队长").into());
                    }
                    Some(_) if self.source_map_pk_mode(&self.player.map)? >= 2 => {
                        self.effects
                            .system_messages
                            .push(xlqy3_shared::tr!("你所在的地图不能召唤").into());
                    }
                    Some(party) => {
                        let portals = self.portals.ok_or_else(|| {
                            anyhow!("RecallTeamMember requires authoritative source map-file paths")
                        })?;
                        for member_name in &party.members {
                            if member_name == &self.player.name {
                                continue;
                            }
                            let target = self
                                .online_players
                                .expect("validated team-recall online snapshot")
                                .players
                                .iter()
                                .find(|target| target.name == *member_name)
                                .cloned();
                            let Some(target) = target else {
                                // The Windows loop silently skips offline
                                // roster entries.
                                continue;
                            };
                            if !portals.source_recall_region_matches(&self.player.map, &target.map)
                            {
                                continue;
                            }
                            self.world_actions.push(TaskWorldAction::RemoteRecall(
                                TaskRemoteRecallIntent {
                                    target_name: target.name,
                                    destination_map: self.player.map.clone(),
                                    destination_x: self.player.x,
                                    destination_y: self.player.y,
                                    interaction_id: self
                                        .source_script_name
                                        .clone()
                                        .or_else(|| self.task_context.clone())
                                        .unwrap_or_else(|| "RecallTeamMember".into()),
                                    unavailable_message: String::new(),
                                    policy: TaskRemoteRecallPolicy::TeamMember {
                                        party_id: party.id.clone(),
                                    },
                                },
                            ));
                        }
                    }
                }
            }
            "RandomSpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "RandomSpcPos takes no arguments"
                );
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你所在的地图不能随机传送").into());
                } else {
                    let position = self
                        .passability
                        .ok_or_else(|| {
                            anyhow!("RandomSpcPos requires authoritative source collision data")
                        })?
                        .random_player_position(&self.player.map, &mut rand::thread_rng())
                        .ok_or_else(|| {
                            anyhow!(
                                "RandomSpcPos could not find a source-valid point on '{}'",
                                self.player.map
                            )
                        })?;
                    let map_id = self.player.map.clone();
                    self.relocate(map_id, position.x, position.y);
                    self.player.move_direction = position.direction;
                }
            }
            "LoadMap" => {
                if self.player.honor_v2 > 20
                    && crate::source_flags::active(self.player, crate::source_flags::PUNISH)
                {
                    self.travel_profile.pending_map = None;
                    return Ok(HostControl::Continue);
                }
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("LoadMap requires the authoritative source map catalogue")
                })?;
                let source_path = source_string_argument(instruction, 0)?;
                let map_id = portals.resolve_script_map(source_path).ok_or_else(|| {
                    anyhow!("LoadMap references unknown source map '{source_path}'")
                })?;
                self.travel_profile.pending_map = Some(map_id.to_string());
            }
            "Stand" => {
                if self.player.honor_v2 > 20
                    && crate::source_flags::active(self.player, crate::source_flags::PUNISH)
                {
                    self.travel_profile.pending_map = None;
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("流放时不能传送").into());
                    let portals = self.portals.ok_or_else(|| {
                        anyhow!("Stand exile return requires the source map catalogue")
                    })?;
                    if !self.player.dead && self.source_map_pk_mode(&self.player.map)? == 1 {
                        self.player.fight_map = self.player.map.clone();
                        self.player.fight_x = self.player.x;
                        self.player.fight_y = self.player.y;
                    }
                    let return_map = self.player.return_map.clone();
                    let destination = if return_map.is_empty() || return_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = portals
                            .resolve_map_reference(&return_map)
                            .ok_or_else(|| anyhow!("Stand exile return references unknown map"))?
                            .to_string();
                        (map_id, self.player.return_x, self.player.return_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                    return Ok(HostControl::Continue);
                }
                let map_id = self
                    .travel_profile
                    .pending_map
                    .take()
                    .ok_or_else(|| anyhow!("Stand has no preceding source LoadMap"))?;
                let x = u16::try_from(argument_integer(instruction, 0, variables)?)
                    .context("Stand x outside source coordinate range")?;
                let y = u16::try_from(argument_integer(instruction, 1, variables)?)
                    .context("Stand y outside source coordinate range")?;
                let direction = u8::try_from(argument_integer(instruction, 2, variables)?)
                    .context("Stand direction outside u8")?;
                anyhow::ensure!(direction <= 7, "Stand direction outside source range");

                self.player.move_direction = direction;
                self.relocate(map_id, x, y);
            }
            "SaveReturnMap" => {
                anyhow::ensure!(
                    instruction.arguments.is_empty(),
                    "SaveReturnMap takes no arguments"
                );
                // The client wrapper sends the server command `住店`. Its
                // server handler checks the durable punishment flag first,
                // then reads the selected map INI's static `Pk` value rather
                // than the map's mutable live PK mode. Both outcomes are
                // silent; the following client-script line still renders its
                // source confirmation text.
                if !crate::source_flags::active(self.player, crate::source_flags::PUNISH) {
                    let portals = self.portals.ok_or_else(|| {
                        anyhow!("SaveReturnMap requires the source map catalogue")
                    })?;
                    if portals.pk_mode(&self.player.map) == 0 {
                        let destination = (self.player.map.clone(), self.player.x, self.player.y);
                        let changed = (
                            self.player.return_map.as_str(),
                            self.player.return_x,
                            self.player.return_y,
                        ) != (destination.0.as_str(), destination.1, destination.2);
                        self.player.return_map = destination.0;
                        self.player.return_x = destination.1;
                        self.player.return_y = destination.2;
                        self.mutated |= changed;
                    }
                }
            }
            "ReturnCity" => {
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("ReturnCity requires the authoritative source map catalogue")
                })?;
                if !self.player.dead && self.source_map_pk_mode(&self.player.map)? == 1 {
                    self.player.fight_map = self.player.map.clone();
                    self.player.fight_x = self.player.x;
                    self.player.fight_y = self.player.y;
                }
                let return_map = self.player.return_map.clone();
                let destination = if return_map.is_empty() || return_map.contains("比武场") {
                    self.default_return_destination()?
                } else {
                    let map_id = portals
                        .resolve_map_reference(&return_map)
                        .ok_or_else(|| anyhow!("ReturnCity references unknown return map"))?
                        .to_string();
                    (map_id, self.player.return_x, self.player.return_y)
                };
                self.relocate(destination.0, destination.1, destination.2);
            }
            "ReturnBack" => {
                let fight_map = self.player.fight_map.clone();
                if !fight_map.is_empty() {
                    let destination = if fight_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = self
                            .portals
                            .and_then(|portals| portals.resolve_map_reference(&fight_map))
                            .ok_or_else(|| anyhow!("ReturnBack references unknown fight map"))?
                            .to_string();
                        (map_id, self.player.fight_x, self.player.fight_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                }
            }
            "SaveFixedMap" => {
                if self.source_map_pk_mode(&self.player.map)? >= 2 {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("当前地图不能定位").into());
                } else {
                    self.player.fixed_map = self.player.map.clone();
                    self.player.fixed_x = self.player.x;
                    self.player.fixed_y = self.player.y;
                    self.mutated = true;
                    self.effects.state_changed = true;
                }
            }
            "GotoFixedMap" => {
                let fixed_map = self.player.fixed_map.clone();
                if fixed_map.is_empty() {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有定位地图不能传送").into());
                } else {
                    let destination = if fixed_map.contains("比武场") {
                        self.default_return_destination()?
                    } else {
                        let map_id = self
                            .portals
                            .and_then(|portals| portals.resolve_map_reference(&fixed_map))
                            .ok_or_else(|| anyhow!("GotoFixedMap references unknown fixed map"))?
                            .to_string();
                        (map_id, self.player.fixed_x, self.player.fixed_y)
                    };
                    self.relocate(destination.0, destination.1, destination.2);
                }
            }
            "GotoNpc" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "GotoNpc requires one source task-string variable"
                );
                let variable = argument_variable(instruction, 0)?;
                let npc_name = self
                    .player
                    .task_strings
                    .get(variable)
                    .cloned()
                    .unwrap_or_default();
                let anchor = self
                    .maps
                    .ok_or_else(|| anyhow!("GotoNpc requires the authoritative map snapshot"))?
                    .get(&self.player.map)
                    .and_then(|map| first_source_map_npc_anchor(map, &npc_name));
                let Some((x, y)) = anchor else {
                    self.effects
                        .presentations
                        .push(TaskPresentationEvent::SystemMessage(
                            xlqy3_shared::tr!("你要寻找的NPC不存在").into(),
                        ));
                    return Ok(HostControl::Continue);
                };

                let passability = self.passability.ok_or_else(|| {
                    anyhow!("GotoNpc requires the authoritative passability catalogue")
                })?;
                let destination =
                    if passability.is_passable(&self.player.map, x, y, self.player.is_mounted()) {
                        (self.player.map.clone(), x, y)
                    } else {
                        self.effects
                            .presentations
                            .push(TaskPresentationEvent::SystemMessage(
                                xlqy3_shared::tr!("地图位置非法").into(),
                            ));
                        self.default_return_destination()?
                    };
                // GotoNpc retains direction but still performs a source
                // leave/re-enter even when destination.map is unchanged.
                self.world_actions.push(TaskWorldAction::TaskTravelBarrier);
                self.relocate(destination.0, destination.1, destination.2);
            }
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
