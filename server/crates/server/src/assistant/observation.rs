use super::*;

#[derive(Debug)]
pub struct WorldObservation {
    pub player: PlayerObservation,
    pub targets: Vec<TargetObservation>,
    pub skills: Vec<SkillObservation>,
}

/// What the player's assistant decides on: what its connection has, as far as
/// it sees. Without a connection only the distance counts.
pub(crate) fn observe_world(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    visibility: Option<&crate::world::SessionVisibility>,
) -> WorldObservation {
    use xlqy3_shared::models::{
        BossKind, EntityInteraction, EntityKind, EntityState, MonsterGrade, NpcTargetKind,
    };

    let team = world.parties.find_by_member(&player.name);
    let today = crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms());
    let auto_open_treasure = player.assistant_profile.config.auto_open_treasure;
    let has_free_bag_slot = crate::treasure::has_free_bag_slot(player);
    let sees = source_npcs::sees(player, world);
    let sent = source_npcs::sent(player, world, visibility);
    let in_sight = sent.iter().copied().filter(|npc| sees(&npc.id, npc.x, npc.y));
    let npcs: Vec<_> = in_sight.collect();
    let mut targets: Vec<TargetObservation> = npcs
        .iter()
        .copied()
        .filter_map(|npc| {
            let capability = match (npc.entity_kind, npc.interaction) {
                (
                    EntityKind::Enemy,
                    EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack,
                ) => {
                    if resource_observation::can_skin(player, world, npc) {
                        TargetCapability::SkinnableCorpse
                    } else {
                        TargetCapability::Enemy
                    }
                }
                (EntityKind::TaskObject, EntityInteraction::Gather)
                    if resource_observation::can_harvest(
                        player,
                        world,
                        npc,
                        EntityInteraction::Gather,
                    ) =>
                {
                    TargetCapability::GatherNode
                }
                (EntityKind::TaskObject, EntityInteraction::Dig)
                    if resource_observation::can_harvest(
                        player,
                        world,
                        npc,
                        EntityInteraction::Dig,
                    ) =>
                {
                    TargetCapability::MineNode
                }
                (EntityKind::TaskObject, EntityInteraction::Item)
                    if auto_open_treasure
                        && crate::treasure::is_openable_chest(
                            npc.entity_kind,
                            npc.interaction,
                            npc.source_action,
                            npc.state,
                        )
                        && (npc.template.name != crate::treasure::LOST_CHEST_NAME
                            || has_free_bag_slot)
                        && crate::treasure::has_valid_key(player, &npc.template.name, today) =>
                {
                    TargetCapability::TreasureChest
                }
                _ => return None,
            };
            let eligible = capability != TargetCapability::Enemy
                || (matches!(npc.source_action, 1 | 2)
                    && npc.state != EntityState::Dead
                    && world.data.passability.is_source_assistant_attack_line_clear(
                        &player.map, player.x, player.y, npc.x, npc.y,
                    ));
            let blocked_by_escape = eligible
                && capability == TargetCapability::Enemy
                && !source_escape_allows_attack(
                    &player.assistant_profile.config.escape,
                    npc.template.source_class,
                );
            Some(TargetObservation {
                entity_id: npc.id.clone(),
                template_id: npc.template.template_id.clone(),
                display_name: npc.template.name.clone(),
                capability,
                level: i32::from(npc.template.level),
                monster_grade: MonsterGrade::from_source_class(npc.template.source_class)
                    as u8,
                boss_kind: BossKind::from_chr_file(&npc.chr_file) as u8,
                targets_player: source_npcs::in_source_npc_list(npc)
                    && npc.target_kind == NpcTargetKind::Player
                    && npc.target_player == player.name,
                source_attack_eligible: eligible && !blocked_by_escape,
                blocked_by_escape,
                x: npc.x,
                y: npc.y,
                source_dead: npc.state == EntityState::Dead,
                life: npc.hp,
                life_max: npc.template.life_max,
                team_damage: npc
                    .contributions
                    .iter()
                    .filter(|entry| {
                        entry.player_name == player.name
                            || team.is_some_and(|team| {
                                (team.members().iter()).any(|member| member.id == entry.player_name)
                            })
                    })
                    .map(|entry| i64::from(entry.damage))
                    .sum(),
            })
        })
        .collect();

    if let Some(map) = world.maps.get(&player.map) {
        let mut items = match visibility {
            Some(visible) => visible.source_floor_items_of(&player.map, &map.floor_items),
            None => map.floor_items.iter().collect(),
        };
        items.retain(|item| sees(&item.id, item.x, item.y));
        targets.extend(items.into_iter().map(|item| TargetObservation {
            entity_id: item.id.clone(),
            template_id: String::new(),
            display_name: item.item.name.clone(),
            capability: TargetCapability::PickupItem,
            level: 0,
            monster_grade: 0,
            boss_kind: 0,
            targets_player: false,
            source_attack_eligible: true,
            blocked_by_escape: false,
            x: item.x,
            y: item.y,
            source_dead: false,
            life: 1,
            life_max: 1,
            team_damage: 0,
        }));
    }

    let skills = player
        .skills
        .iter()
        .filter_map(|entry| {
            let template = world.data.skills.template_for_entry(entry)?;
            let level = crate::skills::runtime_level_for_entry(template, entry)?;
            let function = crate::skills::source_skill_function(template)?;
            let active_castable = function.active_cast_rejection().is_none()
                && function != crate::skills::SourceSkillFunction::Relive
                && crate::skills::source_profession_matches(player, template);
            // Approach until the cast covers the target: an owner-region,
            // line or sector attack cast from the 400x300 limit hits
            // nothing while the companion fights on (player bug #12).
            let range = crate::skills::source_skill_effective_reach(template, &level);
            let aoe = level.timing.aoe_range.max(0).min(i32::from(u16::MAX)) as u16;
            Some(SkillObservation {
                skill_id: entry.skill_id.clone(),
                active_castable,
                offensive: function.is_offensive(),
                requires_enemy_target: function == crate::skills::SourceSkillFunction::Catch
                    || (function.is_offensive() && template.target == "ENTITY"),
                ready: entry.cooldown_ticks == 0 && player.pending_skill_cast.is_none(),
                shortage: crate::skills::source_cast_shortage(player, &level).or_else(|| {
                    (!crate::inventory::has_skill_cast_item(player, &level.req_item))
                        .then_some(crate::skills::CastShortage::Item)
                }),
                target_range_x: range.0,
                target_range_y: range.1,
                aoe_range_x: aoe,
                aoe_range_y: aoe / 2,
            })
        })
        .collect::<Vec<_>>();

    // Source KmSpc::UseSkill resolves a quick key through the learned list.
    // Do not manufacture castable observations from legacy config IDs.

    let active_buffs = player
        .effects
        .active_skills
        .keys()
        .chain(player.effects.received_skills.keys())
        .cloned()
        .collect();
    let pending_resource_target_presence = player.pending_resource_action.as_ref().map(|pending| {
        let present = world
            .maps
            .get(&player.map)
            .and_then(|map| map.find_npc(&pending.npc_id))
            .is_some_and(|npc| {
                let visible = visibility
                    .is_none_or(|visible| visible.source_npc_visible(&player.map, &pending.npc_id));
                if !visible {
                    return false;
                }
                if pending.treasure {
                    crate::treasure::is_openable_chest(
                        npc.entity_kind,
                        npc.interaction,
                        npc.source_action,
                        npc.state,
                    ) && crate::treasure::has_valid_key(player, &npc.template.name, today)
                } else {
                    true
                }
            });
        (pending.npc_id.clone(), present)
    });
    WorldObservation {
        player: PlayerObservation {
            experience: player.exp,
            numen: i64::from(player.numen),
            occupied_bag_slots: player.inventory.bag.iter().flatten().count(),
            package_to_open: auto_open::select(
                player.assistant_profile.config.auto_open_package
                    && !crate::social::is_feud_locked(player),
                &player.inventory,
            ),
            efficiency: player.assistant_profile.config.efficiency.clone(),
            random_charm: if crate::social::is_feud_locked(player) {
                None
            } else {
                crate::travel_scrolls::for_the_assistant(player, world)
            },
            capture: capture::observe(player, world, &npcs),
            protection: protection::observe(player, world, &sent),
            quick_skill_ids: player.quick_skill_ids.clone(),
            basic_attack_target: player.basic_attack_target.clone(),
            has_living_companions: world
                .maps
                .get(&player.map)
                .is_some_and(|map| map.has_living_companion_of(&player.name)),
            pet_is_dead: crate::pets::services::equipped_pet_is_dead(player),
            entity_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            dead: player.dead,
            mounted: player.is_mounted(),
            cast_prepared: crate::session::assistant_cast_is_ready(player),
            casting_or_gathering: matches!(
                player.entity_state,
                xlqy3_shared::models::EntityState::Magic
                    | xlqy3_shared::models::EntityState::Gather
                    | xlqy3_shared::models::EntityState::Dig
            ) || player.pending_skill_cast.is_some()
                || player.pending_resource_action.is_some(),
            pending_resource_target_presence,
            // Assistant.cpp::MainLoop/OnNormal has no gate for vending,
            // crafting, or an item-use delay. Only the source NPC_MAGIC,
            // NPC_GET and NPC_DIG states pause OnNormal above. Individual
            // commands may still be rejected by their ordinary handlers.
            exclusive_activity: false,
            life: player.life,
            life_max: player.life_max,
            mana: player.mana,
            mana_max: player.mana_max,
            thew: player.thew,
            thew_max: player.thew_max,
            active_buffs,
        },
        targets,
        skills,
    }
}

