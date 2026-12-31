//! A rider slowed by a monster gets its full speed back, whatever happens
//! while the slow lasts (player report 2026-12-28).

use super::*;
use crate::effects::{apply_npc_skill_to_player, tick_player_effects, TIMER_SPEED_TIME};
use crate::skills::SkillTemplate;

fn slowing_monster_skills(world: &World) -> Vec<SkillTemplate> {
    let slows = |template: &SkillTemplate| {
        matches!(template.func.as_str(), "3" | "6")
            && template
                .levels
                .iter()
                .any(|level| level.effects.get("speed").is_some_and(|speed| *speed < 0))
    };
    let skills = world.data.skills.by_id.values();
    skills.filter(|template| slows(template)).cloned().collect()
}

fn pass(world: &World, player: &mut PlayerState, seconds: i32) {
    for _ in 0..seconds {
        tick_player_effects(player, &world.data.skills, 1);
    }
}

fn hit(world: &World, player: &mut PlayerState, template: &SkillTemplate, level: usize) {
    let skills = &world.data.skills;
    let hurt = &template.levels[level - 1];
    apply_npc_skill_to_player(player, skills, template, hurt, level as u8);
}

#[test]
fn every_slow_of_the_game_ends_on_time_on_every_mount() {
    // Arrange
    let world = starter_world();
    let skills = slowing_monster_skills(&world);
    assert!(skills.len() > 40, "{} slowing skills", skills.len());
    let mounted = new_starter(&world, true);
    let mut tried = 0;
    for speed in 5..=9 {
        for template in &skills {
            for level in 1..=template.levels.len() {
                let mut player = mounted.clone();
                player.speed = speed;
                let lasts = i32::from(template.levels[level - 1].timing.duration);
                let slows = template.levels[level - 1].effects.get("speed").copied();
                if slows.is_none_or(|slows| slows >= 0) {
                    continue;
                }

                // Act
                hit(&world, &mut player, template, level);
                let slowed = movement::authoritative_speed(&player);
                pass(&world, &mut player, lasts - 1);
                let near_the_end = movement::authoritative_speed(&player);
                pass(&world, &mut player, 1);

                // Assert
                let what = format!("{} level {level} at speed {speed}", template.id);
                assert!(slowed < speed, "{what}: {slowed}");
                assert_eq!(near_the_end, slowed, "{what}");
                assert_eq!(movement::authoritative_speed(&player), speed, "{what}");
                tried += 1;
            }
        }
    }
    println!("{tried} slows ended on time");
}

type Event = fn(&mut World, &mut PlayerState);

fn settle(world: &World, player: &mut PlayerState) {
    let today = crate::inventory::source_local_day();
    crate::equipment::recalculate_player(player, &world.data.items, today);
    world.data.mounts.synchronize_player(player);
}

fn dies_and_revives(world: &mut World, player: &mut PlayerState) {
    crate::death::enter_death_state(player);
    settle(world, player);
    pass(world, player, 2);
    let method = crate::death::REVIVE_OTHER_PLAYER;
    let life_max = player.life_max.max(1);
    crate::death::revive_on_site_with_life_max(player, method, 1, true, life_max)
        .expect("revived");
}

fn logs_in_again(world: &mut World, player: &mut PlayerState) {
    let now = world.simulation_clock.now();
    crate::session::lifecycle::restore_player_for_session(world, player, now);
}

fn changes_map(world: &mut World, player: &mut PlayerState) {
    const NEXT: &str = "大鱼岛";
    world.maps.insert(NEXT.into(), MapInstance::new(NEXT.into()));
    let before = player.clone();
    player.map = NEXT.into();
    let (mut out, mut moved, mut own) = (Out::new(), Vec::new(), Vec::new());
    prepare_source_task_teleport_in(
        &before, player, "test", world, &mut out, &mut moved, &mut own,
    )
    .expect("travel");
}

fn is_thrown_off(world: &mut World, player: &mut PlayerState) {
    player.mount_active = false;
    settle(world, player);
}

fn gets_a_slower_mount(world: &mut World, player: &mut PlayerState) {
    let mount = player.inventory.equip[8].as_mut().expect("mount");
    mount.name = "浮云".into();
    settle(world, player);
}

#[test]
fn the_full_speed_returns_whatever_happens_during_the_slow() {
    let cases: [(&str, Event); 6] = [
        ("equipment is worked out again", |w, p| settle(w, p)),
        ("death and revival", dies_and_revives),
        ("a new login", logs_in_again),
        ("another map", changes_map),
        ("thrown off the mount", is_thrown_off),
        ("a slower mount", gets_a_slower_mount),
    ];
    for (what, event) in cases {
        // Arrange: the same thing happens to a rider that is not slowed.
        let mut world = starter_world();
        let mut free = new_starter(&world, true);
        let mut slowed = free.clone();
        let template = world.data.skills.get_by_id("怪物/光芒冰晶").expect("skill").clone();
        hit(&world, &mut slowed, &template, 10);
        assert_eq!(slowed.effects.timers[TIMER_SPEED_TIME], 5, "{what}");
        assert!(movement::authoritative_speed(&slowed) < free.speed, "{what}");
        pass(&world, &mut slowed, 1);

        // Act
        event(&mut world, &mut free);
        event(&mut world, &mut slowed);
        pass(&world, &mut slowed, 5);

        // Assert
        let (is, should) = (
            movement::authoritative_speed(&slowed),
            movement::authoritative_speed(&free),
        );
        println!("{what}: speed {is}, never slowed {should}, riding {}", slowed.is_mounted());
        assert_eq!(is, should, "{what}");
        assert_eq!(slowed.speed, free.speed, "{what}");
        assert_eq!(slowed.is_mounted(), free.is_mounted(), "{what}");
        assert!(slowed.effects.received_skills.is_empty(), "{what}");
    }
}

#[test]
fn a_slowed_rider_who_gets_off_is_as_slow_as_one_slowed_on_foot() {
    // Arrange
    let world = starter_world();
    let template = world.data.skills.get_by_id("怪物/光芒冰晶").expect("skill").clone();
    let mut on_foot = new_starter(&world, true);
    on_foot.mount_active = false;
    settle(&world, &mut on_foot);
    let mut rider = new_starter(&world, true);
    let riding = rider.speed;
    for player in [&mut on_foot, &mut rider] {
        hit(&world, player, &template, 10);
        pass(&world, player, 1);
    }
    let points = riding - movement::authoritative_speed(&rider);

    // Act
    rider.mount_active = false;
    settle(&world, &mut rider);
    let off = movement::authoritative_speed(&rider);
    settle(&world, &mut rider);
    let worked_out_again = movement::authoritative_speed(&rider);
    pass(&world, &mut rider, 4);
    let over = movement::authoritative_speed(&rider);
    rider.mount_active = true;
    settle(&world, &mut rider);

    // Assert
    assert_eq!(off, 4 - points);
    assert_eq!(off, movement::authoritative_speed(&on_foot));
    assert_eq!(worked_out_again, off);
    assert_eq!(over, 4);
    assert_eq!(movement::authoritative_speed(&rider), riding);
}

#[test]
fn a_slow_refuses_only_getting_on_and_a_speed_up_refuses_both() {
    // Arrange: a slow of two points, a speed-up of one, nothing.
    let world = starter_world();
    let free = new_starter(&world, true);
    let changed = |speed: u8| {
        let mut player = free.clone();
        player.effects.timers[crate::effects::TIMER_SPEED] = i32::from(speed);
        player.effects.timers[TIMER_SPEED_TIME] = 3;
        player
    };
    let refusals = |player: &PlayerState| {
        [true, false].map(|mounted| crate::mounts::speed_effect_refuses(player, mounted))
    };

    // Act
    let slowed = refusals(&changed(free.speed - 2));
    let faster = refusals(&changed(free.speed + 1));

    // Assert
    let both = Some("加速时不能上下坐骑");
    assert_eq!(slowed, [Some("减速时不能上坐骑"), None]);
    assert_eq!(faster, [both, both]);
    assert_eq!(refusals(&free), [None, None]);
}
