//! KmNpc::ProcessAI TYPE_PET/TYPE_SMN: owner assistance overrides retaliation
//! during acquisition, but does not replace an already retained combat object.
use super::*;

fn scene(
    kind: EntityKind,
    attacked_kind: NpcTargetKind,
    assist: bool,
) -> (
    MapInstance,
    HashMap<String, NpcPlayerSnapshot>,
    PassabilityMap,
) {
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let mut enemy = instance("反击目标", "npc-spawn/source-retaliation");
    enemy.x = 1_040;
    enemy.y = 1_000;
    enemy.target_player = "主人".into();
    enemy.target_kind = attacked_kind;
    enemy.active_ai = true;
    let mut assisted = instance("协助目标", "npc-spawn/source-assist");
    assisted.x = 1_060;
    assisted.y = 1_000;
    let owner = NpcPlayerSnapshot {
        name: "主人".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        direction: 0,
        basic_attack_target: if assist {
            assisted.id.clone()
        } else {
            String::new()
        },
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let mut owned = selected_summon_instance("主人", 1_000, 1_000, 0);
    owned.entity_kind = kind;
    owned.id = match kind {
        EntityKind::Pet => "entity/pet/主人".into(),
        EntityKind::Summon => "entity/summon/主人".into(),
        _ => unreachable!(),
    };
    let mut map = MapInstance::new("测试地图".into());
    map.npcs = vec![enemy, assisted, owned];
    (map, HashMap::from([(owner.name.clone(), owner)]), terrain)
}

#[test]
fn owner_attack_object_overrides_retaliation_for_both_owned_kinds() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        // Arrange
        let (mut map, players, terrain) = scene(kind, NpcTargetKind::Player, true);
        let expected = map.npcs[1].id.clone();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, expected);
        assert_eq!(map.npcs[2].owned_target_id, expected);
    }
}

#[test]
fn each_owned_actor_retaliates_when_the_enemy_targets_itself() {
    for (kind, targeted) in [
        (EntityKind::Pet, NpcTargetKind::Pet),
        (EntityKind::Summon, NpcTargetKind::Summon),
    ] {
        // Arrange
        let (mut map, players, terrain) = scene(kind, targeted, false);
        let expected = map.npcs[0].id.clone();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, expected);
    }
}

#[test]
fn retaliation_does_not_confuse_pet_summon_or_another_owner() {
    for (kind, targeted, other_owner) in [
        (EntityKind::Pet, NpcTargetKind::Summon, false),
        (EntityKind::Summon, NpcTargetKind::Pet, false),
        (EntityKind::Pet, NpcTargetKind::Pet, true),
        (EntityKind::Summon, NpcTargetKind::Summon, true),
    ] {
        // Arrange
        let (mut map, players, terrain) = scene(kind, targeted, false);
        if other_owner {
            map.npcs[0].target_player = "其他主人".into();
        }
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert!(attacks.is_empty());
        assert!(map.npcs[2].owned_target_id.is_empty());
    }
}

#[test]
fn invalid_owner_object_preserves_the_retaliation_fallback() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        for dead in [false, true] {
            // Arrange
            let (mut map, players, terrain) = scene(kind, NpcTargetKind::Player, true);
            if dead {
                map.npcs[1].hp = 0;
                map.npcs[1].state = EntityState::Dead;
            } else {
                map.npcs[1].source_action = 0;
            }
            let expected = map.npcs[0].id.clone();
            let mut rng = rand::rngs::mock::StepRng::new(0, 0);
            // Act
            let attacks =
                map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
            // Assert
            assert_eq!(attacks.len(), 1);
            assert_eq!(attacks[0].target_id, expected);
        }
    }
}

#[test]
fn owner_assistance_does_not_replace_an_existing_retained_object() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        // Arrange
        let (mut map, players, terrain) = scene(kind, NpcTargetKind::Player, true);
        let expected = map.npcs[0].id.clone();
        map.npcs[2].owned_target_id.clone_from(&expected);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, expected);
    }
}

#[test]
fn stale_distant_owner_combat_object_does_not_suppress_pet_self_defense() {
    for (kind, targeted) in [
        (EntityKind::Pet, NpcTargetKind::Pet),
        (EntityKind::Summon, NpcTargetKind::Summon),
    ] {
        // Arrange: owner's old combat_object is > 400 px away; another monster is hitting the pet.
        let (mut map, players, terrain) = scene(kind, targeted, true);
        map.npcs[1].x = 1_600;
        let expected = map.npcs[0].id.clone();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);

        // Assert: pet ignores the out-of-leash combat_object and fights back against its attacker.
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, expected);
        assert_eq!(map.npcs[2].owned_target_id, expected);
    }
}

#[test]
fn pet_retaliates_against_melee_attacker_just_outside_owner_follow_box() {
    for (kind, targeted) in [
        (EntityKind::Pet, NpcTargetKind::Pet),
        (EntityKind::Summon, NpcTargetKind::Summon),
    ] {
        // Arrange: owner at 1000, pet at 1360 (within 400 leash), monster at 1420
        // (60 px from pet, 420 px from owner — the exact geometry where active
        // monsters aggro the pet instead of the player).
        let (mut map, players, terrain) = scene(kind, targeted, false);
        map.npcs[2].x = 1_360;
        map.npcs[0].x = 1_420;
        let expected = map.npcs[0].id.clone();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);

        // Assert: pet fights back in place instead of clearing its target and standing still.
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, expected);
        assert_eq!(map.npcs[2].owned_target_id, expected);
    }
}

#[test]
fn pet_prioritizes_player_attacker_then_falls_back_to_own_attacker() {
    // Arrange: monster 0 attacks the pet, monster 1 attacks the player.
    let (mut map, players, terrain) = scene(EntityKind::Pet, NpcTargetKind::Pet, false);
    map.npcs[1].target_player = "主人".into();
    map.npcs[1].target_kind = NpcTargetKind::Player;
    map.npcs[1].active_ai = true;
    let pet_attacker = map.npcs[0].id.clone();
    let player_attacker = map.npcs[1].id.clone();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    // Act 1: while the player is under attack, pet prioritizes defending the player.
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
    assert_eq!(attacks.len(), 1);
    assert_eq!(attacks[0].target_id, player_attacker);

    // Act 2: once no monster is attacking the player, pet retaliates against its own attacker.
    map.npcs[1].hp = 0;
    map.npcs[1].state = EntityState::Dead;
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
    assert_eq!(attacks.len(), 1);
    assert_eq!(attacks[0].target_id, pet_attacker);
    assert_eq!(map.npcs[2].owned_target_id, pet_attacker);
}

#[test]
fn struck_idle_pet_locks_onto_bystander_attacker_and_retaliates() {
    // Arrange: enemy is targeting another player, but splashes our pet via physical hit.
    let (mut map, players, terrain) = scene(EntityKind::Pet, NpcTargetKind::Player, false);
    map.npcs[0].target_player = "路人".into();
    map.npcs[2].hp = 500;
    map.npcs[2].template_mut().life_max = 500;
    let attacker_id = map.npcs[0].id.clone();
    let pet_id = map.npcs[2].id.clone();
    let hit = NpcAggroHit {
        map_id: "测试地图".into(),
        npc_id: attacker_id.clone(),
        npc_name: map.npcs[0].template.name.clone(),
        target_player: "主人".into(),
        target_kind: NpcTargetKind::Pet,
        target_entity_id: pet_id.clone(),
        attack_kind: NpcAttackKind::Physical,
        ability: "普通攻击".into(),
        target_origin_x: map.npcs[2].x,
        target_origin_y: map.npcs[2].y,
    };
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    let plan = map
        .prepare_owned_pet_hit(&hit, &crate::skills::SkillCatalogue::default(), &mut rng)
        .expect("pet hit plan");

    // Act
    assert!(map.commit_owned_pet_hit(plan));
    assert_eq!(map.npcs[2].owned_target_id, attacker_id);
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);

    // Assert
    assert_eq!(attacks.len(), 1);
    assert_eq!(attacks[0].target_id, attacker_id);
}
