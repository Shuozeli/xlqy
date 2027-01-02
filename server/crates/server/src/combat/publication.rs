use super::*;

#[derive(Debug)]
pub(super) struct DeferredDropRoll {
    pub(super) drop_section: String,
    pub(super) npc_name: String,
    pub(super) min_drop_count: u8,
    pub(super) max_drop_count: u8,
    pub(super) npc_class: u8,
    pub(super) contributor: String,
    pub(super) task_vars: HashMap<String, i32>,
}


/// Map-visible and cross-session consequences of one resolved NPC hit.
///
/// `process_attack` changes the NPC, but the authenticated session commits
/// the player. Keeping publication
/// here prevents a death, drop, party rotation, or remote reward from escaping
/// before that commit succeeds.
#[derive(Debug)]
pub(crate) struct AttackPublication {
    pub(super) map_id: String,
    pub(super) target_id: String,
    pub(crate) public_events: Vec<S2cMsg>,
    pub(super) remote_rewards: Vec<crate::world::CombatReward>,
    pub(super) deferred_drop_rolls: Vec<DeferredDropRoll>,
    pub(super) drop_x: u16,
    pub(super) drop_y: u16,
    pub(super) rollback_npc: Option<NpcInstance>,
    pub(super) source_script_before: Option<crate::death_scripts::SourceScriptState>,
    pub(super) source_world_messages: Vec<String>,
    pub(super) source_spawns: Vec<crate::death_scripts::SourceSpawnIntent>,
    pub(super) source_logs: Vec<(String, String, String)>,
    pub(super) source_runtime_errors: Vec<String>,
}

impl AttackPublication {
    pub(crate) fn push_public_event(&mut self, event: S2cMsg) {
        self.public_events.push(event);
    }

    pub(crate) fn correlate_skill_action(&mut self, skill_id: &str, client_action_id: u64) {
        for event in &mut self.public_events {
            if let S2cMsg::ActionResult {
                skill_id: event_skill_id,
                client_action_id: event_client_action_id,
                ..
            } = event
            {
                *event_skill_id = skill_id.to_string();
                *event_client_action_id = client_action_id;
            }
        }
    }

    pub(crate) async fn publish(self, world: &SharedWorld) {
        crate::session::world_job::on_world(world, |job_world| self.publish_in(&mut *job_world))
            .await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(crate) fn publish_in(self, world: &mut crate::world::World) {
        for reward in self.remote_rewards {
            let target = reward.target_player.clone();
            world
                .mailboxes
                .combat
                .post(&target, crate::world::CombatSessionEvent::Reward(reward));
        }

        let mut rng = rand::thread_rng();
        let mut dropped_names = Vec::new();
        let mut appeared_items = Vec::new();
        {
            let crate::world::World {
                data: game_data,
                v3,
                source_drops,
                parties,
                maps,
                ..
            } = &mut *world;
            let crate::world::GameData { items, .. } = &**game_data;
            if let Some(map) = maps.get_mut(&self.map_id) {
                for roll in self.deferred_drop_rolls {
                    source_drops.roll_npc_with(
                        &roll.drop_section,
                        &roll.npc_name,
                        roll.min_drop_count,
                        roll.max_drop_count,
                        &roll.task_vars,
                        &mut rng,
                        |drop, rng| {
                            let creation_kind = match drop.kind {
                                crate::loot::SourceDropKind::Item => {
                                    crate::items::SourceNpcDropKind::Specific
                                }
                                crate::loot::SourceDropKind::Common => {
                                    crate::items::SourceNpcDropKind::Common
                                }
                                crate::loot::SourceDropKind::Task => {
                                    crate::items::SourceNpcDropKind::Task
                                }
                            };
                            let name = match drop.kind {
                                crate::loot::SourceDropKind::Task => drop.item_name.as_str(),
                                _ => v3.original_drop(items, &self.map_id, &drop.item_name),
                            };
                            let item = match items.new_npc_drop_slot(
                                name,
                                roll.npc_class,
                                creation_kind,
                                rng,
                            ) {
                                Ok(item) => item,
                                Err(error) => {
                                    tracing::warn!(
                                        item = %drop.item_name,
                                        %error,
                                        "source NPC drop references an invalid item"
                                    );
                                    return;
                                }
                            };
                            let x = (i32::from(self.drop_x) + rng.gen_range(-64..=64))
                                .clamp(0, i32::from(u16::MAX))
                                as u16;
                            let y = (i32::from(self.drop_y) + rng.gen_range(-32..=32))
                                .clamp(0, i32::from(u16::MAX))
                                as u16;
                            let owner = if drop.kind == crate::loot::SourceDropKind::Task {
                                roll.contributor.clone()
                            } else {
                                parties
                                    .find_by_member_mut_for_loot(&roll.contributor)
                                    .map(|party| {
                                        crate::party::XlqyPartyExt::take_loot_owner(
                                            party,
                                            &roll.contributor,
                                        )
                                    })
                                    .unwrap_or_else(|| roll.contributor.clone())
                            };
                            let id = map.drop_item_with_rng(item, x, y, owner, rng);
                            let floor = map
                                .floor_items
                                .iter()
                                .rev()
                                .find(|item| item.id == id)
                                .expect("new source floor item");
                            dropped_names.push(floor.item.name.clone());
                            appeared_items.push(crate::world::floor_item_view(floor));
                        },
                    );
                }
            }
        }

        if let Some(map) = world.maps.get_mut(&self.map_id) {
            for mut event in self.public_events {
                if let S2cMsg::NpcDied { id, drops, .. } = &mut event {
                    if id == &self.target_id {
                        *drops = dropped_names.clone();
                    }
                }
                map.broadcast(event);
            }
            for item in appeared_items {
                map.broadcast(S2cMsg::FloorItem {
                    item,
                    appeared: true,
                });
            }
        }
        for text in self.source_world_messages {
            for map in world.maps.values() {
                map.broadcast(xlqy3_shared::chat_channel::announcement(text.clone()));
            }
        }
        for intent in self.source_spawns {
            world.spawn_source_script_npcs(&intent, &mut rng);
        }
        for (category, subject, detail) in self.source_logs {
            tracing::info!(%category, %subject, %detail, "source death-script log");
        }
        for error in self.source_runtime_errors {
            tracing::warn!(%error, "source death-script runtime error");
        }
    }

    /// Restore a kill reservation when the actor's durable reward cannot be
    /// committed. A dead NPC cannot accept another hit, so this conditional
    /// replacement cannot erase a later contributor's successful attack.
    pub(crate) async fn rollback(&self, world: &SharedWorld) {
        crate::session::world_job::on_world(world, |job_world| self.rollback_in(&mut *job_world))
            .await
    }

    /// [`rollback`] on the world itself (inside a world job).
    pub(crate) fn rollback_in(&self, world: &mut crate::world::World) {
        if let Some(before) = &self.source_script_before {
            world.source_death_scripts.restore_state(before.clone());
        }
        if let Some(before) = &self.rollback_npc {
            if let Some(npc) = world
                .maps
                .get_mut(&self.map_id)
                .and_then(|map| map.find_npc_mut(&self.target_id))
            {
                let reserved_live_hp = self.public_events.iter().find_map(|event| match event {
                    S2cMsg::NpcUpdate { id, hp } if id == &self.target_id => Some(*hp),
                    _ => None,
                });
                if npc.state == EntityState::Dead || reserved_live_hp == Some(npc.hp) {
                    *npc = before.clone();
                }
            }
        }
    }
}

