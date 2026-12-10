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
    let changed = player.profile.asc_path != path;
    player.profile.asc_path = path;
    Ok(changed)
}

// ── Name colors ───────────────────────────────────────────────────────────────

/// Exact selected `TMainForm::SpcClassUpgrade` mutation. Path selection,
/// primary resets, skill resets, task-log clearing, rewards, and world text
/// are separate script calls and must not be invented here.
pub fn source_upgrade(player: &mut PlayerState) -> Result<SourceUpgradeOutcome> {
    if player.progress.level < source_upgrade_requirement(player.profile.asc_class) {
        return Ok(SourceUpgradeOutcome::Rejected {
            message: UNDER_LEVEL_MESSAGE,
        });
    }
    if player.profile.asc_class == AscClass::Fifth {
        return Ok(SourceUpgradeOutcome::Rejected {
            message: MAX_CLASS_MESSAGE,
        });
    }

    player.progress.level = 1;
    player.progress.exp = 0;
    player.profile.asc_class = match player.profile.asc_class {
        AscClass::Mortal => AscClass::First,
        AscClass::First => AscClass::Second,
        AscClass::Second => AscClass::Third,
        AscClass::Third => AscClass::Fourth,
        AscClass::Fourth => AscClass::Fifth,
        AscClass::Fifth => unreachable!("class-five guard precedes increment"),
    };

    let rebuilt_state = matches!(player.profile.asc_class, AscClass::Fourth | AscClass::Fifth);
    let cleared_task_sections = if rebuilt_state {
        let level = if player.profile.asc_class == AscClass::Fifth {
            120
        } else {
            90
        };
        player.progress.level = level;
        player.progress.base_pts = player.progress.base_pts.wrapping_add(i32::from(level));
        player.progress.fight_pts = player.progress.fight_pts.wrapping_add(5);
        crate::task_state::clear_source_ascension_sections(player)?
    } else {
        false
    };

    Ok(SourceUpgradeOutcome::Upgraded {
        class: player.profile.asc_class,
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
            progress: xlqy3_shared::models::PlayerProgress {
                level: level,
                exp: 123,
                base_pts: 50,
                fight_pts: 20,
                strength: 30,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                asc_class: asc_class,
                ..Default::default()
            },
            quests: xlqy3_shared::models::PlayerQuests {
                task_vars: [("保留前".into(), 7)].into(),
                task_strings: [("文字".into(), "值".into())].into(),
                task_log: vec!["任务记录保留".into()],
                ..Default::default()
            },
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
        assert_eq!(player.profile.asc_path, AscPath::Immortal);
        assert!(set_source_path(&mut player, 2).unwrap());
        assert_eq!(player.profile.asc_path, AscPath::Demon);
        assert!(set_source_path(&mut player, 0).is_err());
    }

    #[test]
    fn first_three_upgrades_reset_only_level_exp_and_class() {
        let mut player = make_player(60, AscClass::Mortal);
        player.profile.asc_path = AscPath::Immortal;
        for (level, expected) in [
            (60, AscClass::First),
            (70, AscClass::Second),
            (80, AscClass::Third),
        ] {
            player.progress.level = level;
            let outcome = source_upgrade(&mut player).unwrap();
            assert_eq!(
                outcome,
                SourceUpgradeOutcome::Upgraded {
                    class: expected,
                    rebuilt_state: false,
                    cleared_task_sections: false,
                }
            );
            assert_eq!((player.progress.level, player.progress.exp), (1, 0));
            assert_eq!(
                (
                    player.progress.base_pts,
                    player.progress.fight_pts,
                    player.progress.strength
                ),
                (50, 20, 30)
            );
            assert_eq!(player.profile.asc_path, AscPath::Immortal);
            assert_eq!(player.quests.task_log, ["任务记录保留"]);
            assert_eq!(player.quests.task_vars["保留前"], 7);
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
        assert_eq!((fourth.progress.level, fourth.progress.exp), (90, 0));
        assert_eq!(
            (fourth.progress.base_pts, fourth.progress.fight_pts),
            (140, 25)
        );
        assert!(fourth.quests.task_vars.is_empty());
        assert!(fourth.quests.task_strings.is_empty());
        assert_eq!(fourth.quests.task_log, ["任务记录保留"]);

        fourth.progress.level = 100;
        fourth.quests.task_vars.insert("再次清除".into(), 1);
        let outcome = source_upgrade(&mut fourth).unwrap();
        assert_eq!(
            outcome,
            SourceUpgradeOutcome::Upgraded {
                class: AscClass::Fifth,
                rebuilt_state: true,
                cleared_task_sections: true,
            }
        );
        assert_eq!((fourth.progress.level, fourth.progress.exp), (120, 0));
        assert_eq!(
            (fourth.progress.base_pts, fourth.progress.fight_pts),
            (260, 30)
        );
        assert_eq!(fourth.quests.task_log, ["任务记录保留"]);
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
        player.progress.level = 110;
        assert_eq!(
            source_upgrade(&mut player).unwrap(),
            SourceUpgradeOutcome::Rejected {
                message: MAX_CLASS_MESSAGE,
            }
        );
        assert_eq!(player.profile.asc_class, AscClass::Fifth);
    }
}
