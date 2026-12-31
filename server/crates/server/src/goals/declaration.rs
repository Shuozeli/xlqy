//! Versioned batch-4 declarations: `data/goals/weekly_season.json` (周活跃
//! chests and the 赛季 track) and `data/goals/achievements.json` (成就).
//!
//! Read once at startup and validated fail-closed: unknown format, version or
//! fields, chest thresholds that do not rise, seasons that are not 4 weeks
//! starting on a Monday or that overlap, a level table that is not exactly
//! 1..=max, empty rewards, duplicate achievement ids, unknown condition kinds
//! and reward items missing from the catalogue all refuse to start the server.
//! Neither file is ever served; players see the result only inside the
//! FlatBuffers `S2cWelfareStatus` and the 活动大使 dialogue.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use chrono::{Datelike, NaiveDate, Weekday};
use serde::Deserialize;

use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

#[cfg(test)]
pub(crate) const WEEKLY_SEASON_PATH: &str = "goals/weekly_season.json";
#[cfg(test)]
pub(crate) const ACHIEVEMENTS_PATH: &str = "goals/achievements.json";
const WEEKLY_SEASON_FORMAT: &str = "xlqy-weekly-season";
const ACHIEVEMENTS_FORMAT: &str = "xlqy-achievements";
const VERSION: u32 = 1;
/// A season is exactly four weeks (decision 16).
pub(crate) const SEASON_DAYS: i32 = 28;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WeeklyChest {
    pub(crate) points: u16,
    pub(crate) rewards: Vec<RewardEntry>,
}

/// 赛季积分 per source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeasonSources {
    /// Per 活跃度 point gained.
    pub(crate) activity_point: u32,
    /// Per 通天塔 floor cleared for the first time this week (real clears).
    pub(crate) tower_first_clear: u32,
    /// Per 灵兽谷 / 御风台 reward run.
    pub(crate) trial_clear: u32,
    /// Per finished 每日任务 (on top of its 活跃度).
    pub(crate) commission: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredSeason {
    pub(crate) id: u32,
    pub(crate) name: String,
    /// ISO date of the first (Monday) day, server local calendar.
    pub(crate) start: String,
    pub(crate) days: i32,
}

/// One season with resolved day numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Season {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) start_day: i32,
    /// Last day, inclusive.
    pub(crate) end_day: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeasonLevel {
    pub(crate) level: u8,
    pub(crate) major: bool,
    pub(crate) rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredSeasonTrack {
    pub(crate) points_per_level: u32,
    pub(crate) max_level: u8,
    pub(crate) sources: SeasonSources,
    pub(crate) seasons: Vec<DeclaredSeason>,
    pub(crate) levels: Vec<SeasonLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WeeklySeasonFile {
    pub(crate) format: String,
    pub(crate) version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) weekly_chests: Vec<WeeklyChest>,
    pub(crate) season: DeclaredSeasonTrack,
}

/// What an achievement measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ConditionKind {
    /// Highest 强化 star of a worn item.
    EnhanceStar,
    /// Highest catalogue level of a worn item (pet excluded).
    EquipmentLevel,
    /// 飞升 stage (`asc_class`).
    Ascension,
    /// 通天塔 all-time best floor.
    TowerFloor,
    /// Cumulative 循环任务 completions.
    CycleTasks,
    /// 攻城 幽冥鬼王分身 kills.
    GhostKingKills,
    /// 黄鹤楼地宫 completions.
    MazeClears,
    /// Worn pet's 资质.
    PetAptitude,
    /// Worn mount's 阶.
    MountTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Condition {
    pub(crate) kind: ConditionKind,
    pub(crate) target: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Achievement {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) description: String,
    pub(crate) condition: Condition,
    pub(crate) rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AchievementsFile {
    pub(crate) format: String,
    pub(crate) version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) achievements: Vec<Achievement>,
}

/// The validated batch-4 rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoalRules {
    pub(crate) weekly_chests: Vec<WeeklyChest>,
    pub(crate) points_per_level: u32,
    pub(crate) max_level: u8,
    pub(crate) sources: SeasonSources,
    pub(crate) seasons: Vec<Season>,
    /// Index `L - 1` is level `L`.
    pub(crate) levels: Vec<SeasonLevel>,
    pub(crate) achievements: Vec<Achievement>,
}

impl GoalRules {
    pub(crate) fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let (weekly, achievements) = crate::world_tables_fbs::goals_gifts::decode_goals(&raw)
            .with_context(|| format!("decode goals from {}", path.display()))?;
        build(weekly, achievements, items)
    }

    /// The season running on `day`.
    pub(crate) fn season_at(&self, day: i32) -> Option<&Season> {
        self.seasons
            .iter()
            .find(|season| (season.start_day..=season.end_day).contains(&day))
    }

    pub(crate) fn achievement(&self, id: &str) -> Option<&Achievement> {
        self.achievements.iter().find(|entry| entry.id == id)
    }

    pub(crate) fn level(&self, level: u8) -> Option<&SeasonLevel> {
        level
            .checked_sub(1)
            .and_then(|index| self.levels.get(usize::from(index)))
    }
}

fn validate_rewards(rewards: &[RewardEntry], items: &ItemCatalogue, what: &str) -> Result<()> {
    ensure!(!rewards.is_empty(), "{what} has no rewards");
    for reward in rewards {
        reward
            .validate(items)
            .with_context(|| format!("{what} reward"))?;
    }
    Ok(())
}

fn build(
    weekly: WeeklySeasonFile,
    achievements: AchievementsFile,
    items: &ItemCatalogue,
) -> Result<GoalRules> {
    ensure!(
        weekly.format == WEEKLY_SEASON_FORMAT && weekly.version == VERSION,
        "unsupported weekly/season declaration {} v{}",
        weekly.format,
        weekly.version
    );
    ensure!(
        achievements.format == ACHIEVEMENTS_FORMAT && achievements.version == VERSION,
        "unsupported achievement declaration {} v{}",
        achievements.format,
        achievements.version
    );
    ensure!(
        !weekly.weekly_chests.is_empty() && weekly.weekly_chests.len() <= 8,
        "weekly chests must be 1..=8"
    );
    let mut previous = 0;
    for chest in &weekly.weekly_chests {
        ensure!(
            chest.points > previous && chest.points <= 700,
            "weekly chest thresholds must rise and stay within 7 × 100 points"
        );
        previous = chest.points;
        validate_rewards(&chest.rewards, items, "weekly chest")?;
    }
    let track = weekly.season;
    ensure!(
        track.points_per_level > 0,
        "points_per_level must be positive"
    );
    ensure!(
        (1..=64).contains(&track.max_level),
        "max_level must be 1..=64"
    );
    ensure!(
        track.levels.len() == usize::from(track.max_level),
        "season levels must list every level 1..={}",
        track.max_level
    );
    for (index, level) in track.levels.iter().enumerate() {
        ensure!(
            usize::from(level.level) == index + 1,
            "season level {} is out of order",
            level.level
        );
        validate_rewards(
            &level.rewards,
            items,
            &format!("season level {}", level.level),
        )?;
    }
    ensure!(!track.seasons.is_empty(), "no season is declared");
    let mut seasons: Vec<Season> = Vec::new();
    for declared in &track.seasons {
        let start = NaiveDate::parse_from_str(&declared.start, "%Y-%m-%d")
            .with_context(|| format!("season {} start '{}'", declared.id, declared.start))?;
        ensure!(
            start.weekday() == Weekday::Mon,
            "season {} must start on a Monday",
            declared.id
        );
        ensure!(
            declared.days == SEASON_DAYS,
            "season {} must last {SEASON_DAYS} days",
            declared.id
        );
        ensure!(
            !declared.name.trim().is_empty(),
            "season {} has no name",
            declared.id
        );
        let start_day = crate::inventory::day_number(start);
        if let Some(last) = seasons.last() {
            ensure!(
                declared.id > last.id && start_day > last.end_day,
                "season {} overlaps or is out of order",
                declared.id
            );
        } else {
            ensure!(declared.id > 0, "season ids start at 1");
        }
        seasons.push(Season {
            id: declared.id,
            name: declared.name.clone(),
            start_day,
            end_day: start_day + SEASON_DAYS - 1,
        });
    }
    let mut ids = HashSet::new();
    for achievement in &achievements.achievements {
        ensure!(
            !achievement.id.is_empty()
                && achievement
                    .id
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'),
            "achievement id '{}' must be ASCII [A-Za-z0-9_]",
            achievement.id
        );
        ensure!(
            ids.insert(achievement.id.as_str()),
            "duplicate achievement '{}'",
            achievement.id
        );
        ensure!(
            !achievement.name.trim().is_empty() && !achievement.category.trim().is_empty(),
            "achievement '{}' needs a name and category",
            achievement.id
        );
        if achievement.condition.target == 0 {
            bail!("achievement '{}' has a zero target", achievement.id);
        }
        validate_rewards(
            &achievement.rewards,
            items,
            &format!("achievement '{}'", achievement.id),
        )?;
    }
    Ok(GoalRules {
        weekly_chests: weekly.weekly_chests,
        points_per_level: track.points_per_level,
        max_level: track.max_level,
        sources: track.sources,
        seasons,
        levels: track.levels,
        achievements: achievements.achievements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn files() -> (serde_json::Value, serde_json::Value) {
        let read = |path: &str| {
            serde_json::from_slice(&std::fs::read(data().join(path)).unwrap()).unwrap()
        };
        (read(WEEKLY_SEASON_PATH), read(ACHIEVEMENTS_PATH))
    }

    fn build_values(
        weekly: serde_json::Value,
        achievements: serde_json::Value,
    ) -> Result<GoalRules> {
        build(
            serde_json::from_value(weekly)?,
            serde_json::from_value(achievements)?,
            crate::pet_mount::test_items(),
        )
    }

    #[test]
    fn production_declarations_load() {
        // Arrange
        let items = crate::pet_mount::test_items();

        // Act
        let rules = GoalRules::load(&data(), items).expect("production goals");

        // Assert
        assert_eq!(
            rules
                .weekly_chests
                .iter()
                .map(|chest| chest.points)
                .collect::<Vec<_>>(),
            [200, 350, 500]
        );
        assert_eq!(rules.max_level, 50);
        let majors: Vec<u8> = rules
            .levels
            .iter()
            .filter(|level| level.major)
            .map(|level| level.level)
            .collect();
        assert_eq!(majors, [10, 25, 40, 50]);
        assert!(rules.achievements.len() >= 15);
    }

    #[test]
    fn major_levels_carry_the_designed_equipment_rewards() {
        // Arrange
        let rules = GoalRules::load(&data(), crate::pet_mount::test_items()).unwrap();
        let has =
            |level: u8, wanted: RewardEntry| rules.level(level).unwrap().rewards.contains(&wanted);

        // Act
        let checks = [
            has(
                10,
                RewardEntry::Item {
                    name: "无瑕升级宝石".into(),
                    count: 5,
                },
            ),
            has(
                25,
                RewardEntry::Item {
                    name: "强化保护".into(),
                    count: 5,
                },
            ),
            has(
                40,
                RewardEntry::Item {
                    name: "强化保护".into(),
                    count: 3,
                },
            ),
            has(
                50,
                RewardEntry::Item {
                    name: "强化保护".into(),
                    count: 10,
                },
            ),
            rules
                .level(50)
                .unwrap()
                .rewards
                .iter()
                .any(|reward| matches!(reward, RewardEntry::Title { .. })),
        ];

        // Assert
        assert_eq!(checks, [true; 5]);
    }

    #[test]
    fn unknown_version_fails_closed() {
        // Arrange
        let (mut weekly, achievements) = files();
        weekly["version"] = 2.into();

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_season_not_starting_on_monday_fails_closed() {
        // Arrange
        let (mut weekly, achievements) = files();
        weekly["season"]["seasons"][0]["start"] = "2026-11-17".into();

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn overlapping_seasons_fail_closed() {
        // Arrange
        let (mut weekly, achievements) = files();
        weekly["season"]["seasons"][1]["start"] = weekly["season"]["seasons"][0]["start"].clone();

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_missing_level_fails_closed() {
        // Arrange
        let (mut weekly, achievements) = files();
        weekly["season"]["levels"].as_array_mut().unwrap().remove(3);

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_condition_kind_fails_closed() {
        // Arrange
        let (weekly, mut achievements) = files();
        achievements["achievements"][0]["condition"]["kind"] = "pvp_kills".into();

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_reward_item_fails_closed() {
        // Arrange
        let (weekly, mut achievements) = files();
        achievements["achievements"][0]["rewards"][0] =
            serde_json::json!({"kind": "item", "name": "不存在的道具", "count": 1});

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn duplicate_achievement_fails_closed() {
        // Arrange
        let (weekly, mut achievements) = files();
        let first = achievements["achievements"][0].clone();
        achievements["achievements"]
            .as_array_mut()
            .unwrap()
            .push(first);

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_field_fails_closed() {
        // Arrange
        let (mut weekly, achievements) = files();
        weekly["extra"] = 1.into();

        // Act
        let result = build_values(weekly, achievements);

        // Assert
        assert!(result.is_err());
    }
}
