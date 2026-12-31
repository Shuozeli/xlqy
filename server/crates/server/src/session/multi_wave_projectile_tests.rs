//! Three-object tracking skills (移动 11) whose first object kills the target.
//!
//! Original behaviour (blade2): `KmMagicList::OnFlyMultiTrace`
//! (KmMagicList.cpp:361-379) builds three MAGIC_TRACE objects five frames
//! apart, all with the same victim. `KmMagic::CheckObst` (KmMagic.cpp:611-660)
//! only steers a MAGIC_TRACE object toward its victim
//! (`CheckVictimDirection`, 837-860); it stops the object on the first live
//! `m_NpcList` entry inside its `[x ± 范围, y ± 范围/2]` rectangle
//! (`GetInRect`, KmNpcList.cpp:122-132, skips `NPC_DIE`), whoever that is.
//! `MagicBlow` -> `OnMagicBlow` (872-917) then reports through
//! `KmNpcList::OnMagic`; only MAGIC_LOCK kinds strike just `m_Victim`. So
//! once the first object kills the victim, the later objects fly on along
//! the same line and strike the next monster they meet there.
//!
//! Remake rule (2026-12-12): unlike the original, a MAGIC_TRACE object
//! passes talk NPCs and task objects (chests, ore) instead of blowing on them.

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{
    ActionResultKind, C2sMsg, EntityInteraction, NpcTemplate, Profession, SkillEntry,
    SkillPresentationKind,
};

pub(super) const MAP: &str = "multi-wave-trial";
const CASTER: &str = "multi-wave-caster";
const ALLY: &str = "multi-wave-ally";
pub(super) const CASTER_X: u16 = 1024;
pub(super) const CASTER_Y: u16 = 512;
const LIFE: i32 = 5000;
/// The victim, 96 px east of the caster.
const VICTIM_X: u16 = CASTER_X + 96;
/// A second monster on the same line, 80 px behind the victim.
const BEHIND_X: u16 = CASTER_X + 176;

/// Every player three-object tracking skill (移动 11) of the three schools.
const MULTI_WAVE_SKILLS: &[(&str, Profession)] = &[
    ("道家/剑术/006", Profession::Taoist),   // 飞剑追魂
    ("儒家/冰系/012", Profession::Scholar),  // 冰冻三尺
    ("儒家/电系/008", Profession::Scholar),  // 闪雷之劫
    ("释家/密宗/006", Profession::Buddhist), // 鸠摩罗什刃
];

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

pub(super) struct Fixture {
    pub(super) player: PlayerState,
    pub(super) world: SharedWorld,
}

fn caster(name: &str, x: u16, y: u16, profession: Profession) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: MAP.into(),
        x,
        y,
        profession,
        level: 100,
        life: 1000,
        life_max: 1000,
        mana: 5000,
        mana_max: 5000,
        thew: 1000,
        thew_max: 1000,
        dander: 1000,
        dander_max: 1000,
        ..PlayerState::default()
    }
}

pub(super) fn fixture(skill_id: &str, profession: Profession) -> Fixture {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let template = skills.get_by_id(skill_id).unwrap().clone();
    let mut passability = crate::passability::PassabilityMap::new();
    // Room for the whole flight: the map edge is an obstacle.
    passability.insert_test_map(MAP, 256, 256, vec![0; 256 * 256]);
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

    let mut player = caster(CASTER, CASTER_X, CASTER_Y, profession);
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
    }
}

/// Place an NPC and return its runtime id.
async fn add_npc(
    f: &Fixture,
    name: &str,
    kind: EntityKind,
    interaction: EntityInteraction,
    x: u16,
    y: u16,
    hp: i32,
) -> String {
    let mut world = f.world.lease().await;
    let template_id = format!("npc-template/test/{name}");
    world.data_mut().npc_templates.insert(
        template_id.clone(),
        NpcTemplate {
            template_id: template_id.clone(),
            name: name.into(),
            entity_kind: kind,
            interaction,
            level: 1,
            // Source talk NPCs carry no 生命 (KmObj::DrawLife skips them).
            life_max: if kind == EntityKind::FriendlyNpc {
                0
            } else {
                LIFE
            },
            ..Default::default()
        }
        .into(),
    );
    world
        .replace_debug_actor_preview(MAP, &template_id, name, x, y)
        .unwrap();
    let npc = world
        .maps
        .get_mut(MAP)
        .unwrap()
        .npcs
        .iter_mut()
        .find(|npc| npc.template.name == name)
        .unwrap();
    assert_eq!((npc.x, npc.y), (x, y));
    if kind != EntityKind::FriendlyNpc {
        npc.hp = hp;
    }
    npc.id.clone()
}

/// A monster with `hp` left; 1 dies to the first object.
pub(super) async fn add_monster(f: &Fixture, name: &str, x: u16, y: u16, hp: i32) -> String {
    add_npc(
        f,
        name,
        EntityKind::Enemy,
        EntityInteraction::PassiveAttack,
        x,
        y,
        hp,
    )
    .await
}

/// Cast `skill_id` at `target_id` and run every object to completion.
async fn cast(f: &mut Fixture, skill_id: &str, target_id: &str, x: u16, y: u16) -> Vec<S2cMsg> {
    cast_at_mover(f, skill_id, target_id, x, y, (x, y)).await
}

/// [`cast`], with the target walking to `moved` right after the release.
async fn cast_at_mover(
    f: &mut Fixture,
    skill_id: &str,
    target_id: &str,
    x: u16,
    y: u16,
    moved: (u16, u16),
) -> Vec<S2cMsg> {
    let request = C2sMsg::UseSkill {
        skill_id: skill_id.into(),
        skill_name: String::new(),
        target_type: 0,
        target_id: target_id.into(),
        target_x: x,
        target_y: y,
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
    {
        let mut world = f.world.lease().await;
        let map = world.maps.get_mut(MAP).unwrap();
        let target = map.npcs.iter_mut().find(|npc| npc.id == target_id).unwrap();
        (target.x, target.y) = moved;
    }
    // 距离/速度 (≤ 50 frames) plus 发出 and the 2 × 5 frame launch stagger.
    for _ in 0..90 {
        f.world
            .lease()
            .await
            .simulation_clock
            .advance(std::time::Duration::from_millis(40))
            .unwrap();
        advance_skill_deadline(
            "multi-wave-account",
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

/// `(explode, retire_x, retire_y)` of every Retired skill object.
fn retired_objects(frames: &[S2cMsg]) -> Vec<(bool, u16, u16)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::SkillPresentation {
                kind: SkillPresentationKind::Retired,
                explode,
                retire_x,
                retire_y,
                ..
            } => Some((*explode, *retire_x, *retire_y)),
            _ => None,
        })
        .collect()
}

/// Damage results (`Hit`/`Killed`/`Miss`) reported for `target_id`.
fn strikes_on(frames: &[S2cMsg], target_id: &str) -> usize {
    frames
        .iter()
        .filter(|frame| {
            matches!(
                frame,
                S2cMsg::ActionResult { result, target_id: target, .. }
                    if target == target_id
                        && matches!(
                            result,
                            ActionResultKind::Hit | ActionResultKind::Killed | ActionResultKind::Miss
                        )
            )
        })
        .count()
}

async fn npc_hp(f: &Fixture, id: &str) -> (i32, bool) {
    let world = f.world.lease().await;
    let npc = world.maps[MAP].find_npc(id).unwrap();
    (npc.hp, npc.is_alive())
}

#[tokio::test]
async fn later_waves_strike_the_monster_behind_a_killed_target() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;
        let behind = add_monster(&f, "wave-behind", BEHIND_X, CASTER_Y, LIFE).await;

        // Act
        let frames = cast(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y).await;

        // Assert
        assert!(
            !npc_hp(&f, &victim).await.1,
            "{skill_id}: the first object kills the victim"
        );
        let (behind_hp, _) = npc_hp(&f, &behind).await;
        assert!(
            behind_hp < LIFE,
            "{skill_id}: a later object damages the monster behind: {frames:?}"
        );
        assert_eq!(
            strikes_on(&frames, &behind),
            2,
            "{skill_id}: the second and third objects each strike it"
        );
        let retired = retired_objects(&frames);
        assert_eq!(retired.len(), 3, "{skill_id}: {retired:?}");
        assert!(
            retired[1..]
                .iter()
                .all(|(explode, x, _)| *explode && x.abs_diff(BEHIND_X) <= 80),
            "{skill_id}: the later objects blow on the monster behind: {retired:?}"
        );
    }
}

/// `CheckVictimDirection` (KmMagic.cpp:837-860) reads `m_Victim->m_X/m_Y`
/// with no `NPC_DIE` test: later objects keep steering at the corpse, not at
/// the point where the victim stood when the skill was cast.
#[tokio::test]
async fn later_waves_follow_the_line_through_the_corpse_of_a_target_that_moved() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;
        let (behind_x, behind_y) = (CASTER_X + 140, CASTER_Y + 140);
        let behind = add_monster(&f, "wave-behind", behind_x, behind_y, LIFE).await;
        let moved = (CASTER_X + 80, CASTER_Y + 80);

        // Act
        let frames = cast_at_mover(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y, moved).await;

        // Assert
        assert!(!npc_hp(&f, &victim).await.1, "{skill_id}");
        assert_eq!(strikes_on(&frames, &behind), 2, "{skill_id}: {frames:?}");
        assert!(npc_hp(&f, &behind).await.0 < LIFE, "{skill_id}");
    }
}

#[tokio::test]
async fn later_waves_leave_a_monster_off_the_line_alone() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange: 120 px south of the line, well outside every 范围/2.
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;
        let aside = add_monster(&f, "wave-aside", BEHIND_X, CASTER_Y + 120, LIFE).await;

        // Act
        let frames = cast(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y).await;

        // Assert
        assert!(!npc_hp(&f, &victim).await.1, "{skill_id}");
        assert_eq!(npc_hp(&f, &aside).await.0, LIFE, "{skill_id}: {frames:?}");
        assert_eq!(strikes_on(&frames, &aside), 0, "{skill_id}");
        let retired = retired_objects(&frames);
        assert!(
            retired[1..].iter().all(|(explode, ..)| !explode),
            "{skill_id}: the later objects vanish without a blow: {retired:?}"
        );
    }
}

#[tokio::test]
async fn a_lone_killed_target_takes_no_more_waves_and_nothing_blows_on_its_corpse() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;

        // Act
        let frames = cast(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y).await;

        // Assert
        assert_eq!(strikes_on(&frames, &victim), 1, "{skill_id}: {frames:?}");
        let retired = retired_objects(&frames);
        assert_eq!(retired.len(), 3, "{skill_id}: {retired:?}");
        assert!(retired[0].0, "{skill_id}: {retired:?}");
        assert!(
            retired[1..]
                .iter()
                .all(|(explode, x, _)| !explode && *x > VICTIM_X),
            "{skill_id}: the later objects fly past the corpse: {retired:?}"
        );
    }
}

#[tokio::test]
async fn a_tracking_object_strikes_the_first_monster_in_its_way() {
    // Arrange: 索命一剑 (移动 10, one MAGIC_TRACE object) aimed at a monster
    // with another one standing in front of it on the same line.
    let skill_id = "道家/剑术/001";
    let mut f = fixture(skill_id, Profession::Taoist);
    let in_front = add_monster(&f, "wave-front", VICTIM_X, CASTER_Y, LIFE).await;
    let target = add_monster(&f, "wave-target", BEHIND_X, CASTER_Y, LIFE).await;

    // Act
    let frames = cast(&mut f, skill_id, &target, BEHIND_X, CASTER_Y).await;

    // Assert
    assert_eq!(strikes_on(&frames, &in_front), 1, "{frames:?}");
    assert_eq!(strikes_on(&frames, &target), 0);
    assert!(npc_hp(&f, &in_front).await.0 < LIFE);
    assert_eq!(npc_hp(&f, &target).await.0, LIFE);
}

/// The things a caster cannot damage that used to eat tracking objects.
const PASSED_BY: &[(EntityKind, EntityInteraction)] = &[
    (EntityKind::FriendlyNpc, EntityInteraction::Talk),
    (EntityKind::TaskObject, EntityInteraction::Talk),
];

/// Every player single-object tracking skill (移动 10).
const SINGLE_TRACKING_SKILLS: &[(&str, Profession)] = &[
    ("道家/剑术/001", Profession::Taoist), // 索命一剑
    ("道家/符术/001", Profession::Taoist), // 乾坤符
    ("儒家/火系/001", Profession::Scholar), // 灵台幻火
    ("儒家/火系/014", Profession::Scholar), // 三昧真火
    ("释家/密宗/017", Profession::Buddhist), // 逆天刀
    ("释家/禅宗/006", Profession::Buddhist), // 变易法空刃
];

#[tokio::test]
async fn a_box_or_talk_npc_in_front_of_the_target_does_not_stop_a_tracking_skill() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS.iter().chain(SINGLE_TRACKING_SKILLS) {
        for (kind, interaction) in PASSED_BY {
            // Arrange
            let mut f = fixture(skill_id, *profession);
            let thing = add_npc(&f, "wave-thing", *kind, *interaction, VICTIM_X, CASTER_Y, 1).await;
            let target = add_monster(&f, "wave-target", BEHIND_X, CASTER_Y, LIFE).await;

            // Act
            let frames = cast(&mut f, skill_id, &target, BEHIND_X, CASTER_Y).await;

            // Assert
            let waves = retired_objects(&frames).len();
            assert!(waves > 0, "{skill_id} {kind:?}");
            assert_eq!(strikes_on(&frames, &target), waves, "{skill_id} {kind:?}: {frames:?}");
            assert!(npc_hp(&f, &target).await.0 < LIFE, "{skill_id} {kind:?}");
            assert_eq!(strikes_on(&frames, &thing), 0, "{skill_id} {kind:?}");
        }
    }
}

#[tokio::test]
async fn later_waves_pass_a_talk_npc_and_strike_the_monster_behind_it() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange: victim, then a talk NPC, then a monster on one line.
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;
        let talk = add_npc(
            &f,
            "wave-talk",
            EntityKind::FriendlyNpc,
            EntityInteraction::Talk,
            VICTIM_X + 40,
            CASTER_Y,
            0,
        )
        .await;
        let behind = add_monster(&f, "wave-behind", BEHIND_X, CASTER_Y, LIFE).await;

        // Act
        let frames = cast(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y).await;

        // Assert
        assert_eq!(strikes_on(&frames, &talk), 0, "{skill_id}: {frames:?}");
        assert_eq!(strikes_on(&frames, &behind), 2, "{skill_id}: {frames:?}");
        let world = f.world.lease().await;
        let npc = world.maps[MAP].find_npc(&talk).unwrap();
        assert!(npc.target_player.is_empty(), "{skill_id}: no aggro");
    }
}

#[tokio::test]
async fn later_waves_never_hurt_another_player_on_the_line() {
    for (skill_id, profession) in MULTI_WAVE_SKILLS {
        // Arrange: no 切磋/仇杀 relation, so `combat::can_damage` refuses
        // the player.
        let mut f = fixture(skill_id, *profession);
        let victim = add_monster(&f, "wave-victim", VICTIM_X, CASTER_Y, 1).await;
        f.world.lease().await.online.insert(
            ALLY.into(),
            caster(ALLY, BEHIND_X, CASTER_Y, Profession::Taoist),
        );

        // Act
        let frames = cast(&mut f, skill_id, &victim, VICTIM_X, CASTER_Y).await;

        // Assert
        assert_eq!(
            strikes_on(&frames, &crate::world::player_entity_id(ALLY)),
            0,
            "{skill_id}"
        );
        let world = f.world.lease().await;
        let ally = &world.online[ALLY];
        assert_eq!(ally.life, 1000, "{skill_id}");
        assert!(!ally.dead, "{skill_id}");
    }
}
