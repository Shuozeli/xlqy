use super::snapshot;
use crate::effects::{
    apply_npc_skill_to_player, apply_player_skill, effective_player_speed, tick_player_effects,
    TIMER_FIXUP, TIMER_SPEED_TIME,
};
use crate::skills::{SkillAttack, SkillCatalogue, SkillLevel, SkillTemplate, SkillTiming};
use xlqy3_shared::models::{PlayerState, SkillEntry, StatusEffectKind};

fn template(id: &str, name: &str, func: &str, levels: Vec<SkillLevel>) -> SkillTemplate {
    SkillTemplate {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        profession: String::new(),
        school: String::new(),
        func: func.into(),
        func_name: String::new(),
        kind: 0,
        target: String::new(),
        target_code: String::new(),
        wu_xing: "NONE".into(),
        req_profession: String::new(),
        max_level: 10,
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
        unlock: Default::default(),
        runtime_base: SkillLevel::default(),
        levels,
        anim_timing: Default::default(),
        semantic: Default::default(),
    }
}

fn level(duration: u16, effects: &[(&str, i32)]) -> SkillLevel {
    SkillLevel {
        timing: SkillTiming {
            duration,
            ..Default::default()
        },
        effects: effects
            .iter()
            .map(|(key, value)| (key.to_string(), *value))
            .collect(),
        ..Default::default()
    }
}

fn catalogue(templates: &[&SkillTemplate]) -> SkillCatalogue {
    let mut catalogue = SkillCatalogue::default();
    for template in templates {
        catalogue
            .by_id
            .insert(template.id.clone(), (*template).clone());
    }
    catalogue
}

fn player() -> PlayerState {
    PlayerState {
        derived: xlqy3_shared::models::DerivedStats {
            speed: 5,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn level_one(template: &SkillTemplate) -> SkillLevel {
    template.levels[0].clone()
}

fn monster_slow() -> SkillTemplate {
    template(
        "怪物/寒冰掌",
        "寒冰掌",
        "3",
        vec![level(5, &[("speed", -2)]), level(5, &[("speed", -2)])],
    )
}

#[test]
fn self_cast_enhance_buff_projects_a_self_entry_with_its_duration_and_hint() {
    // Arrange
    let buff = template(
        "道家/符术/003",
        "乾坤符",
        "1",
        vec![SkillLevel {
            defend: Some(SkillAttack {
                phys: 12,
                ..Default::default()
            }),
            ..level(30, &[])
        }],
    );
    let skills = catalogue(&[&buff]);
    let mut player = player();
    player.skills.push(SkillEntry {
        skill_id: buff.id.clone(),
        name: buff.name.clone(),
        level: 1,
        ..SkillEntry::default()
    });
    apply_player_skill(&mut player, &skills, &buff, &level_one(&buff));

    // Act
    let strip = snapshot(&player, &skills);

    // Assert
    assert_eq!(strip.len(), 1);
    assert_eq!(strip[0].kind, StatusEffectKind::SelfSkill);
    assert_eq!(strip[0].effect_id, "道家/符术/003");
    assert_eq!(strip[0].remaining_seconds, 30);
    assert_eq!(strip[0].hint, ["乾坤符", "等级 1/10", "增加物防 12"]);
}

#[test]
fn monster_slow_magic_slows_the_player_and_projects_a_received_entry() {
    // Arrange
    let slow = monster_slow();
    let skills = catalogue(&[&slow]);
    let mut player = player();

    // Act
    let changed = apply_npc_skill_to_player(&mut player, &skills, &slow, &level_one(&slow), 2);

    // Assert
    assert!(changed);
    assert_eq!(effective_player_speed(&player), 3);
    assert_eq!(player.effects.timers[TIMER_SPEED_TIME], 5);
    let strip = snapshot(&player, &skills);
    assert_eq!(strip.len(), 1);
    assert_eq!(strip[0].kind, StatusEffectKind::ReceivedSkill);
    assert_eq!(strip[0].level, 2);
    assert_eq!(strip[0].remaining_seconds, 5);
    assert_eq!(strip[0].hint, ["寒冰掌", "等级 2/10", "减速 2"]);
}

#[test]
fn monster_fixup_magic_roots_the_player_for_its_source_seconds() {
    // Arrange
    let root = template(
        "怪物/缚身咒",
        "缚身咒",
        "3",
        vec![level(0, &[("fixup", 3)])],
    );
    let skills = catalogue(&[&root]);
    let mut player = player();

    // Act
    apply_npc_skill_to_player(&mut player, &skills, &root, &level_one(&root), 1);

    // Assert
    assert_eq!(player.effects.timers[TIMER_FIXUP], 3);
    assert_eq!(
        snapshot(&player, &skills)[0].hint,
        ["缚身咒", "等级 1/10", "定身"]
    );
}

#[test]
fn received_entry_is_removed_when_its_countdown_expires() {
    // Arrange
    let slow = monster_slow();
    let skills = catalogue(&[&slow]);
    let mut player = player();
    apply_npc_skill_to_player(&mut player, &skills, &slow, &level_one(&slow), 1);

    // Act
    tick_player_effects(&mut player, &skills, 5);

    // Assert
    assert!(snapshot(&player, &skills).is_empty());
    assert_eq!(effective_player_speed(&player), 5);
}

#[test]
fn monster_non_attack_magic_is_not_a_received_effect() {
    // Arrange
    let heal = template("怪物/回春", "回春", "2", vec![level(9, &[])]);
    let skills = catalogue(&[&heal]);
    let mut player = player();

    // Act
    let changed = apply_npc_skill_to_player(&mut player, &skills, &heal, &level_one(&heal), 1);

    // Assert
    assert!(!changed);
    assert!(snapshot(&player, &skills).is_empty());
}

#[test]
fn strip_orders_self_oldest_first_then_received_newest_first_then_system() {
    // Arrange
    let skills = SkillCatalogue::default();
    let mut player = player();
    crate::effects::activate_owned_skill(&mut player.effects, "self/old", 9);
    crate::effects::activate_owned_skill(&mut player.effects, "self/new", 8);
    crate::effects::record_received_skill(&mut player.effects, "recv/old", 1, 7);
    crate::effects::record_received_skill(&mut player.effects, "recv/new", 1, 6);
    player.clocks.source_flags[crate::source_flags::DOUBLE_EXP] = 3600;

    // Act
    let ids = snapshot(&player, &skills)
        .into_iter()
        .map(|effect| (effect.effect_id, effect.hint))
        .collect::<Vec<_>>();

    // Assert
    let order = ids.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            "self/old",
            "self/new",
            "recv/new",
            "recv/old",
            "source-flag/0"
        ]
    );
    assert_eq!(ids[4].1, ["双倍经验"]);
}

#[test]
fn attack_hint_stops_before_the_shared_attribute_rows() {
    // Arrange
    let attack = template(
        "怪物/重击",
        "重击",
        "3",
        vec![SkillLevel {
            attack: Some(SkillAttack {
                phys: 40,
                ..Default::default()
            }),
            ..level(0, &[("faint", 2)])
        }],
    );

    // Act
    let lines = super::hint::lines(&attack, 1, attack.levels.first());

    // Assert
    assert_eq!(lines, ["重击", "等级 1/10", "眩晕"]);
}
