use super::*;
use crate::world::{source_floor_respawn_secs, NpcPlayerSnapshot};
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, EntityState, NpcTemplate};

const MAP: &str = "战斗规则测试图";

fn actor(id: &str, kind: EntityKind, x: u16, y: u16) -> NpcInstance {
    NpcInstance {
        id: id.to_string(),
        spawn_id: format!("spawn/{id}"),
        owner_name: String::new(),
        entity_kind: kind,
        chr_file: "/char/test.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: EntityInteraction::ActiveAttack,
        source_action: 2,
        anchor_x: x,
        anchor_y: y,
        has_anchor: true,
        home_x: x,
        home_y: y,
        provenance: Default::default(),
        template: Arc::new(NpcTemplate {
            name: "测试怪".into(),
            level: 10,
            life_max: 1_000,
            speed: 2,
            attack_interval_secs: 2,
            ..NpcTemplate::default()
        }),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: 1_000,
        x,
        y,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

fn owned(id: &str, kind: EntityKind, owner: &str, x: u16, y: u16) -> NpcInstance {
    let mut owned = actor(id, kind, x, y);
    owned.owner_name = owner.into();
    owned.source_action = 0;
    owned
}

fn snapshot(name: &str, x: u16, y: u16) -> NpcPlayerSnapshot {
    NpcPlayerSnapshot {
        name: name.into(),
        map: MAP.into(),
        x,
        y,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    }
}

#[test]
fn client_aggro_takes_a_player_inside_the_source_ellipse_only() {
    // Arrange: dy = 100 is sqrt(4·100²) = 200 (KmObj.cpp:499-501, KmNpc.cpp:983);
    // dy = 101 is 202 and stays out of reach.
    let mut map = MapInstance::new(MAP.into());
    map.npcs
        .push(actor("npc/near", EntityKind::Enemy, 1_000, 1_000));
    map.npcs
        .push(actor("npc/far", EntityKind::Enemy, 3_000, 1_000));
    let players = [
        snapshot("近处玩家", 1_000, 1_100),
        snapshot("远处玩家", 3_000, 1_101),
    ];

    // Act.
    let acquired = map.acquire_npcs_by_client_aggro(&players);

    // Assert.
    assert_eq!(acquired, vec!["npc/near".to_string()]);
    assert_eq!(map.npcs[0].target_player, "近处玩家");
    assert_eq!(map.npcs[0].target_kind, NpcTargetKind::Player);
    assert!(map.npcs[0].active_ai);
    assert!(map.npcs[1].target_player.is_empty());
}

#[test]
fn client_aggro_falls_back_to_the_pet_of_a_transparent_player() {
    // Arrange: the owner is hidden (m_Alpha != 0, KmNpc.cpp:980) but the
    // pet stands 150 to the right (KmNpc.cpp:989-996).
    let mut map = MapInstance::new(MAP.into());
    map.npcs
        .push(actor("npc/hunter", EntityKind::Enemy, 1_000, 1_000));
    map.npcs
        .push(owned("pet/1", EntityKind::Pet, "隐身主人", 1_150, 1_000));
    let mut owner = snapshot("隐身主人", 1_000, 1_050);
    owner.hidden = true;

    // Act.
    map.acquire_npcs_by_client_aggro(&[owner]);

    // Assert: `RecvNpcAttackPet` stores the owner with m_AppeAct = 1.
    assert_eq!(map.npcs[0].target_player, "隐身主人");
    assert_eq!(map.npcs[0].target_kind, NpcTargetKind::Pet);
}

#[test]
fn monster_swing_also_strikes_faced_bystanders_and_their_pets() {
    // Arrange: the monster faces east (6) toward its target. A bystander and
    // another player's pet stand in the swing; a third player is behind it.
    let mut npc = actor("npc/swinger", EntityKind::Enemy, 1_000, 1_000);
    npc.direction = 6;
    let players = HashMap::from([
        ("目标".to_string(), snapshot("目标", 1_064, 1_000)),
        ("旁观者".to_string(), snapshot("旁观者", 1_090, 1_010)),
        ("身后者".to_string(), snapshot("身后者", 910, 1_000)),
    ]);
    let owned_targets = [NpcAggroTargetSnapshot {
        entity_id: "pet/bystander".into(),
        owner_name: "身后者".into(),
        map: MAP.into(),
        x: 1_080,
        y: 1_015,
        life: 50,
        life_max: 50,
        target_kind: NpcTargetKind::Pet,
    }];

    // Act.
    let hits = source_swing_bystander_hits(
        &npc,
        MAP,
        &player_entity_id("目标"),
        &players,
        &owned_targets,
    );

    // Assert: KmNpc::OnAttack → BeAttacked (KmNpc.cpp:766-775, 1666-1673):
    // facing and AttackRange + radius, Y halved; the target itself is not
    // duplicated and the player behind is untouched.
    let mut struck: Vec<_> = hits
        .iter()
        .map(|hit| (hit.target_entity_id.as_str(), hit.target_kind))
        .collect();
    struck.sort_by_key(|(id, _)| *id);
    assert_eq!(
        struck,
        vec![
            (player_entity_id("旁观者").as_str(), NpcTargetKind::Player),
            ("pet/bystander", NpcTargetKind::Pet),
        ]
    );
    assert!(hits
        .iter()
        .all(|hit| hit.attack_kind == NpcAttackKind::Physical && hit.npc_id == "npc/swinger"));
}

#[test]
fn a_stunned_monster_neither_attacks_nor_chases_its_target() {
    // Arrange: an adjacent target whose attack would be due this second.
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut map = MapInstance::new(MAP.into());
    let mut npc = actor("npc/stunned", EntityKind::Enemy, 1_000, 1_000);
    npc.target_player = "目标".into();
    npc.active_ai = true;
    npc.state = EntityState::Attack;
    npc.effects.timers[crate::effects::TIMER_FAINT] = 3;
    map.npcs.push(npc);
    let players = HashMap::from([("目标".to_string(), snapshot("目标", 1_040, 1_000))]);
    let mut rng = rand::rngs::mock::StepRng::new(0, 1);

    // Act.
    let hits = map.process_active_npcs(&players, &passability, &mut rng);

    // Assert: KmNpc::DoAttack/DoMagic return while 眩晕 (KmNpc.cpp:331, 376).
    assert!(hits.is_empty());
    assert_eq!(map.npcs[0].state, EntityState::Stand);
}

#[test]
fn template_load_floors_monster_and_boss_respawn_but_keeps_task_lifetimes() {
    // Arrange.
    let template = |source_class: u8, source_type: u8, respawn_secs: u32| NpcTemplate {
        entity_kind: EntityKind::Enemy,
        source_class,
        source_type,
        respawn_secs,
        ..NpcTemplate::default()
    };
    let mut ordinary = template(0, 0, 0);
    let mut boss = template(2, 0, 600);
    let mut task = template(0, 1, 30);

    // Act.
    for template in [&mut ordinary, &mut boss, &mut task] {
        source_floor_respawn_secs(template);
    }

    // Assert: GetNpcData (GameMain.cpp:12401-12406).
    assert_eq!(ordinary.respawn_secs, 60);
    assert_eq!(boss.respawn_secs, 7_200);
    assert_eq!(task.respawn_secs, 30);
}
