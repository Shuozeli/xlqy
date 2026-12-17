//! The rule matrix of the default attack skills on the production skill data.
use super::{load, needed, Moment};
use crate::skills::SkillCatalogue;
use std::path::Path;
use xlqy3_shared::models::{
    PlayerState, Profession, SkillEntry, StoredAssistantActivityKind as Kind,
    StoredAssistantSkillSlot,
};

const START: Moment = Moment::Start {
    has_living_companions: false,
};
const PROFESSIONS: [Profession; 3] = [
    Profession::Buddhist,
    Profession::Scholar,
    Profession::Taoist,
];

fn catalogue() -> SkillCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    SkillCatalogue::load_required(&data).expect("production skill catalogue")
}

fn entry(skills: &SkillCatalogue, id: &str, level: u8) -> SkillEntry {
    SkillEntry {
        skill_id: id.to_owned(),
        name: skills.get_by_id(id).expect("skill").name.clone(),
        level,
        exp: 0,
        cooldown_ticks: 0,
    }
}

/// A character with large pools who learned the whole default bar at rank 1,
/// with the settings of a new character and an empty bar.
fn character(skills: &SkillCatalogue, profession: Profession) -> PlayerState {
    let defaults = skills.default_quick_bar.row(profession).expect("defaults");
    let mut player = PlayerState {
        profession,
        life_max: 10_000,
        mana_max: 10_000,
        thew_max: 10_000,
        dander_max: 10_000,
        skills: defaults.iter().map(|id| entry(skills, id, 1)).collect(),
        ..Default::default()
    };
    player.assistant_profile.config = crate::db::source_assistant_config();
    player
}

fn on_default_bar(skills: &SkillCatalogue, profession: Profession) -> PlayerState {
    let mut player = character(skills, profession);
    skills
        .default_quick_bar
        .fill_new_character(&mut player, skills)
        .expect("default bar");
    player
}

/// Skills behind the attack rows which are switched on.
fn attacks(player: &PlayerState) -> Vec<&str> {
    player
        .assistant_profile
        .config
        .attack_skills
        .iter()
        .filter(|row| !row.disabled)
        .filter_map(|row| row.quick_slot)
        .map(|key| player.quick_skill_ids[usize::from(key)].as_str())
        .collect()
}

fn only_activity(player: &mut PlayerState, kind: Kind) {
    for activity in &mut player.assistant_profile.config.activities {
        activity.enabled = activity.kind == kind;
    }
}

fn switch_attacks_off(player: &mut PlayerState) {
    for row in &mut player.assistant_profile.config.attack_skills {
        row.disabled = true;
    }
}

#[test]
fn an_empty_bar_gets_the_whole_default_bar_single_target_attacks_first() {
    let expected = [
        [
            "释家/密宗/006",
            "释家/禅宗/006",
            "释家/武道/005",
            "释家/武道/008",
            "释家/武道/010",
            "释家/禅宗/008",
        ],
        [
            "儒家/火系/011",
            "儒家/火系/010",
            "儒家/火系/002",
            "儒家/火系/013",
            "儒家/冰系/006",
            "儒家/冰系/013",
        ],
        [
            "道家/剑术/006",
            "道家/剑术/001",
            "道家/符术/001",
            "道家/剑术/015",
            "道家/咒术/013",
            "道家/咒术/005",
        ],
    ];
    let skills = catalogue();
    for (profession, expected) in PROFESSIONS.into_iter().zip(expected) {
        // Arrange: the state 转职 leaves behind.
        let mut player = character(&skills, profession);

        // Act
        let loaded = load(&mut player, &skills, START).expect("defaults loaded");

        // Assert
        assert_eq!(attacks(&player), expected, "{profession:?}");
        assert_eq!(loaded.skill_names.len(), 6);
        assert_eq!(
            Some(&player.quick_skill_ids),
            skills.default_quick_bar.row(profession)
        );
        crate::assistant::Config::try_from(&player.assistant_profile.config)
            .expect("a runnable configuration");
        assert!(!needed(&player, &skills, START), "nothing left to load");
    }
}

#[test]
fn rewritten_rows_bump_the_configuration_revision_once() {
    // Arrange
    let skills = catalogue();
    let mut player = character(&skills, Profession::Taoist);
    let before = player.assistant_profile.config_revision;

    // Act
    let first = load(&mut player, &skills, START);
    let second = load(&mut player, &skills, START);

    // Assert
    assert!(first.is_some_and(|loaded| loaded.config_changed));
    assert_eq!(second, None);
    assert_eq!(player.assistant_profile.config_revision, before + 1);
}

#[test]
fn skills_that_cannot_be_cast_are_replaced() {
    let skills = catalogue();
    let unusable: [(&str, &dyn Fn(&mut PlayerState)); 4] = [
        ("not learned", &|player| {
            player
                .skills
                .retain(|held| held.skill_id != "道家/剑术/015");
        }),
        ("rank 0", &|player| {
            for held in player.skills.iter_mut() {
                if held.skill_id == "道家/剑术/015" {
                    held.level = 0;
                }
            }
        }),
        ("another profession", &|player| {
            let other = entry(&catalogue(), "释家/密宗/006", 3);
            player.skills.push(other);
            player.quick_skill_ids[0] = "释家/密宗/006".into();
        }),
        ("a buff", &|player| {
            player.quick_skill_ids[0] = player.quick_skill_ids[6].clone();
            player.quick_skill_ids[6].clear();
        }),
    ];
    for (case, spoil) in unusable {
        // Arrange: one attack row, on F1.
        let mut player = on_default_bar(&skills, Profession::Taoist);
        player.assistant_profile.config.attack_skills.truncate(1);
        spoil(&mut player);

        // Act
        let loaded = load(&mut player, &skills, START);

        // Assert
        assert!(loaded.is_some(), "{case}");
        assert_eq!(
            attacks(&player)[..3],
            ["道家/剑术/006", "道家/剑术/001", "道家/符术/001"],
            "{case}"
        );
    }
}

#[test]
fn a_configuration_with_one_usable_attack_is_never_changed() {
    // Arrange: one area attack on F3, every other row dead or off.
    let skills = catalogue();
    let mut player = on_default_bar(&skills, Profession::Scholar);
    for key in [0, 1, 3, 4, 5] {
        player.quick_skill_ids[key].clear();
    }
    player.assistant_profile.config.attack_skills[1].disabled = true;
    let before = player.clone();

    // Act
    let loaded = [START, Moment::Running].map(|moment| load(&mut player, &skills, moment));

    // Assert
    assert_eq!(loaded, [None, None]);
    assert_eq!(player.quick_skill_ids, before.quick_skill_ids);
    assert_eq!(player.assistant_profile, before.assistant_profile);
}

#[test]
fn rows_all_off_are_filled_at_the_next_start_only() {
    // Arrange
    let skills = catalogue();
    let mut player = on_default_bar(&skills, Profession::Buddhist);
    switch_attacks_off(&mut player);

    // Act
    let running = load(&mut player, &skills, Moment::Running);
    let start = load(&mut player, &skills, START);

    // Assert
    assert_eq!(running, None);
    assert!(start.is_some());
    assert_eq!(attacks(&player).len(), 6);
}

#[test]
fn modes_without_an_attack_are_respected() {
    let skills = catalogue();
    let modes: [(&str, Moment, &dyn Fn(&mut PlayerState)); 5] = [
        ("pickup only", START, &|player| {
            only_activity(player, Kind::Pickup)
        }),
        ("gathering with every attack off", START, &|player| {
            only_activity(player, Kind::Gather);
            switch_attacks_off(player);
        }),
        ("mining with every attack off", START, &|player| {
            only_activity(player, Kind::Mine);
            switch_attacks_off(player);
        }),
        (
            "the pet fights alone",
            Moment::Start {
                has_living_companions: true,
            },
            &switch_attacks_off,
        ),
        ("only 自动捕捉", START, &|player| {
            switch_attacks_off(player);
            player.assistant_profile.config.auto_capture = true;
        }),
    ];
    for (mode, moment, arrange) in modes {
        // Arrange: an empty bar, so there is nothing to cast.
        let mut player = character(&skills, Profession::Scholar);
        arrange(&mut player);

        // Act
        let loaded = load(&mut player, &skills, moment);

        // Assert
        assert_eq!(loaded, None, "{mode}");
        assert!(player.quick_skill_ids.iter().all(String::is_empty));
    }
}

#[test]
fn gathering_with_attack_rows_on_can_strike_back() {
    // Arrange
    let skills = catalogue();
    let mut player = character(&skills, Profession::Scholar);
    only_activity(&mut player, Kind::Gather);

    // Act
    let loaded = load(&mut player, &skills, START);

    // Assert
    assert!(loaded.is_some());
}

#[test]
fn skills_which_cost_more_than_the_full_pools_come_last() {
    // Arrange: 万仞穿心 costs 208 法力.
    let skills = catalogue();
    let mut player = character(&skills, Profession::Taoist);
    player.mana_max = 20;

    // Act
    let loaded = load(&mut player, &skills, START).expect("defaults loaded");

    // Assert
    assert_eq!(
        loaded.skill_names,
        [
            "飞剑追魂",
            "索命一剑",
            "乾坤符",
            "天降怒雷",
            "万仞穿心",
            "灭魔神雷"
        ]
    );
}

#[test]
fn a_lone_skill_too_expensive_for_the_character_keeps_its_row() {
    // Arrange
    let skills = catalogue();
    let mut player = on_default_bar(&skills, Profession::Taoist);
    player.mana_max = 20;
    player.assistant_profile.config.attack_skills.truncate(1);

    // Act
    let loaded = load(&mut player, &skills, START).expect("defaults loaded");

    // Assert
    assert_eq!(attacks(&player)[..2], ["道家/剑术/015", "道家/剑术/006"]);
    assert!(!loaded.skill_names.contains(&"万仞穿心".to_owned()));
}

#[test]
fn other_skills_on_the_bar_stay_where_they_are() {
    // Arrange: F1 holds a buff, every other key nothing.
    let skills = catalogue();
    let mut player = character(&skills, Profession::Buddhist);
    let buff = skills.default_quick_bar.row(Profession::Buddhist).unwrap()[6].clone();
    player.quick_skill_ids[0] = buff.clone();

    // Act
    load(&mut player, &skills, START).expect("defaults loaded");

    // Assert: the five other keys and no key of the auxiliary rows.
    assert_eq!(player.quick_skill_ids[0], buff);
    assert!(player.quick_skill_ids[6..].iter().all(String::is_empty));
    assert_eq!(
        player.quick_skill_ids[1..6],
        [
            "释家/密宗/006",
            "释家/禅宗/006",
            "释家/武道/005",
            "释家/武道/008",
            "释家/武道/010"
        ]
        .map(String::from)
    );
}

#[test]
fn without_a_learned_default_attack_nothing_is_loaded() {
    // Arrange
    let skills = catalogue();
    let mut player = character(&skills, Profession::Scholar);
    for held in player.skills.iter_mut() {
        held.level = 0;
    }
    let before = player.clone();

    // Act
    let loaded = load(&mut player, &skills, START);

    // Assert
    assert_eq!(loaded, None);
    assert_eq!(player.quick_skill_ids, before.quick_skill_ids);
    assert_eq!(player.assistant_profile, before.assistant_profile);
}

#[test]
fn a_binding_from_before_the_f_key_rows_is_left_for_the_start_to_refuse() {
    // Arrange
    let skills = catalogue();
    let mut player = character(&skills, Profession::Scholar);
    player.assistant_profile.config.attack_skills = vec![StoredAssistantSkillSlot {
        skill_id: "儒家/火系/011".into(),
        ..Default::default()
    }];

    // Act
    let loaded = load(&mut player, &skills, START);

    // Assert
    assert_eq!(loaded, None);
}
