use super::fixture::Fixture;
use crate::assistant::{self, TargetCapability};
use xlqy3_shared::models::*;

#[tokio::test]
async fn source_corpse_is_observed_as_skinnable_without_changing_its_interaction() {
    // Arrange
    let fixture = Fixture::new().await;
    let world = fixture.world.lease().await;
    let npc = &world.maps[&fixture.player.location.map].npcs[0];
    assert_eq!(npc.template.name, "雪貂");
    assert!(matches!(
        npc.interaction,
        EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
    ));
    // Act
    let observed = assistant::observe_world(&fixture.player, &world);
    // Assert
    let target = observed
        .targets
        .iter()
        .find(|t| t.entity_id == fixture.corpse_id)
        .unwrap();
    assert_eq!(target.capability, TargetCapability::SkinnableCorpse);
    assert_eq!(target.life, 0);
}

#[tokio::test]
async fn source_corpse_with_unlearned_or_underlevel_skill_is_not_a_skin_target() {
    for level in [None, Some(2)] {
        // Arrange
        let mut fixture = Fixture::new().await;
        if let Some(level) = level {
            fixture.player.skills[0].level = level;
        } else {
            fixture.player.skills.clear();
        }
        let world = fixture.world.lease().await;
        // Act
        let observed = assistant::observe_world(&fixture.player, &world);
        // Assert
        assert!(!observed
            .targets
            .iter()
            .any(|t| t.capability == TargetCapability::SkinnableCorpse));
    }
}

async fn arrange_ranked_source_resource(
    fixture: &mut Fixture,
    interaction: EntityInteraction,
) -> (String, String, u8) {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = fixture.world.lease().await;
    world.data_mut().npc_templates.extend(
        crate::world::load_npc_templates(&data)
            .unwrap()
            .into_iter()
            .map(|(id, template)| (id, template.into())),
    );
    let (source_index, rule) = world
        .source_gathering
        .resource_names(interaction)
        .into_iter()
        .enumerate()
        .find_map(|(index, name)| {
            world
                .source_gathering
                .rule(interaction, &name)
                .filter(|rule| rule.required_level > 0)
                .map(|rule| (index, rule))
        })
        .expect("ranked source resource");
    let views = world
        .replace_debug_resource_showcase(
            &fixture.player.location.map,
            fixture.player.location.x,
            fixture.player.location.y,
            interaction,
            source_index,
            0,
            true,
            false,
        )
        .unwrap();
    assert_eq!(views.len(), 1);
    let result = (views[0].id.clone(), rule.skill_id, rule.required_level);
    drop(world);
    fixture.introduce_npc(views[0].clone());
    result
}

#[tokio::test]
async fn unlearned_or_underlevel_gathering_skills_do_not_select_source_nodes() {
    for interaction in [EntityInteraction::Gather, EntityInteraction::Dig] {
        // Arrange
        let mut fixture = Fixture::new().await;
        let (target_id, skill_id, required_level) =
            arrange_ranked_source_resource(&mut fixture, interaction).await;
        fixture.player.skills.clear();

        // Act / Assert: a missing learned entry is filtered before pursuit.
        let world = fixture.world.lease().await;
        let observed = assistant::observe_world(&fixture.player, &world);
        assert!(!observed
            .targets
            .iter()
            .any(|target| target.entity_id == target_id));
        drop(world);

        // Act / Assert: the exact stable skill one level short is also not a
        // candidate, matching IsNpcCanBeGet/IsNpcCanBeDig before selection.
        fixture.player.skills = vec![SkillEntry {
            skill_id,
            level: required_level - 1,
            ..Default::default()
        }];
        let world = fixture.world.lease().await;
        let observed = assistant::observe_world(&fixture.player, &world);
        assert!(!observed
            .targets
            .iter()
            .any(|target| target.entity_id == target_id));
    }
}

#[tokio::test]
async fn exact_required_gathering_skill_level_selects_the_source_node() {
    for interaction in [EntityInteraction::Gather, EntityInteraction::Dig] {
        // Arrange
        let mut fixture = Fixture::new().await;
        let (target_id, skill_id, required_level) =
            arrange_ranked_source_resource(&mut fixture, interaction).await;
        fixture.player.skills = vec![SkillEntry {
            skill_id,
            level: required_level,
            ..Default::default()
        }];
        let world = fixture.world.lease().await;

        // Act
        let observed = assistant::observe_world(&fixture.player, &world);

        // Assert
        assert!(observed
            .targets
            .iter()
            .any(|target| target.entity_id == target_id));
    }
}

#[tokio::test]
async fn real_session_does_not_pursue_or_use_an_underlevel_gathering_node() {
    // Arrange
    let mut fixture = Fixture::new().await;
    let (target_id, skill_id, required_level) =
        arrange_ranked_source_resource(&mut fixture, EntityInteraction::Gather).await;
    fixture.player.skills = vec![SkillEntry {
        skill_id,
        level: required_level - 1,
        ..Default::default()
    }];
    {
        let mut world = fixture.world.lease().await;
        world
            .assistant_runtimes
            .get_mut(&fixture.player.name)
            .unwrap()
            .update_config(assistant::Config {
                activities: vec![assistant::ActivityConfig {
                    kind: assistant::ActivityKind::Gather,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: vec![],
                support_skills: vec![],
            })
            .unwrap();
        world
            .online
            .insert(fixture.player.name.clone(), fixture.player.clone());
    }
    fixture.step(0).await;

    // Act
    let messages = fixture.step(1_000).await;

    // Assert: the production session may fall through to RandomMove, but it
    // must never cache, chase, or dispatch the ineligible source node.
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert!(messages.iter().all(|message| !matches!(
        message,
        S2cMsg::ActionResult { target_id: actual, .. } if actual == &target_id
    )));
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert!(runtime
        .target
        .as_ref()
        .is_none_or(|target| target.entity_id != target_id));
    assert_eq!(runtime.statistics.gather_attempts, 0);
    assert!(world
        .assistant_navigations
        .get(&fixture.player.name)
        .is_none_or(|navigation| navigation.target_entity_id != target_id));
    assert!(world.maps[&fixture.player.location.map]
        .npcs
        .iter()
        .any(|npc| npc.id == target_id));
}

#[tokio::test]
async fn living_unknown_wrong_kind_or_inconsistent_dead_state_is_not_skinnable() {
    for boundary in ["alive", "unknown-table", "pet", "wrong-state"] {
        // Arrange
        let fixture = Fixture::new().await;
        let mut world = fixture.world.lease().await;
        let npc = &mut world
            .maps
            .get_mut(&fixture.player.location.map)
            .unwrap()
            .npcs[0];
        match boundary {
            "alive" => {
                npc.hp = npc.template.life_max;
                npc.state = EntityState::Stand;
                npc.relive_timer = 0;
            }
            "unknown-table" => npc.template_mut().name = "未定义剥取表".into(),
            "pet" => npc.entity_kind = EntityKind::Pet,
            _ => npc.state = EntityState::Stand,
        }
        // Act
        let observed = assistant::observe_world(&fixture.player, &world);
        // Assert
        assert!(
            !observed
                .targets
                .iter()
                .any(|t| t.capability == TargetCapability::SkinnableCorpse),
            "{boundary}"
        );
    }
}

#[tokio::test]
async fn actual_assistant_session_starts_the_normal_five_second_peeling_action() {
    // Arrange
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    // Act
    let messages = fixture.step(1_000).await;
    // Assert: decode the actual production response, not an intent or click log.
    assert!(
        messages.iter().any(|m| matches!(m, S2cMsg::ActionResult {
        result: ActionResultKind::Accepted, target_id, skill_id, reason, ..
    } if target_id == &fixture.corpse_id && skill_id == "生活/剥取" && reason == "preparing")),
        "{messages:?}"
    );
    let pending = fixture
        .player
        .pending
        .pending_resource_action
        .as_ref()
        .expect("real resource timer");
    assert_eq!(pending.npc_id, fixture.corpse_id);
    assert_eq!(pending.interaction, EntityInteraction::Item);
    assert_eq!(pending.ticks_remaining, 5);
    assert_eq!(fixture.player.actor.entity_state, EntityState::Gather);
    let world = fixture.world.lease().await;
    assert_eq!(
        world.online[&fixture.player.name].actor.entity_state,
        EntityState::Gather
    );
    assert!(world.assistant_runtimes[&fixture.player.name]
        .pending_action_id
        .is_some());
}

#[tokio::test]
async fn mounted_assistant_dismounts_before_starting_the_source_resource_action() {
    // Arrange: source AutoPeel calls GetDownMount before PeelNpc. Keep the
    // ordinary mounted server state so the production resource handler would
    // reject the action if the assistant skipped that preparation.
    let mut fixture = Fixture::new().await;
    fixture.player.inventory.equip[8] = Some(ItemSlot {
        name: "浮云".into(),
        kind: 7,
        quantity: 1,
        ..ItemSlot::default()
    });
    fixture.player.mount_active = true;
    {
        let world = fixture.world.lease().await;
        assert!(world.data.mounts.synchronize_player(&mut fixture.player));
    }
    assert!(fixture.player.is_mounted());
    {
        let mut world = fixture.world.lease().await;
        let online = world.online.get_mut(&fixture.player.name).unwrap();
        online.mount_active = true;
        online.derived.mount_id = 1;
    }
    fixture.step(0).await;

    // Act
    let messages = fixture.step(1_000).await;

    // Assert: the normal SetMount command is applied before the ordinary
    // ResourceAction command, so no mounted invalid-state loop can begin.
    assert!(!fixture.player.is_mounted(), "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, S2cMsg::ActionResult {
            result: ActionResultKind::Accepted,
            target_id,
            skill_id,
            reason,
            ..
        } if target_id == &fixture.corpse_id
            && skill_id == "生活/剥取"
            && reason == "preparing")),
        "{messages:?}"
    );
    let pending = fixture
        .player
        .pending
        .pending_resource_action
        .as_ref()
        .expect("resource action starts after dismount");
    assert_eq!(pending.npc_id, fixture.corpse_id);
    assert_eq!(pending.ticks_remaining, 5);
}

async fn arrange_resource_counterattack(
    fixture: &mut Fixture,
    attacking: bool,
) -> (String, String) {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let attack = skills.get_by_id("儒家/火系/001").unwrap();
    let attack_id = attack.id.clone();
    let attack_name = attack.name.clone();
    fixture.player.profile.profession = Profession::Scholar;
    fixture.player.skills.push(SkillEntry {
        skill_id: attack_id.clone(),
        name: attack_name,
        level: 1,
        ..Default::default()
    });
    fixture.player.quick_skill_ids[0] = attack_id.clone();
    let (attacker_id, attacker_view) = {
        let mut world = fixture.world.lease().await;
        world.data_mut().skills = skills;
        world.data_mut().npc_templates.insert(
            "source-resource-attacker".into(),
            NpcTemplate {
                template_id: "source-resource-attacker".into(),
                name: "剥取反击测试怪".into(),
                entity_kind: EntityKind::Enemy,
                interaction: EntityInteraction::PassiveAttack,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        world.spawn_map(
            &fixture.player.location.map,
            &[("source-resource-attacker".into(), 1, 1_050, 1_000)],
        );
        let attacker = world
            .maps
            .get_mut(&fixture.player.location.map)
            .unwrap()
            .npcs
            .iter_mut()
            .find(|npc| npc.template.template_id == "source-resource-attacker")
            .unwrap();
        if attacking {
            attacker.target_kind = NpcTargetKind::Player;
            attacker.target_player = fixture.player.name.clone();
        }
        let attacker_id = attacker.id.clone();
        let attacker_view = crate::world::npc_view(attacker);
        world
            .online
            .insert(fixture.player.name.clone(), fixture.player.clone());
        let resource_activity = world.assistant_runtimes[&fixture.player.name]
            .config
            .as_ref()
            .expect("running resource configuration")
            .activities[0]
            .kind;
        world
            .assistant_runtimes
            .get_mut(&fixture.player.name)
            .unwrap()
            .update_config(assistant::Config {
                activities: vec![assistant::ActivityConfig {
                    kind: resource_activity,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: vec![assistant::SkillSlot {
                    disabled: false,
                    quick_slot: Some(0),
                    min_interval_ms: 0,
                    min_nearby_targets: 0,
                    target_life_below_percent: 100,
                    actor_life_above_percent: 0,
                    actor_mana_above_percent: 0,
                    actor_thew_above_percent: 0,
                    boss_only: false,
                    require_buff_absent: String::new(),
                }],
                support_skills: vec![],
            })
            .unwrap();
        (attacker_id, attacker_view)
    };
    fixture.introduce_npc(attacker_view);
    (attacker_id, attack_id)
}

#[tokio::test]
async fn real_session_counterattacks_the_player_attacker_before_peeling_with_combat_disabled() {
    // Arrange: preserve the source corpse as AutoPeel's candidate, but add a
    // live source-list NPC whose m_Object equivalent is this exact player.
    let mut fixture = Fixture::new().await;
    let (attacker_id, attack_id) = arrange_resource_counterattack(&mut fixture, true).await;
    fixture.step(0).await;

    // Act
    let messages = fixture.step(1_000).await;

    // Assert: this is the ordinary session command path, not only a reducer
    // intent. Auto-combat is absent from the config, yet the attacker receives
    // the accepted spell and the corpse never starts a resource timer.
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert!(fixture.player.cast.pending_skill_cast.is_none());
    assert_eq!(fixture.player.skills[1].cooldown_ticks, 2);
    assert_eq!(fixture.player.pools.mana, 992);
    assert!(
        messages.iter().any(|message| matches!(
            message,
            S2cMsg::ActionResult {
                result: ActionResultKind::Accepted,
                target_id,
                skill_id,
                ..
            } if target_id == &attacker_id && skill_id == &attack_id
        )),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|message| matches!(
            message,
            S2cMsg::SkillPresentation {
                kind: SkillPresentationKind::Released,
                target_id,
                skill_id,
                ..
            } if target_id == &attacker_id && skill_id == &attack_id
        )),
        "{messages:?}"
    );
}

#[tokio::test]
async fn real_session_cancels_an_active_peeling_bar_then_releases_the_counterattack_spell() {
    // Arrange: begin the ordinary five-second peeling action while the nearby
    // enemy is idle, then make that same source-list NPC target the player.
    let mut fixture = Fixture::new().await;
    let (attacker_id, attack_id) = arrange_resource_counterattack(&mut fixture, false).await;
    fixture.step(0).await;
    fixture.step(1_000).await;
    assert_eq!(
        fixture
            .player
            .pending
            .pending_resource_action
            .as_ref()
            .expect("peeling preparation")
            .npc_id,
        fixture.corpse_id
    );
    {
        let mut world = fixture.world.lease().await;
        let attacker = world
            .maps
            .get_mut(&fixture.player.location.map)
            .unwrap()
            .npcs
            .iter_mut()
            .find(|npc| npc.id == attacker_id)
            .unwrap();
        attacker.target_kind = NpcTargetKind::Player;
        attacker.target_player = fixture.player.name.clone();
    }

    // Act
    let messages = fixture.step(1_000).await;

    // Assert: normal Stand authority retires the exact resource bar before the
    // same callback executes the ordinary skill command against the attacker.
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert_eq!(fixture.player.actor.entity_state, EntityState::Magic);
    assert_eq!(fixture.player.skills[1].cooldown_ticks, 2);
    assert_eq!(fixture.player.pools.mana, 992);
    let interrupted_index = messages
        .iter()
        .position(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    result: ActionResultKind::Rejected,
                    target_id,
                    skill_id,
                    reason,
                    ..
                } if target_id == &fixture.corpse_id
                    && skill_id == "生活/剥取"
                    && reason == "interrupted-by-action"
            )
        })
        .expect("resource interruption receipt");
    let spell_index = messages
        .iter()
        .position(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    result: ActionResultKind::Accepted,
                    target_id,
                    skill_id,
                    ..
                } if target_id == &attacker_id && skill_id == &attack_id
            )
        })
        .expect("counterattack acceptance");
    assert!(interrupted_index < spell_index, "{messages:?}");
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::Released,
            target_id,
            skill_id,
            ..
        } if target_id == &attacker_id && skill_id == &attack_id
    )));
}

#[tokio::test]
async fn vanished_resource_stands_on_the_next_assistant_callback_before_counterattacking() {
    for interaction in [
        EntityInteraction::Gather,
        EntityInteraction::Dig,
        EntityInteraction::Item,
    ] {
        // Arrange: start an ordinary resource progress timer, then remove its
        // NPC while a nearby enemy begins targeting the player.
        let mut fixture = Fixture::new().await;
        let (resource_id, resource_skill) = if interaction == EntityInteraction::Item {
            (fixture.corpse_id.clone(), "生活/剥取".to_string())
        } else {
            let (id, skill_id, required_level) =
                arrange_ranked_source_resource(&mut fixture, interaction).await;
            fixture.player.skills = vec![SkillEntry {
                skill_id: skill_id.clone(),
                level: required_level,
                ..Default::default()
            }];
            let activity = match interaction {
                EntityInteraction::Gather => assistant::ActivityKind::Gather,
                EntityInteraction::Dig => assistant::ActivityKind::Mine,
                _ => unreachable!(),
            };
            let mut world = fixture.world.lease().await;
            world
                .assistant_runtimes
                .get_mut(&fixture.player.name)
                .unwrap()
                .update_config(assistant::Config {
                    activities: vec![assistant::ActivityConfig {
                        kind: activity,
                        enabled: true,
                        filter: Default::default(),
                    }],
                    attack_skills: vec![],
                    support_skills: vec![],
                })
                .unwrap();
            (id, skill_id)
        };
        let (attacker_id, attack_skill) = arrange_resource_counterattack(&mut fixture, false).await;
        fixture.step(0).await;
        let preparing = fixture.step(1_000).await;
        assert!(
            preparing.iter().any(|message| matches!(
                message,
                S2cMsg::ActionResult {
                    result: ActionResultKind::Accepted,
                    target_id,
                    skill_id,
                    reason,
                    ..
                } if target_id == &resource_id
                    && skill_id == &resource_skill
                    && reason == "preparing"
            )),
            "{interaction:?}: {preparing:?}"
        );
        assert!(fixture
            .player
            .pending
            .pending_resource_action
            .as_ref()
            .is_some_and(|pending| {
                pending.npc_id == resource_id && pending.ticks_remaining > 1
            }));
        {
            let mut world = fixture.world.lease().await;
            let map = world.maps.get_mut(&fixture.player.location.map).unwrap();
            map.npcs.retain(|npc| npc.id != resource_id);
            let attacker = map
                .npcs
                .iter_mut()
                .find(|npc| npc.id == attacker_id)
                .unwrap();
            attacker.target_kind = NpcTargetKind::Player;
            attacker.target_player = fixture.player.name.clone();
        }

        // Act: only one assistant callback passes; the five-second effect
        // timer has not run and cannot be responsible for this cancellation.
        let messages = fixture.step(1_000).await;

        // Assert: the missing NPC wins over the attacker and the exact
        // preparing skill is retired through the ordinary Stand command.
        assert!(
            fixture.player.pending.pending_resource_action.is_none(),
            "{interaction:?}"
        );
        assert_eq!(
            fixture.player.actor.entity_state,
            EntityState::Stand,
            "{interaction:?}"
        );
        assert!(
            messages.iter().any(|message| matches!(
                message,
                S2cMsg::ActionResult {
                    kind: ActionKind::Interact,
                    result: ActionResultKind::Rejected,
                    target_id,
                    skill_id,
                    reason,
                    ..
                } if target_id == &resource_id
                    && skill_id == &resource_skill
                    && reason == "interrupted-by-action"
            )),
            "{interaction:?}: {messages:?}"
        );
        assert!(
            messages.iter().all(|message| !matches!(
                message,
                S2cMsg::ActionResult {
                    result: ActionResultKind::Accepted,
                    target_id,
                    skill_id,
                    ..
                } if target_id == &attacker_id && skill_id == &attack_skill
            )),
            "{interaction:?}: {messages:?}"
        );
        let world = fixture.world.lease().await;
        assert!(
            world.assistant_runtimes[&fixture.player.name]
                .pending_action_id
                .is_none(),
            "{interaction:?}"
        );
    }
}

#[tokio::test]
async fn assistant_started_peeling_completes_through_the_ordinary_effect_timer() {
    // Arrange: retain the normal server's random drop result, not a guaranteed-reward override.
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    fixture.step(1_000).await;
    for remaining in [4, 3, 2, 1] {
        fixture.effect_second().await;
        assert_eq!(
            fixture
                .player
                .pending
                .pending_resource_action
                .as_ref()
                .unwrap()
                .ticks_remaining,
            remaining
        );
    }
    // Act: the fifth real effect callback, not an injected timer completion.
    let messages = fixture.effect_second().await;
    // Assert: both legitimate source RNG outcomes must terminate the action.
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert_eq!(fixture.player.actor.entity_state, EntityState::Stand);
    assert!(
        messages.iter().any(|m| matches!(m, S2cMsg::ActionResult {
        result: ActionResultKind::Hit | ActionResultKind::Miss, target_id, skill_id, ..
    } if target_id == &fixture.corpse_id && skill_id == "生活/剥取")),
        "{messages:?}"
    );
    let world = fixture.world.lease().await;
    assert_eq!(
        world.online[&fixture.player.name].actor.entity_state,
        EntityState::Stand
    );
}

#[tokio::test]
async fn peeling_checks_skill_level_without_a_gathering_player_level_gate() {
    // Arrange: source 疯羊 requires peeling skill 2. The character is level
    // 19, below the gather/mining-only level 20 threshold.
    let mut fixture = Fixture::new().await;
    fixture.player.progress.level = 19;
    fixture.player.skills[0].level = 2;
    let (sheep_id, sheep_view) = {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut world = fixture.world.lease().await;
        world.data_mut().npc_templates.extend(
            crate::world::load_npc_templates(&data)
                .unwrap()
                .into_iter()
                .map(|(id, template)| (id, template.into())),
        );
        let names = world
            .source_gathering
            .resource_names(EntityInteraction::Item);
        let index = names.iter().position(|name| name == "疯羊").unwrap();
        let rule = world
            .source_gathering
            .rule(EntityInteraction::Item, "疯羊")
            .unwrap();
        assert_eq!(rule.required_level, 2);
        let views = world
            .replace_debug_resource_showcase(
                &fixture.player.location.map,
                fixture.player.location.x,
                fixture.player.location.y,
                EntityInteraction::Item,
                index,
                0,
                true,
                false,
            )
            .unwrap();
        assert_eq!(views.len(), 1);
        world
            .online
            .insert(fixture.player.name.clone(), fixture.player.clone());
        (views[0].id.clone(), views[0].clone())
    };
    fixture.introduce_npc(sheep_view);
    fixture.step(0).await;

    // Act: accept the ordinary assistant command and run its full effect timer.
    let preparing = fixture.step(1_000).await;
    let mut completed = Vec::new();
    for _ in 0..5 {
        completed = fixture.effect_second().await;
    }

    // Assert: both validation points accept the same source peeling rule.
    assert!(
        preparing.iter().any(|message| matches!(
            message,
            S2cMsg::ActionResult {
                result: ActionResultKind::Accepted,
                target_id,
                skill_id,
                reason,
                ..
            } if target_id == &sheep_id
                && skill_id == "生活/剥取"
                && reason == "preparing"
        )),
        "{preparing:?}"
    );
    assert!(
        completed.iter().any(|message| matches!(
            message,
            S2cMsg::ActionResult {
                result: ActionResultKind::Hit | ActionResultKind::Miss,
                target_id,
                skill_id,
                ..
            } if target_id == &sheep_id && skill_id == "生活/剥取"
        )),
        "{completed:?}"
    );
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert_eq!(fixture.player.actor.entity_state, EntityState::Stand);
}

#[tokio::test]
async fn resource_removed_mid_preparation_retires_the_correlated_action() {
    // Arrange: begin the ordinary five-second peeling action, then remove its
    // authoritative target before the completion callback.
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    fixture.step(1_000).await;
    {
        let mut world = fixture.world.lease().await;
        world
            .maps
            .get_mut(&fixture.player.location.map)
            .unwrap()
            .npcs
            .retain(|npc| npc.id != fixture.corpse_id);
    }
    for _ in 0..4 {
        fixture.effect_second().await;
    }

    // Act
    let messages = fixture.effect_second().await;

    // Assert: the terminal rejection names the same stable skill as the
    // preparing event, allowing the browser to clear its resource loop.
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert_eq!(fixture.player.actor.entity_state, EntityState::Stand);
    assert!(!fixture.player.motion.move_running);
    assert!(
        messages.iter().any(|message| matches!(
            message,
            S2cMsg::ActionResult {
                kind: ActionKind::Interact,
                result: ActionResultKind::Rejected,
                target_id,
                skill_id,
                reason,
                ..
            } if target_id == &fixture.corpse_id
                && skill_id == "生活/剥取"
                && reason == "invalid-target-or-range"
        )),
        "{messages:?}"
    );
    let world = fixture.world.lease().await;
    assert_eq!(
        world.online[&fixture.player.name].actor.entity_state,
        EntityState::Stand
    );
}

#[tokio::test]
async fn unreachable_gather_target_is_retried_to_the_source_limit_then_ignored_locally() {
    // Arrange: keep the real source gathering catalogue and production
    // session callback, but isolate the actor and one herb on passable cells
    // separated by an otherwise blocked map. FindPath must reject every chase.
    let mut fixture = Fixture::new().await;
    fixture.player.skills = vec![SkillEntry {
        skill_id: "生活/采集".into(),
        name: "摘取".into(),
        level: 10,
        ..Default::default()
    }];
    let (target_id, target_view) = {
        let mut world = fixture.world.lease().await;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        world.data_mut().npc_templates.extend(
            crate::world::load_npc_templates(&data)
                .unwrap()
                .into_iter()
                .map(|(id, template)| (id, template.into())),
        );
        let views = world
            .replace_debug_resource_showcase(
                &fixture.player.location.map,
                1_400,
                fixture.player.location.y,
                EntityInteraction::Gather,
                0,
                0,
                true,
                false,
            )
            .unwrap();
        assert_eq!(views.len(), 1);
        let target_id = views[0].id.clone();
        let mut cells = vec![crate::passability::MAP_OBST; 128 * 128];
        let actor_cell = usize::from(fixture.player.location.y / crate::passability::CELL_HEIGHT)
            * 128
            + usize::from(fixture.player.location.x / crate::passability::CELL_WIDTH);
        let target_cell = usize::from(views[0].y / crate::passability::CELL_HEIGHT) * 128
            + usize::from(views[0].x / crate::passability::CELL_WIDTH);
        cells[actor_cell] = 0;
        cells[target_cell] = 0;
        world
            .data_mut()
            .passability
            .insert_test_map(&fixture.player.location.map, 128, 128, cells);
        world
            .assistant_runtimes
            .get_mut(&fixture.player.name)
            .unwrap()
            .update_config(assistant::Config {
                activities: vec![assistant::ActivityConfig {
                    kind: assistant::ActivityKind::Gather,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: vec![],
                support_skills: vec![],
            })
            .unwrap();
        world
            .online
            .insert(fixture.player.name.clone(), fixture.player.clone());
        (target_id, views[0].clone())
    };
    fixture.introduce_npc(target_view);
    fixture.step(0).await;

    // Act / Assert: source AutoGet keeps m_GetNpc and consumes one shared
    // m_AttackCount on every failed DoRun. It must not reacquire with count 0.
    for expected_failures in 1..=5 {
        fixture.step(1_000).await;
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!(
            runtime
                .target
                .as_ref()
                .map(|target| target.entity_id.as_str()),
            Some(target_id.as_str()),
            "failure {expected_failures} replaced the cached source target"
        );
        assert_eq!(
            runtime
                .statistics
                .failures
                .get("navigation-unreachable")
                .copied(),
            Some(expected_failures),
        );
        assert!(runtime.pending_navigation_id.is_none());
        assert!(!world
            .assistant_navigations
            .contains_key(&fixture.player.name));
    }

    // Act: the following admitted callback observes the source limit before
    // issuing a sixth route attempt.
    fixture.step(1_000).await;
    {
        let mut world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert!(runtime.target.is_none());
        assert_eq!(
            runtime
                .statistics
                .failures
                .get("navigation-unreachable")
                .copied(),
            Some(5)
        );
        assert!(!world
            .assistant_navigations
            .contains_key(&fixture.player.name));
        // Make roaming possible so its unrelated route failure cannot obscure
        // the next assertion about the exhausted resource target.
        world.data_mut().passability.insert_test_map(
            &fixture.player.location.map,
            128,
            128,
            vec![0; 128 * 128],
        );
    }

    // Act: another admitted callback sees the same authoritative resource on
    // a now-reachable map, but the per-run source suppression must win.
    fixture.step(1_000).await;

    // Assert: suppression is private to this assistant run. The authoritative
    // world row remains available to every other player.
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert!(runtime.target.is_none());
    assert_eq!(
        runtime
            .statistics
            .failures
            .get("navigation-unreachable")
            .copied(),
        Some(5)
    );
    assert!(fixture.player.pending.pending_resource_action.is_none());
    assert!(world.maps[&fixture.player.location.map]
        .npcs
        .iter()
        .any(|npc| npc.id == target_id));
}

/// Run the assistant's five-second 雪貂 peel with fixed reward odds.
async fn complete_peel_with_odds(fixture: &mut Fixture, odds: u16) -> Vec<S2cMsg> {
    fixture
        .world
        .lease()
        .await
        .source_gathering
        .set_reward_odds_for_test(EntityInteraction::Item, "雪貂", odds);
    fixture.step(0).await;
    fixture.step(1_000).await;
    let mut completed = Vec::new();
    for _ in 0..5 {
        completed = fixture.effect_second().await;
    }
    completed
}

#[tokio::test]
async fn completed_peel_reports_the_received_item_in_the_system_log() {
    // Arrange
    let mut fixture = Fixture::new().await;

    // Act
    let completed = complete_peel_with_odds(&mut fixture, 10_000).await;

    // Assert: SendSpcGetItem -> RecvSpcGetItem 「你得到了%s，数量：%d」.
    let reward = completed
        .iter()
        .find_map(|message| match message {
            S2cMsg::ActionResult {
                result: ActionResultKind::Hit,
                item_name,
                ..
            } => Some(item_name.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no peel hit: {completed:?}"));
    let lines: Vec<_> = completed
        .iter()
        .filter_map(|message| match message {
            S2cMsg::ItemReceived { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [format!("你得到了{reward}，数量：1")]);
    assert!(fixture
        .player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == reward));
    assert!(fixture.player.inventory.source_item_receipts.is_empty());
}

#[tokio::test]
async fn failed_peel_says_peeling_failed_without_an_item_line() {
    // Arrange
    let mut fixture = Fixture::new().await;

    // Act
    let completed = complete_peel_with_odds(&mut fixture, 0).await;

    // Assert: SendSpcPeelItem's miss line (GameMain.cpp:16076), not the
    // dig/gather 您什么也没有找到.
    let system: Vec<_> = completed
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { channel, text, .. }
                if *channel == xlqy3_shared::chat_channel::SYSTEM =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(system, ["剥取失败"], "{completed:?}");
    assert!(!completed
        .iter()
        .any(|message| matches!(message, S2cMsg::ItemReceived { .. })));
}
