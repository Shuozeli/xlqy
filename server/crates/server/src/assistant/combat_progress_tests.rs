// Departure from `Assistant.cpp` m_AttackCount: the 50 attacks count from the
// last time the fight went forward (see `combat_progress.rs`).
use super::*;
use crate::world::World;
use std::collections::HashMap;
use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcTemplate, PlayerState};

const BOSS_LIFE: i32 = 40_000;

#[test]
fn previewing_a_healed_monster_does_not_spend_another_measurement() {
    let mut actor = Runtime::default();
    let mut monster = gold_monster("boss", 32);
    hurt(&mut monster, 100);
    actor.begin_combat_attempts(&monster);
    actor.source_attempt_count = 50;
    monster.life += 10;
    monster.team_damage += 1;
    let previous = actor.combat_progress;
    for _ in 0..2 {
        assert!(matches!(
            actor.combat_decision(&monster),
            crate::assistant::combat_progress::CombatDecision::RestartMeasurement(_)
        ));
        assert_eq!(actor.combat_progress, previous);
        assert_eq!(actor.source_attempt_count, 50);
    }
    assert!(!actor.apply_combat_limit(&monster));
    assert_eq!(actor.source_attempt_count, 0);
    assert_ne!(actor.combat_progress, previous);
}

#[test]
fn checking_missing_attacks_does_not_advance_the_callback_count() {
    let mut runtime = Runtime::default();
    for count in 1..=5 {
        assert_eq!(runtime.missing_attack_decision(true), (count, count == 5));
        assert_eq!(runtime.missing_attack_decision(true), (count, count == 5));
        assert_eq!(runtime.record_attack_availability(true), count == 5);
    }
    assert!(!runtime.record_attack_availability(false));
    assert_eq!(runtime.missing_attack_decision(true), (1, false));
}

fn gold_monster(id: &str, x: u16) -> TargetObservation {
    let mut monster = target(id, "金怪", TargetCapability::Enemy, x);
    monster.monster_grade = 5;
    monster.life = BOSS_LIFE;
    monster.life_max = BOSS_LIFE;
    monster
}

fn hurt(monster: &mut TargetObservation, damage: i32) {
    let damage = damage.min(monster.life);
    monster.life -= damage;
    monster.team_damage += i64::from(damage);
    monster.source_dead = monster.life == 0;
}

/// One admitted callback per second; returns the monster that was attacked.
fn attack(
    runtime: &mut Runtime,
    second: u64,
    actor: &PlayerObservation,
    targets: &[TargetObservation],
) -> Option<String> {
    let now_ms = 1 + second * 1_000;
    let intents = runtime.tick(now_ms, actor, targets, &[skill("fire", 100)]);
    let attacked = intents.iter().find_map(|intent| match intent {
        Intent::UseSkill {
            target_entity_id, ..
        } => Some(target_entity_id.clone()),
        _ => None,
    });
    if let Some(action_id) = runtime.pending_action_id {
        runtime.action_resolved(action_id, true, true, now_ms);
    }
    attacked
}

#[test]
fn a_gold_monster_that_needs_hundreds_of_attacks_is_fought_until_it_dies() {
    for has_living_companions in [false, true] {
        // Arrange: 400 attacks of 100 damage.
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let mut actor = player();
        actor.has_living_companions = has_living_companions;
        let mut monster = gold_monster("gold", 1_010);

        // Act
        let mut attacks = 0;
        for second in 0..400 {
            if attack(&mut runtime, second, &actor, &[monster.clone()]).is_some() {
                attacks += 1;
                hurt(&mut monster, 100);
            }
        }
        runtime.tick(400_001, &actor, &[monster.clone()], &[]);

        // Assert
        assert_eq!(attacks, 400, "companions: {has_living_companions}");
        assert_eq!(monster.life, 0);
        assert!(runtime.ignored_combat_targets.is_empty());
        assert_eq!(runtime.statistics.kills, 1);
    }
}

#[test]
fn damage_of_the_pet_alone_keeps_the_fight_going() {
    // Arrange: the character's own attacks do nothing, but every tenth
    // second the pet hurts the monster.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.has_living_companions = true;
    let mut monster = gold_monster("gold", 1_010);

    // Act
    let attacks = (0..300)
        .filter(|second| {
            if second % 10 == 9 {
                hurt(&mut monster, 50);
            }
            attack(&mut runtime, *second, &actor, &[monster.clone()]).is_some()
        })
        .count();

    // Assert
    assert_eq!(attacks, 300);
}

#[test]
fn fifty_attacks_are_counted_from_the_last_progress() {
    // Arrange: 30 attacks without effect, one that hurts, then none again.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let mut monster = gold_monster("gold", 1_010);
    for second in 0..30 {
        attack(&mut runtime, second, &actor, &[monster.clone()]).expect("attack");
    }
    hurt(&mut monster, 100);

    // Act
    let more = (30..200)
        .filter(|second| attack(&mut runtime, *second, &actor, &[monster.clone()]).is_some())
        .count();

    // Assert: the original limit still ends a fight that stopped moving.
    assert_eq!(more, 50);
    assert!(runtime.ignored_combat_targets.contains("gold"));
}

#[test]
fn a_monster_that_healed_in_the_middle_of_the_fight_is_still_killed() {
    // Arrange: a monster that loses its target heals a third of its life.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let mut monster = gold_monster("gold", 1_010);

    // Act
    let mut healed = false;
    for second in 0..600 {
        if attack(&mut runtime, second, &actor, &[monster.clone()]).is_some() {
            hurt(&mut monster, 100);
        }
        if !healed && monster.life == BOSS_LIFE / 2 {
            monster.life += BOSS_LIFE / 3;
            healed = true;
        }
    }

    // Assert
    assert!(healed);
    assert_eq!(monster.life, 0);
}

#[test]
fn a_monster_that_heals_faster_than_it_is_hurt_is_given_up() {
    // Arrange: 10 x 100 damage against 13 333 healed every ten seconds.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let mut monster = gold_monster("gold", 1_010);

    // Act
    let attacks = (0..2_000)
        .filter(|second| {
            if second % 10 == 9 {
                monster.life = (monster.life + BOSS_LIFE / 3).min(BOSS_LIFE);
            }
            let attacked = attack(&mut runtime, *second, &actor, &[monster.clone()]).is_some();
            if attacked {
                hurt(&mut monster, 100);
            }
            attacked
        })
        .count();

    // Assert
    assert!((50..=300).contains(&attacks), "{attacks} attacks");
    assert!(runtime.ignored_combat_targets.contains("gold"));
}

#[test]
fn natural_healing_of_an_unhurt_monster_is_not_progress() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let mut monster = gold_monster("gold", 1_010);
    monster.life = 100;

    // Act
    let attacks = (0..200)
        .filter(|second| {
            monster.life += 1;
            attack(&mut runtime, *second, &actor, &[monster.clone()]).is_some()
        })
        .count();

    // Assert
    assert_eq!(attacks, 50);
}

#[test]
fn damage_dealt_by_a_stranger_is_not_progress() {
    // Arrange: this character hits nothing while somebody else kills it.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let mut monster = gold_monster("gold", 1_010);

    // Act
    let attacks = (0..200)
        .filter(|second| {
            monster.life -= 100;
            attack(&mut runtime, *second, &actor, &[monster.clone()]).is_some()
        })
        .count();

    // Assert
    assert_eq!(attacks, 50);
}

#[test]
fn an_unreachable_gold_monster_is_dropped_after_fifty_failed_routes() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let monster = gold_monster("gold", 1_500);

    // Act
    let mut routes = 0;
    for second in 0..60 {
        let intents = runtime.tick(1 + second * 1_000, &actor, &[monster.clone()], &[]);
        if let Some(navigation_id) = intents.iter().find_map(|intent| match intent {
            Intent::NavigateToEntity { navigation_id, .. } => Some(*navigation_id),
            _ => None,
        }) {
            routes += 1;
            runtime.navigation_rejected(navigation_id);
        }
    }

    // Assert
    assert_eq!(routes, 50);
    assert!(runtime.ignored_combat_targets.contains("gold"));
}

#[test]
fn splash_damage_on_a_second_monster_does_not_count_for_the_first() {
    // Arrange: the nearer monster is immune, the one beside it is not.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let immune = gold_monster("immune", 1_010);
    let mut mortal = gold_monster("mortal", 1_020);

    // Act
    let mut attacked = Vec::new();
    for second in 0..460 {
        let targets = [immune.clone(), mortal.clone()];
        if let Some(id) = attack(&mut runtime, second, &actor, &targets) {
            hurt(&mut mortal, 100);
            attacked.push(id);
        }
    }

    // Assert: 50 attacks on the immune one, then the other until it dies.
    let on_immune = attacked.iter().filter(|id| *id == "immune").count();
    assert_eq!(on_immune, 50);
    assert!(attacked[..50].iter().all(|id| id == "immune"));
    assert_eq!(mortal.life, 0);
}

#[test]
fn the_resource_counterattack_branch_counts_the_same_way() {
    for goes_forward in [false, true] {
        // Arrange: a combat lease parked over a cached herb, at the limit.
        let mut configured = config(vec![
            activity(ActivityKind::Gather),
            activity(ActivityKind::Combat),
        ]);
        configured.attack_skills[0].min_interval_ms = 1_000;
        let mut runtime = running(configured);
        let mut actor = player();
        actor.has_living_companions = true;
        let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
        let mut monster = gold_monster("gold", 1_050);
        monster.targets_player = true;
        runtime.target = Some(TargetLease {
            entity_id: "gold".into(),
            activity: ActivityKind::Combat,
            acquired_at_ms: 0,
            last_observed_at_ms: 0,
        });
        runtime.begin_combat_attempts(&monster);
        runtime.source_attempt_count = 50;
        if goes_forward {
            hurt(&mut monster, 100);
        }

        // Act
        let intents = runtime.tick(1_000, &actor, &[herb, monster], &[skill("fire", 100)]);

        // Assert
        assert!(
            intents
                .iter()
                .any(|intent| matches!(intent, Intent::StandForResourceCounterattack { .. })),
            "not the counterattack branch: {intents:?}"
        );
        let released = intents
            .iter()
            .any(|intent| matches!(intent, Intent::ReleaseCompanions { .. }));
        assert_eq!(released, !goes_forward, "{intents:?}");
        assert_eq!(
            runtime.ignored_combat_targets.contains("gold"),
            !goes_forward
        );
    }
}

#[test]
fn efficiency_protection_leaves_a_standing_fight_alone_until_it_gets_stuck() {
    // Arrange: 60 s window, a charm in the bag, and a character that never
    // has to move because the monster stands beside it.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.efficiency = xlqy3_shared::models::StoredAssistantEfficiencyConfig {
        enabled: true,
        interval_seconds: 60,
    };
    actor.random_charm = Some(item_use::Selection {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 0,
        item_name: "随机传送符".into(),
        source_instance_id: 9,
    });
    let mut monster = gold_monster("gold", 1_010);
    let mut charm_after = |runtime: &mut Runtime, seconds: std::ops::Range<u64>, damage| {
        for second in seconds {
            let intents = runtime.tick(
                1 + second * 1_000,
                &actor,
                &[monster.clone()],
                &[skill("fire", 100)],
            );
            if intents
                .iter()
                .any(|intent| matches!(intent, Intent::UseEfficiencyCharm { .. }))
            {
                return Some(second);
            }
            if let Some(action_id) = runtime.pending_action_id {
                runtime.action_resolved(action_id, true, true, 0);
            }
            hurt(&mut monster, damage);
        }
        None
    };

    // Act
    let during_the_fight = charm_after(&mut runtime, 0..300, 100);
    let once_stuck = charm_after(&mut runtime, 300..500, 0);

    // Assert
    assert_eq!(during_the_fight, None);
    assert!(
        once_stuck.is_some(),
        "a stuck character keeps the protection"
    );
}

#[test]
fn observed_team_damage_is_the_players_and_his_teams_share_of_the_ledger() {
    // Arrange
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world.data_mut().npc_templates.insert(
        "gold".into(),
        NpcTemplate {
            template_id: "gold".into(),
            name: "金怪".into(),
            entity_kind: EntityKind::Enemy,
            interaction: EntityInteraction::ActiveAttack,
            source_action: 2,
            source_class: 4,
            life_max: BOSS_LIFE,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("测试", &[("gold".into(), 1, 100, 100)]);
    let member = |name: &str| PlayerState {
        name: name.into(),
        map: "测试".into(),
        x: 120,
        y: 100,
        life: 100,
        life_max: 100,
        ..Default::default()
    };
    let actor = member("助手");
    world.parties.create(&member("队长"));
    world.parties.accept_invite("队长", &actor);
    let monster = &mut world.maps.get_mut("测试").unwrap().npcs[0];
    for (name, damage) in [("助手", 300), ("队长", 500), ("路人", 9_000)] {
        monster.record_contribution(name, damage);
    }

    // Act
    let observed = observe_world(&actor, &world, None);

    // Assert
    assert_eq!(observed.targets[0].team_damage, 800);
}

#[test]
fn a_monster_that_keeps_going_out_of_sight_is_left_alone_for_a_minute() {
    // Arrange: seen in one callback, gone in the next, again and again.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let monster = [target("far", "怪", TargetCapability::Enemy, 1_400)];
    let actor = player();
    let mut chases = |second: u64, seen: bool| {
        let targets: &[TargetObservation] = if seen { &monster } else { &[] };
        runtime.tick(1 + second * 1_000, &actor, targets, &[skill("fire", 100)]);
        runtime.target.is_some()
    };

    // Act
    let first: Vec<bool> = (0..4).map(|second| chases(second, second % 2 == 0)).collect();
    let left_alone = (4..60).any(|second| chases(second, second % 2 == 0));
    let after_a_minute = chases(64, true);

    // Assert
    assert_eq!(first, [true, false, true, false]);
    assert!(!left_alone);
    assert!(after_a_minute);
}
