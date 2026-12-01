//! 攻击 on the touch HUD: one press fights the target to the end, casting
//! F1..F4 in turn as each is ready and swinging while none is.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;

/// A hero at (1000, 1000) with five attack skills on F1..F5 and a monster
/// `m1` in reach.
fn fighter() -> crate::WebClient {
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
            Skill {
                id: "s3",
                cooldown: 0,
            },
            Skill {
                id: "s4",
                cooldown: 0,
            },
            Skill {
                id: "s5",
                cooldown: 0,
            },
        ],
        quick: &["s1", "s2", "s3", "s4", "s5"],
        ..combat(&[("m1", 1_040, 1_000)], &[])
    };
    let mut client = hero_world(&world);
    let attack = |id: &str| xlqy_core::world::SkillDef {
        skill_id: id.into(),
        name: id.into(),
        func: "ATTACK".into(),
        max_level: 10,
        automation: xlqy_core::world::SkillAutomation {
            function: xlqy_core::world::SkillFunction::Attack,
            ..Default::default()
        },
        ..Default::default()
    };
    client.receive_frame(xlqy_wire::S2cKind::Catalogue(
        Vec::new(),
        ["s1", "s2", "s3", "s4", "s5"].map(attack).to_vec(),
        Default::default(),
        Vec::new(),
        Vec::new(),
    ));
    drain(&mut client);
    client
}

/// The skill casts in `frames`: (skill id, client action id).
fn casts(frames: &[Vec<u8>]) -> Vec<(String, u64)> {
    frames
        .iter()
        .filter_map(|frame| {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).ok()?;
            let cast = wrapper.msg_as_c2s_use_skill()?;
            Some((cast.skill_id()?.to_owned(), cast.client_action_id()))
        })
        .collect()
}

/// Tick until `count` casts went out, accepting each on the server.
fn fight(client: &mut crate::WebClient, first: Vec<Vec<u8>>, count: usize) -> Vec<String> {
    let mut cast_ids = Vec::new();
    let mut frames = first;
    let mut now = 0;
    while cast_ids.len() < count && now < 20_000 {
        for (skill_id, action_id) in casts(&frames) {
            client.on_message(&action_result(p::ActionKind::Skill, true, "", action_id));
            cast_ids.push(skill_id);
        }
        frames = run(client, now, 400);
        now += 400;
    }
    cast_ids
}

#[test]
fn attack_casts_f1_to_f4_in_turn_and_never_f5() {
    // Arrange
    let mut client = fighter();

    // Act: one 攻击 press, then let each cast land.
    client.press_attack();
    let first = drain(&mut client);
    let cast_ids = fight(&mut client, first, 6);

    // Assert
    assert_eq!(cast_ids, ["s1", "s2", "s3", "s4", "s1", "s2"]);
    assert!(client.auto_attacking());
}

#[test]
fn attack_with_no_attack_skill_swings_once_and_lets_the_server_repeat_it() {
    // Arrange: no catalogue, so no slot counts as an attack skill.
    let mut client = hero_world(&combat(&[("m1", 1_040, 1_000)], &["s1"]));

    // Act
    client.press_attack();
    let mut frames = drain(&mut client);
    frames.extend(run(&mut client, 0, 2_000));

    // Assert: one basic attack in two seconds (the server repeats the swing).
    let attacks = kinds(&frames)
        .into_iter()
        .filter(|kind| *kind == p::AnyC2s::C2sAttack)
        .count();
    assert_eq!(attacks, 1);
    assert!(client.auto_attacking());
}

#[test]
fn the_stick_ends_the_auto_attack() {
    // Arrange
    let mut client = fighter();
    client.press_attack();
    drain(&mut client);

    // Act
    client.stick(1.0, 0.0, 100);

    // Assert
    assert!(!client.auto_attacking());
}

#[test]
fn the_auto_attack_ends_with_its_target() {
    // Arrange
    let mut client = fighter();
    client.press_attack();
    drain(&mut client);

    // Act: the server's next world has no m1 (it died and was removed).
    client.on_message(&combat_world(&Combat {
        quick: &["s1", "s2", "s3", "s4", "s5"],
        ..combat(&[], &[])
    }));
    run(&mut client, 0, 400);

    // Assert
    assert!(!client.auto_attacking());
}
