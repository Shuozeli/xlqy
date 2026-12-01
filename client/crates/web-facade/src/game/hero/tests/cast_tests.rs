use xlqy_movement::cast::CastRefusal;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::{NoticeKind, PressOutcome};

fn position_of(kinds: &[p::AnyC2s], kind: p::AnyC2s) -> Option<usize> {
    kinds.iter().position(|k| *k == kind)
}

#[test]
fn a_press_while_running_casts_only_after_the_stand() {
    // Arrange
    let mut client = hero_world(&combat(&[("m1", 1_300, 1_000)], &["s1"]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    let mut frames = hold(&mut client, 600, |_| (1.0, 0.0));

    // Act
    let press = client.press_skill(0);
    frames.extend(drain(&mut client));
    frames.extend(run(&mut client, 600, 1_000));

    // Assert
    assert_eq!(press.outcome, PressOutcome::Queued);
    let kinds = kinds(&frames);
    let stand = position_of(&kinds, p::AnyC2s::C2sStand).expect("stand");
    let cast = position_of(&kinds, p::AnyC2s::C2sUseSkill).expect("cast");
    assert!(stand < cast, "{kinds:?}");
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == p::AnyC2s::C2sUseSkill)
            .count(),
        1
    );
}

#[test]
fn a_standing_press_casts_at_the_nearest_monster_at_once() {
    // Arrange
    let mut client = hero_world(&combat(
        &[("far", 1_350, 1_000), ("near", 1_100, 1_020)],
        &["s1"],
    ));

    // Act
    let press = client.press_skill(0);
    let frames = drain(&mut client);

    // Assert
    assert_eq!(press.outcome, PressOutcome::Sent);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    let cast = wrapper.msg_as_c2s_use_skill().expect("cast");
    assert_eq!(cast.target_id(), Some("near"));
}

#[test]
fn empty_slots_and_cooling_skills_are_refused_locally_with_a_reason() {
    // Arrange
    let world = Combat {
        skills: &[Skill {
            id: "s1",
            cooldown: 3,
        }],
        ..combat(&[("m1", 1_100, 1_000)], &["s1"])
    };
    let mut client = hero_world(&world);

    // Act
    let empty = client.press_skill(4);
    let cooling = client.press_skill(0);
    let frames = drain(&mut client);

    // Assert
    assert_eq!(empty.refusal, Some(CastRefusal::EmptySlot));
    assert!(
        matches!(cooling.refusal, Some(CastRefusal::CoolingDown { remaining_ms }) if remaining_ms > 2_000)
    );
    assert!(frames.is_empty());
    let reasons: Vec<_> = client
        .game()
        .hero()
        .notices()
        .map(|n| (n.kind, n.reason.clone()))
        .collect();
    assert_eq!(
        reasons,
        [
            (NoticeKind::Cast, "empty-slot".into()),
            (NoticeKind::Cast, "cooldown".into())
        ]
    );
}

#[test]
fn a_press_on_a_skill_off_the_quick_bar_is_refused() {
    // Arrange: learned, but F1 holds another skill.
    let world = Combat {
        skills: &[
            Skill {
                id: "s1",
                cooldown: 0,
            },
            Skill {
                id: "s2",
                cooldown: 0,
            },
        ],
        ..combat(&[], &["s2"])
    };
    let mut client = hero_world(&world);

    // Act
    let press = client.press_skill_id("s1");

    // Assert
    assert_eq!(press.refusal, Some(CastRefusal::NotOnQuickBar));
    assert!(drain(&mut client).is_empty());
}

#[test]
fn a_mounted_press_dismounts_and_casts_after_the_ack() {
    // Arrange
    let mounted = Combat {
        mounted: true,
        ..combat(&[("m1", 1_100, 1_000)], &["s1"])
    };
    let mut client = hero_world(&mounted);

    // Act
    let press = client.press_skill(0);
    let before_ack = kinds(&drain(&mut client));
    client.on_message(&combat_world(&combat(&[("m1", 1_100, 1_000)], &["s1"])));
    let after_ack = kinds(&run(&mut client, 100, 200));

    // Assert
    assert_eq!(press.outcome, PressOutcome::Queued);
    assert_eq!(before_ack, [p::AnyC2s::C2sSetMount]);
    assert_eq!(after_ack, [p::AnyC2s::C2sUseSkill]);
}

#[test]
fn a_server_refusal_becomes_a_typed_notice_and_settles_the_cast() {
    // Arrange
    let mut client = hero_world(&combat(&[("m1", 1_100, 1_000)], &["s1"]));
    client.press_skill(0);
    drain(&mut client);

    // Act
    client.on_message(&action_result(
        p::ActionKind::Skill,
        false,
        "insufficient-resources",
        1,
    ));

    // Assert
    let notice = client
        .game()
        .hero()
        .notices()
        .last()
        .cloned()
        .expect("notice");
    assert_eq!(
        (notice.kind, notice.reason.as_str()),
        (NoticeKind::Cast, "insufficient-resources")
    );
    assert!(client.game().hero().clock().in_flight(0).is_none());
}

#[test]
fn quick_bar_assign_binds_a_learned_skill_and_finds_a_free_slot() {
    // Arrange
    let world = Combat {
        skills: &[
            Skill {
                id: "s1",
                cooldown: 0,
            },
            Skill {
                id: "s2",
                cooldown: 0,
            },
        ],
        ..combat(&[], &["s1"])
    };
    let mut client = hero_world(&world);

    // Act
    let free = client.free_quick_slot();
    let bound = client.quick_bar_assign("s2", 1);
    let unknown = client.quick_bar_assign("nope", 2);

    // Assert
    assert_eq!(free, Some(1));
    assert!(bound && !unknown);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sSkillCommand]);
}

/// A hero who learned an attack `s1`, the life skill `life` and the passive
/// `basic` (each at level 1), with their definitions from the catalogue.
fn hero_with_life_and_passive_skills() -> crate::WebClient {
    let world = Combat {
        skills: &[
            Skill {
                id: "s1",
                cooldown: 0,
            },
            Skill {
                id: "life",
                cooldown: 0,
            },
            Skill {
                id: "basic",
                cooldown: 0,
            },
        ],
        ..combat(&[], &[])
    };
    let mut client = hero_world(&world);
    let definition = |id: &str, func: &str| xlqy_core::world::SkillDef {
        skill_id: id.into(),
        name: id.into(),
        func: func.into(),
        max_level: 10,
        ..Default::default()
    };
    client.receive_frame(xlqy_wire::S2cKind::Catalogue(
        Vec::new(),
        vec![
            definition("s1", "ATTACK"),
            definition("life", "LIVE"),
            definition("basic", "BASIC"),
        ],
        Default::default(),
        Vec::new(),
        Vec::new(),
    ));
    drain(&mut client);
    client
}

#[test]
fn quick_bar_assign_refuses_a_life_skill_with_the_skill_window_notice() {
    // Arrange
    let mut client = hero_with_life_and_passive_skills();

    // Act
    let bound = client.quick_bar_assign("life", 4);

    // Assert: Skill.cpp:135-157; the server would drop it without an answer.
    assert!(!bound);
    assert!(drain(&mut client).is_empty());
    let notice = client.game().hero().notices().last().expect("notice");
    assert_eq!(notice.kind, NoticeKind::Other);
    assert_eq!(
        notice.reason,
        crate::game::hero::cast::QUICK_BAR_PICK_REFUSED
    );
    assert_eq!(notice.text, "此技能无需拿起，在生活技能窗口中可以直接使用");
}

#[test]
fn quick_bar_assign_refuses_a_passive_skill_and_binds_an_attack() {
    // Arrange
    let mut client = hero_with_life_and_passive_skills();

    // Act
    let passive = client.quick_bar_assign("basic", 4);
    let attack = client.quick_bar_assign("s1", 4);

    // Assert
    assert!(!passive && attack);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sSkillCommand]);
    let notice = client.game().hero().notices().last().expect("notice");
    assert_eq!(notice.text, "被动技能加点后直接起效，不必拿起使用");
}

#[test]
fn the_scene_skill_rows_carry_the_pick_refusal() {
    // Arrange
    let client = hero_with_life_and_passive_skills();

    // Act
    let rows = crate::projection::project_scene(&client)
        .expect("scene")
        .skills;

    // Assert
    let refusal = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .map(|row| row.pick_refusal.clone())
    };
    assert_eq!(refusal("s1").as_deref(), Some(""));
    assert_eq!(
        refusal("life").as_deref(),
        Some("此技能无需拿起，在生活技能窗口中可以直接使用")
    );
    assert_eq!(
        refusal("basic").as_deref(),
        Some("被动技能加点后直接起效，不必拿起使用")
    );
}

#[test]
fn press_attack_casts_the_first_ready_attack_or_swings() {
    // Arrange: no catalogue, so no slot counts as an attack skill.
    let mut client = hero_world(&combat(&[("m1", 1_040, 1_000)], &["s1"]));

    // Act
    let press = client.press_attack();

    // Assert: a basic attack on the monster in reach.
    assert_eq!(press.outcome, PressOutcome::Sent);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sAttack]);
    assert_eq!(client.game().hero().locked_target(), Some("m1"));
}

/// An `S2cStateUpdate` with 免疫 (`immunity_seconds`) on the hero.
fn immune_update(seconds: i32) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let msg = p::S2cStateUpdate::create(
        &mut b,
        &p::S2cStateUpdateArgs {
            life: 100,
            life_max: 100,
            immunity_seconds: seconds,
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cStateUpdate, msg.as_union_value())
}

#[test]
fn an_immune_hero_still_runs_but_its_skill_press_is_refused() {
    // Arrange: KmNpc::DoMagic refuses while EFFECT_IMMUNITY is active; the
    // run stays free, so the stick still moves the hero.
    let mut client = hero_world(&combat(&[("m1", 1_100, 1_000)], &["s1"]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    client.on_message(&immune_update(30));
    let moved = hold(&mut client, 300, |_| (1.0, 0.0));

    // Act
    let press = client.press_skill(0);
    let frames = drain(&mut client);

    // Assert
    assert!(kinds(&moved).contains(&p::AnyC2s::C2sRun), "{:?}", kinds(&moved));
    assert_eq!(press.refusal, Some(CastRefusal::Controlled));
    assert!(!kinds(&frames).contains(&p::AnyC2s::C2sUseSkill));
}
