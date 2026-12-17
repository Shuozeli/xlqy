//! ascension.rs — Prestige / rebirth system (飞升).
//!
//! The selected Windows server exposes path selection and class advancement
//! only through trusted task scripts. Keep its unusual fourth/fifth class
//! transitions here rather than the old demo rebirth shortcut.
//!
//! Current rules: docs/gameplay-overview.md §3.

use anyhow::{bail, Result};
use xlqy3_shared::models::{AscClass, AscPath, PlayerState};

pub const UNDER_LEVEL_MESSAGE: &str = "你还没有达到飞升要求的等级";
pub const MAX_CLASS_MESSAGE: &str = "你无法再进行飞升";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceUpgradeOutcome {
    Rejected {
        message: &'static str,
    },
    Upgraded {
        class: AscClass,
        rebuilt_state: bool,
        cleared_task_sections: bool,
    },
}

/// `SpcClassUpgrade` checks this expression before the class-five guard.
pub fn source_upgrade_requirement(asc: AscClass) -> u8 {
    60 + (asc as u8) * 10
}

pub fn source_path(value: i64) -> Result<AscPath> {
    match value {
        1 => Ok(AscPath::Immortal),
        2 => Ok(AscPath::Demon),
        _ => bail!("source ascension path must be 1 or 2"),
    }
}

pub fn set_source_path(player: &mut PlayerState, value: i64) -> Result<bool> {
    let path = source_path(value)?;
    let changed = player.asc_path != path;
    player.asc_path = path;
    Ok(changed)
}

// ── Name colors ───────────────────────────────────────────────────────────────

/// Exact selected `TMainForm::SpcClassUpgrade` mutation. Path selection,
/// primary resets, skill resets, task-log clearing, rewards, and world text
/// are separate script calls and must not be invented here.
pub fn source_upgrade(player: &mut PlayerState) -> Result<SourceUpgradeOutcome> {
    if player.level < source_upgrade_requirement(player.asc_class) {
        return Ok(SourceUpgradeOutcome::Rejected {
            message: UNDER_LEVEL_MESSAGE,
        });
    }
    if player.asc_class == AscClass::Fifth {
        return Ok(SourceUpgradeOutcome::Rejected {
            message: MAX_CLASS_MESSAGE,
        });
    }

    player.level = 1;
    player.exp = 0;
    player.asc_class = match player.asc_class {
        AscClass::Mortal => AscClass::First,
        AscClass::First => AscClass::Second,
        AscClass::Second => AscClass::Third,
        AscClass::Third => AscClass::Fourth,
        AscClass::Fourth => AscClass::Fifth,
        AscClass::Fifth => unreachable!("class-five guard precedes increment"),
    };

    let rebuilt_state = matches!(player.asc_class, AscClass::Fourth | AscClass::Fifth);
    let cleared_task_sections = if rebuilt_state {
        let level = if player.asc_class == AscClass::Fifth {
            120
        } else {
            90
        };
        player.level = level;
        player.base_pts = player.base_pts.wrapping_add(i32::from(level));
        player.fight_pts = player.fight_pts.wrapping_add(5);
        crate::task_state::clear_source_ascension_sections(player)?
    } else {
        false
    };

    Ok(SourceUpgradeOutcome::Upgraded {
        class: player.asc_class,
        rebuilt_state,
        cleared_task_sections,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_player(level: u8, asc_class: AscClass) -> PlayerState {
        PlayerState {
            level,
            asc_class,
            exp: 123,
            base_pts: 50,
            fight_pts: 20,
            strength: 30,
            task_vars: std::collections::HashMap::from([("保留前".into(), 7)]).into(),
            task_strings: std::collections::HashMap::from([("文字".into(), "值".into())]).into(),
            task_log: vec!["任务记录保留".into()].into(),
            ..PlayerState::default()
        }
    }

    #[test]
    fn source_requirements_follow_class_times_ten() {
        assert_eq!(source_upgrade_requirement(AscClass::Mortal), 60);
        assert_eq!(source_upgrade_requirement(AscClass::First), 70);
        assert_eq!(source_upgrade_requirement(AscClass::Second), 80);
        assert_eq!(source_upgrade_requirement(AscClass::Third), 90);
        assert_eq!(source_upgrade_requirement(AscClass::Fourth), 100);
        assert_eq!(source_upgrade_requirement(AscClass::Fifth), 110);
    }

    #[test]
    fn path_assignment_accepts_only_the_two_source_values() {
        let mut player = PlayerState::default();
        assert!(set_source_path(&mut player, 1).unwrap());
        assert_eq!(player.asc_path, AscPath::Immortal);
        assert!(set_source_path(&mut player, 2).unwrap());
        assert_eq!(player.asc_path, AscPath::Demon);
        assert!(set_source_path(&mut player, 0).is_err());
    }

    #[test]
    fn first_three_upgrades_reset_only_level_exp_and_class() {
        let mut player = make_player(60, AscClass::Mortal);
        player.asc_path = AscPath::Immortal;
        for (level, expected) in [
            (60, AscClass::First),
            (70, AscClass::Second),
            (80, AscClass::Third),
        ] {
            player.level = level;
            let outcome = source_upgrade(&mut player).unwrap();
            assert_eq!(
                outcome,
                SourceUpgradeOutcome::Upgraded {
                    class: expected,
                    rebuilt_state: false,
                    cleared_task_sections: false,
                }
            );
            assert_eq!((player.level, player.exp), (1, 0));
            assert_eq!(
                (player.base_pts, player.fight_pts, player.strength),
                (50, 20, 30)
            );
            assert_eq!(player.asc_path, AscPath::Immortal);
            assert_eq!(player.task_log, ["任务记录保留"]);
            assert_eq!(player.task_vars["保留前"], 7);
        }
    }

    #[test]
    fn fourth_and_fifth_upgrades_apply_the_source_special_blocks() {
        let mut fourth = make_player(90, AscClass::Third);
        let outcome = source_upgrade(&mut fourth).unwrap();
        assert_eq!(
            outcome,
            SourceUpgradeOutcome::Upgraded {
                class: AscClass::Fourth,
                rebuilt_state: true,
                cleared_task_sections: true,
            }
        );
        assert_eq!((fourth.level, fourth.exp), (90, 0));
        assert_eq!((fourth.base_pts, fourth.fight_pts), (140, 25));
        assert!(fourth.task_vars.is_empty());
        assert!(fourth.task_strings.is_empty());
        assert_eq!(fourth.task_log, ["任务记录保留"]);

        fourth.level = 100;
        fourth.task_vars.insert("再次清除".into(), 1);
        let outcome = source_upgrade(&mut fourth).unwrap();
        assert_eq!(
            outcome,
            SourceUpgradeOutcome::Upgraded {
                class: AscClass::Fifth,
                rebuilt_state: true,
                cleared_task_sections: true,
            }
        );
        assert_eq!((fourth.level, fourth.exp), (120, 0));
        assert_eq!((fourth.base_pts, fourth.fight_pts), (260, 30));
        assert_eq!(fourth.task_log, ["任务记录保留"]);
    }

    #[test]
    fn source_rejection_order_checks_level_before_max_class() {
        let mut player = make_player(109, AscClass::Fifth);
        assert_eq!(
            source_upgrade(&mut player).unwrap(),
            SourceUpgradeOutcome::Rejected {
                message: UNDER_LEVEL_MESSAGE,
            }
        );
        player.level = 110;
        assert_eq!(
            source_upgrade(&mut player).unwrap(),
            SourceUpgradeOutcome::Rejected {
                message: MAX_CLASS_MESSAGE,
            }
        );
        assert_eq!(player.asc_class, AscClass::Fifth);
    }
}
