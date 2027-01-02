use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MapNpcResetOutcome {
    pub maps: Vec<String>,
    pub removed: usize,
    pub spawned: usize,
}

impl World {
    fn source_monster_siege_gate_wave_actions() -> Vec<crate::task_ir::TaskWorldAction> {
        use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
        use crate::task_ir::TaskWorldAction;

        const GATES: [(&str, (u16, u16), &[(u16, u16)]); 4] = [
            (
                xlqy3_shared::tr!("北"),
                (20035, 5087),
                &[
                    (20046, 4993),
                    (20205, 5095),
                    (20085, 4867),
                    (20246, 4977),
                    (20351, 5063),
                    (20185, 4789),
                    (20291, 4892),
                    (20368, 4955),
                    (20514, 5040),
                ],
            ),
            (
                xlqy3_shared::tr!("南"),
                (7032, 13033),
                &[
                    (6734, 13085),
                    (6846, 13212),
                    (6541, 13055),
                    (6732, 13225),
                    (6873, 13327),
                    (6372, 13054),
                    (6463, 13221),
                    (6520, 13369),
                    (6705, 13553),
                ],
            ),
            (
                xlqy3_shared::tr!("西"),
                (5166, 6453),
                &[
                    (5149, 6378),
                    (5020, 6430),
                    (5179, 6288),
                    (5005, 6356),
                    (4871, 6416),
                    (4723, 6297),
                    (4890, 6269),
                    (5017, 6210),
                    (5118, 6171),
                ],
            ),
            (
                xlqy3_shared::tr!("东"),
                (20174, 13301),
                &[
                    (20174, 13439),
                    (20313, 13354),
                    (20138, 13540),
                    (20275, 13426),
                    (20381, 13333),
                    (20143, 13642),
                    (20222, 13758),
                    (20387, 13417),
                    (20466, 13327),
                ],
            ),
        ];

        let mut actions = Vec::with_capacity(44);
        for (gate, head, elites) in GATES {
            actions.push(TaskWorldAction::Spawn(SourceSpawnIntent {
                npc_name: "鬼兵头目".into(),
                count: 1,
                location: SourceSpawnLocation::FixedMap {
                    map_id: "杭州城".into(),
                    x: head.0,
                    y: head.1,
                },
            }));
            actions.extend(elites.iter().map(|&(x, y)| {
                TaskWorldAction::Spawn(SourceSpawnIntent {
                    npc_name: "鬼兵精锐".into(),
                    count: 1,
                    location: SourceSpawnLocation::FixedMap {
                        map_id: "杭州城".into(),
                        x,
                        y,
                    },
                })
            }));
            actions.push(TaskWorldAction::announcement(
                xlqy3_shared::tr!(fmt "杭州城{gate}门出现大批鬼王精锐！请将士们奋勇抗敌！"),
            ));
        }
        actions
    }

    /// Execute only the selected `GongCheng/gqgc/gqnpc` procedures from the
    /// minute script. This stays explicit like the already-selected
    /// global-EXP branch, while retaining source ordering and inclusive
    /// `CheckTime` endpoints.
    pub(super) fn run_source_monster_siege_minute(&mut self, now: chrono::DateTime<chrono::Local>) {
        use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
        use crate::task_ir::TaskWorldAction;

        if now.weekday().number_from_monday() <= 6 {
            return;
        }
        let time = now.time();
        if !source_time_between(time, 8, 53, 11, 3) {
            return;
        }

        if source_time_between(time, 8, 55, 8, 59) {
            self.source_monster_siege_state = 0;
        }
        if source_time_between(time, 8, 59, 9, 0) {
            self.publish_task_world_actions(vec![TaskWorldAction::announcement(
                xlqy3_shared::tr!("今天的『怪物攻城』活动还有1分钟就开始啦！"),
            )]);
            return;
        }
        if source_time_between(time, 9, 0, 9, 1) {
            self.publish_task_world_actions(vec![TaskWorldAction::announcement(
                xlqy3_shared::tr!("『怪物攻城』活动开始！"),
            )]);
        }
        if source_time_between(time, 9, 0, 9, 5) {
            if self.source_monster_siege_state == 0 {
                self.publish_task_world_actions(Self::source_monster_siege_gate_wave_actions());
                self.source_monster_siege_state = 1;
            }
            return;
        }
        if source_time_between(time, 9, 5, 10, 59) {
            if self.source_monster_siege_state == 1 {
                let first_wave_alive = self.maps.get("杭州城").is_some_and(|map| {
                    map.npcs.iter().any(|npc| {
                        npc.state != EntityState::Dead
                            && matches!(npc.template.name.as_str(), "鬼兵头目" | "鬼兵精锐")
                    })
                });
                if !first_wave_alive {
                    let mut actions = vec![
                        TaskWorldAction::Spawn(SourceSpawnIntent {
                            npc_name: "幽冥鬼王分身".into(),
                            count: 10,
                            location: SourceSpawnLocation::RandomMap {
                                map_id: "杭州城".into(),
                            },
                        }),
                        TaskWorldAction::Spawn(SourceSpawnIntent {
                            npc_name: "鬼王援兵".into(),
                            count: 130,
                            location: SourceSpawnLocation::RandomMap {
                                map_id: "杭州城".into(),
                            },
                        }),
                        TaskWorldAction::announcement(
                            xlqy3_shared::tr!("幽冥鬼王分身带领援兵出现在杭州城外！"),
                        ),
                    ];
                    actions.extend(Self::source_monster_siege_gate_wave_actions());
                    self.publish_task_world_actions(actions);
                    self.source_monster_siege_state = 2;
                }
            }
            return;
        }
        if source_time_between(time, 10, 59, 11, 0) {
            self.publish_task_world_actions(vec![TaskWorldAction::announcement(
                xlqy3_shared::tr!("今天的『怪物攻城』活动还有1分钟就结束啦！"),
            )]);
        }
        if source_time_between(time, 11, 0, 11, 1) {
            self.publish_task_world_actions(vec![TaskWorldAction::announcement(
                xlqy3_shared::tr!("今天的『怪物攻城』活动结束！"),
            )]);
        }
    }

    /// Materialize `AddNpc` / `AddMapNpc` after the killing player's durable
    /// transaction commits. The selected server marks both forms type 1, so
    /// they disappear on death instead of joining the normal respawn cycle.
    pub(crate) fn spawn_source_script_npcs(
        &mut self,
        intent: &crate::death_scripts::SourceSpawnIntent,
        rng: &mut impl Rng,
    ) {
        use crate::death_scripts::SourceSpawnLocation;

        let map_id = match &intent.location {
            SourceSpawnLocation::RandomMap { map_id }
            | SourceSpawnLocation::AroundPlayer { map_id, .. }
            | SourceSpawnLocation::FixedMap { map_id, .. } => map_id,
        };
        // Remake rule: on a permanently open treasure-cave map the declared
        // roster respawns by itself, so a script copy (e.g. 骷髅战将.txt's
        // replacement `AddMapNpc`) would only grow the population.
        if self.always_open_suppresses_script_spawn(map_id, &intent.npc_name) {
            return;
        }
        let template_id = template_id_for_name(&intent.npc_name);
        let Some(mut template) = self.data.npc_templates.get(&template_id).cloned() else {
            tracing::warn!(
                npc = %intent.npc_name,
                "source death script requested an unknown NPC template"
            );
            return;
        };
        Arc::make_mut(&mut template).source_type = 1;

        for _ in 0..intent.count {
            let (map_name, x, y, direction) = match &intent.location {
                SourceSpawnLocation::RandomMap { map_id } => {
                    let Some(position) = self
                        .data
                        .passability
                        .random_source_npc_position(map_id, rng)
                    else {
                        tracing::warn!(
                            map = %map_id,
                            npc = %intent.npc_name,
                            "source death script could not find a random NPC position"
                        );
                        continue;
                    };
                    (map_id.clone(), position.x, position.y, position.direction)
                }
                SourceSpawnLocation::AroundPlayer { map_id, x, y } => {
                    let mut candidate = (*x, *y);
                    for _ in 0..100 {
                        candidate = (
                            (i32::from(*x) + rng.gen_range(-320..=320))
                                .clamp(0, i32::from(u16::MAX)) as u16,
                            (i32::from(*y) + rng.gen_range(-240..=240))
                                .clamp(0, i32::from(u16::MAX)) as u16,
                        );
                        if self.data.passability.is_passable(
                            map_id,
                            candidate.0,
                            candidate.1,
                            false,
                        ) {
                            break;
                        }
                    }
                    (map_id.clone(), candidate.0, candidate.1, 0)
                }
                SourceSpawnLocation::FixedMap { map_id, x, y } => (map_id.clone(), *x, *y, 0),
            };
            let Some(map) = self.maps.get_mut(&map_name) else {
                tracing::warn!(
                    map = %map_name,
                    npc = %intent.npc_name,
                    "source death script requested an unloaded map"
                );
                continue;
            };
            let spawn_id = format!("npc-spawn/source-script/{}", Uuid::new_v4());
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                template.entity_kind,
                &template.chr_file,
                direction,
                template.interaction,
                template.source_action,
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            // `AddSpcNpc`/`AddMapNpc` set `m_Type = 1`; `ProcessNpcAI`
            // (GameMain.cpp:6593-6607) counts `m_ReliveTime` down for every such
            // NPC, living or dead, and deletes it at zero. `GetNpcData` floors
            // `m_ReliveTime` to 60 s and `类别 × 3600` s for every NPC
            // (GameMain.cpp:12392-12406), talk NPCs included.
            npc.temporary_lifetime_secs = source_script_npc_lifetime_secs(&template);
            let event = S2cMsg::NpcSpawned {
                npc: npc_view(&npc),
            };
            map.push_npc(npc);
            map.broadcast(event);
        }
    }

    /// Publish task-script NPC additions/removals only after the owning
    /// player's durable command has committed.
    pub(crate) fn publish_task_world_actions(
        &mut self,
        actions: Vec<crate::task_ir::TaskWorldAction>,
    ) {
        let mut rng = rand::thread_rng();
        let mut changed_guilds = Vec::new();
        for action in actions {
            match action {
                crate::task_ir::TaskWorldAction::GuildCreate {
                    name,
                    master,
                    level,
                } => {
                    if self.guilds.guilds.contains_key(&name) {
                        tracing::warn!(guild = %name, "source CreateGroup publication found an existing guild");
                        continue;
                    }
                    let mut members = std::collections::HashMap::new();
                    members.insert(
                        master.clone(),
                        crate::guild::GuildMember {
                            name: master.clone(),
                            rank: "帮主".into(),
                            title: xlqy3_shared::tr!("掌门").into(),
                            level: 1,
                            online: true,
                            contribution: 0,
                            online_client: self
                                .online
                                .get(&master)
                                .map(|player| player.online_client.presented())
                                .unwrap_or_default(),
                        },
                    );
                    self.guilds.guilds.insert(
                        name.clone(),
                        crate::guild::Guild {
                            name: name.clone(),
                            master: master.clone(),
                            level: i32::from(level),
                            exp: 0,
                            fame: 0,
                            money: 0,
                            members,
                            member_order: vec![master.clone()],
                            notices: Vec::new(),
                        },
                    );
                    changed_guilds.push(name.clone());
                    let text = xlqy3_shared::tr!(fmt "恭喜帮派『{name}』成立了，帮主：{master}");
                    for map in self.maps.values() {
                        map.broadcast(xlqy3_shared::chat_channel::celebration(text.clone()));
                    }
                }
                crate::task_ir::TaskWorldAction::Spawn(intent) => {
                    // Remake overlay: these quest targets are fixed spawns, so
                    // the step's temporary copy is not added.
                    if self
                        .data
                        .source_map_npcs
                        .suppresses_script_spawn(&intent.npc_name)
                    {
                        continue;
                    }
                    self.spawn_source_script_npcs(&intent, &mut rng);
                }
                crate::task_ir::TaskWorldAction::ReplaceSummon(intent) => {
                    self.replace_owned_summon(intent);
                }
                crate::task_ir::TaskWorldAction::DeleteNpcs { map_id, npc_name } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    // Remake overlay and always-open activity spawns are
                    // permanent map monsters; a step's DeleteNpc only clears
                    // temporary script copies.
                    let deletable = |npc: &NpcInstance| {
                        npc.template.name == npc_name
                            && !matches!(
                                npc.provenance.origin,
                                NpcSpawnOrigin::QuestTargetOverlay
                                    | NpcSpawnOrigin::AlwaysOpenActivity
                            )
                    };
                    let removed: Vec<String> = map
                        .npcs
                        .iter()
                        .filter(|npc| deletable(npc))
                        .map(|npc| npc.id.clone())
                        .collect();
                    map.retain_npcs(|npc| !deletable(npc));
                    for id in removed {
                        map.broadcast(S2cMsg::NpcDespawned { id });
                    }
                }
                crate::task_ir::TaskWorldAction::NpcAttackPlayer {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player, None).into(),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.activate_script_npc_attack(&npc_name, &player);
                }
                crate::task_ir::TaskWorldAction::HideNpc {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player, None).into(),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.hide_near_script_npc(&npc_name, &player);
                }
                crate::task_ir::TaskWorldAction::RandomizeNearNpc {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player, None).into(),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let has_match = self
                        .maps
                        .get(&map_id)
                        .is_some_and(|map| map.near_script_npc_index(&npc_name, &player).is_some());
                    if !has_match {
                        continue;
                    }
                    let Some(position) = self
                        .data
                        .passability
                        .random_source_npc_position(&map_id, &mut rng)
                    else {
                        continue;
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    let Some(npc_id) = map.randomize_near_script_npc(&npc_name, &player, position)
                    else {
                        continue;
                    };
                    // `DeleteMapNpc::CheckSpcHurt` removes this NPC from every
                    // player's delayed hurt list before its new map broadcast.
                    self.pending_npc_hits
                        .retain(|pending| pending.hit.npc_id != npc_id);
                }
                crate::task_ir::TaskWorldAction::DropFloorItem {
                    map_id,
                    item,
                    x,
                    y,
                    owner,
                } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    let id = map.drop_item_with_rng(item, x, y, owner, &mut rng);
                    let item = map
                        .floor_items
                        .iter()
                        .rev()
                        .find(|item| item.id == id)
                        .map(floor_item_view)
                        .expect("new task-script floor item");
                    map.broadcast(S2cMsg::FloorItem {
                        item,
                        appeared: true,
                    });
                }
                crate::task_ir::TaskWorldAction::SetTeamExp { value } => {
                    self.source_team_exp_limit = value;
                }
                crate::task_ir::TaskWorldAction::ResetMapNpcs { query, reload } => {
                    if let Err(error) = self.reset_source_map_npcs(&query, reload) {
                        tracing::error!(
                            %query,
                            reload,
                            %error,
                            "selected task map-NPC reset failed before publication"
                        );
                    }
                }
                crate::task_ir::TaskWorldAction::SetMapPk { map_id, pk_mode } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.pk_mode = pk_mode;
                    // UpdateMapPkMode sends even when the value is unchanged.
                    map.broadcast(S2cMsg::MapPkMode { map_id, pk_mode });
                }
                crate::task_ir::TaskWorldAction::ActorEffect(presentation) => {
                    let Some(map) = self.maps.get(&presentation.map_id) else {
                        continue;
                    };
                    map.broadcast(presentation.message());
                }
                crate::task_ir::TaskWorldAction::MapPresentation(presentation) => {
                    let Some(map) = self.maps.get(&presentation.map_id) else {
                        continue;
                    };
                    map.broadcast(presentation.message());
                }
                crate::task_ir::TaskWorldAction::WorldMessage { text, kind } => {
                    let message = xlqy3_shared::chat_channel::system_line(kind, text);
                    for map in self.maps.values() {
                        map.broadcast(message.clone());
                    }
                }
                crate::task_ir::TaskWorldAction::TellPlayer { name, text } => {
                    social_notices::tell(self, &name, text);
                }
                crate::task_ir::TaskWorldAction::TaskTravelBarrier => {
                    tracing::error!(
                        "task travel publication barrier escaped the authenticated transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::GlobalItem(intent) => {
                    tracing::error!(
                        item = %intent.grant.name,
                        recipient_count = intent.recipients.len(),
                        "global item grant escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteRecall(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        interaction = %intent.interaction_id,
                        "remote recall escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteTeammateMutation(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        party = %intent.party_id,
                        "remote teammate mutation escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteTeammateAudits {
                    target_name,
                    audits,
                } => {
                    tracing::error!(
                        target = %target_name,
                        audit_count = audits.len(),
                        "remote teammate audit marker escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteClientTeamVariable(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        party = %intent.party_id,
                        "remote client team variable escaped the authenticated owner transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::AuditLog {
                    category,
                    actor,
                    text,
                } => {
                    tracing::info!(%category, %actor, %text, "source task audit log");
                }
            }
        }
        if !changed_guilds.is_empty() {
            self.snapshot_guilds_nonblocking();
            for guild_name in changed_guilds {
                self.publish_guild_info(&guild_name);
            }
        }
    }

    /// Apply selected-server `FreeNpc` / `LoadNpc` after the enclosing task
    /// transaction commits. Replacement construction is completed for every
    /// matching map before the first live entity is removed.
    pub(crate) fn reset_source_map_npcs(
        &mut self,
        query: &str,
        reload: bool,
    ) -> Result<MapNpcResetOutcome> {
        let mut rng = rand::thread_rng();
        self.reset_source_map_npcs_with_rng(query, reload, &mut rng)
    }

    pub(super) fn reset_source_map_npcs_with_rng(
        &mut self,
        query: &str,
        reload: bool,
        rng: &mut impl Rng,
    ) -> Result<MapNpcResetOutcome> {
        let map_names = self
            .data
            .source_portals
            .matching_loaded_map_names(query)
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        if map_names.is_empty() {
            return Ok(MapNpcResetOutcome::default());
        }
        for map_name in &map_names {
            if !self.maps.contains_key(map_name) {
                bail!("matched source map '{}' is not loaded", map_name);
            }
        }

        let mut replacements = Vec::with_capacity(map_names.len());
        for map_name in &map_names {
            let instances = if reload {
                self.data.source_map_npcs.instantiate_map(
                    map_name,
                    &self.data.npc_templates,
                    &self.data.passability,
                    true,
                    rng,
                )?
            } else {
                Vec::new()
            };
            replacements.push((map_name.clone(), instances));
        }

        self.replace_source_map_npcs(replacements)
    }

    /// Restore one debug-mutated map to the deterministic converted-source
    /// population. Unlike selected-server `LoadNpc`, this does not rerandomize
    /// `MapList.txt` slots, so repeated browser suites start from the same
    /// authoritative world and cannot leak fixtures into the playable server.
    pub(crate) fn restore_debug_source_map(
        &mut self,
        map_name: &str,
    ) -> Result<MapNpcResetOutcome> {
        if !self.maps.contains_key(map_name) {
            bail!("debug source restore map '{}' is not loaded", map_name);
        }
        let mut rng = rand::thread_rng();
        let instances = self.data.source_map_npcs.instantiate_map(
            map_name,
            &self.data.npc_templates,
            &self.data.passability,
            false,
            &mut rng,
        )?;
        self.replace_source_map_npcs(vec![(map_name.to_string(), instances)])
    }

    pub(super) fn replace_source_map_npcs(
        &mut self,
        replacements: Vec<(String, Vec<NpcInstance>)>,
    ) -> Result<MapNpcResetOutcome> {
        let map_names = replacements
            .iter()
            .map(|(map_name, _)| map_name.clone())
            .collect::<Vec<_>>();
        // Preflight every incarnation before mutating a map or broadcasting a
        // despawn, preserving the transaction boundary for multi-map resets.
        let generations = map_names
            .iter()
            .map(|map_name| {
                self.maps
                    .get(map_name)
                    .ok_or_else(|| anyhow::anyhow!("source map '{}' is not loaded", map_name))?
                    .source_npc_reset_generation
                    .checked_add(1)
                    .ok_or_else(|| {
                        anyhow::anyhow!("source NPC reset generation overflow in '{}'", map_name)
                    })
            })
            .collect::<Result<Vec<_>>>()?;

        let removed_by_map = map_names
            .iter()
            .map(|map_name| {
                self.maps[map_name]
                    .npcs
                    .iter()
                    .filter(|npc| npc.owner_name.is_empty())
                    .map(|npc| npc.id.clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let removed_ids = removed_by_map
            .iter()
            .flatten()
            .cloned()
            .collect::<HashSet<_>>();

        self.pending_npc_hits
            .retain(|pending| !removed_ids.contains(&pending.hit.npc_id));
        for player in self.online.values_mut() {
            crate::player_targets::clear_removed_npc_targets(player, &removed_ids);
        }

        let mut outcome = MapNpcResetOutcome {
            maps: map_names.clone(),
            removed: removed_ids.len(),
            spawned: 0,
        };
        for (((map_name, removed), (_, replacement)), generation) in map_names
            .into_iter()
            .zip(removed_by_map)
            .zip(replacements)
            .zip(generations)
        {
            let map = self
                .maps
                .get_mut(&map_name)
                .expect("matched maps were validated before reset");
            map.source_npc_reset_generation = generation;
            map.retain_npcs(|npc| !npc.owner_name.is_empty());
            map.npc_routes
                .retain(|actor_id, _| !removed_ids.contains(actor_id));
            for owned in &mut map.npcs {
                if removed_ids.contains(&owned.owned_target_id) {
                    owned.owned_target_id.clear();
                    owned.target_player.clear();
                    owned.target_kind = NpcTargetKind::Player;
                    owned.active_ai = false;
                }
            }

            for id in removed {
                map.broadcast(S2cMsg::NpcDespawned { id });
            }
            outcome.spawned = outcome.spawned.saturating_add(replacement.len());
            for mut npc in replacement {
                npc.id = format!(
                    "{}@map-reset-{generation:016x}",
                    runtime_entity_id(&npc.spawn_id)
                );
                let view = npc_view(&npc);
                map.push_npc(npc);
                map.broadcast(S2cMsg::NpcSpawned { npc: view });
            }
        }
        Ok(outcome)
    }

}
