mod diagnostics_tests {
    include!("diagnostics_tests.rs");
}
mod source_filters {
    include!("filters/runtime_tests.rs");
}
mod source_target_eligibility {
    include!("source_target_eligibility_tests.rs");
}
mod source_navigation {
    include!("source_navigation_tests.rs");
}
mod source_companions {
    include!("source_companion_tests.rs");
}
mod source_quick_keys {
    include!("source_quick_key_tests.rs");
}
mod source_slots {
    include!("source_slots_tests.rs");
}
mod source_timing {
    include!("source_timing_tests.rs");
}
mod source_decision {
    include!("source_decision_tests.rs");
}
mod source_restart_cache {
    include!("source_restart_cache_tests.rs");
}
mod source_exchange_cache {
    include!("source_exchange_cache_tests.rs");
}
mod source_combat_preparation {
    include!("source_combat_preparation_tests.rs");
}
mod source_unavailable_attack {
    include!("source_unavailable_attack_tests.rs");
}
mod combat_progress {
    include!("combat_progress_tests.rs");
}
mod fruitless_fights {
    include!("fruitless_fights_tests.rs");
}
mod unreachable_targets {
    include!("unreachable_targets_tests.rs");
}
mod source_support {
    include!("source_support_tests.rs");
}
mod source_resource_competition {
    include!("source_resource_competition_tests.rs");
}
mod source_resource_attempts {
    include!("source_resource_attempt_tests.rs");
}
mod source_pickup {
    include!("source_pickup_tests.rs");
}
mod source_pickup_navigation {
    include!("source_pickup_navigation_tests.rs");
}
mod source_statistics {
    include!("source_statistics_tests.rs");
}
mod empty_config {
    include!("empty_config_tests.rs");
}
mod source_capture {
    include!("source_capture_tests.rs");
}
use super::*;

pub(super) fn player() -> PlayerObservation {
    PlayerObservation {
        experience: 0,
        numen: 0,
        occupied_bag_slots: 0,
        package_to_open: None,
        efficiency: Default::default(),
        random_charm: None,
        protection: Default::default(),
        capture: Default::default(),
        has_living_companions: false,
        pet_is_dead: false,
        basic_attack_target: String::new(),
        quick_skill_ids: [
            "fire",
            "learned-server-skill",
            "aoe-fire",
            "fire-shield",
            "",
            "",
            "shield",
            "",
            "",
            "",
        ]
        .map(str::to_owned),
        entity_id: "player".into(),
        map_id: "武夷山".into(),
        x: 1_000,
        y: 1_000,
        dead: false,
        mounted: false,
        cast_prepared: true,
        casting_or_gathering: false,
        pending_resource_target_presence: None,
        exclusive_activity: false,
        life: 1_000,
        life_max: 1_000,
        mana: 1_000,
        mana_max: 1_000,
        thew: 1_000,
        thew_max: 1_000,
        active_buffs: Vec::new(),
    }
}

fn target(id: &str, name: &str, capability: TargetCapability, x: u16) -> TargetObservation {
    TargetObservation {
        entity_id: id.into(),
        template_id: format!("template-{id}"),
        display_name: name.into(),
        capability,
        level: 20,
        monster_grade: 1,
        boss_kind: 0,
        targets_player: false,
        source_attack_eligible: true,
        blocked_by_escape: false,
        x,
        y: 1_000,
        source_dead: capability == TargetCapability::SkinnableCorpse,
        life: if capability == TargetCapability::SkinnableCorpse {
            0
        } else {
            100
        },
        life_max: 100,
        team_damage: 0,
    }
}

fn activity(kind: ActivityKind) -> ActivityConfig {
    ActivityConfig {
        kind,
        enabled: true,
        filter: TargetFilter::default(),
    }
}

fn config(activities: Vec<ActivityConfig>) -> Config {
    Config {
        activities,
        attack_skills: vec![SkillSlot {
            disabled: false,
            quick_slot: Some(0),
            min_interval_ms: 0,
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: String::new(),
        }],
        support_skills: Vec::new(),
    }
}

fn skill(id: &str, range: u16) -> SkillObservation {
    SkillObservation {
        skill_id: id.into(),
        active_castable: true,
        offensive: true,
        requires_enemy_target: false,
        ready: true,
        shortage: None,
        target_range_x: range,
        target_range_y: range,
        aoe_range_x: range,
        aoe_range_y: range,
    }
}

fn running(config: Config) -> Runtime {
    let mut runtime = Runtime::default();
    runtime.start(7, 0, config).unwrap();
    runtime
}

#[test]
fn death_suspension_reason_survives_the_following_snapshot() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut dead_player = player();
    dead_player.dead = true;

    // Act
    let intents = runtime.tick(1, &dead_player, &[], &[]);
    let projected = snapshot(&runtime, &AssistantProfile::default());

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::StateChanged {
            phase: Phase::Suspended,
            reason: Some(StopReason::Dead),
            ..
        }]
    ));
    assert!(matches!(
        projected,
        S2cMsg::AssistantSnapshot {
            phase: AssistantRuntimePhase::Suspended,
            reason: AssistantRuntimeStopReason::Dead,
            ..
        }
    ));
}

#[test]
fn leaving_death_suspension_clears_the_snapshot_reason() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.dead = true;
    runtime.tick(1, &actor, &[], &[]);
    actor.dead = false;

    // Act
    runtime.tick(1_000, &actor, &[], &[]);
    let projected = snapshot(&runtime, &AssistantProfile::default());

    // Assert
    assert!(matches!(
        projected,
        S2cMsg::AssistantSnapshot {
            reason: AssistantRuntimeStopReason::None,
            ..
        }
    ));
    assert_ne!(runtime.phase, Phase::Suspended);
}

#[test]
fn exact_name_filter_does_not_accept_substrings() {
    let mut combat = activity(ActivityKind::Combat);
    combat.filter.include_exact_names = vec!["强盗".into()];
    let mut runtime = running(config(vec![combat]));
    let targets = [target(
        "bandit",
        "武夷山强盗",
        TargetCapability::Enemy,
        1_010,
    )];
    assert!(matches!(
        runtime
            .tick(1, &player(), &targets, &[skill("fire", 100)])
            .as_slice(),
        [Intent::NavigateToRoam { .. }]
    ));
    assert!(runtime.target.is_none());
}

#[test]
fn roaming_is_fallback_and_any_enabled_activity_can_interrupt_it() {
    let mut runtime = running(config(vec![
        activity(ActivityKind::Combat),
        activity(ActivityKind::Gather),
    ]));
    let roam = runtime.tick(1, &player(), &[], &[skill("fire", 100)]);
    let roam_id = match roam.as_slice() {
        [Intent::NavigateToRoam { navigation_id, .. }] => *navigation_id,
        other => panic!("expected roam, got {other:?}"),
    };
    let herb = target("herb", "初级药草", TargetCapability::GatherNode, 1_200);
    assert!(runtime
        .tick(2, &player(), &[herb.clone()], &[skill("fire", 100)])
        .is_empty());
    let intents = runtime.tick(1_000, &player(), &[herb], &[skill("fire", 100)]);
    assert!(matches!(
        intents.as_slice(),
        [
            Intent::CancelNavigation { navigation_id, .. },
            Intent::NavigateToEntity {
                activity: ActivityKind::Gather,
                ..
            }
        ] if *navigation_id == roam_id
    ));
}

#[test]
fn random_move_reissues_pending_dorun_each_admitted_callback() {
    // Arrange: source RandomMove retains m_RandomX/Y while NPC_RUN, but
    // still calls DoRun on every normal Assistant callback.
    let mut runtime = running(config(vec![]));
    let first = runtime.tick(1, &player(), &[], &[]);
    let navigation_id = match first.as_slice() {
        [Intent::NavigateToRoam { navigation_id, .. }] => *navigation_id,
        other => panic!("expected initial roam, got {other:?}"),
    };
    let run_id = runtime.run_id;

    // Act
    let repeated = runtime.tick(1_000, &player(), &[], &[]);

    // Assert: the session can defer the remembered destination without
    // starting a second route or replacing the correlated navigation ID.
    assert!(matches!(
        repeated.as_slice(),
        [Intent::NavigateToRoam {
            run_id: repeated_run_id,
            navigation_id: repeated_id,
            allow_auto_mount,
            ..
        }] if *repeated_run_id == run_id && *repeated_id == navigation_id && *allow_auto_mount
    ));
    assert_eq!(runtime.pending_navigation_id, Some(navigation_id));
}

#[test]
fn targetless_callback_does_not_reissue_an_unowned_pending_navigation_as_roam() {
    // Arrange: a target can disappear from the visible list while its
    // earlier entity navigation is still pending. It is not RandomMove.
    let mut runtime = running(config(vec![]));
    runtime.pending_navigation_id = Some(37);
    let run_id = runtime.run_id;

    // Act
    let intents = runtime.tick(1, &player(), &[], &[]);

    // Assert
    assert!(intents.is_empty());
    assert_eq!(runtime.pending_navigation_id, Some(37));
    assert_eq!(runtime.run_id, run_id);
}

#[test]
fn fixed_scheduler_selects_gather_before_farther_combat() {
    let mut runtime = running(config(vec![
        activity(ActivityKind::Combat),
        activity(ActivityKind::Gather),
    ]));
    let targets = [
        target("enemy", "强盗", TargetCapability::Enemy, 1_015),
        target("herb", "初级药草", TargetCapability::GatherNode, 1_010),
    ];
    let intents = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
    assert!(matches!(
        intents.as_slice(),
        [Intent::ResourceAction {
            activity: ActivityKind::Gather,
            target_entity_id,
            ..
        }] if target_entity_id == "herb"
    ));
}

#[test]
fn fixed_scheduler_selects_pickup_before_every_world_activity() {
    let mut runtime = running(config(vec![
        activity(ActivityKind::Combat),
        activity(ActivityKind::Mine),
        activity(ActivityKind::Gather),
        activity(ActivityKind::Skin),
        activity(ActivityKind::Pickup),
    ]));
    let targets = [
        target("enemy", "强盗", TargetCapability::Enemy, 1_005),
        target("herb", "药草", TargetCapability::GatherNode, 1_006),
        target("drop", "铜钱", TargetCapability::PickupItem, 1_010),
    ];
    assert!(matches!(
        runtime.tick(1, &player(), &targets, &[skill("fire", 100)]).as_slice(),
        [Intent::PickupItem { drop_id, .. }] if drop_id == "drop"
    ));
}

#[test]
fn support_slots_run_before_attack_slots_and_skip_existing_buff() {
    let buff_slot = SkillSlot {
        disabled: false,
        quick_slot: Some(3),
        min_interval_ms: 0,
        min_nearby_targets: 1,
        target_life_below_percent: 100,
        actor_life_above_percent: 0,
        actor_mana_above_percent: 0,
        actor_thew_above_percent: 0,
        boss_only: false,
        require_buff_absent: "火盾".into(),
    };
    let mut configured = config(vec![activity(ActivityKind::Combat)]);
    configured.support_skills.push(buff_slot);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let mut buff = skill("fire-shield", 100);
    buff.offensive = false;
    let skills = [buff, skill("fire", 100)];

    let mut runtime = running(configured.clone());
    assert!(matches!(
        runtime.tick(1, &player(), &targets, &skills).as_slice(),
        [Intent::UseSkill { skill_id, .. }] if skill_id == "fire-shield"
    ));

    let mut actor = player();
    actor.active_buffs.push("火盾".into());
    let mut runtime = running(configured);
    assert!(matches!(
        runtime.tick(1, &actor, &targets, &skills).as_slice(),
        [Intent::UseSkill { skill_id, .. }] if skill_id == "fire"
    ));
}

#[test]
fn each_resource_activity_has_a_distinct_typed_target() {
    for (activity_kind, capability) in [
        (ActivityKind::Gather, TargetCapability::GatherNode),
        (ActivityKind::Mine, TargetCapability::MineNode),
        (ActivityKind::Skin, TargetCapability::SkinnableCorpse),
    ] {
        let mut runtime = running(config(vec![activity(activity_kind)]));
        let targets = [target("node", "目标", capability, 1_010)];
        let intents = runtime.tick(1, &player(), &targets, &[]);
        assert!(matches!(
            intents.as_slice(),
            [Intent::ResourceAction { activity, .. }] if *activity == activity_kind
        ));
    }
}

#[test]
fn resource_actions_share_the_authoritative_source_ellipse() {
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    let at_axis_boundary = target("node", "初级药草", TargetCapability::GatherNode, 1_100);
    assert!(matches!(
        runtime
            .tick(1, &player(), &[at_axis_boundary], &[])
            .as_slice(),
        [Intent::ResourceAction {
            activity: ActivityKind::Gather,
            ..
        }]
    ));

    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    let outside = target("node", "初级药草", TargetCapability::GatherNode, 1_101);
    assert!(matches!(
        runtime.tick(1, &player(), &[outside], &[]).as_slice(),
        [Intent::NavigateToEntity {
            activity: ActivityKind::Gather,
            desired_range_x: 71,
            desired_range_y: 35,
            ..
        }]
    ));

    assert!(source_resource_in_range(1_000, 1_000, 1_071, 1_035));
    assert!(!source_resource_in_range(1_000, 1_000, 1_101, 1_000));
}

#[test]
fn rejected_resource_action_returns_to_pursuit_not_skill_selection() {
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    let node = target("node", "初级药草", TargetCapability::GatherNode, 1_010);
    let action_id = match runtime.tick(1, &player(), &[node], &[]).as_slice() {
        [Intent::ResourceAction { action_id, .. }] => *action_id,
        other => panic!("expected resource action, got {other:?}"),
    };
    runtime.action_resolved(action_id, false, false, 2);
    assert_eq!(runtime.phase, Phase::Pursuing);
}

#[test]
fn empty_filter_accepts_every_target_and_explicit_exclusions_win() {
    let mut combat = activity(ActivityKind::Combat);
    combat.filter.exclude_template_ids = vec!["template-blocked".into()];
    combat.filter.excluded_monster_grades = vec![5];
    combat.filter.boss_policy = BossPolicy::ExcludeBosses;
    let mut runtime = running(config(vec![combat]));
    let blocked = target("blocked", "任意名称", TargetCapability::Enemy, 1_010);
    let mut gold = target("gold", "金怪", TargetCapability::Enemy, 1_015);
    gold.monster_grade = 5;
    let mut boss = target("boss", "首领", TargetCapability::Enemy, 1_018);
    boss.boss_kind = 2;
    let valid = target("valid", "未配置名称", TargetCapability::Enemy, 1_020);
    let intents = runtime.tick(
        1,
        &player(),
        &[blocked, gold, boss, valid],
        &[skill("fire", 100)],
    );
    assert!(matches!(
        intents.as_slice(),
        [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "valid"
    ));
}

#[test]
fn target_preference_beats_distance_within_one_activity() {
    let mut combat = activity(ActivityKind::Combat);
    combat.filter.preferences = vec![TargetPreference {
        exact_name: "优先怪".into(),
        priority: 1,
        ..Default::default()
    }];
    let mut runtime = running(config(vec![combat]));
    let near = target("near", "普通怪", TargetCapability::Enemy, 1_005);
    let preferred = target("preferred", "优先怪", TargetCapability::Enemy, 1_050);
    let intents = runtime.tick(1, &player(), &[near, preferred], &[skill("fire", 100)]);
    assert!(matches!(
        intents.as_slice(),
        [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "preferred"
    ));
}

#[test]
fn only_bosses_policy_does_not_treat_gold_monsters_as_bosses() {
    let mut combat = activity(ActivityKind::Combat);
    combat.filter.boss_policy = BossPolicy::OnlyBosses;
    let mut runtime = running(config(vec![combat]));
    let mut gold = target("gold", "金怪", TargetCapability::Enemy, 1_005);
    gold.monster_grade = 5;
    gold.boss_kind = 1;
    let mut boss = target("boss", "真正首领", TargetCapability::Enemy, 1_010);
    boss.monster_grade = 1;
    boss.boss_kind = 2;
    let intents = runtime.tick(1, &player(), &[gold, boss], &[skill("fire", 100)]);
    assert!(matches!(
        intents.as_slice(),
        [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "boss"
    ));
}

#[test]
fn source_combat_has_no_city_zone_filter() {
    // Arrange: Assistant.cpp::IsNpcCanBeAttack checks action, state,
    // escape classes and obstacles, but never applies IsInCity to targets.
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map_with_city(
        "杭州城",
        16,
        32,
        vec![0; 16 * 32],
        [[320, 128], [128, 320], [320, 512], [512, 320]],
    );
    let mut world = crate::world::World::new(
        std::collections::HashMap::from([(
            "enemy".into(),
            xlqy3_shared::models::NpcTemplate {
                template_id: "enemy".into(),
                name: "城内敌人".into(),
                entity_kind: xlqy3_shared::models::EntityKind::Enemy,
                interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
                life_max: 100,
                ..Default::default()
            },
        )]),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("杭州城", &[("enemy".into(), 1, 320, 320)]);
    let player = xlqy3_shared::models::PlayerState {
        name: "测试者".into(),
        map: "杭州城".into(),
        x: 300,
        y: 320,
        ..Default::default()
    };

    // Act
    let observed = observe_world(&player, &world, None);

    // Assert
    assert!(world
        .data
        .passability
        .source_city_contains(&player.map, 320, 320));
    assert_eq!(observed.targets.len(), 1);
    assert_eq!(observed.targets[0].display_name, "城内敌人");
    assert_eq!(observed.targets[0].capability, TargetCapability::Enemy);
}

#[test]
fn combat_skill_selection_resolves_the_configured_quickbar_key() {
    let mut configured = config(vec![activity(ActivityKind::Combat)]);
    configured.attack_skills[0].quick_slot = Some(1);
    let mut runtime = running(configured);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let intents = runtime.tick(
        1,
        &player(),
        &targets,
        &[SkillObservation {
            skill_id: "learned-server-skill".into(),
            active_castable: true,
            offensive: true,
            requires_enemy_target: false,
            ready: true,
            shortage: None,
            target_range_x: 100,
            target_range_y: 100,
            aoe_range_x: 100,
            aoe_range_y: 100,
        }],
    );
    assert!(matches!(
        intents.as_slice(),
        [Intent::UseSkill { skill_id, .. }] if skill_id == "learned-server-skill"
    ));
}

#[test]
fn target_lease_stays_sticky_when_a_nearer_target_appears() {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let first = target("first", "强盗", TargetCapability::Enemy, 1_050);
    runtime.tick(1, &player(), &[first.clone()], &[skill("fire", 100)]);
    runtime.pending_action_id = None;
    runtime.phase = Phase::SelectingSkill;
    let nearer = target("nearer", "强盗", TargetCapability::Enemy, 1_005);
    runtime.tick(1_000, &player(), &[first, nearer], &[skill("fire", 100)]);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "first");
}

#[test]
fn distant_target_reuses_one_navigation_identity_until_correlated_response() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_500)];
    // Act
    let first = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
    let navigation_id = match first.as_slice() {
        [Intent::NavigateToEntity { navigation_id, .. }] => *navigation_id,
        other => panic!("expected navigation, got {other:?}"),
    };
    let repeated = runtime.tick(1_000, &player(), &targets, &[skill("fire", 100)]);
    // Assert: Assistant.cpp calls DoRun again, but NPC_RUN only updates
    // m_Dest and therefore retains the same correlated navigation ID.
    assert!(matches!(
        repeated.as_slice(),
        [Intent::NavigateToEntity {
            navigation_id: repeated_id,
            ..
        }] if *repeated_id == navigation_id
    ));
    runtime.navigation_reached(navigation_id.saturating_add(1));
    assert_eq!(runtime.pending_navigation_id, Some(navigation_id));
    runtime.navigation_reached(navigation_id);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn manual_override_invalidates_run_before_cancelling_navigation() {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_500)];
    runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
    let previous_revision = runtime.revision;
    let intents = runtime.manual_override();
    assert_eq!(runtime.phase, Phase::Idle);
    assert!(runtime.revision > previous_revision);
    assert!(matches!(
        intents.as_slice(),
        [
            Intent::CancelNavigation { .. },
            Intent::StateChanged {
                phase: Phase::Idle,
                reason: Some(StopReason::ManualOverride),
                ..
            }
        ]
    ));
}

#[test]
fn stale_action_result_cannot_advance_current_attempt() {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let intents = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
    let action_id = match intents.as_slice() {
        [Intent::UseSkill { action_id, .. }] => *action_id,
        other => panic!("expected skill, got {other:?}"),
    };
    runtime.action_resolved(action_id.saturating_add(1), true, true, 2);
    assert_eq!(runtime.pending_action_id, Some(action_id));
    runtime.action_resolved(action_id, true, true, 2);
    assert_eq!(runtime.phase, Phase::Recovering);
}

#[test]
fn invalid_config_fails_closed() {
    // Arrange: duplicate activity entries remain malformed, unlike an empty
    // configuration which the original assistant explicitly permits.
    let mut runtime = Runtime::default();
    let malformed = config(vec![
        activity(ActivityKind::Combat),
        activity(ActivityKind::Combat),
    ]);
    // Act
    let result = runtime.start(1, 0, malformed);
    // Assert
    assert_eq!(
        result,
        Err(StartError::InvalidConfig(ConfigError::DuplicateActivity(
            ActivityKind::Combat
        )))
    );
    assert_eq!(runtime.phase, Phase::Idle);
}

#[test]
fn configured_attack_slot_applies_resource_life_buff_boss_and_nearby_conditions() {
    let mut runtime = running(Config {
        activities: vec![activity(ActivityKind::Combat)],
        attack_skills: vec![SkillSlot {
            disabled: false,
            quick_slot: Some(2),
            min_interval_ms: 3_000,
            min_nearby_targets: 2,
            target_life_below_percent: 80,
            actor_life_above_percent: 50,
            actor_mana_above_percent: 20,
            actor_thew_above_percent: 10,
            boss_only: true,
            require_buff_absent: "烈火诀".into(),
        }],
        support_skills: Vec::new(),
    });
    let mut boss = target("boss", "Boss", TargetCapability::Enemy, 1_010);
    boss.boss_kind = 1;
    boss.life = 70;
    let nearby = target("add", "小怪", TargetCapability::Enemy, 1_020);
    let targets = [boss, nearby];
    let mut actor = player();
    actor.mana = 100;
    let no_mana = runtime.tick(1, &actor, &targets, &[skill("aoe-fire", 100)]);
    assert!(matches!(
        no_mana.as_slice(),
        [Intent::NavigateToEntity {
            desired_range_x: 0,
            desired_range_y: 0,
            ..
        }]
    ));

    actor.mana = 500;
    let cast = runtime.tick(1_000, &actor, &targets, &[skill("aoe-fire", 100)]);
    assert!(matches!(
        cast.as_slice(),
        [Intent::CancelNavigation { .. }, Intent::UseSkill { skill_id, .. }]
            if skill_id == "aoe-fire"
    ));
}

fn stored_combat_config() -> StoredAssistantConfig {
    StoredAssistantConfig {
        chat: Default::default(),
        medicine: Default::default(),
        meditation: Default::default(),
        escape: Default::default(),
        auto_mount: false,
        auto_team: false,
        auto_repair: false,
        auto_identify: false,
        auto_open_package: false,
        efficiency: Default::default(),
        show_life: true,
        auto_capture: false,
        auto_open_treasure: false,
        activities: vec![xlqy3_shared::models::StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: xlqy3_shared::models::StoredAssistantTargetFilter::default(),
        }],
        attack_skills: Vec::new(),
        support_skills: Vec::new(),
    }
}

#[test]
fn typed_control_handler_updates_starts_and_stops_with_separate_revisions() {
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let mut next_run_id = 0;
    let config = stored_combat_config();

    let updated = handle_control_command(
        &C2sMsg::AssistantUpdateConfig {
            client_request_id: 10,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 0,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: config.clone(),
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        100,
    )
    .expect("assistant command");
    assert_eq!(profile.config_revision, 1);
    assert_eq!(profile.config, config);
    assert_eq!(runtime.revision, 0);
    assert!(matches!(
        updated.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::Accepted,
                config_revision: 1,
                runtime_revision: 0,
                ..
            },
            S2cMsg::AssistantConfigChanged {
                config_revision: 1,
                ..
            }
        ]
    ));

    let started = handle_control_command(
        &C2sMsg::AssistantStart {
            client_request_id: 11,
            expected_runtime_revision: 0,
            expected_config_revision: 1,
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        200,
    )
    .expect("assistant command");
    assert_eq!(runtime.run_id, 1);
    assert_eq!(runtime.revision, 1);
    assert_eq!(runtime.started_at_server_ms, 200);
    assert!(runtime.run_checkbox_checked);
    assert!(matches!(
        started.last(),
        Some(S2cMsg::AssistantStateChanged {
            phase: AssistantRuntimePhase::Searching,
            runtime_revision: 1,
            config_revision: 1,
            ..
        })
    ));

    let stopped = handle_control_command(
        &C2sMsg::AssistantStop {
            client_request_id: 12,
            run_id: 1,
            expected_runtime_revision: 1,
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        300,
    )
    .expect("assistant command");
    assert_eq!(runtime.phase, Phase::Idle);
    assert_eq!(runtime.revision, 2);
    assert!(!runtime.run_checkbox_checked);
    assert!(matches!(
        stopped.last(),
        Some(S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::UserRequested,
            runtime_revision: 2,
            ..
        })
    ));
}

#[test]
fn checking_run_during_idle_origin_exchange_switches_the_same_run_to_normal() {
    // Arrange: Button5Click starts emSwapItem while the source RunCheck is
    // unchecked. It owns an active run and an already advancing clock.
    let mut profile = AssistantProfile {
        config_revision: 1,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let mut runtime = Runtime::default();
    let mut next_run_id = 1;
    runtime.main_loop_clock.advance(0);
    runtime.main_loop_clock.advance(1_000);
    runtime.statistics.running_ms = 1_000;
    runtime.enter_exchange(1, 1_000);
    let exchange_revision = runtime.revision;
    let source_timer = runtime.debug_main_loop_phase();

    // Act: RunCheckClick invokes Run(), changing emSwapItem to emNormal.
    let response = handle_control_command(
        &C2sMsg::AssistantStart {
            client_request_id: 47,
            expected_runtime_revision: exchange_revision,
            expected_config_revision: profile.config_revision,
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        2_000,
    )
    .expect("assistant command");

    // Assert: this is a CAS-protected mode transition, never Stop+Start.
    assert!(matches!(
        response.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::Accepted,
                run_id: 1,
                ..
            },
            S2cMsg::AssistantStateChanged {
                phase: AssistantRuntimePhase::Searching,
                run_id: 1,
                ..
            }
        ]
    ));
    assert_eq!(runtime.run_id, 1);
    assert_eq!(runtime.started_at_server_ms, 1_000);
    assert_eq!(runtime.revision, exchange_revision + 1);
    assert!(runtime.run_checkbox_checked);
    assert_eq!(runtime.debug_main_loop_phase(), source_timer);
    assert_eq!(runtime.statistics.running_ms, 1_000);
    assert_eq!(next_run_id, 1);
}

#[test]
fn stale_run_click_during_exchange_cannot_change_mode_or_clock() {
    // Arrange
    let mut profile = AssistantProfile {
        config_revision: 1,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let mut runtime = Runtime::default();
    let mut next_run_id = 3;
    runtime.enter_exchange(3, 1_000);
    let exchange_revision = runtime.revision;

    // Act
    let response = handle_control_command(
        &C2sMsg::AssistantStart {
            client_request_id: 48,
            expected_runtime_revision: exchange_revision - 1,
            expected_config_revision: profile.config_revision,
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        2_000,
    )
    .expect("assistant command");

    // Assert
    assert!(matches!(
        response.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            },
            S2cMsg::AssistantSnapshot { .. },
        ]
    ));
    assert_eq!(runtime.phase, Phase::Exchanging);
    assert_eq!(runtime.run_id, 3);
    assert_eq!(runtime.revision, exchange_revision);
    assert_eq!(runtime.started_at_server_ms, 1_000);
    assert!(!runtime.run_checkbox_checked);
    assert_eq!(next_run_id, 3);
}

#[test]
fn unchecking_after_normal_origin_exchange_completion_clears_source_checkbox() {
    // Arrange: Button6/OnSwapItem stops m_Running but leaves RunCheck as it
    // was. A checked normal-origin exchange therefore ends idle+checked.
    let mut profile = AssistantProfile {
        config_revision: 1,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start_at(7, 0, Config::try_from(&profile.config).unwrap(), 1_000)
        .unwrap();
    runtime.enter_exchange(7, 1_500);
    assert!(runtime.finish_exchange());
    assert_eq!(runtime.phase, Phase::Idle);
    assert!(runtime.run_checkbox_checked);
    let revision = runtime.revision;
    let mut next_run_id = 7;

    // Act: the user unchecks the still-checked source RunCheck.
    let response = handle_control_command(
        &C2sMsg::AssistantStop {
            client_request_id: 49,
            run_id: 7,
            expected_runtime_revision: revision,
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        2_000,
    )
    .expect("assistant command");

    // Assert
    assert!(matches!(
        response.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::Accepted,
                run_id: 7,
                ..
            },
            S2cMsg::AssistantStateChanged {
                phase: AssistantRuntimePhase::Idle,
                run_checkbox_checked: false,
                ..
            }
        ]
    ));
    assert_eq!(runtime.run_id, 7);
    assert_eq!(runtime.revision, revision + 1);
    assert_eq!(runtime.started_at_server_ms, 1_000);
    assert_eq!(next_run_id, 7);
}

#[test]
fn stale_config_update_fails_closed_without_mutating_profile_or_runtime() {
    let mut profile = AssistantProfile {
        config_revision: 5,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let before = profile.clone();
    let mut runtime = Runtime::default();
    let mut next_run_id = 9;
    let response = handle_control_command(
        &C2sMsg::AssistantUpdateConfig {
            client_request_id: 20,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 4,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: stored_combat_config(),
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        400,
    )
    .expect("assistant command");
    assert_eq!(profile, before);
    assert_eq!(runtime.revision, 0);
    assert_eq!(next_run_id, 9);
    assert!(matches!(
        response.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            },
            S2cMsg::AssistantSnapshot {
                config_revision: 5,
                ..
            },
        ]
    ));
}

#[test]
fn config_update_succeeds_even_when_runtime_revision_advances_during_combat() {
    let mut profile = AssistantProfile {
        config_revision: 2,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start_at(7, 0, Config::try_from(&profile.config).unwrap(), 1_000)
        .unwrap();
    // Simulate server runtime advancing while the user edited checkboxes.
    runtime.revision = 15;
    let mut next_run_id = 7;
    let mut edited = stored_combat_config();
    edited.auto_team = true;

    let response = handle_control_command(
        &C2sMsg::AssistantUpdateConfig {
            client_request_id: 21,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 2,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: edited.clone(),
        },
        &mut profile,
        &mut runtime,
        &mut next_run_id,
        2_000,
    )
    .expect("assistant command");

    assert_eq!(profile.config_revision, 3);
    assert_eq!(profile.config, edited);
    assert!(matches!(
        response.first(),
        Some(S2cMsg::AssistantControlResult {
            kind: AssistantControlResultKind::Accepted,
            config_revision: 3,
            ..
        })
    ));
}

fn assert_command_preserves_active_assistant(command: C2sMsg) {
    // Arrange: a running Assistant with a stable run/revision, as the
    // source's `m_Running` remains set across ordinary gameplay input.
    let profile = AssistantProfile {
        config_revision: 1,
        config: stored_combat_config(),
        ..AssistantProfile::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start_at(7, 0, Config::try_from(&profile.config).unwrap(), 100)
        .unwrap();
    let before = (runtime.phase, runtime.run_id, runtime.revision);

    // Act: mirror the session's pre-dispatch manual-override branch.
    if is_manual_override_command(&command) {
        let _ = manual_override(&mut runtime, &profile, 500);
    }

    // Assert: neither an accepted input nor a rejected input may revoke
    // the source Assistant's run before command validation/execution.
    assert_eq!(
        (runtime.phase, runtime.run_id, runtime.revision),
        before,
        "{command:?} revoked a running Assistant"
    );
}

#[test]
fn source_manual_attack_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::Attack {
        target_id: "monster/test".into(),
    });
}

#[test]
fn rejected_manual_attack_does_not_stop_the_assistant_before_validation() {
    assert_command_preserves_active_assistant(C2sMsg::Attack {
        target_id: String::new(),
    });
}

#[test]
fn source_manual_skill_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::UseSkill {
        skill_id: "skill/test".into(),
        skill_name: "测试技能".into(),
        target_type: 0,
        target_id: String::new(),
        target_x: 100,
        target_y: 100,
        client_action_id: 1,
    });
}

#[test]
fn rejected_manual_skill_does_not_stop_the_assistant_before_validation() {
    assert_command_preserves_active_assistant(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: String::new(),
        target_type: 0,
        target_id: String::new(),
        target_x: 0,
        target_y: 0,
        client_action_id: 0,
    });
}

#[test]
fn source_manual_item_use_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::UseItem {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 1,
    });
}

#[test]
fn rejected_manual_item_use_does_not_stop_the_assistant_before_validation() {
    assert_command_preserves_active_assistant(C2sMsg::UseItem {
        container: xlqy3_shared::models::ItemContainer::Unspecified,
        slot: u16::MAX,
    });
}

#[test]
fn source_manual_sit_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::Sit);
}

#[test]
fn source_manual_mount_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::SetMount { mounted: true });
}

#[test]
fn source_revival_command_does_not_stop_a_running_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::Revive { method: 0 });
}

#[test]
fn source_npc_dialogue_response_does_not_stop_the_assistant() {
    assert_command_preserves_active_assistant(C2sMsg::DialogueResponse {
        interaction_id: "interaction/test".into(),
        node_id: "node/test".into(),
        kind: xlqy3_shared::models::DialogueResponseKind::Choose,
        choice_id: "choice/test".into(),
        input_value: String::new(),
    });
}

#[test]
fn automatic_screen_fade_ack_is_not_a_manual_assistant_stop() {
    assert_command_preserves_active_assistant(C2sMsg::ScreenFadeComplete {
        interaction_id: "interaction/test".into(),
        fade_id: "fade/test".into(),
    });
}

#[test]
fn unpaired_web_command_is_not_claimed_as_a_source_manual_stop() {
    assert_command_preserves_active_assistant(C2sMsg::SortBag);
}

#[test]
fn source_ground_movement_packets_do_not_override_an_active_assistant() {
    // Arrange
    let movement = [
        C2sMsg::Run {
            x: 10,
            y: 20,
            dest_x: 30,
            dest_y: 40,
            speed: 4,
        },
        C2sMsg::Move {
            dest_x: 20,
            dest_y: 20,
        },
        C2sMsg::Stand {
            x: 20,
            y: 20,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        },
    ];

    // Act / Assert
    for packet in movement {
        assert!(!is_manual_override_command(&packet), "{packet:?}");
    }
}

#[test]
fn unsupported_duel_command_does_not_stop_the_assistant() {
    // Arrange
    let command = C2sMsg::Duel {
        target: "另一个玩家".into(),
    };

    // Act
    let takeover = is_manual_override_command(&command);

    // Assert
    assert!(!takeover);
}
