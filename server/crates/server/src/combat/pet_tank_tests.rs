//! Source pet-tank aggro (`GameServer/Src/GameMain.cpp`):
//! `NpcBeAttackByPet` (12829) locks an idle monster on the pet
//! (`m_AppeAct = 1`, `m_SpcName = owner`). Later owner hits reach
//! `NpcBeAttackBySpc` (4506) with the same `m_SpcName`, so the lock is kept.
//! A different player only takes it through `NpcHateSpc` (17754) after holding
//! the strictly greatest `AddToSpcList` total.
use super::*;
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, NpcContribution};

const MAP: &str = "宠物抗怪图";
const OWNER: &str = "宠物主人";
const PET: &str = "entity/pet/宠物主人";
const TARGET: &str = "npc/pet-tank-target";

fn npc(id: &str, kind: EntityKind, x: u16) -> NpcInstance {
    let template = NpcTemplate {
        name: "抗怪目标".into(),
        level: 80,
        life_max: 1_000_000,
        accuracy: 20_000,
        phys_atk: 500,
        ..NpcTemplate::default()
    };
    NpcInstance {
        id: id.into(),
        spawn_id: format!("spawn/{id}"),
        owner_name: String::new(),
        entity_kind: kind,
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
        hp: 1_000_000,
        x,
        y: 1_000,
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

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: MAP.into(),
        level: 80,
        life: 10_000,
        life_max: 10_000,
        phys_atk: 300,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    }
}

fn scene() -> SharedWorld {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut pet = npc(PET, EntityKind::Pet, 1_000);
    pet.owner_name = OWNER.into();
    pet.owned_target_id = TARGET.into();
    let mut map = crate::world::MapInstance::new(MAP.into());
    map.npcs
        .extend([pet, npc(TARGET, EntityKind::Enemy, 1_040)]);
    world.maps.insert(MAP.into(), map);
    crate::world::share(world)
}

async fn pet_hit(world: &SharedWorld, owner: &mut PlayerState) {
    let attack = crate::world::OwnedSummonAttack {
        owner_name: OWNER.into(),
        map_id: MAP.into(),
        summon_id: PET.into(),
        target_id: TARGET.into(),
        target_kind: EntityKind::Enemy,
        target_player: String::new(),
    };
    process_owned_summon_attack(&attack, owner, world)
        .await
        .expect("pet hit settles");
}

async fn target_lock(world: &SharedWorld) -> (String, NpcTargetKind, bool) {
    let world = world.lease().await;
    let npc = world.maps[MAP].find_npc(TARGET).unwrap();
    (npc.target_player.clone(), npc.target_kind, npc.active_ai)
}

#[tokio::test]
async fn a_monster_first_hit_by_the_pet_attacks_the_pet() {
    // Arrange
    let world = scene();
    let mut owner = player(OWNER);
    // Act
    pet_hit(&world, &mut owner).await;
    // Assert
    assert_eq!(
        target_lock(&world).await,
        (OWNER.into(), NpcTargetKind::Pet, true)
    );
}

#[tokio::test]
async fn the_owner_hitting_a_pet_tanked_monster_keeps_aggro_on_the_pet() {
    // Arrange
    let world = scene();
    let mut owner = player(OWNER);
    pet_hit(&world, &mut owner).await;
    // Act
    process_attack(
        TARGET,
        &mut owner,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();
    // Assert: same `m_SpcName`, so `NpcHateSpc` is never consulted.
    assert_eq!(
        target_lock(&world).await,
        (OWNER.into(), NpcTargetKind::Pet, true)
    );
}

#[tokio::test]
async fn another_player_takes_pet_aggro_only_with_the_greatest_damage_total() {
    for (other_total, expected) in [
        (1, (OWNER.to_string(), NpcTargetKind::Pet)),
        (900_000, ("路人".to_string(), NpcTargetKind::Player)),
    ] {
        // Arrange
        let world = scene();
        let mut owner = player(OWNER);
        pet_hit(&world, &mut owner).await;
        world
            .lease()
            .await
            .maps
            .get_mut(MAP)
            .unwrap()
            .npcs
            .iter_mut()
            .find(|npc| npc.id == TARGET)
            .unwrap()
            .contributions = vec![
            NpcContribution {
                player_name: OWNER.into(),
                damage: 100_000,
            },
            NpcContribution {
                player_name: "路人".into(),
                damage: other_total,
            },
        ];
        let mut other = player("路人");
        // Act
        process_attack(
            TARGET,
            &mut other,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();
        // Assert
        let (name, kind, _) = target_lock(&world).await;
        assert_eq!((name, kind), expected);
    }
}

#[tokio::test]
async fn a_monster_the_owner_struck_first_turns_to_the_pet_once_it_bites() {
    // Arrange
    let world = scene();
    let mut owner = player(OWNER);
    process_attack(
        TARGET,
        &mut owner,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();
    assert_eq!(target_lock(&world).await.1, NpcTargetKind::Player);
    // Act
    pet_hit(&world, &mut owner).await;
    // Assert
    assert_eq!(
        target_lock(&world).await,
        (OWNER.into(), NpcTargetKind::Pet, true)
    );
}

#[tokio::test]
async fn a_monster_the_owner_strikes_calls_his_idle_pet() {
    // Arrange
    let world = scene();
    let mut owner = player(OWNER);
    let pet = PET;
    world
        .lease()
        .await
        .maps
        .get_mut(MAP)
        .unwrap()
        .find_npc_mut(pet)
        .unwrap()
        .owned_target_id
        .clear();
    // Act
    process_attack(
        TARGET,
        &mut owner,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();
    // Assert
    let world = world.lease().await;
    let npc = world.maps[MAP].find_npc(pet).unwrap();
    assert_eq!(npc.owned_target_id, TARGET);
}

#[tokio::test]
async fn the_rule_for_blows_on_players_spares_no_monster() {
    // Arrange: a blow on a player could take one of its thousand points of
    // life in every hundred, no more.
    let world = scene();
    let mut owner = player(OWNER);
    {
        let mut world = world.lease().await;
        world.pet_rules.most_player_life_pct = 1;
        let map = world.maps.get_mut(MAP).unwrap();
        let target = map.find_npc_mut(TARGET).unwrap();
        Arc::make_mut(&mut target.template).life_max = 1_000;
        target.hp = 1_000;
    }
    // Act
    pet_hit(&world, &mut owner).await;
    // Assert
    let world = world.lease().await;
    let left = world.maps[MAP].find_npc(TARGET).unwrap().hp;
    assert!(left < 900, "{left}");
}
