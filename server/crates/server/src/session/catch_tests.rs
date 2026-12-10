//! End-to-end 捕捉宠物 flow: binary `UseSkill` command, source release and
//! impact schedule, eligibility, and the caught pet item in the bag.
//!
//! Intentional user-requested divergence (2026-11-15): an eligible target is
//! always caught, even at full HP (see
//! `source_catch_succeeds_for_eligible_target`).

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{C2sMsg, NpcTemplate, Profession, SkillEntry};

const MAP: &str = "catch-trial";
const CATCH_SKILL: &str = "生活/捕捉";

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn system_texts(frames: &[S2cMsg]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::Chat { channel, text, .. }
                if *channel == xlqy3_shared::chat_channel::SYSTEM =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .collect()
}

struct CatchFixture {
    player: PlayerState,
    world: SharedWorld,
    target_id: String,
    target_x: u16,
    target_y: u16,
}

/// A level-`player_level` caster beside one full-HP `monster` (level
/// `monster_level`) on a passable test map with the production skill and item
/// catalogues.
async fn catch_fixture(
    seed: u64,
    monster: &str,
    monster_level: u8,
    player_level: u8,
) -> CatchFixture {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let template = skills.get_by_id(CATCH_SKILL).unwrap().clone();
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
    world.debug_random_seed = Some(seed);
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    let template_id = format!("npc-template/test/{monster}");
    world.data_mut().npc_templates.insert(
        template_id.clone(),
        NpcTemplate {
            template_id: template_id.clone(),
            name: monster.into(),
            entity_kind: EntityKind::Enemy,
            level: monster_level,
            life_max: 84,
            ..Default::default()
        }
        .into(),
    );
    world
        .replace_debug_actor_preview(MAP, &template_id, "catch-target", 560, 400)
        .unwrap();
    let npc = world.maps[MAP].npcs[0].clone();
    assert_eq!(npc.hp, npc.template.life_max, "target starts at full HP");

    let mut player = PlayerState {
        name: "catch-tester".into(),
        skills: vec![SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        }],
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 500,
            y: 400,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Taoist,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: player_level,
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
    };
    player.quick_skill_ids[1] = template.id.clone();
    if player.inventory.bag.is_empty() {
        player.inventory.bag = vec![None; 200];
    }
    world.online.insert(player.name.clone(), player.clone());
    CatchFixture {
        player,
        world: crate::world::share(world),
        target_id: npc.id,
        target_x: npc.x,
        target_y: npc.y,
    }
}

/// Send the exact command the client's 目标-0 aim produces (the monster's
/// point, no target id) and run the source release/impact deadlines.
async fn cast_catch(f: &mut CatchFixture) -> Vec<S2cMsg> {
    let request = C2sMsg::UseSkill {
        skill_id: CATCH_SKILL.into(),
        skill_name: String::new(),
        target_type: 0,
        target_id: String::new(),
        target_x: f.target_x,
        target_y: f.target_y,
        client_action_id: 7,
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
    for _ in 0..40 {
        f.world
            .lease()
            .await
            .simulation_clock
            .advance(std::time::Duration::from_millis(40))
            .unwrap();
        advance_skill_deadline(
            "catch-account",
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

fn bag_count(player: &PlayerState, name: &str) -> usize {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == name)
        .count()
}

#[tokio::test]
async fn catch_skill_always_captures_an_eligible_full_hp_monster() {
    for seed in 1..=8 {
        // Arrange
        let mut f = catch_fixture(seed, "山鸡", 3, 10).await;
        {
            let world = f.world.lease().await;
            let definition = world.data.items.definition("山鸡").expect("山鸡 pet item");
            assert_eq!(definition.kind.source_id, 8, "山鸡 is a source pet item");
            assert_eq!(bag_count(&f.player, "山鸡"), 0);
        }

        // Act
        let frames = cast_catch(&mut f).await;

        // Assert
        let world = f.world.lease().await;
        assert_eq!(bag_count(&f.player, "山鸡"), 1, "seed {seed}: {frames:?}");
        assert!(system_texts(&frames).is_empty(), "seed {seed}: {frames:?}");
        assert!(
            frames
                .iter()
                .any(|frame| matches!(frame, S2cMsg::Inventory { .. })),
            "seed {seed}: the caught pet is delivered to the client bag"
        );
        let respawned = world.maps[MAP]
            .npcs
            .iter()
            .find(|npc| npc.id == f.target_id)
            .expect("source relocates the caught monster");
        assert_eq!(respawned.hp, respawned.template.life_max);
        assert!(respawned.target_player.is_empty(), "no failure aggro");
    }
}

#[tokio::test]
async fn catch_skill_still_rejects_a_monster_above_the_caster_level() {
    // Arrange
    let mut f = catch_fixture(3, "山鸡", 12, 10).await;

    // Act
    let frames = cast_catch(&mut f).await;

    // Assert
    let world = f.world.lease().await;
    assert_eq!(
        system_texts(&frames),
        vec!["不能捕捉比自己等级高的动物".to_string()]
    );
    assert_eq!(bag_count(&f.player, "山鸡"), 0);
    let npc = world.maps[MAP]
        .find_npc(&f.target_id)
        .expect("target stays");
    assert_eq!((npc.x, npc.y), (f.target_x, f.target_y));
}

#[tokio::test]
async fn catch_skill_still_rejects_a_monster_with_no_pet_item() {
    // Arrange
    let mut f = catch_fixture(3, "不可捕捉测试怪", 1, 10).await;
    assert!(f
        .world
        .lease()
        .await
        .data
        .items
        .definition("不可捕捉测试怪")
        .is_none());

    // Act
    let frames = cast_catch(&mut f).await;

    // Assert
    let world = f.world.lease().await;
    assert_eq!(
        system_texts(&frames),
        vec!["此动物/怪物无法捕捉".to_string()]
    );
    assert!(world.maps[MAP].find_npc(&f.target_id).is_some());
}
