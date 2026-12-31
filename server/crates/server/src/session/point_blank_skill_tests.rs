//! Flying and tracking attack skills cast at a monster 0-128 px away.
//!
//! Original behaviour (blade2): `KmMagicList::New` builds the objects
//! (`OnFlySingleLine` / `OnFlySingleTrace` / `OnFlyMultiTrace` / `OnFlyCircle`,
//! KmMagicList.cpp:208-380) from the caster's position (`InitMoveKind`,
//! KmMagic.cpp:78-103). `KmMagic::OnMove` (KmMagic.cpp:329-374) runs
//! `CheckObst(2, 4)` on every 发出 frame and then `CheckObst(a, a + 1)` from
//! `a = 4`; `CheckObst` (KmMagic.cpp:611-660) samples `Dt` from
//! `Begin * 速度` and tests the monster's foot point against
//! `[x ± 范围, y ± 范围/2]` (`KmNpcList::GetInRect` / `KmObj::IsInRect`,
//! KmNpcList.cpp:122-132, KmObj.cpp:528-532). Nothing tests the first
//! `2 * 速度` px of the flight, so a monster standing closer than that
//! (outside the rectangle around the first sample) is never hit: the
//! object flies on past it. A tracking object recomputes its direction
//! from the fixed cast origin (`CheckVictimDirection`, KmMagic.cpp:837-860),
//! so it cannot turn back either.
//!
//! 3.0 differs in one point: nobody holds a cell, so a hero can stand on the
//! monster. An object aimed at one target (移动 1/5/10/11) therefore hits from
//! the caster on (`skills::first_hit_sample`). A circle keeps the gap.

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{
    ActionResultKind, C2sMsg, EntityInteraction, NpcTemplate, Profession, SkillEntry,
};

const MAP: &str = "point-blank-skill-trial";
const CASTER: &str = "point-blank-caster";
const CASTER_X: u16 = 1024;
const CASTER_Y: u16 = 512;
const MONSTER_LIFE: i32 = 5000;

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

struct Fixture {
    player: PlayerState,
    world: SharedWorld,
    monster_id: String,
}

fn fixture(skill_id: &str, profession: Profession, monster_x: u16, monster_y: u16) -> Fixture {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    // The 新增/飞行 move-1 rows (乾坤符-style 符咒, req 道家) are the only
    // single-flying (移动 1) attack definitions, but no learned list,
    // monster 法术 or script grant in the data reaches them. Re-label one as
    // a 道家 row so the cast path below can exercise the move-1 geometry.
    if let Some(template) = skills
        .by_id
        .get_mut(skill_id)
        .filter(|template| template.profession == "新增")
    {
        template.profession = "道家".into();
    }
    let template = skills.get_by_id(skill_id).unwrap().clone();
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
    let template_id = "npc-template/test/point-blank-monster".to_string();
    world.data_mut().npc_templates.insert(
        template_id.clone(),
        NpcTemplate {
            template_id: template_id.clone(),
            name: "point-blank-monster".into(),
            entity_kind: EntityKind::Enemy,
            interaction: EntityInteraction::PassiveAttack,
            level: 1,
            life_max: MONSTER_LIFE,
            ..Default::default()
        }
        .into(),
    );
    world
        .replace_debug_actor_preview(MAP, &template_id, "point-blank", monster_x, monster_y)
        .unwrap();
    let monster = &world.maps[MAP].npcs[0];
    assert_eq!((monster.x, monster.y), (monster_x, monster_y));
    let monster_id = monster.id.clone();

    let mut player = PlayerState {
        name: CASTER.into(),
        map: MAP.into(),
        x: CASTER_X,
        y: CASTER_Y,
        profession,
        level: 100,
        life: 1000,
        life_max: 1000,
        // 天默人间 spends 470 法力 and 400 怒气.
        mana: 5000,
        mana_max: 5000,
        thew: 1000,
        thew_max: 1000,
        dander: 1000,
        dander_max: 1000,
        ..PlayerState::default()
    };
    player.skills = vec![SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    }].into();
    player.quick_skill_ids[1] = template.id.clone();
    world.online.insert(player.name.clone(), player.clone());
    Fixture {
        player,
        world: crate::world::share(world),
        monster_id,
    }
}

/// Cast `skill_id` at the monster and run the object to completion.
async fn cast(f: &mut Fixture, skill_id: &str, target_x: u16, target_y: u16) -> Vec<S2cMsg> {
    let request = C2sMsg::UseSkill {
        skill_id: skill_id.into(),
        skill_name: String::new(),
        target_type: 0,
        target_id: f.monster_id.clone(),
        target_x,
        target_y,
        client_action_id: 9,
    };
    let request = decode_c2s(&encode_c2s(&request)).expect("typed UseSkill");
    let mut response = crate::session::Out::new();
    let mut visibility =
        SessionVisibility::new(&f.player.name, &f.player.map, f.player.x, f.player.y, &[]);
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
    // 75 frames covers 距离/速度 of every skill below plus 发出 and delays.
    for _ in 0..90 {
        f.world
            .lease()
            .await
            .simulation_clock
            .advance(std::time::Duration::from_millis(40))
            .unwrap();
        advance_skill_deadline(
            "point-blank-account",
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

/// C/C++ `int / int` (truncates toward zero, like Rust `i32 /`).
fn c_div(a: i32, b: i32) -> i32 {
    a / b
}

/// Port of `KmMagic::InitMoveKind` / `CheckVictimDirection`
/// (KmMagic.cpp:78-103, 837-860): unit vector * 1024 toward the target.
fn original_direction(dx: i32, dy: i32) -> (i32, i32) {
    let squared = dx * dx + dy * dy;
    let (dy, distance) = if squared <= 0 {
        (1, 1)
    } else {
        (dy, f64::from(squared).sqrt() as i32)
    };
    (c_div(dx * 1024, distance), c_div(dy * 1024, distance))
}

/// iCos / iSin (KmMagicList.cpp:18-31).
const ORIGINAL_SIN: [i32; 32] = [
    -1024, -1004, -946, -851, -724, -569, -392, -200, 0, 200, 392, 569, 724, 851, 946, 1004, 1024,
    1004, 946, 851, 724, 569, 392, 200, 0, -200, -392, -569, -724, -851, -946, -1004,
];
const ORIGINAL_COS: [i32; 32] = [
    0, -200, -392, -569, -724, -851, -946, -1004, -1024, -1004, -946, -851, -724, -569, -392, -200,
    0, 200, 392, 569, 724, 851, 946, 1004, 1024, 1004, 946, 851, 724, 569, 392, 200,
];

/// Does one original flying object starting at the caster with direction
/// `(cos_x, cos_y)` ever put the monster (offset `dx, dy` from the caster)
/// inside its `CheckObst` rectangle? `OnMove` checks `[2S, 4S)` while 发出
/// and `[aS, (a+1)S)` for `a = 4..=距离/速度` (75 when 距离 is 0).
fn original_object_hits(
    cos_x: i32,
    cos_y: i32,
    half_y: bool,
    speed: i32,
    range: i32,
    max_distance: i32,
    dx: i32,
    dy: i32,
) -> bool {
    let last_action = if max_distance > 0 {
        max_distance / speed
    } else {
        75
    }
    .max(4);
    (2 * speed..(last_action + 1) * speed).any(|t| {
        let x = c_div(t * cos_x, 1024);
        let y = if half_y {
            c_div((t / 2) * cos_y, 1024)
        } else {
            c_div(t * cos_y, 1024)
        };
        (x - dx).abs() <= range && (y - dy).abs() <= range / 2
    })
}

/// Outcome in 3.0: the original one, and a hit when the monster stands within
/// the part of an aimed flight that the original leaves out.
fn cast_hits(move_code: i32, speed: i32, range: i32, max_distance: i32, dx: i32, dy: i32) -> bool {
    let near = || {
        let (cos_x, cos_y) = original_direction(dx, dy);
        (0..2 * speed).any(|t| {
            (c_div(t * cos_x, 1024) - dx).abs() <= range
                && (c_div(t * cos_y, 1024) - dy).abs() <= range / 2
        })
    };
    original_cast_hits(move_code, speed, range, max_distance, dx, dy)
        || (matches!(move_code, 1 | 10 | 11) && near())
}

/// Original outcome of one cast of `move_code` at a monster `(dx, dy)` away.
fn original_cast_hits(
    move_code: i32,
    speed: i32,
    range: i32,
    max_distance: i32,
    dx: i32,
    dy: i32,
) -> bool {
    match move_code {
        // OnFlySingleLine (KmMagicList.cpp:208-229): one MAGIC_FLY object
        // aimed at the destination by InitMoveKind. OnFlySingleTrace /
        // OnFlyMultiTrace: every object tracks the victim from the same
        // origin, so they share one path.
        1 | 10 | 11 => {
            let (cos_x, cos_y) = original_direction(dx, dy);
            original_object_hits(cos_x, cos_y, false, speed, range, max_distance, dx, dy)
        }
        // OnFlyCircle: 32 objects on iCos[i]/iSin[i] with m_Circle (half y).
        4 => (0..32).any(|i| {
            original_object_hits(
                ORIGINAL_COS[i],
                ORIGINAL_SIN[i],
                true,
                speed,
                range,
                max_distance,
                dx,
                dy,
            )
        }),
        _ => unreachable!("move {move_code} is not covered"),
    }
}

/// Player flying/tracking attack skills (移动 1/4/10/11) of every school.
const FLYING_SKILLS: &[(&str, Profession)] = &[
    ("新增/飞行/001", Profession::Taoist),   // 乾坤符 (方向 16), 1
    ("新增/飞行/002", Profession::Taoist),   // 旋镖符 (方向 1), 1
    ("新增/飞行/009", Profession::Taoist),   // 灼热之心符, 1
    ("道家/剑术/001", Profession::Taoist),   // 索命一剑, 10
    ("道家/符术/001", Profession::Taoist),   // 乾坤符, 10
    ("道家/剑术/006", Profession::Taoist),   // 飞剑追魂, 11
    ("儒家/火系/001", Profession::Scholar),  // 灵台幻火, 10
    ("儒家/火系/014", Profession::Scholar),  // 三昧真火, 10
    ("儒家/火系/015", Profession::Scholar),  // 天默人间, 4
    ("儒家/冰系/012", Profession::Scholar),  // 冰冻三尺, 11
    ("儒家/电系/008", Profession::Scholar),  // 闪雷之劫, 11
    ("释家/密宗/006", Profession::Buddhist), // 鸠摩罗什刃, 11
    ("释家/禅宗/006", Profession::Buddhist), // 变易法空刃, 10
    ("释家/密宗/017", Profession::Buddhist), // 逆天刀, 10
];

/// The eight compass directions; diagonals are scaled by 724/1024 so every
/// offset is `distance` px from the caster.
fn offset(direction: usize, distance: i32) -> (i32, i32) {
    const UNIT: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let (ux, uy) = UNIT[direction];
    let length = if ux != 0 && uy != 0 {
        distance * 724 / 1024
    } else {
        distance
    };
    (ux * length, uy * length)
}

/// `(reported hit, monster damaged)` for one cast.
async fn server_cast(skill_id: &str, profession: Profession, dx: i32, dy: i32) -> (bool, bool) {
    // Arrange
    let monster_x = u16::try_from(i32::from(CASTER_X) + dx).unwrap();
    let monster_y = u16::try_from(i32::from(CASTER_Y) + dy).unwrap();
    let mut f = fixture(skill_id, profession, monster_x, monster_y);

    // Act
    let frames = cast(&mut f, skill_id, monster_x, monster_y).await;

    // Assert (returned)
    let results: Vec<_> = frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::ActionResult {
                result,
                target_id,
                reason,
                ..
            } => Some((*result, target_id.clone(), reason.clone())),
            _ => None,
        })
        .collect();
    assert!(
        results
            .iter()
            .all(|(kind, ..)| *kind != ActionResultKind::Rejected),
        "{skill_id} ({dx},{dy}): {results:?}"
    );
    let hit = results.iter().any(|(kind, target, _)| {
        target == &f.monster_id
            && matches!(
                kind,
                ActionResultKind::Hit | ActionResultKind::Miss | ActionResultKind::Killed
            )
    });
    let world = f.world.lease().await;
    let monster = world.maps[MAP].find_npc(&f.monster_id).unwrap();
    (hit, monster.hp < MONSTER_LIFE)
}

async fn skill_timing(skill_id: &str) -> (i32, i32, i32, i32) {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let template = skills.get_by_id(skill_id).unwrap();
    let timing = &template.levels[0].timing;
    (
        template.move_code,
        timing.projectile_speed,
        timing.aoe_range,
        timing.max_distance,
    )
}

#[tokio::test]
async fn aimed_flying_skills_hit_at_point_blank_and_circles_as_in_the_original() {
    // Arrange
    let mut mismatches = Vec::new();
    let mut table = String::new();
    for (skill_id, profession) in FLYING_SKILLS {
        let (move_code, speed, range, max_distance) = skill_timing(skill_id).await;
        table.push_str(&format!("{skill_id} move {move_code} S{speed} R{range}:"));
        for distance in [0, 8, 16, 32, 64, 128] {
            table.push(' ');
            for direction in 0..8 {
                let (dx, dy) = offset(direction, distance);
                let expected = cast_hits(move_code, speed, range, max_distance, dx, dy);

                // Act
                let (hit, damaged) = server_cast(skill_id, *profession, dx, dy).await;

                // Assert (collected)
                table.push(match (expected, hit) {
                    (true, true) => 'H',
                    (false, false) => '.',
                    (true, false) => 'm',
                    (false, true) => 'x',
                });
                if hit != expected || (expected && !damaged) {
                    mismatches.push(format!(
                        "{skill_id} d{distance} dir{direction} ({dx},{dy}): expected {expected}, server hit {hit} damaged {damaged}"
                    ));
                }
            }
        }
        table.push('\n');
    }

    // Assert
    println!("H hit / . miss (both agree); m server misses / x server hits\n{table}");
    assert!(mismatches.is_empty(), "{table}\n{mismatches:#?}");
}

#[tokio::test]
async fn soul_sword_hits_a_monster_the_hero_stands_on() {
    // Arrange: main-story E2E, chapter 12 守月蓝毒蛙: player (23384,17936),
    // frog (23392,17943). 索命一剑 (速度 16, 范围 16) samples first at
    // Dt = 32 -> (+25, +22), outside [8 ± 16, 7 ± 8], in the original.
    let skill_id = "道家/剑术/001";
    let (move_code, speed, range, max_distance) = skill_timing(skill_id).await;
    assert!(!original_cast_hits(
        move_code,
        speed,
        range,
        max_distance,
        8,
        7
    ));

    for (dx, dy) in [(8, 7), (0, 0)] {
        // Act
        let result = server_cast(skill_id, Profession::Taoist, dx, dy).await;

        // Assert
        assert_eq!(result, (true, true), "({dx},{dy})");
    }
}

#[tokio::test]
async fn soul_sword_at_forty_two_px_hits_like_the_original() {
    // Arrange: the other E2E run stood about 42 px away.
    let skill_id = "道家/剑术/001";
    let (move_code, speed, range, max_distance) = skill_timing(skill_id).await;
    assert!(original_cast_hits(
        move_code,
        speed,
        range,
        max_distance,
        30,
        29
    ));

    // Act
    let (hit, damaged) = server_cast(skill_id, Profession::Taoist, 30, 29).await;

    // Assert
    assert_eq!((hit, damaged), (true, true));
}

/// A flying object that meets nothing flies on to 距离 and `KmMagic::OnMove`
/// deletes it without a blow (KmMagic.cpp:342-365); only a `CheckObst` hit
/// calls `MagicBlow`.
#[tokio::test]
async fn a_flying_object_that_misses_vanishes_past_the_monster_without_a_blow() {
    // Arrange: 乾坤符 (移动 1) flies to the right, past a monster 200 px below.
    let skill_id = "新增/飞行/001";
    let aim_x = CASTER_X + 100;
    let mut f = fixture(skill_id, Profession::Taoist, CASTER_X, CASTER_Y + 200);
    // Room for the whole flight: the map edge is an obstacle.
    f.world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map(MAP, 256, 256, vec![0; 256 * 256]);

    // Act
    let frames = cast(&mut f, skill_id, aim_x, CASTER_Y).await;

    // Assert
    let retired: Vec<(bool, u16)> = frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::SkillPresentation {
                kind: xlqy3_shared::models::SkillPresentationKind::Retired,
                explode,
                retire_x,
                ..
            } => Some((*explode, *retire_x)),
            _ => None,
        })
        .collect();
    assert!(!retired.is_empty(), "{frames:?}");
    assert!(
        retired
            .iter()
            .all(|(explode, x)| !explode && *x > aim_x),
        "{retired:?}"
    );
}
