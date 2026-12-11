//! The process-wide death-script gate (`script_gate::KEY` among the world owner's gates) is held
//! by an unpublished kill until its owner's durable commit. One area skill
//! can kill several death-script monsters before publishing any of them, so
//! the gate must be re-entrant for the caster: before this was fixed the
//! second kill waited forever on the gate its own first kill still held,
//! hanging the session (no heartbeat, no release on takeover) and every
//! other session that later needed the gate.
use super::*;
use std::sync::Arc;
use std::time::Duration;
use xlqy3_shared::models::EntityInteraction;

const MAP: &str = "死亡脚本门图";
const CASTER: &str = "群攻者";

fn scripted_monster(id: &str, x: u16) -> NpcInstance {
    let template = NpcTemplate {
        name: "脚本怪".into(),
        level: 1,
        life_max: 1,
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

fn arena() -> (PlayerState, SharedWorld) {
    let player = PlayerState {
        name: CASTER.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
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
        scripted_monster("npc/first", 1_032),
        scripted_monster("npc/second", 968),
    ]);
    world.maps.insert(MAP.into(), map);
    (player, crate::world::share(world))
}

async fn kill(player: &mut PlayerState, world: &SharedWorld, target: &str) -> AttackResult {
    // Each hit of one cast passes the source m_Check[9] gate on its own.
    player.attack.source_attack_check = 0;
    let result = tokio::time::timeout(
        Duration::from_secs(2),
        process_attack(target, player, world, ActionKind::BasicAttack, "普通攻击"),
    )
    .await
    .expect("a kill never waits on the death-script gate its own cast holds")
    .expect("attack settles")
    .expect("attack is valid");
    assert!(result.killed, "{target} dies to the hit");
    result
}

#[tokio::test]
async fn one_cast_can_kill_two_death_script_monsters_before_publishing() {
    // Arrange: the first kill's publication still holds the gate.
    let (mut player, world) = arena();
    let first = kill(&mut player, &world, "npc/first").await;

    // Act
    let second = kill(&mut player, &world, "npc/second").await;

    // Assert
    assert!(first.publication.is_some() && second.publication.is_some());
    assert_eq!(
        crate::script_gate::is_held(&world),
        Some(true),
        "the unpublished kills keep the gate"
    );
    for result in [first, second] {
        result.publication.unwrap().publish(&world).await;
    }
    tokio::task::yield_now().await;
    assert_eq!(
        crate::script_gate::is_held(&world),
        Some(false),
        "publishing both kills releases it"
    );
}

#[tokio::test]
async fn another_player_still_waits_for_the_gate() {
    // Arrange
    let (mut player, world) = arena();
    let first = kill(&mut player, &world, "npc/first").await;
    let mut other = player.clone();
    other.name = "旁观者".into();
    other.attack.source_attack_check = 0;

    // Act
    let waited = tokio::time::timeout(
        Duration::from_millis(300),
        process_attack(
            "npc/second",
            &mut other,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        ),
    )
    .await;

    // Assert
    assert!(
        waited.is_err(),
        "the gate still serializes different players"
    );
    drop(first);
}
