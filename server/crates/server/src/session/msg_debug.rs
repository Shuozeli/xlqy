use super::*;
use xlqy3_shared::models::C2sMsg;

#[allow(unused_variables, clippy::too_many_arguments)]
pub(super) async fn handle(msg: C2sMsg, ctx: &mut MsgCtx<'_>) -> Result<()> {
    let origin = ctx.origin;
    let now_ms = ctx.now_ms;
    let simulation_clock = &ctx.simulation_clock;
    let player = &mut *ctx.player;
    let world = ctx.world;
    let writer = &mut *ctx.writer;
    let map_rx = &mut *ctx.map_rx;
    let visibility = &mut *ctx.visibility;
    let publications = &mut *ctx.publications;
    let teleport_publications = &mut *ctx.teleport_publications;
    let session_teleport_publications = &mut *ctx.session_teleport_publications;
    let floor_pickup_publications = &mut *ctx.floor_pickup_publications;
    let player_state_publications = &mut *ctx.player_state_publications;
    let task_dialogue_publications = &mut *ctx.task_dialogue_publications;
    let task_world_publications = &mut *ctx.task_world_publications;
    let deleted_character_counts = ctx.deleted_character_counts;
    let active_character_names = ctx.active_character_names;
    let task_database_actions = &mut *ctx.task_database_actions;

    match msg {
        C2sMsg::DebugActorBars {
            template_id,
            pet_combat,
            lethal_preview,
            engage_existing_actor,
            expected_actor_id,
            expected_actor_x,
            expected_actor_y,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let (view, npcs, items) = {
                        let w = &mut *job_world;
                        anyhow::ensure!(
                            w.debug_simulation,
                            "debug actor-bar setup is disabled on this server"
                        );
                        if engage_existing_actor {
                            anyhow::ensure!(
                                template_id.is_empty() && !pet_combat && !lethal_preview,
                                "existing-actor engagement cannot replace or reset the actor"
                            );
                            debug_fixture::engage_existing_showcase_pet_combat(
                                &mut *w,
                                player,
                                &expected_actor_id,
                                expected_actor_x,
                                expected_actor_y,
                            )?;
                            return Ok(());
                        }
                        anyhow::ensure!(
                            expected_actor_id.is_empty()
                                && expected_actor_x == 0
                                && expected_actor_y == 0,
                            "expected actor coordinates require existing-actor engagement"
                        );
                        let retired_local_target = clear_npc_target_references(player, |target| {
                            target.starts_with("entity/npc-spawn/debug-preview/")
                        });
                        if retired_local_target {
                            if let Some(online) = w.online.get_mut(&player.name) {
                                *online = player.clone();
                            }
                        }
                        if template_id.is_empty() {
                            for (name, slot, x, y) in [
                                // Blue-grade map monster: explicitly not a BOSS. Keep
                                // it inside the selected client's 128-unit
                                // MAGIC_LOCK_REGION boundary so melee skill scenarios
                                // use the production range gate and the original rich
                                // snapshot can retain its sprite declaration.
                                (
                                    "七彩锦鸡",
                                    "bar-monster",
                                    player.x.saturating_sub(96),
                                    player.y.saturating_add(16),
                                ),
                                // Current explicit BOSS candidate used by the bar matrix.
                                (
                                    "九尾狐妖",
                                    "bar-boss",
                                    player.x.saturating_add(160),
                                    player.y.saturating_add(48),
                                ),
                            ] {
                                let template_id = crate::world::template_id_for_name(name);
                                w.replace_debug_actor_preview(
                                    &player.map,
                                    &template_id,
                                    slot,
                                    x,
                                    y,
                                )?;
                            }
                        } else {
                            let (preview_x, preview_y) = if pet_combat {
                                debug_fixture::pet_combat_preview_position(
                                    &w.data.passability,
                                    &player.map,
                                    player.x,
                                    player.y,
                                )
                                .context("debug pet combat has no reachable preview position")?
                            } else if lethal_preview {
                                debug_fixture::lethal_preview_position(
                                    &w.data.passability,
                                    &player.map,
                                    player.x,
                                    player.y,
                                )
                                .context("debug lethal preview has no clear melee position")?
                            } else {
                                let (offset_x, offset_y) =
                                    debug_fixture::actor_preview_offset(false, lethal_preview);
                                (
                                    player.x.saturating_add(offset_x),
                                    player.y.saturating_add(offset_y),
                                )
                            };
                            w.replace_debug_actor_preview(
                                &player.map,
                                &template_id,
                                "actor",
                                preview_x,
                                preview_y,
                            )?;
                        }
                        // Keep the typed single-target fixture deterministic. Map
                        // backgrounds, scene sprites, resource actors, and friendly
                        // NPCs remain visible, while ordinary source enemies are
                        // removed so an area skill cannot spend its first/only hit on
                        // a nearby population spawn instead of the selected preview
                        // monster. Every requested enemy is installed as that preview
                        // in its own matrix case below.
                        if let Some(map) = w.maps.get_mut(&player.map) {
                            map.retain_npcs(|npc| {
                                let is_preview =
                                    npc.id.starts_with("entity/npc-spawn/debug-preview/");
                                let is_owned_actor = npc.owner_name == player.name
                                    && matches!(
                                        npc.entity_kind,
                                        EntityKind::Pet | EntityKind::Summon
                                    );
                                npc.entity_kind != EntityKind::Enemy || is_preview || is_owned_actor
                            });
                            if lethal_preview {
                                let preview = map
                                    .npcs
                                    .iter_mut()
                                    .find(|npc| npc.id == "entity/npc-spawn/debug-preview/actor")
                                    .context("debug lethal preview actor missing")?;
                                preview.hp = 1;
                                preview.contributions.clear();
                                preview.clear_target();
                            }
                        }
                        if pet_combat {
                            let pet_id = w
                                .maps
                                .get(&player.map)
                                .and_then(|map| {
                                    map.npcs
                                        .iter()
                                        .find(|npc| {
                                            npc.entity_kind == EntityKind::Pet
                                                && npc.owner_name == player.name
                                                && npc.is_alive()
                                        })
                                        .map(|npc| npc.id.clone())
                                })
                                .context("debug pet combat requires a living equipped pet")?;
                            let target_id = "entity/npc-spawn/debug-preview/actor";
                            let map = w.maps.get_mut(&player.map).context("debug map missing")?;
                            let target_index = map
                                .npcs
                                .iter()
                                .position(|npc| npc.id == target_id)
                                .context("debug pet combat target missing")?;
                            let pet_index = map
                                .npcs
                                .iter()
                                .position(|npc| npc.id == pet_id)
                                .context("debug equipped pet missing")?;
                            // The test-build starter pet is intentionally much
                            // stronger than early source NPCs. Keep this one preview
                            // alive long enough to expose its own ordinary AI attack;
                            // pet damage still travels through the normal resolver.
                            debug_fixture::protect_pet_combat_preview(
                                &mut map.npcs[target_index].effects,
                            );
                            anyhow::ensure!(
                                map.reset_debug_owned_actor_position(&pet_id, player.x, player.y),
                                "debug equipped pet could not be reset"
                            );
                            map.npcs[pet_index].owned_target_id = target_id.into();
                            map.npcs[target_index]
                                .target_player
                                .clone_from(&player.name);
                            map.npcs[target_index].target_kind = NpcTargetKind::Pet;
                            map.npcs[target_index].active_ai = true;
                        } else if let Some(map) = w.maps.get_mut(&player.map) {
                            // `previewpetcombat` deliberately leaves both actors
                            // engaged so their ordinary AI can prove outgoing and
                            // incoming pet damage. A later single-skill fixture must
                            // explicitly end that engagement; otherwise the pet can
                            // overwrite the one-slot authoritative action outcome
                            // between 100 ms samples and make the matrix flaky.
                            for npc in &mut map.npcs {
                                if npc.owner_name == player.name
                                    && matches!(
                                        npc.entity_kind,
                                        EntityKind::Pet | EntityKind::Summon
                                    )
                                {
                                    npc.owned_target_id.clear();
                                }
                                if npc.id.starts_with("entity/npc-spawn/debug-preview/") {
                                    npc.clear_target();
                                }
                            }
                        }
                        if lethal_preview {
                            let preview = w
                                .maps
                                .get_mut(&player.map)
                                .and_then(|map| {
                                    map.npcs.iter_mut().find(|npc| {
                                        npc.id == "entity/npc-spawn/debug-preview/actor"
                                    })
                                })
                                .context("debug lethal preview actor missing after target reset")?;
                            // A source idle pass heals one third of an untargeted
                            // monster every ten seconds. Keep this debug-only lethal
                            // fixture attached to the player but with AI disabled so
                            // long reward matrices cannot heal or move the 1-HP target
                            // before an ordinary attack wind-up resolves.
                            preview.target_player.clone_from(&player.name);
                            preview.target_kind = NpcTargetKind::Player;
                            preview.active_ai = false;
                        }
                        let npcs =
                            w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        (w.client_view(&player.map, player.x, player.y), npcs, items)
                    };
                    let snapshot = visibility.replace_with_items(&player.map, view, &npcs, &items);
                    npc_motion::write_projection_in(job_world, &player.map, writer, snapshot)?;
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::DebugSkillFixture {
            skill_id,
            level,
            player_dead,
            player_level,
            learned,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let (template, required_item) = {
                        let w = &mut *job_world;
                        anyhow::ensure!(
                            w.debug_simulation,
                            "debug skill fixture is disabled on this server"
                        );
                        let template =
                            w.data.skills.get_by_id(&skill_id).cloned().ok_or_else(|| {
                                anyhow::anyhow!("unknown debug skill fixture {skill_id}")
                            })?;
                        let runtime_level = level.clamp(1, template.max_level.max(1));
                        let required_item = template
                            .levels
                            .get(usize::from(runtime_level.saturating_sub(1)))
                            .map(|level| level.req_item.clone())
                            .unwrap_or_default();
                        let item = if !learned || required_item.is_empty() {
                            None
                        } else {
                            Some(w.data.items.new_slot(&required_item, 20)?)
                        };
                        (template, item)
                    };

                    player.profession = match template.req_profession.as_str() {
                        "释家" => Profession::Buddhist,
                        "道家" => Profession::Taoist,
                        "儒家" => Profession::Scholar,
                        _ => player.profession,
                    };
                    // Every visual fixture is profession-correct and 三飞; callers may
                    // lower the character level explicitly to exercise source gates.
                    // Do not let one persistent avatar accumulate cross-profession state.
                    player.asc_class = xlqy3_shared::models::AscClass::Third;
                    let fixture_player_level = player_level.clamp(1, 90);
                    player.level = fixture_player_level;
                    player.strength = 10_000;
                    player.celerity = 10_000;
                    player.body = 10_000;
                    player.soul = 10_000;
                    player.numen = i32::MAX / 4;
                    player.fight_pts = i32::MAX / 4;
                    player.live_pts = i32::MAX / 4;
                    player.dead = false;
                    player.mount_id = 0;
                    player.entity_state = EntityState::Stand;
                    player.pending_skill_cast = None;
                    player.pending_item_use = None;
                    player.effects = Default::default();
                    player.skill_cast_attempts_this_second = 0;
                    player.skills.retain(|entry| {
                        entry.skill_id.starts_with("生活/")
                            || entry
                                .skill_id
                                .starts_with(&format!("{}/", template.req_profession))
                    });
                    player.inventory.equip.fill(None);
                    {
                        let w = &mut *job_world;
                        let profession = i32::from(player.profession as u8);
                        let gender = match player.gender {
                            xlqy3_shared::models::Gender::Male => 1,
                            xlqy3_shared::models::Gender::Female => 2,
                        };
                        for equip_slot in 0_u8..=7 {
                            let Some(kind) = crate::equipment::expected_kind(equip_slot) else {
                                continue;
                            };
                            let best = w
                                .data
                                .items
                                .definitions()
                                .filter(|definition| {
                                    definition.kind.source_id == kind
                                        && definition.requirements.level
                                            <= i32::from(fixture_player_level)
                                        && (definition.requirements.profession == 0
                                            || definition.requirements.profession == profession)
                                        && (definition.requirements.gender == 0
                                            || definition.requirements.gender == gender)
                                })
                                .max_by_key(|definition| {
                                    let combat = definition.stats.attack.iter().sum::<i32>()
                                        + definition.stats.defend.iter().sum::<i32>()
                                        + definition.stats.life
                                        + definition.stats.thew
                                        + definition.stats.mana;
                                    (definition.requirements.level, combat)
                                });
                            if let Some(definition) = best {
                                let mut item = w.data.items.new_slot(&definition.name, 1)?;
                                item.item_class = 4;
                                item.quality = 4;
                                player.inventory.equip[usize::from(equip_slot)] = Some(item);
                            }
                        }
                        crate::equipment::recalculate_player(
                            player,
                            &w.data.items,
                            crate::inventory::source_local_day(),
                        );
                    }
                    let runtime_level = level.clamp(1, template.max_level.max(1));
                    if learned {
                        if let Some(entry) = player
                            .skills
                            .iter_mut()
                            .find(|entry| entry.skill_id == template.id)
                        {
                            entry.name.clone_from(&template.name);
                            entry.level = runtime_level;
                            entry.cooldown_ticks = 0;
                        } else {
                            player.skills.push(SkillEntry {
                                skill_id: template.id.clone(),
                                name: template.name.clone(),
                                level: runtime_level,
                                exp: 0,
                                cooldown_ticks: 0,
                            });
                        }
                    } else {
                        player.skills.retain(|entry| entry.skill_id != template.id);
                    }
                    player.quick_skill_ids.fill(String::new());
                    if learned {
                        player.quick_skill_ids[0] =
                            debug_fixture::quick_skill_id(&template).to_owned();
                    }
                    if let Some(item) = required_item {
                        let _ = player.inventory.add_to_bag(item);
                    }
                    let maxima = world_job::run_in(job_world, player, |w, job_player| {
                        world_job::with_player(w, job_player, |w, player| {
                            crate::effects::effective_player_stats(player, &w.data.skills)
                        })
                    });
                    player.life = maxima.life_max;
                    player.mana = maxima.mana_max;
                    player.thew = maxima.thew_max;
                    player.dander = maxima.dander_max;
                    if let Some(skill_level) = learned
                        .then(|| {
                            template
                                .levels
                                .get(usize::from(runtime_level.saturating_sub(1)))
                        })
                        .flatten()
                    {
                        // Some source ultimates spend more dander than a fresh
                        // character's nominal maximum. The production resource gate
                        // remains unchanged; the debug fixture merely primes every
                        // required pool so a visual review reaches the real cast.
                        player.life = player.life.max(skill_level.costs.life);
                        player.mana = player.mana.max(skill_level.costs.mana);
                        player.thew = player.thew.max(skill_level.costs.thew);
                        player.dander = player.dander.max(skill_level.costs.dander);
                    }
                    if player_dead {
                        player.dead = true;
                        player.life = 0;
                        player.entity_state = EntityState::Dead;
                    }
                    // Debug fixtures mutate the same authoritative in-memory player
                    // that production commands do. Keep the online registry coherent
                    // so the next periodic projection cannot restore the pre-fixture
                    // life/state over the selected client.
                    {
                        let w = &mut *job_world;
                        if w.online.contains_key(&player.name) {
                            w.online.insert(player.name.clone(), player.clone());
                        }
                        let view = crate::world::player_view(player, &w.data);
                        if let Some(map) = w.maps.get(&player.map) {
                            map.broadcast(S2cMsg::NpcChanged { npc: view });
                        }
                    }

                    let debug_target_visibility = if crate::skills::source_skill_function(&template)
                        == Some(crate::skills::SourceSkillFunction::Catch)
                    {
                        let w = &mut *job_world;
                        let template_id = xlqy3_shared::tr!("npc-template/npc-list/红蝴蝶");
                        w.replace_debug_actor_preview(
                            &player.map,
                            template_id,
                            "skill-target",
                            player.x.saturating_add(96),
                            player.y.saturating_add(32),
                        )?;
                        if let Some(map) = w.maps.get_mut(&player.map) {
                            if let Some(target) = map
                                .npcs
                                .iter_mut()
                                .find(|npc| npc.spawn_id == "npc-spawn/debug-preview/skill-target")
                            {
                                target.hp = (target.template.life_max / 2).max(1);
                            }
                        }
                        let npcs =
                            w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        Some((w.client_view(&player.map, player.x, player.y), npcs, items))
                    } else if crate::skills::source_skill_function(&template)
                        == Some(crate::skills::SourceSkillFunction::Relive)
                    {
                        // A review fixture must not depend on a second browser's
                        // persisted/random spawn point. Keep a deterministic dead
                        // player beside the caster so the real RELIVE validation and
                        // presentation path can be sampled repeatably.
                        let w = &mut *job_world;
                        let mut target = PlayerState::default();
                        target.name = xlqy3_shared::tr!("回魂测试目标").into();
                        target.map.clone_from(&player.map);
                        target.x = player.x.saturating_add(96);
                        target.y = player.y.saturating_add(32);
                        target.life = 0;
                        target.dead = true;
                        target.entity_state = EntityState::Dead;
                        w.online.insert(target.name.clone(), target);
                        let npcs =
                            w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        Some((w.client_view(&player.map, player.x, player.y), npcs, items))
                    } else if crate::skills::source_skill_function(&template)
                        == Some(crate::skills::SourceSkillFunction::Recover)
                        && template.target_code == "1"
                    {
                        let w = &mut *job_world;
                        let mut target = PlayerState::default();
                        target.name = xlqy3_shared::tr!("恢复测试目标").into();
                        target.map.clone_from(&player.map);
                        target.x = player.x.saturating_add(96);
                        target.y = player.y.saturating_add(32);
                        target.life = 25;
                        target.life_max = 100;
                        target.entity_state = EntityState::Stand;
                        w.online.insert(target.name.clone(), target);
                        let npcs =
                            w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        Some((w.client_view(&player.map, player.x, player.y), npcs, items))
                    } else if crate::skills::source_skill_function(&template)
                        .is_some_and(crate::skills::SourceSkillFunction::is_offensive)
                        && (template.target == "SELF_OR_CASTER_AREA" || template.move_code == 30)
                    {
                        // Caster-area skills use their source AoE around the player,
                        // not around the selected entity. Source move 30 is the
                        // close-range physical lock and must also remain inside its
                        // 128x64 lock region. Keep the preview monster visible but
                        // place it inside the relevant source geometry so this
                        // controlled fixture proves a real impact.
                        let w = &mut *job_world;
                        let aoe_range = template
                            .levels
                            .get(usize::from(runtime_level.saturating_sub(1)))
                            .map(|skill_level| skill_level.timing.aoe_range)
                            .unwrap_or(0)
                            .max(8);
                        let offset = if template.move_code == 30 {
                            96
                        } else {
                            u16::try_from(aoe_range.saturating_sub(2).clamp(4, 64)).unwrap_or(4)
                        };
                        if let Some(map) = w.maps.get_mut(&player.map) {
                            if let Some(target) = map
                                .npcs
                                .iter_mut()
                                .find(|npc| npc.id == "entity/npc-spawn/debug-preview/actor")
                            {
                                target.x = player.x.saturating_add(offset);
                                target.y = player.y;
                                target.home_x = target.x;
                                target.home_y = target.y;
                            }
                        }
                        let npcs =
                            w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                        let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                        Some((w.client_view(&player.map, player.x, player.y), npcs, items))
                    } else {
                        None
                    };

                    send!(writer, attr_update_with(player, &job_world.data));
                    send!(writer, state_update_with(player, &job_world.data));
                    send!(
                        writer,
                        S2cMsg::SkillList {
                            skills: player.skills.clone().into_inner(),
                            quick_skill_ids: player.quick_skill_ids.to_vec(),
                        }
                    );
                    send!(writer, inventory_update(player));
                    if let Some((view, npcs, items)) = debug_target_visibility {
                        let snapshot =
                            visibility.replace_with_items(&player.map, view, &npcs, &items);
                        npc_motion::write_projection_in(job_world, &player.map, writer, snapshot)?;
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
