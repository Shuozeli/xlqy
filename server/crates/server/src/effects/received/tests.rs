use super::*;
use crate::skills::SkillCatalogue;
use crate::skills::SkillAttack;

fn skills() -> SkillCatalogue {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    SkillCatalogue::load_required(&data).expect("skills")
}

/// A character on the fastest mounts.
fn rider() -> PlayerState {
    PlayerState {
        speed: 9,
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    }
}

/// What a rider goes through in ten minutes of being hit by one skill.
#[derive(Debug, Default, PartialEq, Eq)]
struct TenMinutes {
    slowed: usize,
    icon: usize,
    /// Seconds in which the icon said "slowed" and the speed was full, or the
    /// other way round.
    wrong_icon: usize,
}

/// `hit(second)` tells whether the skill arrives in that second. `source`
/// takes the immunity away, which is how the original server behaves.
fn ten_minutes(id: &str, level: usize, source: bool, hit: impl Fn(usize) -> bool) -> TenMinutes {
    let skills = skills();
    let template = skills.get_by_id(id).expect("a skill of the game").clone();
    let hurt = template.levels[level - 1].clone();
    let mut player = rider();
    let mut result = TenMinutes::default();
    for second in 0..600 {
        if hit(second) {
            apply_npc_skill_to_player(&mut player, &skills, &template, &hurt, level as u8);
        }
        let slowed = effective_player_speed(&player) < player.speed;
        let icon = player.effects.received_skills.contains_key(id);
        result.slowed += usize::from(slowed);
        result.icon += usize::from(icon);
        result.wrong_icon += usize::from(slowed != icon);
        tick_player_effects(&mut player, &skills, 1);
        if source {
            player.effects.slow_immunity = 0;
            player.effects.root_immunity = 0;
        }
    }
    result
}

const ICE_CRYSTAL: &str = "怪物/光芒冰晶";

#[test]
fn the_icon_of_a_slow_leaves_with_the_slow_under_constant_attack() {
    let skills = skills();
    let levels = &skills.get_by_id(ICE_CRYSTAL).expect("skill").levels;
    for level in [1, 5, 10] {
        // Arrange
        let lasts = usize::from(levels[level - 1].timing.duration);

        // Act: a pack, one hit every second.
        let result = ten_minutes(ICE_CRYSTAL, level, false, |_| true);

        // Assert
        println!("{ICE_CRYSTAL} level {level}, {lasts} s, a hit every second: {result:?}");
        assert_eq!(result.wrong_icon, 0, "level {level}: {result:?}");
        let expected = 600 * lasts / (lasts + CONTROL_IMMUNITY_SECONDS as usize);
        assert!(result.slowed.abs_diff(expected) <= lasts, "{result:?}, about {expected}");
    }
}

#[test]
fn a_single_monster_that_casts_every_four_seconds_leaves_no_false_icon() {
    for level in [1, 5, 10] {
        // Act
        let result = ten_minutes(ICE_CRYSTAL, level, false, |second| second % 4 == 0);

        // Assert
        println!("{ICE_CRYSTAL} level {level}, one cast every 4 s: {result:?}");
        assert_eq!(result.wrong_icon, 0, "level {level}: {result:?}");
    }
}

/// The reason for the immunity (owner decision 2026-12-16), in numbers.
#[test]
fn without_the_immunity_a_pack_slows_without_end() {
    // Act
    let source = ten_minutes(ICE_CRYSTAL, 10, true, |_| true);
    let ours = ten_minutes(ICE_CRYSTAL, 10, false, |_| true);
    for level in [1, 5, 10] {
        let one = ten_minutes(ICE_CRYSTAL, level, true, |second| second % 4 == 0);
        println!("source rules, level {level}, one cast every 4 s: {one:?}");
    }

    // Assert
    println!("a hit every second: source rules {source:?}, ours {ours:?}");
    assert_eq!(source.slowed, 600);
    assert!(ours.slowed < 450);
}

#[test]
fn a_refused_root_does_not_load_its_icon_again() {
    // Arrange
    let skills = skills();
    let template = skills.get_by_id("怪物/惊天龙鸣").expect("skill").clone();
    let hurt = template.levels[0].clone();
    let mut player = rider();
    apply_npc_skill_to_player(&mut player, &skills, &template, &hurt, 1);
    tick_player_effects(&mut player, &skills, 1);
    let left = player.effects.received_skills[&template.id].remaining_seconds;

    // Act
    let changed = apply_npc_skill_to_player(&mut player, &skills, &template, &hurt, 1);

    // Assert
    assert!(!changed);
    assert_eq!(left, player.effects.timers[TIMER_FIXUP]);
    assert_eq!(player.effects.received_skills[&template.id].remaining_seconds, left);
}

fn attack(duration: u16, effects: &[(&str, i32)]) -> (SkillTemplate, SkillLevel) {
    let mut template = skills().get_by_id(ICE_CRYSTAL).expect("skill").clone();
    let mut level = template.levels[0].clone();
    level.timing.duration = duration;
    level.effects = effects.iter().map(|(key, value)| ((*key).to_owned(), *value)).collect();
    template.levels = vec![level.clone()];
    (template, level)
}

#[test]
fn a_skill_that_only_does_damage_still_shows_its_icon() {
    // Arrange
    let (template, hurt) = attack(6, &[]);
    let mut player = rider();

    // Act
    apply_npc_skill_to_player(&mut player, &skills(), &template, &hurt, 1);

    // Assert
    assert_eq!(player.effects.received_skills[&template.id].remaining_seconds, 6);
}

#[test]
fn the_icon_is_loaded_again_when_one_of_two_statuses_lands() {
    // Arrange: the slow is refused, the faint always takes hold.
    let (template, hurt) = attack(5, &[("speed", -2), ("faint", 3)]);
    let mut player = rider();
    apply_npc_skill_to_player(&mut player, &skills(), &template, &hurt, 1);
    tick_player_effects(&mut player, &skills(), 1);

    // Act
    apply_npc_skill_to_player(&mut player, &skills(), &template, &hurt, 1);

    // Assert
    assert_eq!(player.effects.timers[TIMER_SPEED_TIME], 4);
    assert_eq!(player.effects.received_skills[&template.id].remaining_seconds, 5);
}

#[test]
fn a_refused_slow_still_ends_a_faint() {
    // Arrange: `SetSpcStateEffect` clears the faint before anything else.
    let (template, hurt) = attack(3, &[("speed", -2)]);
    let mut player = rider();
    apply_npc_skill_to_player(&mut player, &skills(), &template, &hurt, 1);
    player.effects.timers[TIMER_FAINT] = 2;

    // Act
    let changed = apply_npc_skill_to_player(&mut player, &skills(), &template, &hurt, 1);

    // Assert
    assert!(changed);
    assert_eq!(player.effects.timers[TIMER_FAINT], 0);
}

#[test]
fn a_weaker_lowering_skill_that_changes_nothing_shows_no_icon() {
    // Arrange
    let lower = |id: &str, phys: i32| {
        let (mut template, mut hurt) = attack(8, &[]);
        template.id = id.into();
        template.func = "6".into();
        hurt.attack = Some(SkillAttack {
            phys,
            ..Default::default()
        });
        (template, hurt)
    };
    let (strong, strong_level) = lower("strong", -30);
    let (weak, weak_level) = lower("weak", -20);
    let mut player = rider();
    apply_npc_skill_to_player(&mut player, &skills(), &strong, &strong_level, 1);

    // Act
    apply_npc_skill_to_player(&mut player, &skills(), &weak, &weak_level, 1);

    // Assert
    assert_eq!(player.effects.received_skill_order, ["strong"]);
}

#[test]
fn for_four_seconds_after_a_slow_or_root_neither_lands_nor_shows() {
    let skills = skills();
    for (id, timer) in [(ICE_CRYSTAL, TIMER_SPEED_TIME), ("怪物/惊天龙鸣", TIMER_FIXUP)] {
        // Arrange: one that lasted to its end.
        let template = skills.get_by_id(id).expect("skill").clone();
        let hurt = template.levels[9].clone();
        let mut player = PlayerState { speed: 9, ..PlayerState::default() };
        apply_npc_skill_to_player(&mut player, &skills, &template, &hurt, 10);
        let lasts = player.effects.timers[timer];
        assert!(lasts > 0, "{id}");
        tick_player_effects(&mut player, &skills, lasts);

        // Act: hit at once and after every second.
        let mut seen = Vec::new();
        for _ in 0..=4 {
            apply_npc_skill_to_player(&mut player, &skills, &template, &hurt, 10);
            let icon = player.effects.received_skills.contains_key(id);
            seen.push((player.effects.timers[timer] > 0, icon));
            tick_player_effects(&mut player, &skills, 1);
        }

        // Assert
        let no = (false, false);
        assert_eq!(seen, [no, no, no, no, (true, true)], "{id}");
    }
}
