//! 日志 死亡 entries name the killer: a monster hit or a player hit that
//! kills logs it once, and the per-iteration watch does not log it again.

use super::*;
use crate::world::{NpcAggroHit, NpcAttackKind, PvpHit};
use std::sync::{Arc, OnceLock};
use xlqy3_shared::models::NpcTemplate;
use xlqy3_shared::player_log::{PlayerLogKind, KILLER_MONSTER, KILLER_PLAYER};
use xlqy3_shared::wu_xing::WuXing;

const MAP: &str = "日志死亡测试地图";
const MONSTER: &str = "猛虎";

fn victim() -> PlayerState {
    PlayerState {
        name: "倒霉蛋".into(),
        map: MAP.into(),
        x: 320,
        y: 320,
        level: 40,
        speed: 5,
        life: 1,
        life_max: 1_000,
        thew: 100,
        thew_max: 100,
        mana: 100,
        mana_max: 100,
        pk: crate::social::PK_MODE_DUEL,
        entity_state: EntityState::Stand,
        ..Default::default()
    }
}

fn online(world: &mut crate::world::World, player: &PlayerState) {
    let mut online = player.clone();
    let (epoch, now) = (world.movement_timer_epoch, world.simulation_clock.now());
    crate::movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
}

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

/// The source death script runs after a lethal hit.
fn task_ir() -> crate::task_ir::TaskIrCatalogue {
    static IR: OnceLock<crate::task_ir::TaskIrCatalogue> = OnceLock::new();
    IR.get_or_init(|| crate::task_ir::TaskIrCatalogue::load(&data()).expect("task IR"))
        .clone()
}

/// A 40x40 open map with one strong monster next to the victim.
fn world(victim: &PlayerState, others: &[PlayerState]) -> SharedWorld {
    let data = data();
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 40, 40, vec![0; 40 * 40]);
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::load(&data).unwrap(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    world.data_mut().task_ir = Some(task_ir());
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    world.data_mut().npc_templates.insert(
        MONSTER.into(),
        Arc::new(NpcTemplate {
            name: MONSTER.into(),
            source_class: 4,
            life_max: 10_000,
            level: 60,
            phys_atk: 50_000,
            accuracy: 100_000,
            ..Default::default()
        }),
    );
    world.spawn_map(MAP, &[(MONSTER.into(), 1, 352, 320)]);
    for player in std::iter::once(victim).chain(others) {
        online(&mut world, player);
    }
    Arc::new(tokio::sync::Mutex::new(world))
}

fn died_entries(player: &PlayerState) -> Vec<String> {
    player
        .event_log
        .entries()
        .filter(|entry| entry.kind == PlayerLogKind::Died)
        .map(|entry| entry.text())
        .collect()
}

#[tokio::test]
async fn monster_kill_logs_the_monster_as_killer_once() {
    // Arrange
    let mut player = victim();
    let world = world(&player, &[]);
    let npc_id = world.lock().await.maps[MAP].npcs[0].id.clone();
    let mut watch = crate::player_log::PlayerLogWatch::new(&player);
    let hit = NpcAggroHit {
        map_id: MAP.into(),
        npc_id,
        npc_name: MONSTER.into(),
        target_player: player.name.clone(),
        target_kind: NpcTargetKind::Player,
        target_entity_id: crate::world::player_entity_id(&player.name),
        attack_kind: NpcAttackKind::Physical,
        ability: String::new(),
        target_origin_x: player.x,
        target_origin_y: player.y,
    };
    let mut revision = 0;

    // Act
    advance_npc_hit("log-death", &mut revision, &mut player, &world, "", hit)
        .await
        .expect("monster hit");
    watch.observe(&mut player);

    // Assert
    assert!(player.dead);
    assert_eq!(died_entries(&player), [format!("在{MAP}被{MONSTER}击败")]);
    let entry = player
        .event_log
        .entries()
        .find(|entry| entry.kind == PlayerLogKind::Died);
    assert_eq!(entry.map(|entry| entry.before), Some(KILLER_MONSTER));
}

#[tokio::test]
async fn player_kill_logs_the_attacker_as_killer_once() {
    // Arrange
    let mut player = victim();
    player.life = 50;
    let attacker = PlayerState {
        name: "对手".into(),
        x: 330,
        ..victim()
    };
    let world = world(&player, &[attacker.clone()]);
    let mut watch = crate::player_log::PlayerLogWatch::new(&player);
    let hit = PvpHit {
        target_player: player.name.clone(),
        attacker_name: attacker.name.clone(),
        attacker_entity_id: crate::world::player_entity_id(&attacker.name),
        map_id: MAP.into(),
        action_kind: ActionKind::BasicAttack,
        ability: String::new(),
        attacker_x: attacker.x,
        attacker_y: attacker.y,
        direction: 0,
        damage: 500,
        shield_remaining: 0,
        critical: false,
        is_miss: false,
        element: WuXing::default(),
        source: crate::world::PvpHitSource::Basic,
    };
    let mut revision = 0;

    // Act
    advance_pvp_hit("log-death", &mut revision, &mut player, &world, "", hit)
        .await
        .expect("player hit");
    watch.observe(&mut player);

    // Assert
    assert!(player.dead);
    assert_eq!(died_entries(&player), [format!("在{MAP}被玩家对手击败")]);
    let entry = player
        .event_log
        .entries()
        .find(|entry| entry.kind == PlayerLogKind::Died);
    assert_eq!(entry.map(|entry| entry.before), Some(KILLER_PLAYER));
}
