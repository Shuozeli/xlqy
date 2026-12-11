//! A single-target attack skill aimed at a talk NPC or at another player.
//!
//! Original behaviour: `KmSpc::UseSkill` (blade2/src/KmSpc.cpp:287-338) keeps
//! an NPC or player `m_Npc` for `FUNC_ATTACK` and casts; `RecvSpcMagic`
//! (GameServer GameMain.cpp:1859-1965) charges the cost, starts the cooldown
//! and broadcasts the cast with no relation check. Nobody is damaged: talk
//! NPCs are never attackable (KmNpc.cpp:1209-1214) and players only under
//! `IsCanPk`, which the remake (no PvP) never grants to skills
//! (`combat::can_damage`).

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{
    ActionResultKind, C2sMsg, EntityInteraction, NpcTemplate, Profession, SkillEntry,
};

const MAP: &str = "harmless-skill-trial";
/// 释家 (warrior) 无相退魔斩: 目标 1, MELEE_LOCK_REGION, 20 体力.
const WARRIOR_SKILL: &str = "释家/武道/001";
const ALLY: &str = "harmless-ally";

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

struct Fixture {
    player: PlayerState,
    world: SharedWorld,
    talk_npc_id: String,
    monster_id: String,
}

fn caster(name: &str, x: u16) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: x,
            y: 400,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Buddhist,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 20,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1000,
            mana: 1000,
            thew: 1000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 1000,
            mana_max: 1000,
            thew_max: 1000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn add_npc(
    world: &mut World,
    name: &str,
    kind: EntityKind,
    interaction: EntityInteraction,
    x: u16,
) {
    let template_id = format!("npc-template/test/{name}");
    world.data_mut().npc_templates.insert(
        template_id.clone(),
        NpcTemplate {
            template_id: template_id.clone(),
            name: name.into(),
            entity_kind: kind,
            interaction,
            level: 5,
            // Source talk NPCs carry no 生命 (KmObj::DrawLife skips them).
            life_max: if kind == EntityKind::FriendlyNpc {
                0
            } else {
                500
            },
            ..Default::default()
        }
        .into(),
    );
    world
        .replace_debug_actor_preview(MAP, &template_id, name, x, 400)
        .unwrap();
}

fn fixture() -> Fixture {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let template = skills.get_by_id(WARRIOR_SKILL).unwrap().clone();
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        skills,
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    world.debug_random_seed = Some(7);
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    add_npc(
        &mut world,
        "harmless-talk-npc",
        EntityKind::FriendlyNpc,
        EntityInteraction::Talk,
        560,
    );
    add_npc(
        &mut world,
        "harmless-monster",
        EntityKind::Enemy,
        EntityInteraction::PassiveAttack,
        440,
    );
    let talk_npc_id = world.maps[MAP]
        .npcs
        .iter()
        .find(|npc| npc.template.name == "harmless-talk-npc")
        .unwrap()
        .id
        .clone();
    let monster_id = world.maps[MAP]
        .npcs
        .iter()
        .find(|npc| npc.template.name == "harmless-monster")
        .unwrap()
        .id
        .clone();

    let mut player = caster("harmless-caster", 500);
    player.skills = vec![SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    }];
    player.quick_skill_ids[1] = template.id.clone();
    world.online.insert(player.name.clone(), player.clone());
    world.online.insert(ALLY.into(), caster(ALLY, 540));
    Fixture {
        player,
        world: crate::world::share(world),
        talk_npc_id,
        monster_id,
    }
}

async fn cast_at(f: &mut Fixture, target_id: &str, x: u16) -> Vec<S2cMsg> {
    cast_skill_at(f, WARRIOR_SKILL, target_id, x).await
}

/// Give the caster `skill_id` at rank 1 on quick slot 1 (profession set to
/// the skill's school) so a test can release any player skill.
async fn learn(f: &mut Fixture, skill_id: &str, profession: Profession) {
    let world = f.world.lease().await;
    let template = world.data.skills.get_by_id(skill_id).unwrap().clone();
    drop(world);
    f.player.profile.profession = profession;
    // 万仞穿心 also spends 怒气.
    f.player.pools.dander = 100;
    f.player.derived.dander_max = 100;
    f.player.skills = vec![SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    }];
    f.player.quick_skill_ids[1] = template.id.clone();
    f.world
        .lease()
        .await
        .online
        .insert(f.player.name.clone(), f.player.clone());
}

async fn cast_skill_at(f: &mut Fixture, skill_id: &str, target_id: &str, x: u16) -> Vec<S2cMsg> {
    let request = C2sMsg::UseSkill {
        skill_id: skill_id.into(),
        skill_name: String::new(),
        target_type: 0,
        target_id: target_id.into(),
        target_x: x,
        target_y: 400,
        client_action_id: 9,
    };
    let request = decode_c2s(&encode_c2s(&request)).expect("typed UseSkill");
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &f.player.name,
        &f.player.location.map,
        f.player.location.x,
        f.player.location.y,
        &[],
    );
    let mut publications = Vec::new();
    handle_msg_inner(
        request,
        CommandOrigin::Client,
        &mut f.player,
        &f.world,
        &mut response,
        &mut None,
        &mut visibility,
        &mut publications,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &HashMap::new(),
        &HashSet::new(),
        &mut Vec::new(),
    )
    .await
    .expect("UseSkill handler");
    for publication in publications {
        publication.publish(&f.world).await;
    }
    for _ in 0..60 {
        f.world
            .lease()
            .await
            .simulation_clock
            .advance(std::time::Duration::from_millis(40))
            .unwrap();
        advance_skill_deadline(
            "harmless-account",
            &mut 0,
            &mut f.player,
            &f.world,
            "",
            &mut response,
            &mut None,
            &mut visibility,
        )
        .await
        .expect("skill deadline");
    }
    decode_frames(&response)
}

fn skill_results(frames: &[S2cMsg]) -> Vec<(ActionResultKind, String)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::ActionResult { result, reason, .. } => Some((*result, reason.clone())),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn warrior_skill_at_a_talk_npc_casts_charges_and_cools_down_without_damage() {
    // Arrange
    let mut f = fixture();
    let npc_before = f.world.lease().await.maps[MAP]
        .find_npc(&f.talk_npc_id)
        .unwrap()
        .clone();
    let target = f.talk_npc_id.clone();

    // Act
    let frames = cast_at(&mut f, &target, 560).await;

    // Assert
    let results = skill_results(&frames);
    assert!(
        results
            .iter()
            .all(|(kind, _)| *kind != ActionResultKind::Rejected),
        "{results:?}"
    );
    assert!(
        results
            .iter()
            .any(|(kind, _)| *kind == ActionResultKind::Accepted),
        "{results:?}"
    );
    assert!(
        f.player.pools.thew < 1000,
        "source RecvSpcMagic charges the cost"
    );
    assert!(f.player.skills[0].cooldown_ticks > 0, "cooldown starts");
    let world = f.world.lease().await;
    let npc = world.maps[MAP].find_npc(&f.talk_npc_id).unwrap();
    assert_eq!(npc.hp, npc_before.hp, "a talk NPC never takes damage");
    assert_eq!(npc.state, npc_before.state);
    assert!(npc.target_player.is_empty(), "no aggro");
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    assert_eq!(
        monster.hp, monster.template.life_max,
        "lock skill hits only its target"
    );
}

#[tokio::test]
async fn warrior_skill_at_another_player_casts_but_never_damages_without_pvp() {
    // Arrange
    let mut f = fixture();
    let target = crate::world::player_entity_id(ALLY);

    // Act
    let frames = cast_at(&mut f, &target, 540).await;

    // Assert
    let results = skill_results(&frames);
    assert!(
        results
            .iter()
            .all(|(kind, _)| *kind != ActionResultKind::Rejected),
        "{results:?}"
    );
    assert!(f.player.pools.thew < 1000);
    assert!(f.player.skills[0].cooldown_ticks > 0);
    let world = f.world.lease().await;
    let ally = &world.online[ALLY];
    assert_eq!(ally.pools.life, 1000, "no skill PvP damage");
    assert!(!ally.actor.dead);
}

#[tokio::test]
async fn warrior_skill_at_a_hostile_monster_still_damages_it() {
    // Arrange
    let mut f = fixture();
    let target = f.monster_id.clone();

    // Act
    cast_at(&mut f, &target, 440).await;

    // Assert
    let world = f.world.lease().await;
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    assert!(
        monster.hp < monster.template.life_max,
        "hostile target is hit"
    );
}

#[tokio::test]
async fn can_damage_allows_hostile_monsters_only() {
    // Arrange
    let f = fixture();
    let world = f.world.lease().await;
    let talk = world.maps[MAP].find_npc(&f.talk_npc_id).unwrap();
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    let ally = &world.online[ALLY];

    // Act
    let decisions = (
        crate::combat::can_damage(&f.player, crate::combat::SkillDamageTarget::Npc(monster)),
        crate::combat::can_damage(&f.player, crate::combat::SkillDamageTarget::Npc(talk)),
        crate::combat::can_damage(
            &f.player,
            crate::combat::SkillDamageTarget::Player {
                victim: ally,
                relation: world.pvp_relation(MAP, ALLY, &f.player.name),
            },
        ),
    );

    // Assert
    assert_eq!(decisions, (true, false, false));
}

/// `(explode, retire_x, retire_y)` of every Retired skill object.
fn retired_objects(frames: &[S2cMsg]) -> Vec<(bool, u16, u16)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::SkillPresentation {
                kind: xlqy3_shared::models::SkillPresentationKind::Retired,
                explode,
                retire_x,
                retire_y,
                ..
            } => Some((*explode, *retire_x, *retire_y)),
            _ => None,
        })
        .collect()
}

/// 释家 F1 鸠摩罗什刃: 目标 1, tracking flight (移动 11, three objects).
const BUDDHIST_TRACKING_SKILL: &str = "释家/密宗/006";

#[tokio::test]
async fn tracking_projectile_at_a_talk_npc_blows_on_it_without_damage() {
    // Arrange: `KmMagic::CheckObst` (blade2 KmMagic.cpp:611-660) stops a
    // player's flying object on the first live entry of `m_NpcList`
    // (`GetInRect`, KmNpcList.cpp:122-132, no 行为 filter) and plays its
    // 爆炸 there; `KmNpcList::OnMagic` (KmNpcList.cpp:109-120) then skips
    // ACT_TALK, so the talk NPC 接住 the skill and takes nothing.
    let mut f = fixture();
    learn(&mut f, BUDDHIST_TRACKING_SKILL, Profession::Buddhist).await;
    let npc_before = f.world.lease().await.maps[MAP]
        .find_npc(&f.talk_npc_id)
        .unwrap()
        .clone();
    let target = f.talk_npc_id.clone();

    // Act
    let frames = cast_skill_at(&mut f, BUDDHIST_TRACKING_SKILL, &target, 560).await;

    // Assert
    let results = skill_results(&frames);
    assert!(
        results
            .iter()
            .all(|(kind, _)| *kind != ActionResultKind::Rejected),
        "{results:?}"
    );
    let retired = retired_objects(&frames);
    assert!(!retired.is_empty(), "objects retire: {frames:?}");
    assert!(
        retired
            .iter()
            .all(|(explode, x, y)| *explode && x.abs_diff(560) <= 64 && y.abs_diff(400) <= 32),
        "every object blows on the talk NPC: {retired:?}"
    );
    let world = f.world.lease().await;
    let npc = world.maps[MAP].find_npc(&f.talk_npc_id).unwrap();
    assert_eq!(npc.hp, npc_before.hp, "a talk NPC never takes damage");
    assert_eq!(npc.state, npc_before.state);
    assert_eq!(
        npc.interaction,
        EntityInteraction::Talk,
        "never turns hostile"
    );
    assert!(npc.target_player.is_empty(), "no aggro");
}

#[tokio::test]
async fn skill_never_damages_a_monster_whose_action_is_talk() {
    // Arrange: the selected server refuses `NM_NPC_BEMAGIC` for an ACT_TALK
    // NPC (GameServer GameMain.cpp:4421-4423) and the client never reports
    // one (KmNpcList.cpp:109-120); only the 脚本 `NPC攻击` (9181-9189) makes
    // it ACT_INIT.
    let mut f = fixture();
    {
        let mut world = f.world.lease().await;
        let map = world.maps.get_mut(MAP).unwrap();
        let monster = map
            .npcs
            .iter_mut()
            .find(|npc| npc.id == f.monster_id)
            .unwrap();
        monster.interaction = EntityInteraction::Talk;
    }
    let target = f.monster_id.clone();

    // Act
    cast_at(&mut f, &target, 440).await;

    // Assert
    let world = f.world.lease().await;
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    assert_eq!(monster.hp, monster.template.life_max);
}

#[tokio::test]
async fn tracking_projectile_at_a_monster_still_blows_and_damages_it() {
    // Arrange
    let mut f = fixture();
    learn(&mut f, BUDDHIST_TRACKING_SKILL, Profession::Buddhist).await;
    let target = f.monster_id.clone();

    // Act
    let frames = cast_skill_at(&mut f, BUDDHIST_TRACKING_SKILL, &target, 440).await;

    // Assert
    assert!(
        retired_objects(&frames)
            .iter()
            .any(|(explode, _, _)| *explode),
        "{frames:?}"
    );
    let world = f.world.lease().await;
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    assert!(monster.hp < monster.template.life_max, "monster is hit");
}

/// A three-object tracking skill (移动 11, `OnFlyMultiTrace`,
/// KmMagicList.cpp:361-379) whose first object kills the monster: the corpse
/// leaves `GetInRect` (KmNpcList.cpp:122-132 skips `NPC_DIE`), so the other
/// two fly past it and `KmMagic::OnMove` deletes them at 距离 without a blow
/// (KmMagic.cpp:342-365).
#[tokio::test]
async fn tracking_objects_after_a_kill_fly_past_the_corpse_without_blowing() {
    // Arrange
    let mut f = fixture();
    learn(&mut f, BUDDHIST_TRACKING_SKILL, Profession::Buddhist).await;
    {
        let mut world = f.world.lease().await;
        let map = world.maps.get_mut(MAP).unwrap();
        let monster = map
            .npcs
            .iter_mut()
            .find(|npc| npc.id == f.monster_id)
            .unwrap();
        monster.hp = 1;
    }
    let target = f.monster_id.clone();

    // Act
    let frames = cast_skill_at(&mut f, BUDDHIST_TRACKING_SKILL, &target, 440).await;

    // Assert
    let retired = retired_objects(&frames);
    assert_eq!(retired.len(), 3, "{frames:?}");
    assert!(
        retired[0].0,
        "the first object blows on the monster: {retired:?}"
    );
    assert!(
        retired[1..]
            .iter()
            .all(|(explode, x, _)| !explode && *x < 440),
        "the later objects fly past the corpse at x 440: {retired:?}"
    );
    let world = f.world.lease().await;
    assert!(!world.maps[MAP].find_npc(&f.monster_id).unwrap().is_alive());
}

/// Regression for the default F1 attack of every school (docs
/// default-quick-bar): each still damages a monster in range.
async fn assert_default_attack_hits_monster(skill_id: &str, profession: Profession) {
    // Arrange
    let mut f = fixture();
    learn(&mut f, skill_id, profession).await;
    let target = f.monster_id.clone();

    // Act
    let frames = cast_skill_at(&mut f, skill_id, &target, 440).await;

    // Assert
    let results = skill_results(&frames);
    assert!(
        results
            .iter()
            .all(|(kind, _)| *kind != ActionResultKind::Rejected),
        "{skill_id}: {results:?}"
    );
    let world = f.world.lease().await;
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    assert!(
        monster.hp < monster.template.life_max,
        "{skill_id} damages the monster"
    );
}

#[tokio::test]
async fn buddhist_default_attack_still_hits_a_monster() {
    assert_default_attack_hits_monster("释家/密宗/006", Profession::Buddhist).await;
}

#[tokio::test]
async fn taoist_default_attack_still_hits_a_monster() {
    assert_default_attack_hits_monster("道家/剑术/015", Profession::Taoist).await;
}

#[tokio::test]
async fn scholar_default_attack_still_hits_a_monster() {
    assert_default_attack_hits_monster("儒家/火系/011", Profession::Scholar).await;
}

/// The production 杭州城 population (real talk NPCs, real passability).
fn production_fixture(map_name: &str) -> SharedWorld {
    use rand::SeedableRng;
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = crate::world::load_npc_templates(&data).expect("templates");
    let passability = crate::passability::PassabilityMap::load(&data);
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let mut world = World::new(
        templates,
        skills,
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    world.debug_random_seed = Some(7);
    world.data_mut().source_map_npcs =
        crate::world::SourceMapNpcCatalogue::load(&data).expect("catalogue");
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let npcs = world
        .data
        .source_map_npcs
        .instantiate_map(
            map_name,
            &world.data.npc_templates,
            &world.data.passability,
            false,
            &mut rng,
        )
        .expect("instantiate map");
    let mut map = MapInstance::new(map_name.to_string());
    map.npcs = npcs;
    world.maps.insert(map_name.to_string(), map);
    crate::world::share(world)
}

#[tokio::test]
async fn production_talk_npcs_catch_every_target_skill_without_damage() {
    // Arrange
    let map_name = "杭州城";
    let world = production_fixture(map_name);
    let talk: Vec<_> = world.lease().await.maps[map_name]
        .npcs
        .iter()
        .filter(|npc| {
            npc.entity_kind == EntityKind::FriendlyNpc && npc.interaction == EntityInteraction::Talk
        })
        .take(8)
        .cloned()
        .collect();
    assert!(!talk.is_empty());
    let mut failures = Vec::new();
    for (skill_id, profession) in [
        (BUDDHIST_TRACKING_SKILL, Profession::Buddhist),
        ("释家/禅宗/006", Profession::Buddhist),
        (WARRIOR_SKILL, Profession::Buddhist),
        ("儒家/火系/001", Profession::Scholar),
        ("道家/剑术/006", Profession::Taoist),
    ] {
        for npc in &talk {
            let mut f = Fixture {
                player: caster("production-caster", npc.x.saturating_sub(96)),
                world: world.clone(),
                talk_npc_id: npc.id.clone(),
                monster_id: String::new(),
            };
            f.player.location.map = map_name.into();
            f.player.location.y = npc.y;
            learn(&mut f, skill_id, profession).await;

            // Act
            let frames = cast_skill_at(&mut f, skill_id, &npc.id, npc.x).await;

            // Assert (collected)
            let results = skill_results(&frames);
            let retired = retired_objects(&frames);
            let caught = !retired.is_empty()
                && retired.iter().all(|(explode, x, y)| {
                    *explode && x.abs_diff(npc.x) <= 64 && y.abs_diff(npc.y) <= 32
                });
            let after = f.world.lease().await.maps[map_name]
                .find_npc(&npc.id)
                .unwrap()
                .clone();
            if !caught || after.hp != npc.hp || after.interaction != EntityInteraction::Talk {
                failures.push(format!(
                    "{skill_id} -> {} ({},{}) results={results:?} retired={retired:?}",
                    npc.template.name, npc.x, npc.y
                ));
            }
            f.world.lease().await.online.remove("production-caster");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
