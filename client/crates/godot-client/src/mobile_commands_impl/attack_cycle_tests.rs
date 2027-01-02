use bevy::prelude::Vec2;
use super::*;
use crate::screen_ui::dialogue::DialogueState;
use crate::ui::{
    Entity, EntityInteraction, SkillDef, SkillEntry, SkillLevel, UiModel, WorldSnapshot,
};
use crate::QueuedAction;
use xlqy_app::ClientCommand;

fn world_with_monster_and_skills(
    quick_slots: &[(usize, &str)],
    cooldowns: &[(&str, i64)],
) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "侠客".into();
    world.char.x = 200;
    world.char.y = 200;
    world.char.life = [1000, 1000];
    world.char.mana = [500, 500];
    world.char.thew = [500, 500];
    world.entities.push(Entity {
        id: "mob-1".into(),
        name: "野狼".into(),
        kind: "enemy".into(),
        x: 240,
        y: 200,
        hp: 100,
        hp_max: 100,
        interaction: EntityInteraction::PassiveAttack,
        ..Default::default()
    });
    for &(slot, id) in quick_slots {
        world.quick_skill_ids[slot] = id.into();
        let cd = cooldowns
            .iter()
            .find_map(|&(cid, v)| (cid == id).then_some(v))
            .unwrap_or(0);
        if !world.skills.iter().any(|s| s.skill_id == id) {
            world.skills.push(SkillEntry {
                skill_id: id.into(),
                level: 1,
                cooldown: cd,
                ..Default::default()
            });
        }
        if !world.skill_defs.iter().any(|d| d.skill_id == id) {
            std::sync::Arc::make_mut(&mut world.skill_defs).push(SkillDef {
                skill_id: id.into(),
                name: id.into(),
                levels: vec![SkillLevel {
                    mana: 10,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    world
}

fn dispatch(
    verb: &str,
    a: i32,
    state: &mut MobileRuntimeState,
    world: &WorldSnapshot,
    model: &mut UiModel,
    walker: &mut Walker,
) -> Vec<QueuedAction> {
    let mut actions = Actions::default();
    let mut ui_events = Vec::new();
    execute_commands(
        vec![MobileCmd {
            verb: verb.into(),
            arg: String::new(),
            a,
            b: 0,
        }],
        state,
        true,
        0.0,
        &mut Vec::new(),
        world,
        model,
        walker,
        &MapGrid::default(),
        &mut actions,
        &mut ui_events,
        &mut DialogueState::default(),
    );
    actions.0
}

fn cast_skill_ids(actions: &[QueuedAction]) -> Vec<&str> {
    actions
        .iter()
        .filter_map(|act| match act {
            QueuedAction::Typed(ClientCommand::UseSkill { skill_id, .. }) => {
                Some(skill_id.as_str())
            }
            _ => None,
        })
        .collect()
}

fn has_normal_attack(actions: &[QueuedAction], walker: &Walker, target: &str) -> bool {
    actions.iter().any(|act| match act {
        QueuedAction::Routed(v, arg, _) => v == "attack" && arg == target,
        QueuedAction::Typed(ClientCommand::ForcedAttack { .. }) => true,
        _ => false,
    }) || walker
        .pending
        .as_ref()
        .is_some_and(|p| p.0 == "attack" && p.1 == target)
}

#[test]
fn toggle_off_preserves_normal_attack_behavior() {
    let world = world_with_monster_and_skills(&[(0, "道家/剑术/001"), (1, "道家/剑术/002")], &[]);
    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;

    let actions = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);

    assert!(
        cast_skill_ids(&actions).is_empty(),
        "should not cast skills when toggle is OFF"
    );
    assert!(
        has_normal_attack(&actions, &walker, "mob-1"),
        "expected normal attack toward mob-1"
    );
}

#[test]
fn toggle_on_tap_and_hold_cycles_f1_to_f6_and_wraps() {
    let world = world_with_monster_and_skills(
        &[
            (0, "道家/剑术/001"),
            (1, "道家/剑术/002"),
            (2, "道家/剑术/003"),
            (6, "道家/符术/099"), // F7 utility slot must NOT participate
        ],
        &[],
    );
    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;

    dispatch("set_attack_cycle", 1, &mut state, &world, &mut model, &mut walker);
    assert!(state.attack_skill_cycle);

    let mut fired = Vec::new();
    for _ in 0..5 {
        let actions = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
        fired.extend(cast_skill_ids(&actions).into_iter().map(str::to_owned));
    }

    assert_eq!(
        fired,
        [
            "道家/剑术/001",
            "道家/剑术/002",
            "道家/剑术/003",
            "道家/剑术/001",
            "道家/剑术/002",
        ]
    );
    assert_eq!(state.attack_skill_cycle_cursor, Some(1));
    assert_eq!(model.current_quick_skill, 1);
}

#[test]
fn toggle_on_skips_empty_cooling_unaffordable_and_passive_slots() {
    let mut world = world_with_monster_and_skills(
        &[
            (1, "道家/剑术/001"), // cooling
            (2, "道家/剑术/002"), // ready
            (3, "道家/剑术/003"), // too expensive
            (4, "道家/剑术/004"), // passive
            (5, "道家/剑术/005"), // ready
        ],
        &[("道家/剑术/001", 3)],
    );
    world.char.mana = [50, 500];
    std::sync::Arc::make_mut(&mut world.skill_defs)
        .iter_mut()
        .find(|d| d.skill_id == "道家/剑术/003")
        .unwrap()
        .levels[0]
        .mana = 200;
    std::sync::Arc::make_mut(&mut world.skill_defs)
        .iter_mut()
        .find(|d| d.skill_id == "道家/剑术/004")
        .unwrap()
        .automation
        .activation = xlqy_core::SkillActivation::Passive;

    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;
    dispatch("set_attack_cycle", 1, &mut state, &world, &mut model, &mut walker);

    let first = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
    let second = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
    let third = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);

    assert_eq!(cast_skill_ids(&first), ["道家/剑术/002"]);
    assert_eq!(cast_skill_ids(&second), ["道家/剑术/005"]);
    assert_eq!(cast_skill_ids(&third), ["道家/剑术/002"]);
}

#[test]
fn toggle_on_falls_back_to_normal_attack_when_f1_to_f6_empty_or_all_cooling() {
    let empty_world = world_with_monster_and_skills(&[(6, "道家/符术/099")], &[]);
    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;
    dispatch("set_attack_cycle", 1, &mut state, &empty_world, &mut model, &mut walker);

    let actions = dispatch("attack", 0, &mut state, &empty_world, &mut model, &mut walker);
    assert!(cast_skill_ids(&actions).is_empty());
    assert!(has_normal_attack(&actions, &walker, "mob-1"));

    let cooling_world = world_with_monster_and_skills(
        &[(0, "道家/剑术/001"), (1, "道家/剑术/002")],
        &[("道家/剑术/001", 4), ("道家/剑术/002", 2)],
    );
    let actions2 = dispatch("attack", 0, &mut state, &cooling_world, &mut model, &mut walker);
    assert!(cast_skill_ids(&actions2).is_empty());
    assert!(has_normal_attack(&actions2, &walker, "mob-1"));
}

#[test]
fn toggle_on_while_running_queues_once_and_resets_cursor_on_toggle_off() {
    let world = world_with_monster_and_skills(&[(0, "道家/剑术/001"), (1, "道家/剑术/002")], &[]);
    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;
    walker.moving = true;
    dispatch("set_attack_cycle", 1, &mut state, &world, &mut model, &mut walker);

    // Two hold ticks while still moving only queue F1 once without double-advancing.
    let actions1 = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
    let actions2 = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
    assert!(cast_skill_ids(&actions1).is_empty());
    assert!(cast_skill_ids(&actions2).is_empty());
    assert_eq!(state.queued_quick_skill, Some(0));
    assert_eq!(state.attack_skill_cycle_cursor, Some(0));

    // Toggling OFF resets cursor so re-enabling starts cleanly from F1 again.
    dispatch("set_attack_cycle", 0, &mut state, &world, &mut model, &mut walker);
    assert!(!state.attack_skill_cycle);
    assert_eq!(state.attack_skill_cycle_cursor, None);
}

#[test]
fn toggle_on_while_vending_notices_and_sends_nothing() {
    let mut world = world_with_monster_and_skills(&[(0, "道家/剑术/001")], &[]);
    world.on_sale = true;
    let mut state = MobileRuntimeState::default();
    let mut model = UiModel::default();
    let mut walker = Walker::default();
    walker.pos = Vec2::new(200.0, 200.0);
    walker.have_pos = true;
    dispatch("set_attack_cycle", 1, &mut state, &world, &mut model, &mut walker);

    let actions = dispatch("attack", 0, &mut state, &world, &mut model, &mut walker);
    assert!(actions.is_empty());
    assert_eq!(model.chat_notice.as_deref(), Some("摆摊时不能使用技能"));
}
