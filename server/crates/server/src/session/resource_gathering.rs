use super::*;

pub(super) struct SourceGatheringRandomPhase {
    pub(super) reward: Option<crate::gathering::ResourceReward>,
    pub(super) floor_id: Option<String>,
    pub(super) floor_index: Option<usize>,
    pub(super) floor_event: Option<S2cMsg>,
    pub(super) node_events: Vec<S2cMsg>,
    pub(super) inventory_changed: bool,
}

/// Which source reward routine places a gathered item on the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceGatheringDropKind {
    /// `SendSpcExploreItem`: around the player, GameMain.cpp:15920-15921.
    Explore,
    /// `SendSpcPeelItem`: around the corpse, GameMain.cpp:16046-16047.
    Peel,
}

pub(super) fn source_gathering_drop_position_with_rng<R: Rng>(
    kind: SourceGatheringDropKind,
    origin_x: u16,
    origin_y: u16,
    rng: &mut R,
) -> (u16, u16) {
    let (spread_x, spread_y) = match kind {
        SourceGatheringDropKind::Explore => (64, 32),
        SourceGatheringDropKind::Peel => (32, 16),
    };
    let x = (i32::from(origin_x) + rng.gen_range(-spread_x..=spread_x))
        .clamp(0, i32::from(u16::MAX)) as u16;
    let y = (i32::from(origin_y) + rng.gen_range(-spread_y..=spread_y))
        .clamp(0, i32::from(u16::MAX)) as u16;
    (x, y)
}

/// Apply the RNG-consuming portion of one selected `SendSpcExploreItem`.
///
/// Keep this synchronous and injectable so the original call sequence stays
/// regression-testable: ordered reward rows, quality, item X/Y, RandomName,
/// placement, then (only after the item identity exists) `InitNpcPos`.
pub(super) fn apply_source_gathering_random_phase_with_rng<R: Rng>(
    world: &mut crate::world::World,
    player: &mut PlayerState,
    pending: &PendingResourceAction,
    npc_index: usize,
    npc_before: &xlqy3_shared::models::NpcInstance,
    catalogue_before: &crate::gathering::SourceGatheringCatalogue,
    rng: &mut R,
) -> Result<SourceGatheringRandomPhase> {
    let reward = world
        .source_gathering
        .roll(pending.interaction, &pending.resource_name, rng);
    let mut reward_item = match reward.as_ref() {
        Some(reward) => {
            let score = crate::gathering::source_quality_roll(reward.required_level, rng);
            let mut item = world
                .data
                .items
                .new_slot(&reward.item_name, 1)
                .with_context(|| {
                    format!(
                        "create gathering reward '{}' from '{}'",
                        reward.item_name, pending.resource_name
                    )
                })
                .map_err(|error| {
                    world.source_gathering = catalogue_before.clone();
                    error
                })?;
            let durability_max = world
                .data
                .items
                .definition(&reward.item_name)
                .map_or(0, |definition| definition.stats.durability_max);
            crate::gathering::apply_source_quality(&mut item, score, durability_max);
            Some(item)
        }
        None => None,
    };
    let peeling = pending.interaction == EntityInteraction::Item;
    let drop_position = reward.as_ref().map(|_| {
        source_gathering_drop_position_with_rng(
            if peeling {
                SourceGatheringDropKind::Peel
            } else {
                SourceGatheringDropKind::Explore
            },
            if peeling { npc_before.x } else { player.x },
            if peeling { npc_before.y } else { player.y },
            rng,
        )
    });

    let mut floor_id = None;
    let mut floor_index = None;
    let mut floor_event = None;
    let mut inventory_changed = false;
    if let (Some(_reward), Some(item), Some((drop_x, drop_y))) =
        (reward.as_ref(), reward_item.take(), drop_position)
    {
        if player.inventory.cursor.is_none() {
            // `KsItem::RandomName` happens before the source chooses the
            // pick slot or protected floor destination.
            for _ in 0..10 {
                let _ = rng.gen_range(0..36);
            }
            // The selected client immediately merges `SendSpcGetItem` into
            // carry inventory and checks TaskLog. Only a full carry list
            // leaves the received item in the pick slot.
            if crate::inventory::add_to_bag(&mut player.inventory, &world.data.items, item.clone())
                .is_err()
            {
                player.inventory.cursor = Some(item);
            }
            inventory_changed = true;
        } else {
            let map = world
                .maps
                .get_mut(&pending.map_id)
                .expect("validated gathering map disappeared before floor reward");
            let index = map.floor_items.len();
            let id = map.drop_item_with_rng(item, drop_x, drop_y, player.name.clone(), rng);
            floor_event = map
                .floor_items
                .iter()
                .rev()
                .find(|floor| floor.id == id)
                .map(|floor| S2cMsg::FloorItem {
                    item: crate::world::floor_item_view(floor),
                    appeared: true,
                });
            floor_id = Some(id);
            floor_index = Some(index);
        }
    }

    // `InitNpcPos` is after RandomName and placement in both the successful
    // cursor and protected-floor branches. A miss reaches this point without
    // consuming quality, position, or identity RNG.
    let reset_position = if (peeling && reward.is_some()) || (!peeling && npc_before.hp <= 1) {
        if npc_before.template.fixed_position {
            Some(crate::passability::SourceNpcPosition {
                x: npc_before.home_x,
                y: npc_before.home_y,
                direction: npc_before.direction,
            })
        } else {
            world
                .data
                .passability
                .random_source_npc_position(&pending.map_id, rng)
        }
    } else {
        None
    };

    let mut node_events = Vec::new();
    {
        let map = world
            .maps
            .get_mut(&pending.map_id)
            .expect("validated gathering map disappeared within one turn");
        let npc = map
            .npcs
            .get_mut(npc_index)
            .filter(|npc| npc.id == pending.npc_id)
            .expect("validated gathering node changed within one turn");
        if peeling {
            if reward.is_some() {
                node_events.push(S2cMsg::NpcDespawned { id: npc.id.clone() });
                if let Some(position) = reset_position {
                    npc.x = position.x;
                    npc.y = position.y;
                    npc.direction = position.direction;
                    npc.hp = npc.template.life_max;
                    npc.state = EntityState::Stand;
                    npc.entity_kind = npc.template.entity_kind;
                    npc.interaction = npc.template.interaction;
                    npc.source_action = npc.template.source_action;
                    npc.relive_timer = 0;
                    npc.ai_timer = 0;
                    npc.death_effect_cleanup_pending = false;
                    npc.clear_target();
                    node_events.push(S2cMsg::NpcSpawned {
                        npc: crate::world::npc_view(npc),
                    });
                }
            }
        } else {
            npc.hp = npc.hp.saturating_sub(1);
        }
        if !peeling && npc.hp <= 0 {
            node_events.push(S2cMsg::NpcDespawned { id: npc.id.clone() });
            if let Some(position) = reset_position {
                npc.x = position.x;
                npc.y = position.y;
                npc.direction = position.direction;
                npc.hp = npc.template.life_max;
                npc.state = EntityState::Stand;
                npc.entity_kind = npc.template.entity_kind;
                npc.interaction = npc.template.interaction;
                npc.source_action = npc.template.source_action;
                npc.relive_timer = 0;
                npc.ai_timer = 0;
                npc.death_effect_cleanup_pending = false;
                npc.clear_target();
                node_events.push(S2cMsg::NpcSpawned {
                    npc: crate::world::npc_view(npc),
                });
            } else {
                npc.state = EntityState::Dead;
            }
        }
    }

    Ok(SourceGatheringRandomPhase {
        reward,
        floor_id,
        floor_index,
        floor_event,
        node_events,
        inventory_changed,
    })
}

/// Complete one selected Windows `SendSpcExploreItem` boundary.
///
/// The world mutex keeps reward-key order, node life/reset, cursor/floor
/// destination, and skill proficiency in one in-memory commit. The accepted
/// player state is mirrored to storage afterward without blocking gameplay.
pub(super) fn complete_pending_resource_action_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    let Some(pending) = player.pending_resource_action.as_ref() else {
        return Ok(());
    };
    if pending.ticks_remaining != 0 {
        return Ok(());
    }
    if pending.treasure {
        return treasure::complete_in(account, revision, player, world, writer);
    }
    let pending = pending.clone();
    let node = format!("{}@{}", pending.resource_name, pending.map_id);
    world.because(player, Cause::of(Kind::Gather, node));
    let before = player.clone();
    let task_transition_before = player.task_state.transition_seq;
    let mut direct_messages = Vec::new();
    let mut inventory_changed = false;
    let mut skill_changed = false;

    {
        let w = &mut *world;
        let expected_state = match pending.interaction {
            EntityInteraction::Item => EntityState::Gather,
            EntityInteraction::Dig => EntityState::Dig,
            EntityInteraction::Gather => EntityState::Gather,
            _ => EntityState::Unspecified,
        };
        let intent = match pending.interaction {
            EntityInteraction::Item => Some(EntityIntent::Item),
            EntityInteraction::Dig => Some(EntityIntent::Dig),
            EntityInteraction::Gather => Some(EntityIntent::Gather),
            _ => None,
        };
        let context = (|| -> std::result::Result<_, &'static str> {
            let intent = intent.ok_or("invalid-resource-interaction")?;
            if player.dead
                || player.is_mounted()
                || player.is_body_transformed()
                || player.on_sale
                || player.map != pending.map_id
                || player.entity_state != expected_state
            {
                return Err("invalid-state");
            }
            let npc = w
                .validate_entity_target(&player.map, player.x, player.y, &pending.npc_id, intent)
                .map_err(|_| "invalid-target-or-range")?;
            if npc.template.name != pending.resource_name {
                return Err("resource-changed-or-depleted");
            }
            if pending.interaction == EntityInteraction::Item {
                if npc.state != EntityState::Dead || npc.hp > 0 {
                    return Err("peeling-target-not-dead");
                }
            } else if npc.hp <= 0 || npc.interaction != pending.interaction {
                return Err("resource-changed-or-depleted");
            }
            let rule = w
                .source_gathering
                .rule(pending.interaction, &npc.template.name)
                .ok_or("unknown-resource-table")?;
            if rule.skill_id != pending.skill_id
                || (pending.interaction != EntityInteraction::Item
                    && rule.source_action != npc.source_action)
            {
                return Err("resource-contract-changed");
            }
            let skill = player
                .skills
                .iter()
                .find(|skill| skill.skill_id == rule.skill_id)
                .ok_or("life-skill-not-learned")?;
            // Remake divergence (owner decision 2026-12-13): the source also
            // wants character level >= node level x 10. Only the skill counts.
            if skill.level < rule.required_level {
                return Err("life-skill-level-too-low");
            }
            let map = w.maps.get(&player.map).ok_or("map-not-loaded")?;
            let npc_index = map
                .npcs
                .iter()
                .position(|npc| npc.id == pending.npc_id)
                .ok_or("resource-changed-or-depleted")?;
            Ok((rule, npc_index, npc.clone()))
        })();

        let (rule, npc_index, npc_before) = match context {
            Ok(context) => context,
            Err(reason) => {
                player.pending_resource_action = None;
                movement::stand(player, player.move_direction);
                player.entity_state = EntityState::Stand;
                // The preparing event carried the stable life-skill identity.
                // Preserve that same correlation on every terminal rejection
                // so the owner can retire the exact progress bar and actor
                // animation even when the resource despawns mid-action.
                let action = correlate_skill_action(
                    rejected_player_action(
                        player,
                        ActionKind::Interact,
                        &pending.npc_id,
                        "",
                        reason,
                    ),
                    &pending.skill_id,
                    0,
                );
                w.snapshot_player_nonblocking(account, revision, player);
                if w.online.contains_key(&player.name) {
                    w.online.insert(player.name.clone(), player.clone());
                }
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(action.clone());
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
                direct_messages.push(action);
                for message in direct_messages {
                    writer.push(Outgoing::Message(message));
                }
                return Ok(());
            }
        };

        let catalogue_before = w.source_gathering.clone();
        let mut rng = rand::thread_rng();
        let random_phase = apply_source_gathering_random_phase_with_rng(
            &mut *w,
            player,
            &pending,
            npc_index,
            &npc_before,
            &catalogue_before,
            &mut rng,
        )?;
        let reward = random_phase.reward;
        let floor_id = random_phase.floor_id;
        let floor_index = random_phase.floor_index;
        let floor_event = random_phase.floor_event;
        let node_events = random_phase.node_events;
        inventory_changed |= random_phase.inventory_changed;

        if reward.is_some() {
            let skill_index = player
                .skills
                .iter()
                .position(|skill| skill.skill_id == rule.skill_id)
                .expect("validated gathering skill disappeared");
            let skill_before = player.skills[skill_index].clone();
            if i32::from(skill_before.level) - i32::from(rule.required_level) < 2 {
                let live_exp =
                    crate::source_flags::live_exp(player, i32::from(rule.required_level) + 1);
                crate::gathering::add_source_live_exp(&mut player.skills[skill_index], live_exp);
            }
            skill_changed = player.skills[skill_index] != skill_before;
            // Old 每日委托: one successful 采集 from this node.
            if rule.interaction == EntityInteraction::Gather {
                let today = crate::rewards::session::today(&w);
                if let Some(ctx) = afk_requests::daily_context(&w, today) {
                    for completed in crate::afk::commissions::record_gather(
                        player,
                        &ctx,
                        &npc_before.template.name,
                        &pending.map_id,
                    ) {
                        inventory_changed = true;
                        direct_messages.push(S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: completed.message,
                        });
                    }
                }
            }
        }
        if let Err(error) = crate::task_objectives::reconcile_item_progress(player) {
            *player = before.clone();
            w.source_gathering = catalogue_before.clone();
            let map = w
                .maps
                .get_mut(&pending.map_id)
                .expect("gathering rollback map disappeared");
            map.npcs[npc_index] = npc_before.clone();
            if let Some(index) = floor_index {
                let removed = map.floor_items.remove(index);
                debug_assert_eq!(floor_id.as_deref(), Some(removed.id.as_str()));
            }
            return Err(error);
        }

        player.pending_resource_action = None;
        movement::stand(player, player.move_direction);
        player.entity_state = EntityState::Stand;
        if random_phase.inventory_changed {
            if let Some(reward) = &reward {
                crate::inventory::record_source_item_receipt(
                    &mut player.inventory,
                    &reward.item_name,
                    1,
                );
            }
        }
        let action = correlate_skill_action(
            player_action_result(
                player,
                ActionKind::Interact,
                if reward.is_some() {
                    ActionResultKind::Hit
                } else {
                    ActionResultKind::Miss
                },
                &pending.npc_id,
                &rule.server_command,
                npc_before.x,
                npc_before.y,
                reward
                    .as_ref()
                    .map(|reward| reward.item_name.as_str())
                    .unwrap_or_default(),
                u32::from(reward.is_some()),
                &pending.map_id,
                if reward.is_some() {
                    ""
                } else {
                    "nothing-found"
                },
            ),
            &rule.skill_id,
            0,
        );

        w.snapshot_player_nonblocking(account, revision, player);
        if w.online.contains_key(&player.name) {
            w.online.insert(player.name.clone(), player.clone());
        }
        let player_view = crate::world::player_view(player, &w.data);
        let map = w
            .maps
            .get(&pending.map_id)
            .expect("committed gathering map disappeared");
        for event in node_events {
            map.broadcast(event);
        }
        if let Some(event) = floor_event {
            map.broadcast(event);
        }
        map.broadcast(action.clone());
        map.broadcast(S2cMsg::NpcChanged { npc: player_view });
        direct_messages.push(action);
        if reward.is_none() {
            // SendSpcExploreItem says 您什么也没有找到; SendSpcPeelItem says
            // 剥取失败 (GameServer GameMain.cpp:15955, 16076).
            let text = if pending.interaction == EntityInteraction::Item {
                xlqy3_shared::tr!("剥取失败")
            } else {
                xlqy3_shared::tr!("您什么也没有找到")
            };
            direct_messages.push(xlqy3_shared::chat_channel::system_text(text));
        }
    }

    for message in direct_messages {
        writer.push(Outgoing::Message(message));
    }
    if inventory_changed {
        writer.push(Outgoing::Message(inventory_update(player)));
    }
    if skill_changed {
        writer.push(Outgoing::Message(S2cMsg::SkillList {
            skills: player.skills.clone().into_inner(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }));
    }
    if player.task_state.transition_seq != task_transition_before {
        writer.push(Outgoing::Message(crate::task_state::snapshot(
            player,
            &world.data,
        )));
    }
    Ok(())
}

