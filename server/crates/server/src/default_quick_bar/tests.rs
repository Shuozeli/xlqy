use super::{DefaultQuickBar, PATH};
use crate::skills::SkillCatalogue;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{PlayerState, Profession, SkillEntry};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn catalogue() -> SkillCatalogue {
    SkillCatalogue::load_required(&data_dir()).expect("production skill catalogue")
}

fn declaration() -> String {
    std::fs::read_to_string(data_dir().join(PATH)).expect("read declaration")
}

fn parse_error(raw: &str) -> String {
    format!(
        "{:#}",
        DefaultQuickBar::parse(raw, &catalogue()).unwrap_err()
    )
}

fn learned(skills: &SkillCatalogue, ids: &[String], level: u8) -> Vec<SkillEntry> {
    ids.iter()
        .filter(|id| !id.is_empty())
        .map(|id| SkillEntry {
            skill_id: id.clone(),
            name: skills.get_by_id(id).unwrap().name.clone(),
            level,
            exp: 0,
            cooldown_ticks: 0,
        })
        .collect()
}

#[test]
fn production_declaration_loads_a_row_for_each_profession() {
    // Arrange
    let skills = catalogue();

    // Act
    let bar = &skills.default_quick_bar;

    // Assert
    for profession in [
        Profession::Buddhist,
        Profession::Taoist,
        Profession::Scholar,
    ] {
        let row = bar.row(profession).expect("profession row");
        assert!(row.iter().all(|id| !id.is_empty()));
        assert_eq!(row[9], "生活/捕捉");
    }
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let raw = declaration().replace("\"schema_version\": 1", "\"schema_version\": 2");

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("unsupported default quick bar"), "{error}");
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange
    let raw = declaration().replacen("\"key\": \"F1\",", "\"key\": \"F1\", \"hotkey\": 1,", 1);

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn unknown_profession_is_rejected() {
    // Arrange
    let raw = declaration().replacen("\"profession\": \"释家\"", "\"profession\": \"佛家\"", 1);

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("unknown profession 佛家"), "{error}");
}

#[test]
fn unknown_skill_is_rejected() {
    // Arrange
    let raw = declaration().replacen("释家/密宗/006", "释家/密宗/099", 1);

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("unknown skill 释家/密宗/099"), "{error}");
}

#[test]
fn mismatched_display_name_is_rejected() {
    // Arrange
    let raw = declaration().replacen("鸠摩罗什刃", "灵台幻火", 1);

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("not 灵台幻火"), "{error}");
}

#[test]
fn another_professions_skill_is_rejected() {
    // Arrange
    let raw = declaration().replacen(
        "\"skill_id\": \"释家/密宗/006\", \"name\": \"鸠摩罗什刃\"",
        "\"skill_id\": \"儒家/火系/001\", \"name\": \"灵台幻火\"",
        1,
    );

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("belongs to 儒家"), "{error}");
}

#[test]
fn passive_skill_is_rejected() {
    // Arrange: 儒家/火系/003 雪养天颜 is a source BASIC (passive) skill.
    let raw = declaration().replacen(
        "\"skill_id\": \"儒家/火系/011\", \"name\": \"烽火无尽\"",
        "\"skill_id\": \"儒家/火系/003\", \"name\": \"雪养天颜\"",
        1,
    );

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("passive-skill-not-castable"), "{error}");
}

#[test]
fn life_skill_is_rejected() {
    // Arrange
    let raw = declaration().replacen(
        "\"skill_id\": \"生活/捕捉\", \"name\": \"捕捉宠物\"",
        "\"skill_id\": \"生活/采集\", \"name\": \"摘取\"",
        1,
    );

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("life-skill-requires-operation"), "{error}");
}

#[test]
fn duplicate_skill_is_rejected() {
    // Arrange
    let raw = declaration().replacen(
        "\"skill_id\": \"释家/禅宗/006\", \"name\": \"变易法空刃\"",
        "\"skill_id\": \"释家/密宗/006\", \"name\": \"鸠摩罗什刃\"",
        1,
    );

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("places 释家/密宗/006 twice"), "{error}");
}

#[test]
fn misordered_key_is_rejected() {
    // Arrange
    let raw = declaration().replacen("\"key\": \"F2\"", "\"key\": \"F3\"", 1);

    // Act
    let error = parse_error(&raw);

    // Assert
    assert!(error.contains("expected F2"), "{error}");
}

#[test]
fn only_unheld_skills_leave_their_slots_empty() {
    // Arrange: a level-1 Taoist holds everything on the row except 天降怒雷
    // (F3); 万仞穿心 (F1) is gated far above level 1 and held at rank 0.
    let skills = catalogue();
    let row = skills
        .default_quick_bar
        .row(Profession::Taoist)
        .unwrap()
        .clone();
    let mut player = PlayerState {
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Taoist,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 1,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.skills = learned(&skills, &row, 1);
    player.skills.retain(|entry| entry.skill_id != row[2]);
    player
        .skills
        .iter_mut()
        .find(|e| e.skill_id == row[0])
        .unwrap()
        .level = 0;

    // Act
    let filled = skills
        .default_quick_bar
        .fill_new_character(&mut player, &skills)
        .unwrap();

    // Assert: only the unheld F3 stays empty; the rank-0 F1 is placed.
    assert_eq!(filled, 9);
    for (slot, id) in player.quick_skill_ids.iter().enumerate() {
        if slot == 2 {
            assert!(id.is_empty(), "F3 should stay empty");
        } else {
            assert_eq!(id, &row[slot]);
        }
    }
}

#[test]
fn a_bar_that_already_holds_a_skill_is_never_overwritten() {
    // Arrange
    let skills = catalogue();
    let row = skills
        .default_quick_bar
        .row(Profession::Scholar)
        .unwrap()
        .clone();
    let mut player = PlayerState {
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Scholar,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.skills = learned(&skills, &row, 1);
    player.quick_skill_ids[5] = row[0].clone();
    let before = player.quick_skill_ids.clone();

    // Act
    let result = skills
        .default_quick_bar
        .fill_new_character(&mut player, &skills);

    // Assert
    assert!(result.is_err());
    assert_eq!(player.quick_skill_ids, before);
}
