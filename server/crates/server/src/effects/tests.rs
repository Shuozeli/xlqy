use super::*;
use crate::skills::{SkillAttack, SkillCosts, SkillStatBonus, SkillTiming, SkillUnlock};
use std::collections::HashMap;
use std::path::Path;
use xlqy3_shared::models::SkillEntry;

#[test]
fn zero_item_use_cooldown_does_not_underflow_during_idle_effect_ticks() {
    // Arrange
    let mut player = PlayerState::default();
    let catalogue = SkillCatalogue::default();

    // Act
    tick_player_effects(&mut player, &catalogue, 30);

    // Assert
    assert_eq!(player.effects.item_use_cooldown, 0);
}

#[test]
fn reset_all_cooldowns_puts_the_casting_skill_back_on_its_full_interval() {
    // Arrange
    let mut cool_level = level(5);
    cool_level.timing.cooldown = 30;
    cool_level.effects.insert("cool".into(), 4);
    let cool = template("1", "测试/冷却重置", cool_level.clone());
    let catalogue = catalogue_with(cool.clone());
    let mut player = PlayerState::default();
    player.skills = vec![
        SkillEntry {
            skill_id: cool.id.clone(),
            name: cool.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        },
        SkillEntry {
            skill_id: "测试/其他".into(),
            name: "其他".into(),
            level: 1,
            exp: 0,
            cooldown_ticks: 25,
        },
    ]
    .into();

    // Act
    apply_player_skill(&mut player, &catalogue, &cool, &cool_level);

    // Assert
    assert_eq!(player.skills[0].cooldown_ticks, 30, "GameMain.cpp:2284");
    assert_eq!(player.skills[1].cooldown_ticks, 0);
    assert_eq!(player.effects.timers[TIMER_COOL], 4);
}

#[test]
fn level_transition_refill_matches_the_published_effective_maxima() {
    // Arrange
    let mut player = PlayerState {
        life: 1,
        life_max: 430,
        thew: 2,
        thew_max: 210,
        mana: 3,
        mana_max: 360,
        ..PlayerState::default()
    };
    let catalogue = SkillCatalogue::default();

    // Act
    let stats = refill_player_resources_to_effective_max(&mut player, &catalogue);

    // Assert
    assert_eq!(player.life, stats.life_max);
    assert_eq!(player.thew, stats.thew_max);
    assert_eq!(player.mana, stats.mana_max);
}

fn item_catalogue() -> crate::items::ItemCatalogue {
    crate::items::ItemCatalogue::load(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../data")
            .as_path(),
    )
    .expect("source item catalogue")
}

fn template(function: &str, id: &str, level: SkillLevel) -> SkillTemplate {
    SkillTemplate {
        id: id.into(),
        name: id.into(),
        description: String::new(),
        profession: "释家".into(),
        school: String::new(),
        func: function.into(),
        func_name: String::new(),
        kind: 0,
        target: String::new(),
        target_code: String::new(),
        wu_xing: "NONE".into(),
        req_profession: String::new(),
        max_level: 1,
        damage_cap: 0,
        damage_hits: 0,
        attack_range: 0,
        move_code: 0,
        move_type: String::new(),
        direction: 1,
        position: 0,
        follow: 0,
        cast_action: 0,
        appendable: 0,
        unlock: SkillUnlock::default(),
        runtime_base: SkillLevel::default(),
        levels: vec![level],
        anim_timing: crate::skills::SkillAnimationTiming::default(),
        semantic: crate::skills::SkillSemantic::default(),
    }
}

fn level(duration: u16) -> SkillLevel {
    SkillLevel {
        req_level: 0,
        fight_point_cost: 0,
        req_numen: 0,
        req_skill: String::new(),
        req_skill_level: 0,
        req_item: String::new(),
        percent: 0,
        wu_xing_code: 0,
        summon: 0,
        appendable: 0,
        costs: SkillCosts::default(),
        attack: None,
        defend: None,
        stat_bonus: SkillStatBonus::default(),
        timing: SkillTiming {
            duration,
            ..Default::default()
        },
        effects: HashMap::new(),
    }
}

fn catalogue_with(template: SkillTemplate) -> SkillCatalogue {
    let mut catalogue = SkillCatalogue::default();
    catalogue
        .by_name
        .insert(template.name.clone(), template.clone());
    catalogue.by_id.insert(template.id.clone(), template);
    catalogue
}

#[test]
fn source_merge_keeps_original_positive_and_negative_rules() {
    let mut current = 10;
    assert!(!merge_source_effect(&mut current, 9));
    assert_eq!(current, 10);
    assert!(merge_source_effect(&mut current, -4));
    assert_eq!(current, 6);
    assert!(merge_source_effect(&mut current, -10));
    assert_eq!(current, 0);
    let mut negative = -5;
    assert!(!merge_source_effect(&mut negative, -4));
    assert!(merge_source_effect(&mut negative, -7));
    assert_eq!(negative, -7);
    assert!(merge_source_effect(&mut negative, 20));
    assert_eq!(negative, -7);
}

#[test]
fn pet_food_ticks_the_equipped_live_pet_and_never_revives_it() {
    let skills = SkillCatalogue::default();
    let items = item_catalogue();
    let definition = items
        .definitions()
        .find(|definition| definition.kind.source_id == 8)
        .expect("source pet definition");
    let mut player = PlayerState::default();
    let mut pet = items.new_slot(&definition.name, 1).expect("pet item");
    let life_max = crate::crafting::source_pet_life_max(
        &pet,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );
    pet.pet_life = life_max - 5;
    player.inventory.equip[9] = Some(pet);
    player.effects.pet_food_total = 30;
    player.effects.pet_food_per_second = 10;

    let first = tick_player_effects_with_item_catalogue(&mut player, &skills, &items, 1);
    assert!(first.changed);
    assert!(first.inventory_changed);
    assert_eq!(
        player.inventory.equip[9].as_ref().unwrap().pet_life,
        life_max
    );
    assert_eq!(player.effects.pet_food_total, 20);

    player.inventory.equip[9].as_mut().unwrap().pet_life = 0;
    let second = tick_player_effects_with_item_catalogue(&mut player, &skills, &items, 1);
    assert!(!second.inventory_changed);
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_life, 0);
    assert_eq!(player.effects.pet_food_total, 10);
}

#[test]
fn a_pet_brings_mana_back_every_second() {
    // Arrange
    let mut player = PlayerState {
        mana: 10,
        mana_max: 200,
        ..PlayerState::default()
    };
    player.perks.mana_regen_pct = 2.0;

    // Act
    tick_player_effects(&mut player, &SkillCatalogue::default(), 3);

    // Assert
    assert_eq!(player.mana, 22);
}

#[test]
fn cool_effect_rearms_casting_skill_with_pet_cooldown_reduction() {
    // Arrange: 启娴仙子 (-10% cooldown) casting a "cool" reset skill with 100s CD.
    let mut cool = level(1);
    cool.timing.cooldown = 100;
    cool.effects.insert("cool".into(), 10);
    let template = template("1", "cool_reset", cool.clone());
    let catalogue = catalogue_with(template.clone());
    let mut player = PlayerState::default();
    player.perks.cooldown_reduce_pct = 10.0;
    player.skills.push(SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });

    // Act
    assert!(apply_player_skill(&mut player, &catalogue, &template, &cool));

    // Assert: re-armed at 90s instead of raw 100s.
    assert_eq!(player.skills[0].cooldown_ticks, 90);
}

#[test]
fn recover_ticks_before_expiry_and_caps_every_pool() {
    let mut recover = level(2);
    recover.stat_bonus.bonus_life = 8;
    recover.stat_bonus.bonus_thew = 7;
    recover.stat_bonus.bonus_mana = 6;
    let template = template("2", "recover", recover.clone());
    let catalogue = catalogue_with(template.clone());
    let mut player = PlayerState::default();
    player.life = 90;
    player.thew = 40;
    player.mana = 30;
    player.skills.push(SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });
    assert!(apply_player_skill(
        &mut player,
        &catalogue,
        &template,
        &recover
    ));
    let first = tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        (first.life_added, first.thew_added, first.mana_added),
        (8, 7, 6)
    );
    let second = tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!((player.life, player.thew, player.mana), (100, 50, 40));
    assert_eq!(second.life_added, 2);
    assert_eq!(player.effects.timers[TIMER_RECOVER], 0);
    assert_eq!(
        tick_player_effects(&mut player, &catalogue, 1).life_added,
        0
    );
}

#[test]
fn sitting_recovers_two_percent_of_each_maximum_plus_heart_method() {
    // Arrange: 2600 life, 1000 体力, 100 法力; 心法 adds 5 法力.
    let heart_method = [0, 0, 5];
    let max = [2600, 1000, 100];

    // Act
    let rate = super::sitting_recovery_rate(heart_method, max);

    // Assert
    assert_eq!(rate, [52, 20, 7]);
}

#[test]
fn sitting_recovers_at_least_one_point_of_a_tiny_pool() {
    // Arrange
    let max = [10, 0, 49];

    // Act
    let rate = super::sitting_recovery_rate([0; 3], max);

    // Assert
    assert_eq!(rate, [1, 1, 1]);
}

#[test]
fn sitting_tick_adds_stat_fifths_and_learned_heart_method_recovery() {
    let mut heart_level = level(0);
    heart_level.costs.life = 6;
    heart_level.costs.thew = 7;
    heart_level.costs.mana = 8;
    let heart = template("0", "冥思", heart_level);
    let catalogue = catalogue_with(heart.clone());
    let mut player = PlayerState {
        body: 24,
        strength: 19,
        soul: 14,
        life: 50,
        life_max: 100,
        thew: 20,
        thew_max: 50,
        mana: 10,
        mana_max: 40,
        entity_state: xlqy3_shared::models::EntityState::Sit,
        ..PlayerState::default()
    };
    player.skills.push(SkillEntry {
        skill_id: heart.id,
        name: heart.name,
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });

    let result = tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        (result.life_added, result.thew_added, result.mana_added),
        (8, 8, 9),
    );
    // 2% of 100/50/40 (at least 1) plus the 心法 6/7/8.
    assert_eq!((player.life, player.thew, player.mana), (58, 28, 19));

    player.entity_state = xlqy3_shared::models::EntityState::Stand;
    let result = tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        (result.life_added, result.thew_added, result.mana_added),
        (0, 0, 0),
    );
}

#[test]
fn trans_life_is_immediate_and_caps_the_recipient() {
    let mut transfer = level(0);
    transfer.stat_bonus.bonus_life = 80;
    transfer.effects.insert("trans_life".into(), 1);
    let template = template("2", "transfer", transfer.clone());
    let catalogue = catalogue_with(template.clone());
    let mut recipient = PlayerState::default();
    recipient.life = 35;

    assert!(apply_player_skill(
        &mut recipient,
        &catalogue,
        &template,
        &transfer,
    ));
    assert_eq!(recipient.life, recipient.life_max);
    assert_eq!(recipient.effects.timers[TIMER_RECOVER], 0);
    assert!(!apply_player_skill(
        &mut recipient,
        &catalogue,
        &template,
        &transfer,
    ));
}

#[test]
fn latest_recover_cast_replaces_rate_and_duration() {
    let mut first_level = level(5);
    first_level.stat_bonus.bonus_life = 20;
    let first = template("2", "first-recover", first_level.clone());
    let mut second_level = level(2);
    second_level.stat_bonus.bonus_life = 3;
    let second = template("2", "second-recover", second_level.clone());
    let mut catalogue = catalogue_with(first.clone());
    catalogue
        .by_name
        .insert(second.name.clone(), second.clone());
    catalogue.by_id.insert(second.id.clone(), second.clone());
    let mut player = PlayerState::default();
    player.life = 10;

    apply_player_skill(&mut player, &catalogue, &first, &first_level);
    apply_player_skill(&mut player, &catalogue, &second, &second_level);
    assert_eq!(player.effects.timers[TIMER_RECOVER], 2);
    assert_eq!(player.effects.values[VALUE_RECOVER_LIFE], 3);
    assert_eq!(
        tick_player_effects(&mut player, &catalogue, 1).life_added,
        3,
    );
}

#[test]
fn active_enhance_stacks_by_skill_and_expires_without_stat_drift() {
    let mut first_level = level(2);
    first_level.attack = Some(SkillAttack {
        phys: 20,
        ..Default::default()
    });
    first_level.stat_bonus.bonus_life = 30;
    let first = template("1", "first", first_level.clone());
    let mut second_level = level(1);
    second_level.attack = Some(SkillAttack {
        phys: 7,
        ..Default::default()
    });
    let second = template("1", "second", second_level.clone());
    let mut catalogue = catalogue_with(first.clone());
    catalogue
        .by_name
        .insert(second.name.clone(), second.clone());
    catalogue.by_id.insert(second.id.clone(), second.clone());
    let mut player = PlayerState::default();
    for template in [&first, &second] {
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });
    }
    apply_player_skill(&mut player, &catalogue, &first, &first_level);
    apply_player_skill(&mut player, &catalogue, &second, &second_level);
    let active = effective_player_stats(&player, &catalogue);
    assert_eq!(active.attack.physical, player.phys_atk + 27);
    assert_eq!(active.life_max, player.life_max + 30);
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        effective_player_stats(&player, &catalogue).attack.physical,
        player.phys_atk + 27
    );
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        effective_player_stats(&player, &catalogue).attack.physical,
        player.phys_atk + 20
    );
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(
        effective_player_stats(&player, &catalogue).attack.physical,
        player.phys_atk
    );
}

#[test]
fn passive_recalculation_is_assignment_based_across_every_runtime_boundary() {
    let mut passive_level_one = level(0);
    passive_level_one.attack = Some(SkillAttack {
        phys: 10,
        ..Default::default()
    });
    passive_level_one.defend = Some(SkillAttack {
        magic: 6,
        ..Default::default()
    });
    passive_level_one.stat_bonus.bonus_accuracy = 3;
    passive_level_one.stat_bonus.bonus_life = 20;
    passive_level_one.costs.life = 2;
    passive_level_one.costs.thew = 3;
    passive_level_one.costs.mana = 4;
    passive_level_one.effects.insert("super".into(), 2);
    let mut passive_level_two = passive_level_one.clone();
    passive_level_two.attack.as_mut().unwrap().phys = 25;
    passive_level_two.defend.as_mut().unwrap().magic = 11;
    passive_level_two.stat_bonus.bonus_accuracy = 8;
    passive_level_two.stat_bonus.bonus_life = 50;
    passive_level_two.effects.insert("super".into(), 4);
    let mut passive = template("0", "passive", passive_level_one);
    passive.max_level = 2;
    passive.levels.push(passive_level_two);

    let mut active_level = level(30);
    active_level.attack = Some(SkillAttack {
        phys: 7,
        ..Default::default()
    });
    active_level.stat_bonus.bonus_life = 5;
    active_level.effects.insert("super".into(), 9);
    let active = template("1", "active", active_level.clone());

    let mut catalogue = catalogue_with(passive.clone());
    catalogue
        .by_name
        .insert(active.name.clone(), active.clone());
    catalogue.by_id.insert(active.id.clone(), active.clone());

    let mut player = PlayerState::default();
    player.phys_atk = 100;
    player.magic_def = 40;
    player.accuracy = 20;
    player.life_max = 200;
    player.body = 10;
    player.strength = 15;
    player.soul = 20;
    player.skills = vec![
        SkillEntry {
            skill_id: passive.id.clone(),
            name: passive.name.clone(),
            level: 0,
            exp: 0,
            cooldown_ticks: 0,
        },
        SkillEntry {
            skill_id: active.id.clone(),
            name: active.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        },
    ]
    .into();

    let learned_but_untrained = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            learned_but_untrained.attack.physical,
            learned_but_untrained.defence.magical,
            learned_but_untrained.accuracy,
            learned_but_untrained.life_max,
            learned_but_untrained.critical_bonus,
        ),
        (100, 40, 20, 200, 0),
        "level-zero learning must not grant the catalogue's level-one row",
    );
    assert_eq!(
        source_sitting_recovery(&player, &catalogue),
        [2, 3, 4],
        "level-zero learning must not grant level-one meditation recovery",
    );

    player.skills[0].level = 1;
    let initial = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            initial.attack.physical,
            initial.defence.magical,
            initial.accuracy,
            initial.life_max,
            initial.critical_bonus,
        ),
        (110, 46, 23, 220, 2),
    );
    assert_eq!(source_sitting_recovery(&player, &catalogue), [4, 6, 8]);
    assert_eq!(
        effective_player_stats(&player, &catalogue),
        initial,
        "a repeated read must not feed a derived total into the next pass",
    );

    player.skills[0].level = 2;
    let upgraded = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            upgraded.attack.physical,
            upgraded.defence.magical,
            upgraded.accuracy,
            upgraded.life_max,
            upgraded.critical_bonus,
        ),
        (125, 51, 28, 250, 4),
        "upgrade replaces the selected level rather than retaining level one",
    );

    // An equipment/base rebuild replaces these checkpoints. The passive
    // contribution is then derived exactly once from the new base.
    player.phys_atk = 130;
    player.magic_def = 60;
    player.accuracy = 30;
    player.life_max = 240;
    let equipment_changed = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            equipment_changed.attack.physical,
            equipment_changed.defence.magical,
            equipment_changed.accuracy,
            equipment_changed.life_max,
        ),
        (155, 71, 38, 290),
    );

    assert!(apply_player_skill(
        &mut player,
        &catalogue,
        &active,
        &active_level,
    ));
    let active_stats = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            active_stats.attack.physical,
            active_stats.life_max,
            active_stats.critical_bonus,
        ),
        (162, 295, 13),
        "an active 会心 skill adds to, rather than replaces, the passive's 会心",
    );

    player.effects.values[VALUE_LOWER_ATTACK] = -12;
    player.effects.timers[TIMER_LOWER_ATTACK] = 10;
    clear_negative_effects(&mut player);
    assert_eq!(
        effective_player_stats(&player, &catalogue),
        active_stats,
        "dispel removes its transient slots without losing passive or active skill state",
    );

    player.map = "another-map".into();
    assert_eq!(
        effective_player_stats(&player, &catalogue),
        active_stats,
        "map movement does not duplicate or discard runtime skill state",
    );

    clear_player_effects_on_death(&mut player);
    assert_eq!(
        effective_player_stats(&player, &catalogue),
        active_stats,
        "death freezes beneficial active-skill lifetimes and retains passives",
    );

    clear_transient_effects(&mut player);
    let reconnected = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            reconnected.attack.physical,
            reconnected.defence.magical,
            reconnected.accuracy,
            reconnected.life_max,
            reconnected.critical_bonus,
        ),
        (155, 71, 38, 290, 4),
        "reconnect clears active effects but rebuilds durable passives",
    );
    player.life = 1_000;
    clamp_player_resources(&mut player, &catalogue);
    assert_eq!(player.life, 290);

    // `equipment::recalculate_player` stores the durable flag-adjusted
    // checkpoint. Recover its pre-flag value, add the passive, and then
    // apply the flag once, matching GetSpcState order.
    player.phys_atk = 260;
    player.magic_def = 120;
    player.life_max = 480;
    player.dander_max = 240;
    player.source_flags[crate::source_flags::DOUBLE_ATTACK] = 60;
    player.source_flags[crate::source_flags::DOUBLE_DEFENCE] = 60;
    player.source_flags[crate::source_flags::DOUBLE_LIFE] = 60;
    let flagged = effective_player_stats(&player, &catalogue);
    assert_eq!(
        (
            flagged.attack.physical,
            flagged.defence.magical,
            flagged.life_max,
            flagged.dander_max,
        ),
        (310, 142, 580, 290),
        "durable flags apply after passive stats and do not double rage",
    );
}

#[test]
fn active_enhance_omits_poison_and_a_later_zero_skill_keeps_critical() {
    let mut first_level = level(10);
    first_level.attack = Some(SkillAttack {
        poison: 99,
        ..Default::default()
    });
    first_level.effects.insert("super".into(), 12);
    let first = template("1", "critical-first", first_level.clone());
    let second_level = level(10);
    let second = template("1", "zero-second", second_level.clone());
    let mut catalogue = catalogue_with(first.clone());
    catalogue
        .by_name
        .insert(second.name.clone(), second.clone());
    catalogue.by_id.insert(second.id.clone(), second.clone());
    let mut player = PlayerState::default();
    player.poison_atk = 7;
    for template in [&first, &second] {
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });
    }

    apply_player_skill(&mut player, &catalogue, &first, &first_level);
    apply_player_skill(&mut player, &catalogue, &second, &second_level);
    let effective = effective_player_stats(&player, &catalogue);
    assert_eq!(effective.attack.poison, 7);
    assert_eq!(effective.critical_bonus, 12);
}

#[test]
fn source_speed_state_uses_resulting_speed_and_expires_without_drift() {
    let mut slow = level(2);
    slow.effects.insert("speed".into(), -2);
    let template = template("3", "slow", slow.clone());
    let catalogue = catalogue_with(template.clone());
    let mut player = PlayerState::default();
    player.speed = 4;

    assert!(apply_player_skill(
        &mut player,
        &catalogue,
        &template,
        &slow,
    ));
    assert_eq!(player.speed, 4);
    assert_eq!(player.effects.timers[TIMER_SPEED], 2);
    assert_eq!(effective_player_speed(&player), 2);
    assert_eq!(
        crate::movement::begin_run(&mut player, 2),
        crate::movement::RunStart::Started
    );
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(effective_player_speed(&player), 2);
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(effective_player_speed(&player), 4);
    assert_eq!(player.speed, 4);
}

/// A player and a monster attack that slows by 2 and roots, both for 2 s.
fn slowing_attack() -> (PlayerState, SkillCatalogue, SkillTemplate, SkillLevel) {
    let mut hit = level(2);
    hit.effects.insert("speed".into(), -2);
    hit.effects.insert("fixup".into(), 2);
    let template = template("3", "slow", hit.clone());
    let catalogue = catalogue_with(template.clone());
    let player = PlayerState {
        speed: 4,
        ..PlayerState::default()
    };
    (player, catalogue, template, hit)
}

#[test]
fn a_second_hit_neither_extends_nor_deepens_slow_and_root() {
    // Arrange
    let (mut player, catalogue, template, hit) = slowing_attack();
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
    tick_player_effects(&mut player, &catalogue, 1);

    // Act
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

    // Assert
    assert_eq!(effective_player_speed(&player), 2);
    assert_eq!(player.effects.timers[TIMER_SPEED_TIME], 1);
    assert_eq!(player.effects.timers[TIMER_FIXUP], 1);
}

fn monster() -> NpcInstance {
    NpcInstance {
        id: String::new(),
        spawn_id: String::new(),
        entity_kind: Default::default(),
        chr_file: String::new(),
        direction: 0,
        state: Default::default(),
        interaction: Default::default(),
        source_action: 0,
        anchor_x: 0,
        anchor_y: 0,
        has_anchor: false,
        home_x: 0,
        home_y: 0,
        provenance: Default::default(),
        template: Default::default(),
        element: WuXing::None,
        hp: 1,
        x: 0,
        y: 0,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        owner_name: String::new(),
        target_kind: Default::default(),
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

/// The pause is the players' alone: a monster can be slowed and rooted
/// again at once.
#[test]
fn a_monster_gets_no_immunity_after_a_slow_or_root() {
    // Arrange
    let (_, _, template, hit) = slowing_attack();
    let mut npc = monster();
    assert!(apply_npc_skill(&mut npc, &template, &hit));
    let first = npc.effects.clone();
    while npc.effects.timers[TIMER_SPEED_TIME] > 0 || npc.effects.timers[TIMER_FIXUP] > 0 {
        tick_npc_effects(&mut npc, 1);
    }

    // Act
    let again = apply_npc_skill(&mut npc, &template, &hit);

    // Assert
    assert!(again);
    assert_eq!(npc.effects.timers, first.timers);
    assert_eq!(npc.effects.slow_immunity, 0);
    assert_eq!(npc.effects.root_immunity, 0);
}

#[test]
fn hits_right_after_slow_and_root_ended_do_not_reapply_them() {
    // Arrange
    let (mut player, catalogue, template, hit) = slowing_attack();
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
    tick_player_effects(&mut player, &catalogue, 2);
    tick_player_effects(&mut player, &catalogue, 1);

    // Act
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

    // Assert
    assert_eq!(effective_player_speed(&player), 4);
    assert_eq!(player.effects.timers[TIMER_FIXUP], 0);
}

#[test]
fn slow_and_root_land_again_once_the_immunity_is_over() {
    // Arrange
    let (mut player, catalogue, template, hit) = slowing_attack();
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
    tick_player_effects(&mut player, &catalogue, 2);
    tick_player_effects(&mut player, &catalogue, CONTROL_IMMUNITY_SECONDS);

    // Act
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

    // Assert
    assert_eq!(effective_player_speed(&player), 2);
    assert_eq!(player.effects.timers[TIMER_FIXUP], 2);
}

#[test]
fn an_ended_speed_buff_grants_no_slow_immunity() {
    // Arrange
    let (mut player, catalogue, _, _) = slowing_attack();
    activate_player_speed(&mut player, 2, 1);

    // Act
    tick_player_effects(&mut player, &catalogue, 1);

    // Assert
    assert_eq!(player.effects.slow_immunity, 0);
}

#[test]
fn cleansing_slow_and_root_also_grants_the_immunity() {
    // Arrange
    let (mut player, catalogue, template, hit) = slowing_attack();
    apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

    // Act
    clear_negative_effects(&mut player);

    // Assert
    assert_eq!(player.effects.slow_immunity, CONTROL_IMMUNITY_SECONDS);
    assert_eq!(player.effects.root_immunity, CONTROL_IMMUNITY_SECONDS);
}

#[test]
fn wedding_outfit_forces_speed_two_over_mounts_and_speed_buffs() {
    // Arrange
    let mut player = PlayerState::default();
    player.speed = 6;
    player.effects.timers[TIMER_SPEED] = 8;
    player.effects.timers[TIMER_SPEED_TIME] = 10;
    player.cloth_appearance = 8 << 8;

    // Act
    let speed = effective_player_speed(&player);

    // Assert
    assert_eq!(speed, SOURCE_WEDDING_SPEED);
}

#[test]
fn ordinary_transform_outfits_keep_their_speed() {
    // Arrange
    let mut player = PlayerState::default();
    player.speed = 6;
    player.cloth_appearance = (7 << 8) | 0xff;

    // Act
    let speed = effective_player_speed(&player);

    // Assert
    assert_eq!(speed, 6);
}

#[test]
fn wu_turn_clears_at_the_source_post_decrement_one_boundary() {
    let mut turn = level(3);
    turn.effects.insert("attack_wu".into(), 1);
    let template = template("8", "turn", turn.clone());
    let catalogue = catalogue_with(template.clone());
    let mut player = PlayerState::default();
    player.wu_xing_atk = WuXing::Metal;
    player.skills.push(SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });

    apply_player_skill(&mut player, &catalogue, &template, &turn);
    assert_eq!(
        effective_player_stats(&player, &catalogue).attack_element,
        WuXing::Fire,
    );
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(player.effects.timers[TIMER_TURN_ATTACK_WU], 2);
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(player.effects.timers[TIMER_TURN_ATTACK_WU], 0);
    assert_eq!(
        effective_player_stats(&player, &catalogue).attack_element,
        WuXing::Metal,
    );
}

#[test]
fn weaker_lower_effect_does_not_refresh_the_stronger_timer() {
    let mut strong_level = level(5);
    strong_level.attack = Some(SkillAttack {
        phys: -30,
        ..Default::default()
    });
    let strong = template("6", "strong", strong_level.clone());
    let mut weak_level = level(9);
    weak_level.attack = Some(SkillAttack {
        phys: -20,
        ..Default::default()
    });
    let weak = template("6", "weak", weak_level.clone());
    let catalogue = catalogue_with(strong.clone());
    let mut player = PlayerState::default();

    apply_player_skill(&mut player, &catalogue, &strong, &strong_level);
    apply_player_skill(&mut player, &catalogue, &weak, &weak_level);
    assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], -30);
    assert_eq!(player.effects.timers[TIMER_LOWER_ATTACK], 5);
}

#[test]
fn self_area_non_damage_lower_skill_applies_positive_dodge_as_owned_status() {
    // Arrange
    let mut skill_level = level(600);
    skill_level.effects.insert("dodge".into(), 5);
    let mut skill = template("6", "释家/密宗/003", skill_level.clone());
    skill.target = "SELF_OR_CASTER_AREA".into();
    let catalogue = catalogue_with(skill.clone());
    let mut player = PlayerState::default();

    // Act
    let changed = apply_player_skill(&mut player, &catalogue, &skill, &skill_level);

    // Assert
    assert!(changed);
    assert_eq!(player.effects.values[VALUE_DODGE], 5);
    assert_eq!(player.effects.timers[TIMER_DODGE], 600);
    assert_eq!(player.effects.active_skills["释家/密宗/003"], 600);
}

#[test]
fn unchain_clears_source_state_range_but_preserves_shield_and_speed_slots() {
    let mut player = PlayerState::default();
    player.effects.timers[TIMER_SPEED] = 2;
    for timer in 1..player.effects.timers.len() {
        player.effects.timers[timer] = 9;
    }
    player.effects.values[VALUE_LOWER_ATTACK] = -20;
    player.effects.values[VALUE_MAGIC_DEFEND] = -30;
    player.effects.values[VALUE_ACCURACY] = -4;
    player.effects.values[VALUE_DODGE] = 6;
    player.effects.values[VALUE_SUCK] = 80;

    clear_negative_effects(&mut player);
    assert_eq!(player.effects.timers[TIMER_SPEED], 2);
    assert_eq!(player.effects.timers[TIMER_SUCK], 9);
    for timer in 1..player.effects.timers.len() {
        if timer != TIMER_SUCK {
            assert_eq!(player.effects.timers[timer], 0, "timer {timer}");
        }
    }
    assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], 0);
    assert_eq!(player.effects.values[VALUE_MAGIC_DEFEND], 0);
    assert_eq!(player.effects.values[VALUE_ACCURACY], 0);
    assert_eq!(player.effects.values[VALUE_DODGE], 6);
    assert_eq!(player.effects.values[VALUE_SUCK], 80);
}

#[test]
fn mana_then_thew_absorb_damage_before_life_and_rage_uses_full_hit() {
    let mut player = PlayerState::default();
    player.life = 80;
    player.mana = 20;
    player.thew = 15;
    player.dander = 0;
    player.effects.values[VALUE_MANA_LIFE] = 1;
    player.effects.values[VALUE_THEW_LIFE] = 1;
    let applied = apply_damage_to_player(&mut player, 50);
    assert_eq!(applied.mana_damage, 20);
    assert_eq!(applied.thew_damage, 15);
    assert_eq!(applied.life_damage, 15);
    assert_eq!(player.life, 65);
    assert_eq!(player.dander, 50);
}

#[test]
fn rebound_uses_post_hit_life_and_physical_recovery_caps_resources() {
    let catalogue = SkillCatalogue::default();
    let mut player = PlayerState::default();
    player.life = 70;
    player.mana_max = 100;
    player.mana = 90;
    player.effects.values[VALUE_REBOUND_ATTACK] = 25;
    player.effects.values[VALUE_REBOUND_MAGIC] = 40;
    player.effects.values[VALUE_SUCK_LIFE] = 40;
    player.effects.values[VALUE_SUCK_MANA] = 20;

    let physical = apply_on_hit_reaction(&mut player, &catalogue, 50, false);
    assert_eq!(
        physical,
        OnHitReaction {
            reflected_damage: 12,
            life_restored: 30,
            mana_restored: 10,
        }
    );
    assert_eq!((player.life, player.mana), (100, 100));

    player.life = 30;
    player.mana = 20;
    let magical = apply_on_hit_reaction(&mut player, &catalogue, 50, true);
    assert_eq!(magical.reflected_damage, 12);
    assert_eq!((magical.life_restored, magical.mana_restored), (0, 0));
    assert_eq!((player.life, player.mana), (30, 20));
}

#[test]
fn reconnect_clears_every_transient_effect_while_death_clears_bad_slots() {
    let mut player = PlayerState::default();
    player.effects.values[VALUE_LOWER_ATTACK] = -40;
    player.effects.values[VALUE_SUCK] = 80;
    player.effects.timers[TIMER_LOWER_ATTACK] = 30;
    player.effects.timers[TIMER_SUCK] = 20;
    player.effects.active_skills.insert("buff".into(), 10);
    clear_player_effects_on_death(&mut player);
    assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], 0);
    // The selected SendSpcDie path clears the shield timer but leaves the
    // server shield value; this source quirk is intentional.
    assert_eq!(player.effects.values[VALUE_SUCK], 80);
    assert_eq!(player.effects.timers[TIMER_SUCK], 0);
    assert_eq!(player.effects.active_skills["buff"], 10);
    player.life = 0;
    player.dead = true;
    let catalogue = SkillCatalogue::default();
    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(player.effects.active_skills["buff"], 10);
    clear_transient_effects(&mut player);
    assert_eq!(player.effects, RuntimeEffects::default());
}

#[test]
fn status_lists_preserve_first_activation_and_source_refresh_rules() {
    let mut effects = RuntimeEffects::default();
    assert!(activate_owned_skill(&mut effects, "owned/a", 8));
    assert!(activate_owned_skill(&mut effects, "owned/b", 4));
    assert!(activate_owned_skill(&mut effects, "owned/a", 12));
    assert_eq!(effects.active_skill_order, ["owned/a", "owned/b"]);
    assert_eq!(effects.active_skills["owned/a"], 12);

    assert!(record_received_skill(&mut effects, "received/a", 3, 9));
    assert!(record_received_skill(&mut effects, "received/b", 1, 7));
    assert!(!record_received_skill(&mut effects, "received/a", 2, 99));
    assert_eq!(effects.received_skill_order, ["received/a", "received/b"]);
    assert_eq!(effects.received_skills["received/a"].level, 3);
    assert_eq!(effects.received_skills["received/a"].remaining_seconds, 9);
    assert!(record_received_skill(&mut effects, "received/a", 4, 20));
    assert_eq!(effects.received_skill_order, ["received/a", "received/b"]);
    assert_eq!(effects.received_skills["received/a"].level, 4);
    assert_eq!(effects.received_skills["received/a"].remaining_seconds, 20);
}

#[test]
fn status_list_ticks_match_owned_and_received_windows_expiry_edges() {
    let source = template("4", "owned", level(1));
    let catalogue = catalogue_with(source);
    let mut player = PlayerState::default();
    player.skills.push(SkillEntry {
        skill_id: "owned".into(),
        name: "owned".into(),
        level: 1,
        ..SkillEntry::default()
    });
    activate_owned_skill(&mut player.effects, "owned", 1);
    record_received_skill(&mut player.effects, "received", 1, 2);

    tick_player_effects(&mut player, &catalogue, 1);
    assert_eq!(player.effects.active_skills["owned"], 0);
    assert_eq!(
        player.effects.received_skills["received"].remaining_seconds,
        1
    );
    tick_player_effects(&mut player, &catalogue, 1);
    assert!(!player.effects.active_skills.contains_key("owned"));
    assert!(!player.effects.received_skills.contains_key("received"));

    record_received_skill(&mut player.effects, "received/dead", 1, 1);
    player.dead = true;
    assert!(tick_player_effects(&mut player, &catalogue, 1).changed);
    assert!(!player.effects.received_skills.contains_key("received/dead"));
}

#[test]
fn npc_lower_duration_uses_source_ten_unit_rounding() {
    let mut lower = level(30);
    lower.attack = Some(SkillAttack {
        phys: -90,
        magic: -70,
        ..Default::default()
    });
    lower.defend = Some(SkillAttack {
        magic: -60,
        ..Default::default()
    });
    let template = template("6", "lower", lower.clone());
    let mut npc = monster();
    assert!(apply_npc_skill(&mut npc, &template, &lower));
    assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], -90);
    assert_eq!(npc.effects.timers[TIMER_LOWER_ATTACK], 40);
    assert_eq!(npc.effects.values[VALUE_MAGIC_ATTACK], 0);
    assert_eq!(npc.effects.values[VALUE_MAGIC_DEFEND], 0);
    assert_eq!(npc.effects.timers[TIMER_MAGIC_ATTACK], 0);
    assert_eq!(npc.effects.timers[TIMER_MAGIC_DEFEND], 0);
    tick_npc_effects(&mut npc, 39);
    assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], -90);
    tick_npc_effects(&mut npc, 1);
    assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], 0);
}

#[test]
fn a_buff_released_after_its_ready_delay_counts_from_cast_start() {
    // Arrange: 持续时间 60 s loaded at release after a 3 s 施法时间.
    let mut effects = RuntimeEffects::default();
    activate_owned_skill(&mut effects, "道家/测试/001", 60);

    // Act.
    let aged = age_owned_skill_from_cast_start(&mut effects, "道家/测试/001", 60, 3);

    // Assert: m_LastTimer = m_Last at cast (GameMain.cpp:1911-1912) has
    // already run down through the ready phase.
    assert!(aged);
    assert_eq!(effects.active_skills["道家/测试/001"], 57);
}

fn source_catalogue() -> SkillCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    SkillCatalogue::load_required(&data).expect("required catalogue")
}

fn learned(template: &SkillTemplate, level: u8) -> SkillEntry {
    SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level,
        exp: 0,
        cooldown_ticks: 0,
    }
}

/// Every BASIC skill of `profession`, sorted by id like a new
/// character's list, with `focus` at `focus_level` and the rest at 1.
fn profession_passives(
    catalogue: &SkillCatalogue,
    profession: &str,
    focus: &str,
    focus_level: u8,
) -> Vec<SkillEntry> {
    let mut passives: Vec<&SkillTemplate> = catalogue
        .by_id
        .values()
        .filter(|template| {
            template.profession == profession
                && source_skill_function(template) == Some(SourceSkillFunction::Passive)
        })
        .collect();
    passives.sort_by(|a, b| a.id.cmp(&b.id));
    passives
        .into_iter()
        .map(|template| {
            let level = if template.id == focus { focus_level } else { 1 };
            learned(template, level)
        })
        .collect()
}

// Original 会心 per level 1..=10 (Skill/<id>.txt [1]..[10]). 圣地诀 [10]
// reads `会心=` (empty, i.e. 0) in the source; data restores the linear 10.
const CRITICAL_PASSIVES: [(&str, &str, &str, [i32; 10]); 3] = [
    (
        "道家/剑术/002",
        "圣地诀",
        "道家",
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    ),
    (
        "释家/武道/007",
        "梵圣真意",
        "释家",
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    ),
    (
        "儒家/电系/004",
        "大衍天雷",
        "儒家",
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    ),
];

#[test]
fn critical_passives_grant_their_source_value_at_every_level() {
    for (id, name, _, expected) in CRITICAL_PASSIVES {
        // Arrange
        let catalogue = source_catalogue();
        let template = catalogue.get_by_id(id).expect(name).clone();
        assert_eq!(template.name, name);
        assert_eq!(usize::from(template.max_level), expected.len());

        for level in 0..=template.max_level {
            let player = PlayerState {
                skills: vec![learned(&template, level)].into(),
                ..PlayerState::default()
            };

            // Act
            let stats = effective_player_stats(&player, &catalogue);

            // Assert
            let want = if level == 0 {
                0
            } else {
                expected[usize::from(level - 1)]
            };
            assert_eq!(stats.critical_bonus, want, "{name} level {level}");
        }
    }
}

#[test]
fn critical_passives_survive_later_basic_skills_without_critical() {
    // Arrange: the whole class passive list, where later ids such as
    // 灵水诀 / 本命真源 / the 禅宗 passives carry no 会心 row. 大衍天雷 is
    // the last 儒家 passive; there an active later ENHANCE (偷天换日)
    // without 会心 used to reset it.
    let catalogue = source_catalogue();
    for (id, name, profession, expected) in CRITICAL_PASSIVES {
        for level in 1..=10u8 {
            let mut player = PlayerState {
                skills: profession_passives(&catalogue, profession, id, level).into(),
                ..PlayerState::default()
            };
            if player.skills.last().map(|skill| skill.skill_id.as_str()) == Some(id) {
                let enhance = catalogue.get_by_id("儒家/电系/005").expect("偷天换日");
                assert_eq!(effect(&enhance.levels[0], "super"), 0);
                player.skills.push(learned(enhance, 1));
                activate_owned_skill(&mut player.effects, &enhance.id, 60);
            }
            assert!(player.skills.len() > 1, "{profession} has several passives");
            assert_ne!(
                player.skills.last().map(|skill| skill.skill_id.as_str()),
                Some(id),
                "a zero-会心 skill must follow {name}",
            );

            // Act
            let stats = effective_player_stats(&player, &catalogue);

            // Assert
            assert_eq!(
                stats.critical_bonus,
                expected[usize::from(level - 1)],
                "{name} level {level} with every {profession} passive learned",
            );
        }
    }
}

#[test]
fn bodhi_qi_passive_raises_accuracy_at_every_level() {
    // Arrange: 菩提一气 命中率 per level 1..=10 in the source.
    let catalogue = source_catalogue();
    let template = catalogue
        .get_by_id("释家/武道/006")
        .expect("菩提一气")
        .clone();
    assert_eq!(template.name, "菩提一气");
    let base = PlayerState {
        accuracy: 40,
        ..PlayerState::default()
    };

    for level in 0..=template.max_level {
        let player = PlayerState {
            skills: vec![learned(&template, level)].into(),
            ..base.clone()
        };

        // Act
        let stats = effective_player_stats(&player, &catalogue);

        // Assert
        assert_eq!(
            stats.accuracy,
            40 + i32::from(level),
            "菩提一气 level {level}"
        );
    }
}
