//! Batch 4 长期目标 (design §3.6, §7.4): the per-character durable state of
//! the free 4-week 赛季 track and the one-time 成就, stored in the player
//! save as [`GoalsState`] (schema 1; unknown versions fail closed in the
//! server's save decoder).
//!
//! The rules (season dates, level rewards, achievement conditions) live in the
//! server's versioned declarations (`data/goals/*.json`, `goals` module).
//! The wire format is the batch-4 tail of `welfare.fbs`; the 周活跃 counter
//! lives in [`crate::welfare::WelfareState`] next to the other weekly counter.

use serde::{Deserialize, Serialize};

/// Durable layout version of [`GoalsState`].
pub const SCHEMA_VERSION: u32 = 1;

/// One reached 成就.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AchievementRecord {
    /// Declaration id, e.g. `enhance_10`.
    pub id: String,
    /// Server calendar day it was reached.
    pub achieved_day: i32,
    /// Its reward was granted.
    pub claimed: bool,
}

/// Per-character 赛季 and 成就 state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalsState {
    pub schema_version: u32,
    /// Declared season id the season fields belong to; 0 before the first.
    pub season_id: u32,
    /// 赛季积分 of `season_id`.
    pub season_points: u32,
    /// Bit `L - 1` set when level `L` was claimed.
    pub season_claimed: u64,
    /// Reached achievements, sorted by id, unique.
    pub achievements: Vec<AchievementRecord>,
    /// 循环任务 completions counted since batch 4 (all days).
    pub cycle_total: u32,
    /// 怪物攻城 幽冥鬼王分身 kills.
    pub ghost_king_kills: u32,
    /// 黄鹤楼地宫 completions (one a day at most).
    pub maze_clears: u32,
    /// Last day a 黄鹤楼地宫 completion was counted.
    pub maze_day: i32,
}

impl Default for GoalsState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            season_id: 0,
            season_points: 0,
            season_claimed: 0,
            achievements: Vec::new(),
            cycle_total: 0,
            ghost_king_kills: 0,
            maze_clears: 0,
            maze_day: 0,
        }
    }
}

impl GoalsState {
    fn position(&self, id: &str) -> Result<usize, usize> {
        self.achievements
            .binary_search_by(|record| record.id.as_str().cmp(id))
    }

    pub fn achievement(&self, id: &str) -> Option<&AchievementRecord> {
        self.position(id)
            .ok()
            .map(|index| &self.achievements[index])
    }

    /// Record `id` as reached on `day`; false when it already was.
    pub fn reach(&mut self, id: &str, day: i32) -> bool {
        match self.position(id) {
            Ok(_) => false,
            Err(index) => {
                self.achievements.insert(
                    index,
                    AchievementRecord {
                        id: id.to_owned(),
                        achieved_day: day,
                        claimed: false,
                    },
                );
                true
            }
        }
    }

    /// Mark a reached achievement claimed; false when absent or claimed.
    pub fn mark_claimed(&mut self, id: &str) -> bool {
        match self.position(id) {
            Ok(index) if !self.achievements[index].claimed => {
                self.achievements[index].claimed = true;
                true
            }
            _ => false,
        }
    }

    /// Validate a decoded durable record.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported goals schema version {} (supported {SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.season_id == 0 && (self.season_points != 0 || self.season_claimed != 0) {
            return Err("goals season counters without a season".into());
        }
        for pair in self.achievements.windows(2) {
            if pair[0].id >= pair[1].id {
                return Err("goals achievements are not sorted and unique".into());
            }
        }
        if self
            .achievements
            .iter()
            .any(|record| record.id.is_empty() || record.achieved_day <= 0)
        {
            return Err("goals achievement record is invalid".into());
        }
        if self.maze_day < 0 {
            return Err("goals maze day is invalid".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_through_the_save_encoding() {
        // Arrange
        let mut state = GoalsState::default();
        state.reach("tower_10", 20_776);

        // Act
        let json = serde_json::to_string(&state).unwrap();
        let decoded: GoalsState = serde_json::from_str(&json).unwrap();

        // Assert
        assert_eq!(decoded, state);
        assert!(decoded.validate().is_ok());
    }

    #[test]
    fn reach_keeps_records_sorted_and_unique() {
        // Arrange
        let mut state = GoalsState::default();

        // Act
        let first = state.reach("b", 1);
        state.reach("a", 2);
        let again = state.reach("b", 3);

        // Assert
        assert!(first && !again);
        let ids: Vec<_> = state.achievements.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(state.achievement("b").unwrap().achieved_day, 1);
    }

    #[test]
    fn unknown_version_fails_closed() {
        // Arrange
        let state = GoalsState {
            schema_version: 2,
            ..GoalsState::default()
        };

        // Act
        let result = state.validate();

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unsorted_achievements_fail_closed() {
        // Arrange
        let mut state = GoalsState::default();
        state.reach("a", 1);
        state.reach("b", 1);
        state.achievements.swap(0, 1);

        // Act
        let result = state.validate();

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn claim_marks_a_reached_achievement_once() {
        // Arrange
        let mut state = GoalsState::default();
        state.reach("a", 1);

        // Act
        let first = state.mark_claimed("a");
        let second = state.mark_claimed("a");
        let missing = state.mark_claimed("x");

        // Assert
        assert!(first && !second && !missing);
    }
}
