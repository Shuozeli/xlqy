//! Every way a map monster can die must end with the 10-second
//! `ProcessMapNpc` pass reinitializing its corpse and the kill credited at
//! most once. The lethal hit and its settlement are one turn, so no pass runs
//! between them. Each test drives one kill path (melee, skill, area
//! multi-kill, pet, a settlement that errors) in one turn and then runs the
//! lifecycle pass until the corpse comes back.
use super::*;
use rand::SeedableRng;
use std::path::Path;
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, ItemSlot, SkillEntry};

const MAP: &str = "结算生命周期图";
pub(super) const KILLER: &str = "结算击杀者";
const MONSTER: &str = "结算怪";
const KILL_VAR: &str = "kill_结算怪";
const RESPAWN_SECS: u32 = 30;
const DEATH_SCRIPT: &str = "\\Task\\宝洞\\七星洞白怪死亡脚本.txt";

pub(super) fn monster(id: &str, x: u16, death_script: &str) -> NpcInstance {
    let template = NpcTemplate {
        name: MONSTER.into(),
        level: 30,
        life_max: 1,
        exp_reward: 100,
        respawn_secs: RESPAWN_SECS,
        fixed_position: true,
        death_script: death_script.into(),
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

fn pet(owner: &str, target_id: &str) -> NpcInstance {
    let mut pet = monster("pet/结算宠物", 1_000, "");
    pet.owner_name = owner.into();
    pet.entity_kind = EntityKind::Pet;
    pet.owned_target_id = target_id.into();
    pet.hp = 10_000;
    pet.template = Arc::new(NpcTemplate {
        name: "结算宠物".into(),
        level: 30,
        life_max: 10_000,
        phys_atk: 5_000,
        accuracy: 100_000,
        ..NpcTemplate::default()
    });
    pet
}

pub(super) fn fighter(name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        map: MAP.into(),
        level: 30,
        life: 10_000,
        life_max: 10_000,
        phys_atk: 5_000,
        accuracy: 100_000,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    player.task_vars.insert(KILL_VAR.into(), 0);
    player
}

pub(super) fn arena(skills: crate::skills::SkillCatalogue, npcs: Vec<NpcInstance>) -> SharedWorld {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        skills,
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut map = crate::world::MapInstance::new(MAP.into());
    map.npcs.extend(npcs);
    world.maps.insert(MAP.into(), map);
    crate::world::share(world)
}

/// A selected learnable area-capable attack skill (`func` 3).
fn attack_skill() -> (crate::skills::SkillCatalogue, SkillEntry) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let skill = skills
        .by_id
        .values()
        .filter(|template| {
            template.func == "3"
                && template.appendable != 1
                && matches!(template.profession.as_str(), "释家" | "道家" | "儒家")
        })
        .min_by(|left, right| left.id.cmp(&right.id))
        .expect("a selected attack skill")
        .clone();
    let entry = SkillEntry {
        skill_id: skill.id.clone(),
        name: skill.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    };
    (skills, entry)
}

async fn strike(
    player: &mut PlayerState,
    world: &SharedWorld,
    target: &str,
    kind: ActionKind,
    ability: &str,
) -> AttackResult {
    player.source_attack_check = 0;
    crate::session::world_job::turn::in_one_go(
        "a kill",
        process_attack(target, player, world, kind, ability),
    )
    .await
    .expect("attack settles")
    .expect("attack is valid")
}

pub(super) async fn melee(player: &mut PlayerState, world: &SharedWorld, target: &str) -> AttackResult {
    strike(player, world, target, ActionKind::BasicAttack, "普通攻击").await
}

/// Run 10-second lifecycle passes until `id` stands again; returns the
/// lifecycle seconds that took, or `None` if it never came back.
async fn seconds_until_respawn(world: &SharedWorld, id: &str, max_secs: u32) -> Option<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(11);
    let mut elapsed = 0;
    while elapsed < max_secs {
        let mut guard = world.lease().await;
        let w = &mut *guard;
        w.maps
            .get_mut(MAP)
            .expect("test map")
            .process_source_npc_lifecycle(10, &w.data.passability, &mut rng);
        elapsed += 10;
        let npc = w.maps[MAP]
            .find_npc(id)
            .expect("fixed monster stays listed");
        if npc.state != EntityState::Dead && npc.hp == npc.template.life_max {
            return Some(elapsed);
        }
    }
    None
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

fn assert_credited_once(player: &PlayerState, result: &AttackResult) {
    assert!(result.killed);
    assert_eq!(npc_died_count(result), 1, "exactly one NpcDied");
    assert_eq!(
        player.task_vars.get(KILL_VAR),
        Some(&1),
        "quest credit once"
    );
}

#[tokio::test]
async fn a_melee_kill_settles_and_the_lifecycle_pass_respawns_the_corpse() {
    // Arrange
    let world = arena(Default::default(), vec![monster("npc/melee", 1_032, "")]);
    let mut killer = fighter(KILLER);

    // Act
    let result = melee(&mut killer, &world, "npc/melee").await;

    // Assert
    assert_credited_once(&killer, &result);
    result.publication.unwrap().publish(&world).await;
    assert_eq!(
        seconds_until_respawn(&world, "npc/melee", 120).await,
        Some(RESPAWN_SECS)
    );
}

#[tokio::test]
async fn a_skill_kill_of_a_death_script_monster_respawns_after_settlement() {
    // Arrange
    let (skills, entry) = attack_skill();
    let world = arena(skills, vec![monster("npc/skill", 1_032, DEATH_SCRIPT)]);
    let mut killer = fighter(KILLER);
    let ability = entry.name.clone();
    killer.skills.push(entry);

    // Act
    let result = strike(
        &mut killer,
        &world,
        "npc/skill",
        ActionKind::Skill,
        &ability,
    )
    .await;

    // Assert
    assert_credited_once(&killer, &result);
    result.publication.unwrap().publish(&world).await;
    assert_eq!(
        seconds_until_respawn(&world, "npc/skill", 120).await,
        Some(RESPAWN_SECS)
    );
}

#[tokio::test]
async fn an_area_skill_multi_kill_of_death_script_monsters_respawns_every_corpse() {
    // Arrange: one cast's hits each kill a death-script monster before any of
    // the kills is published.
    let (skills, entry) = attack_skill();
    let world = arena(
        skills,
        vec![
            monster("npc/area-a", 1_032, DEATH_SCRIPT),
            monster("npc/area-b", 968, DEATH_SCRIPT),
        ],
    );
    let mut killer = fighter(KILLER);
    let ability = entry.name.clone();
    killer.skills.push(entry);

    // Act
    let first = strike(
        &mut killer,
        &world,
        "npc/area-a",
        ActionKind::Skill,
        &ability,
    )
    .await;
    let second = strike(
        &mut killer,
        &world,
        "npc/area-b",
        ActionKind::Skill,
        &ability,
    )
    .await;

    // Assert
    assert!(first.killed && second.killed);
    assert_eq!(npc_died_count(&first) + npc_died_count(&second), 2);
    assert_eq!(
        killer.task_vars.get(KILL_VAR),
        Some(&2),
        "each kill credited once"
    );
    for result in [first, second] {
        result.publication.unwrap().publish(&world).await;
    }
    assert_eq!(
        seconds_until_respawn(&world, "npc/area-a", 120).await,
        Some(RESPAWN_SECS)
    );
    let w = world.lease().await;
    let other = w.maps[MAP].find_npc("npc/area-b").unwrap();
    assert_eq!(
        (other.state, other.hp),
        (EntityState::Stand, 1),
        "both respawn together"
    );
}

#[tokio::test]
async fn a_pet_kill_settles_for_its_owner_and_the_corpse_respawns() {
    // Arrange
    let world = arena(
        Default::default(),
        vec![
            pet(KILLER, "npc/pet-target"),
            monster("npc/pet-target", 1_032, DEATH_SCRIPT),
        ],
    );
    let mut owner = fighter(KILLER);
    let attack = crate::world::OwnedSummonAttack {
        owner_name: KILLER.into(),
        map_id: MAP.into(),
        summon_id: "pet/结算宠物".into(),
        target_id: "npc/pet-target".into(),
        target_kind: EntityKind::Enemy,
        target_player: String::new(),
    };

    // Act
    let result = process_owned_summon_attack(&attack, &mut owner, &world)
        .await
        .expect("pet attack settles")
        .expect("pet attack is valid");

    // Assert
    assert_credited_once(&owner, &result);
    result.publication.unwrap().publish(&world).await;
    assert_eq!(
        seconds_until_respawn(&world, "npc/pet-target", 120).await,
        Some(RESPAWN_SECS)
    );
    assert!(
        world.lease().await.maps[MAP]
            .find_npc("pet/结算宠物")
            .is_some(),
        "the owned pet is not a lifecycle member"
    );
}

#[tokio::test]
async fn a_settlement_that_errors_still_releases_the_corpse_and_credits_nothing() {
    // Arrange: the killer's equipped pet cannot absorb more experience, so
    // the settlement fails after the lethal hit marked the corpse.
    let world = arena(
        Default::default(),
        vec![monster("npc/error", 1_032, DEATH_SCRIPT)],
    );
    let mut killer = fighter(KILLER);
    killer.inventory.equip[9] = Some(ItemSlot {
        kind: 8,
        pet_name: "满经验宠物".into(),
        pet_level: 1,
        pet_life: 100,
        pet_exp: i64::MAX,
        ..ItemSlot::default()
    });
    killer.source_attack_check = 0;

    // Act
    let result = process_attack(
        "npc/error",
        &mut killer,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await;

    // Assert
    assert!(
        result.is_err(),
        "the pet experience overflow fails the settlement"
    );
    assert_eq!(
        killer.task_vars.get(KILL_VAR),
        Some(&0),
        "a failed settlement credits nothing"
    );
    assert_eq!(
        seconds_until_respawn(&world, "npc/error", 120).await,
        Some(RESPAWN_SECS)
    );
}
