//! POST-01: the lethal hit and the kill settlement are split by an await
//! (the world lock, and for a death-script monster the process-wide script
//! gate). The source runs both in one step (`NpcBeKilled`,
//! GameMain.cpp:14175-14190), so the 10-second `ProcessMapNpc` pass must not
//! remove or respawn the corpse inside that gap.
use super::*;
use rand::SeedableRng;
use std::sync::Arc;
use std::time::Duration;
use xlqy3_shared::models::EntityInteraction;

const MAP: &str = "结算竞态图";
const HOLDER: &str = "持门者";
const KILLER: &str = "击杀者";
const MONSTER: &str = "脚本怪";
const KILL_VAR: &str = "kill_脚本怪";
const RESPAWN_SECS: u32 = 30;

fn scripted_monster(id: &str, x: u16, source_type: u8) -> NpcInstance {
    let template = NpcTemplate {
        name: MONSTER.into(),
        level: 30,
        life_max: 1,
        exp_reward: 100,
        source_type,
        respawn_secs: RESPAWN_SECS,
        death_script: "\\Task\\宝洞\\七星洞白怪死亡脚本.txt".into(),
        ..NpcTemplate::default()
    };
    NpcInstance {
        id: id.into(),
        spawn_id: format!("spawn/{id}"),
        owner_name: String::new(),
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: x,
        anchor_y: 1_000,
        has_anchor: true,
        home_x: x,
        home_y: 1_000,
        provenance: Default::default(),
        template: Arc::new(template),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: 1,
        x,
        y: 1_000,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        kill_settlement_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
    }
}

fn fighter(name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 10_000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 10_000,
            phys_atk: 5_000,
            accuracy: 100_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.quests.task_vars.insert(KILL_VAR.into(), 0);
    player
}

fn arena(target_type: u8) -> SharedWorld {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut map = crate::world::MapInstance::new(MAP.into());
    map.npcs.extend([
        scripted_monster("npc/held", 1_032, 0),
        scripted_monster("npc/target", 968, target_type),
    ]);
    world.maps.insert(MAP.into(), map);
    crate::world::share(world)
}

async fn attack(player: &mut PlayerState, world: &SharedWorld, target: &str) -> AttackResult {
    player.attack.source_attack_check = 0;
    process_attack(target, player, world, ActionKind::BasicAttack, "普通攻击")
        .await
        .expect("attack settles")
        .expect("attack is valid")
}

type KillerTask = tokio::task::JoinHandle<(PlayerState, AttackResult)>;

/// The holder's unpublished death-script kill keeps the gate, so the
/// killer's lethal hit lands and its settlement then waits on the gate.
async fn kill_parked_in_the_gap(world: &SharedWorld) -> (AttackResult, KillerTask) {
    let mut holder = fighter(HOLDER);
    let held = attack(&mut holder, world, "npc/held").await;
    let task_world = world.clone();
    let killer_task = tokio::spawn(async move {
        let mut killer = fighter(KILLER);
        let result = attack(&mut killer, &task_world, "npc/target").await;
        (killer, result)
    });
    for _ in 0..400 {
        let landed = world
            .lease()
            .await
            .maps
            .get(MAP)
            .and_then(|map| map.find_npc("npc/target"))
            .is_none_or(|npc| npc.hp <= 0);
        if landed {
            return (held, killer_task);
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the killer's lethal hit never landed");
}

async fn run_monster_pass(world: &SharedWorld) -> Vec<String> {
    let mut guard = world.lease().await;
    let w = &mut *guard;
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
    w.maps
        .get_mut(MAP)
        .expect("test map")
        .process_source_npc_lifecycle(10, &w.data.passability, &mut rng)
}

async fn finish(
    world: &SharedWorld,
    held: AttackResult,
    killer_task: KillerTask,
) -> (PlayerState, AttackResult) {
    held.publication.expect("held kill").publish(world).await;
    tokio::time::timeout(Duration::from_secs(2), killer_task)
        .await
        .expect("the killer settles once the gate is free")
        .expect("the killer's settlement does not panic")
}

fn npc_died_count(result: &AttackResult) -> usize {
    result.publication.as_ref().map_or(0, |publication| {
        publication
            .public_events
            .iter()
            .filter(|event| matches!(event, S2cMsg::NpcDied { .. }))
            .count()
    })
}

fn assert_settled_once_for_killer(killer: &PlayerState, result: &AttackResult) {
    assert!(result.killed);
    assert_eq!(npc_died_count(result), 1, "exactly one NpcDied");
    let publication = result.publication.as_ref().expect("kill publication");
    let drop_owners: Vec<&str> = publication
        .deferred_drop_rolls
        .iter()
        .map(|roll| roll.contributor.as_str())
        .collect();
    assert_eq!(drop_owners, vec![KILLER], "one drop roll, for the killer");
    assert_eq!(
        killer.quests.task_vars.get(KILL_VAR),
        Some(&1),
        "quest credit once"
    );
    assert!(killer.progress.exp > 0, "the killer receives the kill exp");
}

#[tokio::test]
async fn the_monster_pass_inside_the_gap_does_not_remove_a_type_one_task_monster() {
    // Arrange
    let world = arena(1);
    let (held, killer_task) = kill_parked_in_the_gap(&world).await;

    // Act
    let removed = run_monster_pass(&world).await;

    // Assert
    assert!(removed.is_empty(), "the pass keeps the pending corpse");
    let (killer, result) = finish(&world, held, killer_task).await;
    assert_settled_once_for_killer(&killer, &result);
    let removed_after = run_monster_pass(&world).await;
    assert_eq!(
        removed_after,
        vec!["npc/target".to_string()],
        "removed once settled"
    );
}

#[tokio::test]
async fn the_monster_pass_inside_the_gap_does_not_respawn_an_ordinary_monster() {
    // Arrange
    let world = arena(0);
    let (held, killer_task) = kill_parked_in_the_gap(&world).await;

    // Act
    let reset = run_monster_pass(&world).await;

    // Assert
    assert!(reset.is_empty(), "no respawn inside the gap");
    let (killer, result) = finish(&world, held, killer_task).await;
    assert_settled_once_for_killer(&killer, &result);
    let w = world.lease().await;
    let npc = w.maps[MAP].find_npc("npc/target").expect("corpse stays");
    assert_eq!(npc.state, EntityState::Dead);
    assert_eq!(npc.hp, 0);
    assert_eq!(
        npc.relive_timer, RESPAWN_SECS,
        "one respawn timer, from the hit"
    );
    assert!(!npc.kill_settlement_pending);
}

#[tokio::test]
async fn a_target_gone_before_settlement_still_settles_without_a_panic() {
    // Arrange
    let world = arena(1);
    let (held, killer_task) = kill_parked_in_the_gap(&world).await;

    // Act
    world
        .lease()
        .await
        .maps
        .get_mut(MAP)
        .expect("test map")
        .npcs
        .retain(|npc| npc.id != "npc/target");

    // Assert
    let (killer, result) = finish(&world, held, killer_task).await;
    assert_settled_once_for_killer(&killer, &result);
}

#[tokio::test]
async fn a_second_attacker_inside_the_gap_cannot_kill_the_corpse_again() {
    // Arrange
    let world = arena(0);
    let (held, killer_task) = kill_parked_in_the_gap(&world).await;
    let mut late = fighter("迟到者");
    late.attack.source_attack_check = 0;

    // Act
    let late_result = process_attack(
        "npc/target",
        &mut late,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .expect("attack settles");

    // Assert
    assert!(late_result.is_none(), "a dead NPC refuses the hit");
    let (killer, result) = finish(&world, held, killer_task).await;
    assert_settled_once_for_killer(&killer, &result);
}
