use bevy::prelude::Vec2;

use super::*;

#[test]
fn empty_current_slot_fails_closed() {
    // Arrange
    let world = xlqy_core::WorldSnapshot::default();

    // Act
    let command = skill_command(0, &world, Vec2::new(120.0, 240.0), None, None);

    // Assert
    assert_eq!(command, None);
}

#[test]
fn blank_world_right_click_repeats_current_skill_at_pointer() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.quick_skill_ids[3] = "道家/剑术/003".into();

    // Act
    let command = skill_command(3, &world, Vec2::new(7212.4, 5499.6), None, None);

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/003".into(),
            target_id: String::new(),
            target_x: 7212,
            target_y: 5500,
            client_action_id: 0,
        })
    );
}

#[test]
fn entity_right_click_uses_stable_target_identity_and_position() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.quick_skill_ids[1] = "道家/剑术/001".into();
    let entity = xlqy_core::Entity {
        id: "entity/enemy/selected".into(),
        kind: "enemy".into(),
        x: 260,
        y: 248,
        ..Default::default()
    };

    // Act
    let command = skill_command(1, &world, Vec2::new(999.0, 999.0), Some(&entity), None);

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/001".into(),
            target_id: "entity/enemy/selected".into(),
            target_x: 260,
            target_y: 248,
            client_action_id: 0,
        })
    );
}

#[test]
fn blank_world_right_click_keeps_ui_locked_target_in_range() {
    // Arrange: hero at (1000, 1000), locked enemy at (1120, 1040) within 400x300.
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.x = 1000;
    world.char.y = 1000;
    world.quick_skill_ids[1] = "道家/剑术/001".into();
    world.entities.push(xlqy_core::Entity {
        id: "entity/enemy/locked".into(),
        kind: "enemy".into(),
        x: 1120,
        y: 1040,
        hp: 50,
        hp_max: 50,
        ..Default::default()
    });

    // Act: right-click on empty ground far from enemy, with locked_target_id set.
    let command = skill_command(
        1,
        &world,
        Vec2::new(1350.0, 1200.0),
        None,
        Some("entity/enemy/locked"),
    );

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/001".into(),
            target_id: "entity/enemy/locked".into(),
            target_x: 1120,
            target_y: 1040,
            client_action_id: 0,
        })
    );
}

fn six_skill_world(cooldowns: [i64; 6]) -> xlqy_core::WorldSnapshot {
    let mut world = xlqy_core::WorldSnapshot::default();
    for i in 0..6 {
        let id = format!("skill/f{}", i + 1);
        world.quick_skill_ids[i] = id.clone();
        world.skills.push(xlqy_core::SkillEntry {
            skill_id: id.clone(),
            name: id,
            level: 1,
            cooldown: cooldowns[i],
            ..Default::default()
        });
    }
    world.quick_skill_ids[9] = "生活/捕捉".into();
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "生活/捕捉".into(),
        name: "捕捉宠物".into(),
        level: 1,
        cooldown: 0,
        ..Default::default()
    });
    world
}

#[test]
fn f1_to_f6_round_robins_when_cooling_and_resets_to_f1_as_soon_as_f1_is_ready() {
    // 1. F1 ready -> casts F1, cursor resets to None.
    let mut world = six_skill_world([0, 0, 0, 0, 0, 0]);
    let mut cursor = None;
    let pick1 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick1,
        RightClickSkillPick::Cast {
            slot: 0,
            skill_id: "skill/f1".into(),
            next_cursor: None,
        }
    );

    // 2. F1 goes on CD -> casts F2 (cursor = Some(1)).
    world.skills[0].cooldown = 5;
    let pick2 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick2,
        RightClickSkillPick::Cast {
            slot: 1,
            skill_id: "skill/f2".into(),
            next_cursor: Some(1),
        }
    );
    cursor = Some(1);

    // 3. Even if F2 has 0s CD while F1 is still cooling, round-robin advances to F3!
    let pick3 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick3,
        RightClickSkillPick::Cast {
            slot: 2,
            skill_id: "skill/f3".into(),
            next_cursor: Some(2),
        }
    );
    cursor = Some(2);

    // 4. F4..F5 cooling -> skips straight to F6 (cursor = Some(5)).
    world.skills[3].cooldown = 3;
    world.skills[4].cooldown = 3;
    let pick4 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick4,
        RightClickSkillPick::Cast {
            slot: 5,
            skill_id: "skill/f6".into(),
            next_cursor: Some(5),
        }
    );
    cursor = Some(5);

    // 5. F1 cooldown resets to 0 -> immediately returns to F1 and resets cursor to None!
    world.skills[0].cooldown = 0;
    let pick5 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick5,
        RightClickSkillPick::Cast {
            slot: 0,
            skill_id: "skill/f1".into(),
            next_cursor: None,
        }
    );
    cursor = None;

    // 6. After returning to F1 and F1 going on CD again, rotation restarts from F2!
    world.skills[0].cooldown = 5;
    let pick6 = pick_skill_slot(0, cursor, &world, &Aim::default());
    assert_eq!(
        pick6,
        RightClickSkillPick::Cast {
            slot: 1,
            skill_id: "skill/f2".into(),
            next_cursor: Some(1),
        }
    );
}

#[test]
fn all_f1_to_f6_cooling_refuses_locally_without_falling_into_f7_to_f10() {
    let world = six_skill_world([3, 2, 1, 4, 2, 1]);
    // F10 (捕捉宠物) is ready, yet F1-F6 rotation must NOT fire F10!
    assert_eq!(
        pick_skill_slot(0, Some(2), &world, &Aim::default()),
        RightClickSkillPick::Refused(CastRefusal::CoolingDown { remaining_ms: 0 })
    );
}

#[test]
fn f7_to_f10_selected_slot_stays_pinned_and_never_rotates_into_f1_to_f6() {
    let mut world = six_skill_world([0, 0, 0, 0, 0, 0]);
    world.skills[6].cooldown = 5; // F10 捕捉宠物 cooling down
    assert_eq!(
        pick_skill_slot(9, None, &world, &Aim::default()),
        RightClickSkillPick::Refused(CastRefusal::CoolingDown { remaining_ms: 0 })
    );
    world.skills[6].cooldown = 0;
    assert_eq!(
        pick_skill_slot(9, None, &world, &Aim::default()),
        RightClickSkillPick::Cast {
            slot: 9,
            skill_id: "生活/捕捉".into(),
            next_cursor: None,
        }
    );
}

#[test]
fn f1_short_on_dander_falls_through_to_affordable_f2_then_returns_when_dander_fills() {
    let mut world = six_skill_world([0, 0, 0, 0, 0, 0]);
    world.char.dander = [0, 100];
    world.char.mana = [200, 200];
    std::sync::Arc::make_mut(&mut world.skill_defs).push(xlqy_core::SkillDef {
        skill_id: "skill/f1".into(),
        levels: vec![xlqy_core::SkillLevel {
            dander: 10,
            ..Default::default()
        }],
        ..Default::default()
    });

    // F1 unaffordable (0 < 10 dander) -> falls through to F2!
    let pick1 = pick_skill_slot(0, None, &world, &Aim::default());
    assert_eq!(
        pick1,
        RightClickSkillPick::Cast {
            slot: 1,
            skill_id: "skill/f2".into(),
            next_cursor: Some(1),
        }
    );

    // Once dander >= 10 -> immediately returns to F1!
    world.char.dander = [15, 100];
    let pick2 = pick_skill_slot(0, Some(1), &world, &Aim::default());
    assert_eq!(
        pick2,
        RightClickSkillPick::Cast {
            slot: 0,
            skill_id: "skill/f1".into(),
            next_cursor: None,
        }
    );
}

/// [`six_skill_world`] of attacks: those of `slots` need a target, the others
/// strike an area.
fn targeted_skill_world(slots: &[usize]) -> xlqy_core::WorldSnapshot {
    let mut world = six_skill_world([0; 6]);
    let definitions = std::sync::Arc::make_mut(&mut world.skill_defs);
    for slot in 0..6 {
        let mut definition = xlqy_core::SkillDef {
            skill_id: format!("skill/f{}", slot + 1),
            ..Default::default()
        };
        definition.automation.function = xlqy_core::SkillFunction::Attack;
        definition.automation.target = if slots.contains(&slot) {
            xlqy_core::SkillTarget::Entity
        } else {
            xlqy_core::SkillTarget::SelfOrCasterArea
        };
        definitions.push(definition);
    }
    world
}

#[test]
fn skills_without_their_target_are_skipped() {
    // Arrange: F1, F2 and F4 need a target.
    let world = targeted_skill_world(&[0, 1, 3]);

    // Act
    let first = pick_skill_slot(0, None, &world, &Aim::default());
    let second = pick_skill_slot(0, Some(2), &world, &Aim::default());

    // Assert
    let cast = |slot: u8| RightClickSkillPick::Cast {
        slot,
        skill_id: format!("skill/f{}", slot + 1),
        next_cursor: Some(slot),
    };
    assert_eq!((first, second), (cast(2), cast(4)));
}

#[test]
fn without_any_target_nothing_is_cast_when_every_skill_needs_one() {
    // Arrange
    let world = targeted_skill_world(&[0, 1, 2, 3, 4, 5]);

    // Act
    let pick = pick_skill_slot(0, None, &world, &Aim::default());

    // Assert
    assert_eq!(pick, RightClickSkillPick::Refused(CastRefusal::NoTarget));
}

#[test]
fn a_target_that_is_too_far_is_skipped_like_none() {
    // Arrange: the monster stands 500 pixels away; F1 needs a target.
    let world = targeted_skill_world(&[0]);
    let monster = xlqy_core::Entity {
        id: "entity/enemy/far".into(),
        kind: "enemy".into(),
        x: 500,
        hp: 50,
        hp_max: 50,
        ..Default::default()
    };
    let far = Aim { selected: Some(&monster), ..Default::default() };
    let near = Aim { hero: Vec2::new(300.0, 0.0), ..far };

    // Act
    let picks = [far, near].map(|aim| pick_skill_slot(0, None, &world, &aim));

    // Assert
    let slots = picks.map(|pick| match pick {
        RightClickSkillPick::Cast { slot, .. } => Some(slot),
        _ => None,
    });
    assert_eq!(slots, [Some(1), Some(0)]);
}
