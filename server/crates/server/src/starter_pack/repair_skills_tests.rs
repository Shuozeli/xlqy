//! `--repair-skills` against a temporary SQLite save store.

use super::{run_with, Options};
use crate::{db, skills::SkillCatalogue};
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{AscClass, PlayerState};

const DRY_RUN: Options = Options {
    dry_run: true,
    restore_fight_points: false,
};

struct Saves {
    directory: PathBuf,
    url: String,
}

impl Saves {
    fn new() -> Self {
        let directory =
            std::env::temp_dir().join(format!("xlqy3-repair-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let url = format!("sqlite:{}", directory.join("save.sqlite3").display());
        db::init_schema(&url).expect("schema");
        Self { directory, url }
    }

    fn record(&self, name: &str) -> db::LoadedPlayer {
        db::load_player_record(&self.url, "账号", name)
            .expect("load")
            .expect("character exists")
    }
}

impl Drop for Saves {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn catalogue() -> SkillCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    SkillCatalogue::load_required(&data).expect("skills")
}

/// A 二飞 道家 at 50 holding every skill.
fn complete(skills: &SkillCatalogue, name: &str) -> PlayerState {
    let mut player = db::build_source_character(&db::SourceCharacterCreationSpec {
        name: name.into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 2,
        spawn_index: 0,
    })
    .expect("source constructor");
    player.level = 50;
    player.asc_class = AscClass::Second;
    player.fight_pts = 12;
    player.live_pts = 70;
    crate::starter_pack::skills::grant_stage(&mut player, skills);
    player
}

/// The same character as an earlier 转职 left it.
fn without_combat_skills(skills: &SkillCatalogue, name: &str) -> PlayerState {
    let mut player = complete(skills, name);
    player
        .skills
        .retain(|entry| entry.skill_id.starts_with("生活"));
    player.fight_pts = 60;
    player
}

/// Two characters: 转职过 needs the repair, 正常 does not.
fn saves(skills: &SkillCatalogue) -> Saves {
    let saves = Saves::new();
    for player in [
        without_combat_skills(skills, "转职过"),
        complete(skills, "正常"),
    ] {
        db::save_player(&saves.url, "账号", &player).expect("save");
    }
    saves
}

#[test]
fn the_batch_repairs_only_the_characters_that_need_it_and_only_once() {
    // Arrange
    let skills = catalogue();
    let saves = saves(&skills);
    let untouched = saves.record("正常").revision;

    // Act
    let first = run_with(&skills, &saves.url, Options::default()).expect("repair");
    let second = run_with(&skills, &saves.url, Options::default()).expect("repair again");

    // Assert
    assert_eq!((first.checked, first.repaired, first.refused), (2, 1, 0));
    assert_eq!((second.checked, second.repaired), (2, 0));
    assert_eq!(saves.record("正常").revision, untouched);
    let repaired = saves.record("转职过").player;
    let expected = complete(&skills, "对照");
    assert_eq!(repaired.skills.len(), expected.skills.len());
    assert!(repaired.skills.iter().all(|entry| entry.level >= 1));
    assert_eq!(repaired.fight_pts, 60);
}

#[test]
fn a_dry_run_reports_the_same_and_writes_nothing() {
    // Arrange
    let skills = catalogue();
    let saves = saves(&skills);
    let before = saves.record("转职过").revision;

    // Act
    let summary = run_with(&skills, &saves.url, DRY_RUN).expect("dry run");

    // Assert
    assert_eq!((summary.checked, summary.repaired), (2, 1));
    assert!(summary.render().contains("DRY RUN"));
    let after = saves.record("转职过");
    assert_eq!(after.revision, before);
    assert!(after
        .player
        .skills
        .iter()
        .all(|entry| entry.skill_id.starts_with("生活")));
}

#[test]
fn missing_points_are_given_back_only_on_request_and_only_once() {
    // Arrange: 正常 holds every skill at rank 1 and 12 of its 60 points.
    let skills = catalogue();
    let saves = Saves::new();
    let mut full = complete(&skills, "足额");
    full.fight_pts = 60;
    for player in [complete(&skills, "正常"), full] {
        db::save_player(&saves.url, "账号", &player).expect("save");
    }
    run_with(&skills, &saves.url, Options::default()).expect("login repairs");
    let kept = saves.record("正常").player.fight_pts;
    let untouched = saves.record("足额").revision;
    let restore = Options {
        dry_run: false,
        restore_fight_points: true,
    };

    // Act
    let first = run_with(&skills, &saves.url, restore).expect("restore");
    let second = run_with(&skills, &saves.url, restore).expect("restore again");

    // Assert
    assert_eq!(kept, 12);
    assert_eq!((first.repaired, first.restored_points), (1, 48));
    assert_eq!((second.repaired, second.restored_points), (0, 0));
    assert_eq!(saves.record("正常").player.fight_pts, 60);
    assert_eq!(saves.record("足额").revision, untouched);
}
