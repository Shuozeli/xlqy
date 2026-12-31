//! 经验丹 = 2,000,000,000 EXP and the level-up math it feeds.
//!
//! Source `AddSpcExp` (GameMain.cpp:6719) refuses a positive award when the
//! level is already at `TopLevel[m_Class]` = {60, 70, 80, 90, 120, 150}.
//! Classes 0–3 compare the cumulative EXP with `KsSpc::GetLevelExp` (level⁴,
//! × 2^class above class one); classes 4–5 subtract each per-level
//! `[升级经验]` value. The source loop never checks the cap; by user decision
//! 2026-11-18 levelling now stops at it, and (survey fix 2026-11-22) the
//! overshoot above the cap level's floor converts to 元神 at 10万:1.

use super::exp_pill::{EXP_PILL_EXP, EXP_PILL_SCRIPT};
use super::{TaskDialogueSession, TaskIrCatalogue};
use std::{collections::HashMap, path::Path};
use xlqy3_shared::formulas::{add_exp, exp_for_next_level_at_class, source_top_level};
use xlqy3_shared::models::{AscClass, ItemContainer, PlayerState};

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn character(level: u8, asc_class: AscClass) -> PlayerState {
    PlayerState {
        level,
        asc_class,
        ..PlayerState::default()
    }
}

/// Use up to `pills` 经验丹 in a row; a pill at the cap is refused and kept.
fn use_pills(player: &mut PlayerState, pills: usize) -> Vec<u8> {
    (0..pills)
        .map_while(|_| {
            if player.level >= source_top_level(player.asc_class) {
                return None;
            }
            add_exp(player, EXP_PILL_EXP);
            Some(player.level)
        })
        .collect()
}

#[test]
fn exp_pill_script_awards_two_billion() {
    // Arrange
    let ir = TaskIrCatalogue::load(&data_dir()).expect("task IR");

    // Act
    let script = ir.script(EXP_PILL_SCRIPT).expect("经验丹 script");

    // Assert
    let add_exp = script
        .instructions
        .iter()
        .find(|instruction| instruction.host_name == "AddExp")
        .expect("AddExp");
    assert_eq!(add_exp.arguments[0].integer(), Some(2_000_000_000));
    assert_eq!(add_exp.raw, "AddExp(2000000000)");
}

#[test]
fn using_one_exp_pill_takes_a_fresh_white_name_to_the_level_60_cap() {
    // Arrange
    let data = data_dir();
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let script = ir.script(EXP_PILL_SCRIPT).expect("经验丹 script");
    let pill = items.new_slot("经验丹", 3).expect("pill");
    let mut player = character(1, AscClass::Mortal);
    player.inventory.bag[0] = Some(pill.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item: pill,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session = TaskDialogueSession::new_item_script(script, &player, &intent).unwrap();

    // Act
    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("经验丹 script");

    // Assert
    assert!(advance.complete && advance.effects.leveled_up);
    // The overshoot above the level-60 floor (59⁴) becomes 元神 at 10万:1.
    assert_eq!((player.level, player.exp), (60, 12_117_361));
    assert_eq!(player.numen, 19_878);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 2);
}

#[test]
fn level_thresholds_are_the_source_get_level_exp_and_ini_table() {
    // Arrange: GameServer.inc [升级经验] spot values.
    let ini = [
        (90, 50_000_000),
        (99, 100_000_000),
        (100, 120_000_000),
        (119, 1_000_000_000),
    ];

    // Act
    let mut mismatches = Vec::new();
    for class in 0..4_u8 {
        for level in 1..=212_u8 {
            let fourth = i64::from(level).pow(4);
            let expected = if class > 1 { fourth << class } else { fourth };
            if exp_for_next_level_at_class(level, class) != expected {
                mismatches.push((class, level));
            }
        }
    }

    // Assert
    assert!(mismatches.is_empty(), "{mismatches:?}");
    for (level, exp) in ini {
        assert_eq!(exp_for_next_level_at_class(level, 4), exp, "L{level}");
        assert_eq!(exp_for_next_level_at_class(level, 5), exp, "L{level}");
    }
    assert_eq!(exp_for_next_level_at_class(150, 5), 5_000_000_000);
    assert_eq!(
        exp_for_next_level_at_class(151, 5),
        0,
        "missing key ends the loop"
    );
}

#[test]
fn fresh_white_name_stops_at_60_and_later_pills_are_refused() {
    // Arrange
    let mut player = character(1, AscClass::Mortal);

    // Act
    let levels = use_pills(&mut player, 100);

    // Assert: one pill reaches the cap; the other 99 stay in the bag. The
    // 1,987,882,639 EXP above the cap floor convert to 19,878 元神 with
    // 82,639 carried.
    assert_eq!(levels, [60]);
    assert_eq!(player.exp, 12_117_361);
    assert_eq!(player.numen, 19_878);
    assert_eq!(player.welfare.cap_exp_remainder, 82_639);
}

#[test]
fn exp_gain_at_the_cap_adds_nothing() {
    // Arrange
    let mut player = character(70, AscClass::First);

    // Act
    let (leveled, level) = add_exp(&mut player, 1_000);

    // Assert
    assert_eq!((leveled, level, player.exp), (false, 70, 0));
}

#[test]
fn a_pill_is_refused_only_at_the_stage_cap() {
    // Arrange
    let items = crate::items::ItemCatalogue::load(&data_dir()).expect("items");
    let pill = items.new_slot("经验丹", 1).unwrap();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item: pill,
        script_file: r"\task\物品\经验丹.txt".into(),
        delay_ticks: 0,
    };

    // Act
    let refused = [
        (59, AscClass::Mortal),
        (60, AscClass::Mortal),
        (119, AscClass::Fourth),
        (120, AscClass::Fourth),
    ]
    .map(|(level, class)| super::exp_pill::refused_at_cap(&character(level, class), &intent));

    // Assert
    assert_eq!(refused, [false, true, false, true]);
}

#[test]
fn exp_pill_is_refused_at_third_ascension_and_above() {
    // Arrange
    let items = crate::items::ItemCatalogue::load(&data_dir()).expect("items");
    let pill = items.new_slot("经验丹", 1).unwrap();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item: pill,
        script_file: r"\task\物品\经验丹.txt".into(),
        delay_ticks: 0,
    };

    // Act
    let results = [
        (59, AscClass::Mortal),
        (60, AscClass::Mortal),
        (69, AscClass::First),
        (70, AscClass::First),
        (79, AscClass::Second),
        (80, AscClass::Second),
        (1, AscClass::Third),
        (89, AscClass::Third),
        (90, AscClass::Third),
        (100, AscClass::Fourth),
        (130, AscClass::Fifth),
    ]
    .map(|(level, class)| {
        super::exp_pill::refusal(&character(level, class), &intent).map(|(reason, _)| reason)
    });

    // Assert: below Third is allowed until stage cap; Third and above are always refused.
    let cap = Some(super::exp_pill::AT_CAP_REASON);
    let asc = Some(super::exp_pill::ASCENSION_LIMIT_REASON);
    assert_eq!(
        results,
        [None, cap, None, cap, None, cap, asc, asc, asc, asc, asc]
    );
}

#[test]
fn each_ascension_stage_stops_at_its_cap_with_one_pill() {
    // Arrange: level 1 right after each of the first three ClassUpgrades.
    let stages = [
        (AscClass::Mortal, 60),
        (AscClass::First, 70),
        (AscClass::Second, 80),
        (AscClass::Third, 90),
    ];

    // Act / Assert
    for (class, cap) in stages {
        let mut player = character(1, class);
        let levels = use_pills(&mut player, 100);
        assert_eq!(levels, [cap], "{class:?}");
        assert_eq!(cap, source_top_level(class));
    }
}

#[test]
fn third_ascension_pill_bonus_lands_exactly_on_level_60() {
    // Arrange: 三次飞升丹 runs ClassUpgrade then AddExp(96938888) = 8 × 59⁴.
    let mut player = character(1, AscClass::Third);

    // Act
    add_exp(&mut player, 96_938_888);

    // Assert
    assert_eq!(player.level, 60);
}

#[test]
fn a_pill_after_the_third_ascension_bonus_reaches_the_90_cap() {
    // Arrange
    let mut player = character(1, AscClass::Third);
    add_exp(&mut player, 96_938_888);

    // Act
    let levels = use_pills(&mut player, 100);

    // Assert
    assert_eq!(levels, [90]);
}

#[test]
fn fourth_ascension_needs_five_pills_from_90_to_the_120_cap() {
    // Arrange
    let mut player = character(90, AscClass::Fourth);

    // Act
    let levels = use_pills(&mut player, 100);

    // Assert
    assert_eq!(levels, [107, 112, 116, 118, 120]);
    assert_eq!((player.exp, player.numen), (0, 9_200));
}
