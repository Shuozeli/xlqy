use super::*;

/// World-visible half of a portal transition. The authenticated session first
/// commits the destination and any fare, then publishes this map membership
/// change so observers can never see a transition that failed to persist.
pub(super) struct TeleportPublication {
    pub(super) old_map: String,
    pub(super) old_player: PlayerState,
    pub(super) player: PlayerState,
    pub(super) action: S2cMsg,
}

/// A pickup reserves the floor item before the player save. Publication is
/// delayed until that save commits; rollback restores the exact reserved item
/// with its remaining ownership and lifetime timers.
pub(super) struct FloorPickupPublication {
    pub(super) map_id: String,
    pub(super) item: xlqy3_shared::models::FloorItem,
    pub(super) index: usize,
    pub(super) action: S2cMsg,
}

/// Equipment/stat mutations update the session copy first. The online combat
/// copy and observer appearance are published only after the durable player
/// row commits.
pub(super) struct PlayerStatePublication {
    pub(super) player: PlayerState,
}

/// One shared-world mutation reserved while an authenticated command is
/// evaluated. The owning player row must commit before its observer packets
/// are released; a failed save restores the exact reservation.
pub(super) enum WorldMutationPublication {
    Attack(crate::combat::AttackPublication),
    Catch(CatchPublication),
    MapEvent(MapEventPublication),
    PlayerSkillEffect(crate::world::PlayerSkillEffect),
    PvpSkill(crate::world::pvp_skill::PvpSkillCast),
    SkillRelocation(SkillRelocationPublication),
    SummonSacrifice(SummonSacrificePublication),
    SummonReplace(crate::summons::SourceSummonIntent),
}

pub(super) struct MapEventPublication {
    pub(super) map_id: String,
    pub(super) event: S2cMsg,
}

pub(super) enum CatchPublication {
    Success {
        map_id: String,
        index: usize,
        before: xlqy3_shared::models::NpcInstance,
        after: xlqy3_shared::models::NpcInstance,
    },
    FailureAggro {
        map_id: String,
        target_id: String,
        player_name: String,
    },
}

pub(super) struct SummonSacrificePublication {
    pub(super) map_id: String,
    pub(super) before: xlqy3_shared::models::NpcInstance,
}

pub(super) struct SkillRelocationPublication {
    pub(super) player: PlayerState,
}

impl From<crate::combat::AttackPublication> for WorldMutationPublication {
    fn from(publication: crate::combat::AttackPublication) -> Self {
        Self::Attack(publication)
    }
}

impl WorldMutationPublication {
    pub(super) async fn rollback(&self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.rollback_in(&mut *job_world)).await
    }

    /// [`rollback`] on the world itself (inside a world job).
    pub(super) fn rollback_in(&self, world: &mut crate::world::World) {
        match self {
            Self::Attack(publication) => publication.rollback_in(world),
            Self::Catch(publication) => publication.rollback_in(world),
            Self::MapEvent(_) => {}
            Self::PlayerSkillEffect(_) => {}
            Self::PvpSkill(_) => {}
            Self::SkillRelocation(_) => {}
            Self::SummonSacrifice(publication) => publication.rollback_in(world),
            Self::SummonReplace(_) => {}
        }
    }

    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        match self {
            Self::Attack(publication) => publication.publish_in(world),
            Self::Catch(publication) => publication.publish_in(world),
            Self::MapEvent(publication) => publication.publish_in(world),
            Self::PlayerSkillEffect(effect) => {
                let target = effect.target_player.clone();
                world.mailboxes.combat.post(
                    &target,
                    crate::world::CombatSessionEvent::PlayerSkillEffect(effect),
                );
            }
            Self::PvpSkill(cast) => world.queue_spc_pk_mpc(&cast),
            Self::SkillRelocation(publication) => publication.publish_in(world),
            Self::SummonSacrifice(publication) => publication.publish_in(world),
            Self::SummonReplace(intent) => {
                world.publish_task_world_actions(vec![
                    crate::task_ir::TaskWorldAction::ReplaceSummon(intent),
                ]);
            }
        }
    }
}

impl SkillRelocationPublication {
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.sync_owned_pet(&self.player);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            let id = crate::world::player_entity_id(&self.player.name);
            map.broadcast(S2cMsg::NpcDespawned { id });
            map.broadcast(S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

impl CatchPublication {
    pub(super) fn rollback_in(&self, world: &mut crate::world::World) {
        let Self::Success {
            map_id,
            index,
            before,
            ..
        } = self
        else {
            return;
        };
        let Some(map) = world.maps.get_mut(map_id) else {
            return;
        };
        if map.npcs.iter().any(|npc| npc.id == before.id) {
            return;
        }
        map.npcs
            .insert((*index).min(map.npcs.len()), before.clone());
    }

    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        match self {
            Self::Success {
                map_id,
                index,
                before,
                after,
            } => {
                let Some(map) = world.maps.get_mut(&map_id) else {
                    return;
                };
                if map.npcs.iter().any(|npc| npc.id == before.id) {
                    return;
                }
                map.broadcast(S2cMsg::NpcDespawned {
                    id: before.id.clone(),
                });
                let view = crate::world::npc_view(&after);
                map.insert_npc_at(index, after);
                map.broadcast(S2cMsg::NpcSpawned { npc: view });
            }
            Self::FailureAggro {
                map_id,
                target_id,
                player_name,
            } => {
                let Some(map) = world.maps.get_mut(&map_id) else {
                    return;
                };
                let Some(npc) = map
                    .find_npc_mut(&target_id)
                    .filter(|npc| npc.is_alive() && npc.target_player.is_empty())
                else {
                    return;
                };
                npc.target_player = player_name;
                npc.target_kind = xlqy3_shared::models::NpcTargetKind::Player;
                npc.active_ai = true;
                let view = crate::world::npc_view(npc);
                map.broadcast(S2cMsg::NpcChanged { npc: view });
            }
        }
    }
}

impl MapEventPublication {
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        if let Some(map) = world.maps.get(&self.map_id) {
            map.broadcast(self.event);
        }
    }
}

impl SummonSacrificePublication {
    pub(super) fn rollback_in(&self, world: &mut crate::world::World) {
        let Some(current) = world
            .maps
            .get_mut(&self.map_id)
            .and_then(|map| map.find_npc_mut(&self.before.id))
        else {
            return;
        };
        if current.entity_kind == EntityKind::Summon
            && current.owner_name == self.before.owner_name
            && current.hp == 0
            && current.state == EntityState::Dead
        {
            *current = self.before.clone();
        }
    }

    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        let Some(map) = world.maps.get(&self.map_id) else {
            return;
        };
        let Some(summon) = map.find_npc(&self.before.id) else {
            return;
        };
        if summon.entity_kind == EntityKind::Summon
            && summon.owner_name == self.before.owner_name
            && summon.hp == 0
            && summon.state == EntityState::Dead
        {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::npc_view(summon),
            });
        }
    }
}

pub(super) fn reserve_owned_summon_sacrifice_in(
    owner: &PlayerState,
    world: &mut crate::world::World,
) -> Option<SummonSacrificePublication> {
    let map = world.maps.get_mut(&owner.map)?;
    let summon = map.npcs.iter_mut().find(|npc| {
        npc.entity_kind == EntityKind::Summon
            && npc.owner_name == owner.name
            && npc.hp > 0
            && npc.state != EntityState::Dead
    })?;
    let before = summon.clone();
    // `SetSpcStateEffect` sets only these two source fields before
    // `SendSummonDie`; unlike combat death, the sacrifice branch does not
    // reset the summon timer or target slots.
    summon.hp = 0;
    summon.state = EntityState::Dead;
    Some(SummonSacrificePublication {
        map_id: owner.map.clone(),
        before,
    })
}

/// A map transition changes connection-local routing as well as durable
/// player state. Keep the new subscription and visibility window private
/// until the player row commits, just like world map publication.
pub(super) struct SessionTeleportPublication {
    pub(super) map_rx: Option<crate::world::MapSubscription>,
    pub(super) visibility: SessionVisibility,
}

impl SessionTeleportPublication {
    pub(super) fn publish(
        self,
        map_rx: &mut Option<crate::world::MapSubscription>,
        visibility: &mut SessionVisibility,
    ) {
        *map_rx = self.map_rx;
        *visibility = self.visibility;
    }
}

/// Source dialogue execution mutates both the durable player and its
/// short-lived interpreter session. Keep the interpreter change private until
/// the player row commits so a rejected save cannot leave the VM ahead of the
/// inventory, rewards, or task variables it changed.
pub(super) struct TaskDialoguePublication {
    pub(super) player_name: String,
    pub(super) before: Option<crate::task_ir::TaskDialogueSession>,
    pub(super) client_variables: HashMap<String, i64>,
    pub(super) screen_fade: crate::task_ir::SourceScreenFadeState,
    pub(super) compact_selection: i64,
    pub(super) after: Option<crate::task_ir::TaskDialogueSession>,
}

pub(super) struct TaskWorldPublication {
    pub(super) actions: Vec<crate::task_ir::TaskWorldAction>,
}

pub(super) struct PlayerIdentityPublication {
    pub(super) old_name: String,
    pub(super) new_name: String,
    pub(super) player: Box<PlayerState>,
}

/// One recalled character, planned in the world: its row is written with the
/// actor's.
pub(super) struct PreparedRemoteRecall {
    pub(super) recall: PlannedRemoteRecall,
}

/// What a committed recall applies to the world.
pub(super) struct PlannedRemoteRecall {
    /// The character as it was, and as it is written (moved).
    pub(super) before: PlayerState,
    pub(super) target: PlayerState,
    pub(super) actor_name: String,
    pub(super) interaction_id: String,
}

/// One teammate's planned mutation: its row is written with the actor's.
pub(super) struct PreparedRemoteTeammateMutation {
    pub(super) plan: TeammatePlan,
}

/// Post-commit observer publication for `SetPartnerBody` or a teammate EXP
/// level-up. The target session owns and applies the state, while the
/// initiating transaction publishes the changed nearby-player projection in
/// deterministic source order.
#[derive(Debug)]
pub(super) struct RemoteTeammatePlayerPublication {
    pub(super) player: PlayerState,
}

/// Client team variables to set on a teammate once the actor's change is
/// committed (stage 3a: checked and applied in the world, without asking the
/// teammate's owner).
pub(super) struct PreparedRemoteClientTeamVariable {
    pub(super) target_name: String,
    pub(super) target_account: String,
    pub(super) variables: Vec<(String, i32)>,
}

/// One recipient's share of a GiveItemToAll, planned in the world: its row is
/// written with the actor's.
pub(super) struct PreparedGlobalItem {
    /// The recipient with the grants received (or queued for pickup), as
    /// it is written.
    pub(super) target: PlayerState,
    pub(super) save_required: bool,
    /// One source `ItemLog("任务奖励")` result per operation. `None` retains
    /// either an exact non-loggable item or a full-list message position
    /// for source-order replay.
    pub(super) audits: Vec<Option<crate::task_ir::TaskAuditIntent>>,
    /// 物品栏已满 lines for a connected recipient, sent after the commit.
    pub(super) post_commit_messages: Vec<String>,
    /// `(intent index, recipient index)` for each operation.
    pub(super) positions: Vec<(usize, usize)>,
}

/// Partner, master or apprentice: who is told about a rename and saved with
/// it.
pub(super) struct PreparedIdentityRename {
    pub(super) tied: Vec<String>,
}

pub(super) struct RemoteTeammateMutationBatch {
    pub(super) target_name: String,
    pub(super) actor_map: String,
    pub(super) party_id: String,
    pub(super) mutations: Vec<crate::task_ir::TaskTeammateMutation>,
}

pub(super) struct RemoteClientTeamVariableBatch {
    pub(super) target_name: String,
    pub(super) actor_map: String,
    pub(super) party_id: String,
    pub(super) variables: Vec<(String, i32)>,
}


impl TaskWorldPublication {
    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        world.publish_task_world_actions(self.actions);
    }
}

impl PlayerIdentityPublication {
    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        world.publish_player_identity_rename(&self.old_name, &self.new_name, self.player.as_ref());
    }
}

impl TaskDialoguePublication {
    pub(super) fn synchronize_durable_variables(&mut self, player: &PlayerState) {
        let durable = source_client_variables(player);
        self.client_variables
            .extend(durable.iter().map(|(name, value)| (name.clone(), *value)));
        if let Some(dialogue) = self.after.as_mut() {
            for (name, value) in durable {
                dialogue.apply_remote_client_task_variable(
                    &name,
                    i32::try_from(value).expect("durable source variable is an i32"),
                );
            }
        }
    }

    pub(super) async fn rollback(&self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.rollback_in(&mut *job_world)).await
    }

    /// [`rollback`] on the world itself (inside a world job).
    pub(super) fn rollback_in(&self, world: &mut crate::world::World) {
        world.task_dialogues.remove(&self.player_name);
        if let Some(dialogue) = &self.before {
            world
                .task_dialogues
                .insert(self.player_name.clone(), dialogue.clone());
        }
    }

    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        world.task_dialogues.remove(&self.player_name);
        if world.owners.linked.contains_key(&self.player_name) {
            world
                .client_script_variables
                .insert(self.player_name.clone(), self.client_variables);
            if let Some(active) = world.owners.linked.get_mut(&self.player_name) {
                active.screen_fade = self.screen_fade;
                active.dialogue_selection = self.compact_selection;
            }
        }
        if let Some(dialogue) = self.after {
            world.task_dialogues.insert(self.player_name, dialogue);
        }
    }
}

impl PlayerStatePublication {
    /// Publish the player the command committed, not the copy its handler
    /// staged. Task objectives, 活跃度 and other follow-up work run between
    /// the two and are already saved; the staged copy would put the older
    /// state back in `World::online`, and the next save (a disconnect, for
    /// example) would write it over the newer one.
    pub(super) fn adopt_committed(&mut self, committed: &PlayerState) {
        // A rename is published on its own, under the old name's entry.
        if self.player.name == committed.name {
            self.player = committed.clone();
        }
    }

    pub(super) async fn publish(self, before: &PlayerState, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(before, &mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, before: &PlayerState, world: &mut crate::world::World) {
        // Only fields present in the nearby-player projection are public.
        // Inventory, gold, numen, task data, and automatic-recovery reserves
        // remain actor-private; life/stat/appearance changes still publish.
        // Compare against the command's pre-mutation actor, not `World::online`:
        // the durable commit installs the new online copy before publications
        // run, so consulting it here suppresses the exact observer transition
        // this publication is responsible for (for example, starting a stall).
        let observer_changed =
            player_observer_projection_changed(before, &self.player, &world.data);
        tracing::debug!(
            player = %self.player.name,
            before_on_sale = before.on_sale,
            after_on_sale = self.player.on_sale,
            observer_changed,
            "committing nearby-player projection"
        );
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.sync_owned_pet(&self.player);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if observer_changed {
            if let Some(map) = world.maps.get(&self.player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(&self.player, &world.data),
                });
            }
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

pub(super) fn player_observer_projection_changed(
    before: &PlayerState,
    after: &PlayerState,
    data: &crate::world::GameData,
) -> bool {
    crate::world::player_view(before, data) != crate::world::player_view(after, data)
}


impl RemoteTeammatePlayerPublication {
    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        // Never resurrect a target which disconnected after the atomic save.
        // While it remains online, install the committed owner proposal and
        // emit the source body-change packet even when the appearance word was
        // already identical.
        if !world.online.contains_key(&self.player.name) {
            return;
        }
        world
            .online
            .insert(self.player.name.clone(), self.player.clone());
        world.sync_owned_pet(&self.player);
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

pub(super) async fn rollback_source_script_state(
    world: &SharedWorld,
    before: Option<&crate::death_scripts::SourceScriptState>,
    drops_before: Option<&crate::loot::SourceDropCatalogue>,
) {
    world_job::on_world(world, |job_world| {
        rollback_source_script_state_in(&mut *job_world, before, drops_before)
    })
    .await
}

/// [`rollback_source_script_state`] on the world itself (inside a world job).
pub(super) fn rollback_source_script_state_in(
    world: &mut crate::world::World,
    before: Option<&crate::death_scripts::SourceScriptState>,
    drops_before: Option<&crate::loot::SourceDropCatalogue>,
) {
    if before.is_some() || drops_before.is_some() {
        if let Some(before) = before {
            world.source_death_scripts.restore_state(before.clone());
        }
        if let Some(before) = drops_before {
            world.source_drops = before.clone();
        }
    }
}

impl FloorPickupPublication {
    pub(super) async fn rollback(&self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.rollback_in(&mut *job_world)).await
    }

    /// [`rollback`] on the world itself (inside a world job).
    pub(super) fn rollback_in(&self, world: &mut crate::world::World) {
        let Some(map) = world.maps.get_mut(&self.map_id) else {
            return;
        };
        if !map.floor_items.iter().any(|item| item.id == self.item.id) {
            map.floor_items
                .insert(self.index.min(map.floor_items.len()), self.item.clone());
        }
    }

    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        if let Some(map) = world.maps.get(&self.map_id) {
            map.broadcast(self.action);
            map.broadcast(S2cMsg::FloorItem {
                item: crate::world::floor_item_view(&self.item),
                appeared: false,
            });
        }
    }
}

impl TeleportPublication {
    pub(super) async fn publish(self, world: &SharedWorld) {
        world_job::on_world(world, |job_world| self.publish_in(&mut *job_world)).await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(super) fn publish_in(self, world: &mut crate::world::World) {
        let departed = S2cMsg::NpcDespawned {
            id: crate::world::player_entity_id(&self.player.name),
        };
        world.publish_distant_team_actor_event(&self.old_player, &departed);
        if let Some(map) = world.maps.get(&self.old_map) {
            map.broadcast(self.action);
            map.broadcast(departed);
        }
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.publish_friend_status(&self.player.name);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            map.broadcast(S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        world.publish_distant_team_actor_event(
            &self.player,
            &S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            },
        );
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
        world.sync_owned_pet(&self.player);
        world.transition_owned_summon(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            self.player.move_direction,
        );
    }
}


/// Roll back all staged world/floor/dialogue publications, script/drop world
/// state, and restore the authenticated player snapshot in one shared step.
pub(super) async fn rollback_authenticated_turn(
    world: &SharedWorld,
    player: &mut PlayerState,
    before: &PlayerState,
    publications: &[WorldMutationPublication],
    floor_pickup_publications: &[FloorPickupPublication],
    task_dialogue_publications: &[TaskDialoguePublication],
    source_script_before: Option<&crate::death_scripts::SourceScriptState>,
    source_drop_before: Option<&crate::loot::SourceDropCatalogue>,
) {
    for publication in publications.iter().rev() {
        publication.rollback(world).await;
    }
    for publication in floor_pickup_publications {
        publication.rollback(world).await;
    }
    for publication in task_dialogue_publications {
        publication.rollback(world).await;
    }
    rollback_source_script_state(world, source_script_before, source_drop_before).await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            restore_authenticated_player_in(player, before, job_world)
        })
    })
    .await;
}
