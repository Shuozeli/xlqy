//! Durable pet/mount progression state (design §8, decisions 17–20).
//!
//! Per-item values (灵泉 buff expiry, 宠物资质, 坐骑升阶) live on
//! [`crate::models::ItemSlot`];
//! this module holds the per-character daily reward runs of the two trial
//! dungeons, 灵兽谷 (pet) and 御风台 (mount). The server validates the record
//! fail-closed whenever a save is read or written.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub const TRIAL_PROGRESS_SCHEMA_VERSION: u32 = 1;
/// Highest retired 灵泉值 a validated save may still carry (migration input).
pub const SPRING_MAX: u16 = 60_000;
/// A save's retired 灵泉值 > 0 becomes a buff lasting this many days from
/// the load day (2026-11-19 change; a one-time migration constant).
pub const LEGACY_SPRING_MIGRATION_DAYS: i32 = 7;

/// The declared 灵泉 heal, published by the server at startup so item frames
/// can carry it for the hint (`每5秒回复500点`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpringDisplay {
    pub heal: i32,
    pub interval_secs: u16,
}

static SPRING_DISPLAY: OnceLock<SpringDisplay> = OnceLock::new();

/// Publish the declared heal (once; later calls are ignored).
pub fn install_spring_display(display: SpringDisplay) {
    let _ = SPRING_DISPLAY.set(display);
}

/// The published heal, or `None` before the server installed its rules.
pub fn spring_display() -> Option<SpringDisplay> {
    SPRING_DISPLAY.get().copied()
}

/// Whether a 灵泉 buff lasting through `expires_day` is active on `today`
/// (source `m_Date` semantics: expired only once strictly before today).
pub fn spring_active(expires_day: i32, today: i32) -> bool {
    expires_day != 0 && expires_day >= today
}

/// Save migration: a retired 灵泉值 > 0 becomes a buff through
/// `today + LEGACY_SPRING_MIGRATION_DAYS` (or keeps a later expiry), and the
/// old pool is cleared. Returns whether the item changed.
pub fn migrate_legacy_spring(item: &mut crate::models::ItemSlot, today: i32) -> bool {
    if item.pet_spring == 0 {
        return false;
    }
    let migrated = today.saturating_add(LEGACY_SPRING_MIGRATION_DAYS);
    item.pet_spring_expires_day = item.pet_spring_expires_day.max(migrated);
    item.pet_spring = 0;
    true
}
/// Highest 宠物资质 level and 坐骑升阶 tier.
pub const PROGRESSION_MAX_LEVEL: u8 = 10;
/// Highest 灵兽谷 floor a save may carry. A technical bound: the valley itself
/// has no last floor.
pub const VALLEY_FLOOR_MAX: u16 = 9_999;
/// Upper bound on any daily run counter a valid save may contain.
pub const MAX_DAILY_RUNS: u8 = 20;

fn schema_version() -> u32 {
    TRIAL_PROGRESS_SCHEMA_VERSION
}

/// Which trial dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Trial {
    /// 灵兽谷: pet dungeon on 天乾.
    BeastValley,
    /// 御风台: mount dungeon on 地兑.
    WindTerrace,
}

impl Trial {
    pub const ALL: [Self; 2] = [Self::BeastValley, Self::WindTerrace];

    /// Stable machine id (declaration, ledger, instance kind).
    pub fn id(self) -> &'static str {
        match self {
            Self::BeastValley => "beast_valley",
            Self::WindTerrace => "wind_terrace",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|trial| trial.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BeastValley => crate::tr!("灵兽谷"),
            Self::WindTerrace => crate::tr!("御风台"),
        }
    }
}

/// Daily reward runs used per trial. `day` is the server local day number
/// (days since 1970-01-01) the counters belong to; another day reads as 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialProgress {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub day: i32,
    #[serde(default)]
    pub beast_valley_runs: u8,
    #[serde(default)]
    pub wind_terrace_runs: u8,
    /// Highest 灵兽谷 floor ever cleared (0 = none). Never falls.
    #[serde(default)]
    pub beast_valley_best: u16,
    /// Next 灵兽谷 floor on `day` (0 = nothing cleared that day).
    #[serde(default)]
    pub beast_valley_next: u16,
}

/// What one cleared 灵兽谷 floor changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValleyClear {
    /// The floor credited to this character (a stronger party can not carry
    /// anybody past their own next floor).
    pub floor: u16,
    /// Cleared for the first time ever.
    pub first: bool,
}

impl Default for TrialProgress {
    fn default() -> Self {
        Self {
            schema_version: TRIAL_PROGRESS_SCHEMA_VERSION,
            day: 0,
            beast_valley_runs: 0,
            wind_terrace_runs: 0,
            beast_valley_best: 0,
            beast_valley_next: 0,
        }
    }
}

impl TrialProgress {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    /// Reward runs already used `today`.
    pub fn runs_on(&self, trial: Trial, today: i32) -> u8 {
        if self.day != today {
            return 0;
        }
        match trial {
            Trial::BeastValley => self.beast_valley_runs,
            Trial::WindTerrace => self.wind_terrace_runs,
        }
    }

    fn roll_day(&mut self, today: i32) {
        if self.day != today {
            self.day = today;
            self.beast_valley_runs = 0;
            self.wind_terrace_runs = 0;
            self.beast_valley_next = 0;
        }
    }

    /// 灵兽谷's floor for `today`: the one after the last floor cleared
    /// today; on a new day `back` floors below the best ever; `first` for a
    /// character who never cleared one.
    pub fn valley_floor(&self, today: i32, back: u16, first: u16) -> u16 {
        let floor = if self.day == today && self.beast_valley_next > 0 {
            self.beast_valley_next
        } else if self.beast_valley_best == 0 {
            first
        } else {
            self.beast_valley_best.saturating_sub(back)
        };
        floor.clamp(1, VALLEY_FLOOR_MAX)
    }

    /// Record a cleared 灵兽谷 floor. `todays` is [`Self::valley_floor`]
    /// before the clear; a lower floor never lowers it.
    pub fn record_valley_clear(&mut self, floor: u16, todays: u16, today: i32) -> ValleyClear {
        self.roll_day(today);
        let reach = todays.max(self.beast_valley_best.saturating_add(1));
        let credited = floor.min(reach).clamp(1, VALLEY_FLOOR_MAX);
        let first = credited > self.beast_valley_best;
        self.beast_valley_best = self.beast_valley_best.max(credited);
        self.beast_valley_next = credited.saturating_add(1).max(todays).min(VALLEY_FLOOR_MAX);
        ValleyClear {
            floor: credited,
            first,
        }
    }

    /// Count one reward run on `today` (the counters of another day reset).
    pub fn record_run(&mut self, trial: Trial, today: i32) {
        self.roll_day(today);
        let runs = match trial {
            Trial::BeastValley => &mut self.beast_valley_runs,
            Trial::WindTerrace => &mut self.wind_terrace_runs,
        };
        *runs = runs.saturating_add(1).min(MAX_DAILY_RUNS);
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != TRIAL_PROGRESS_SCHEMA_VERSION {
            return Err(format!(
                "unsupported trial progress schema version {} (supported {TRIAL_PROGRESS_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.beast_valley_runs > MAX_DAILY_RUNS || self.wind_terrace_runs > MAX_DAILY_RUNS {
            return Err("trial run counters are out of range".into());
        }
        if self.beast_valley_best > VALLEY_FLOOR_MAX || self.beast_valley_next > VALLEY_FLOOR_MAX {
            return Err("beast_valley floors are out of range".into());
        }
        Ok(())
    }
}

/// Validate the per-item progression values of one durable item.
pub fn validate_item(item: &crate::models::ItemSlot) -> Result<(), String> {
    if item.pet_spring > SPRING_MAX {
        return Err(crate::tr!(
            "{} has 灵泉值 {} above {SPRING_MAX}",
            item.name,
            item.pet_spring
        ));
    }
    if item.pet_spring_expires_day < 0 {
        return Err(crate::tr!(
            "{} has a negative 灵泉 expiry day {}",
            item.name,
            item.pet_spring_expires_day
        ));
    }
    if item.pet_aptitude > PROGRESSION_MAX_LEVEL || item.mount_tier > PROGRESSION_MAX_LEVEL {
        return Err(format!(
            "{} has a progression level above {PROGRESSION_MAX_LEVEL}",
            item.name
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_of_another_day_read_as_zero_and_reset_on_record() {
        // Arrange
        let mut progress = TrialProgress {
            day: 10,
            beast_valley_runs: 2,
            wind_terrace_runs: 1,
            ..TrialProgress::default()
        };

        // Act
        progress.record_run(Trial::WindTerrace, 11);

        // Assert
        assert_eq!(progress.runs_on(Trial::BeastValley, 11), 0);
        assert_eq!(progress.runs_on(Trial::WindTerrace, 11), 1);
        assert_eq!(progress.runs_on(Trial::WindTerrace, 10), 0);
    }

    #[test]
    fn a_new_day_starts_below_the_best_floor_and_the_day_climbs_from_there() {
        // Arrange
        let mut progress = TrialProgress {
            day: 10,
            beast_valley_best: 12,
            beast_valley_next: 13,
            ..TrialProgress::default()
        };

        // Act
        let same_day = progress.valley_floor(10, 1, 1);
        let next_day = progress.valley_floor(11, 1, 1);
        let again = progress.record_valley_clear(next_day, next_day, 11);
        let after = progress.valley_floor(11, 1, 1);

        // Assert
        assert_eq!((same_day, next_day, after), (13, 11, 12));
        assert_eq!(
            again,
            ValleyClear {
                floor: 11,
                first: false
            }
        );
        assert_eq!(progress.beast_valley_best, 12);
    }

    #[test]
    fn a_first_visit_starts_at_the_given_floor_and_counts_it() {
        // Arrange
        let mut progress = TrialProgress::default();
        let floor = progress.valley_floor(10, 1, 17);

        // Act
        let clear = progress.record_valley_clear(floor, floor, 10);

        // Assert
        assert_eq!(
            clear,
            ValleyClear {
                floor: 17,
                first: true
            }
        );
        assert_eq!(
            (progress.beast_valley_best, progress.valley_floor(10, 1, 17)),
            (17, 18)
        );
    }

    #[test]
    fn a_strong_party_carries_a_member_one_floor_at_most() {
        // Arrange
        let mut progress = TrialProgress {
            beast_valley_best: 4,
            ..TrialProgress::default()
        };

        // Act
        let clear = progress.record_valley_clear(40, 3, 10);

        // Assert
        assert_eq!(
            clear,
            ValleyClear {
                floor: 5,
                first: true
            }
        );
        assert_eq!(progress.beast_valley_best, 5);
    }

    #[test]
    fn a_lower_floor_keeps_todays_floor_and_the_best() {
        // Arrange
        let mut progress = TrialProgress {
            beast_valley_best: 12,
            ..TrialProgress::default()
        };

        // Act
        let clear = progress.record_valley_clear(8, 11, 10);

        // Assert
        assert_eq!(
            clear,
            ValleyClear {
                floor: 8,
                first: false
            }
        );
        assert_eq!(
            (progress.beast_valley_best, progress.valley_floor(10, 1, 1)),
            (12, 11)
        );
    }

    #[test]
    fn an_unknown_schema_version_fails_validation() {
        // Arrange
        let progress = TrialProgress {
            schema_version: 2,
            ..TrialProgress::default()
        };

        // Act
        let result = progress.validate();

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn out_of_range_item_progression_fails_validation() {
        // Arrange
        let item = crate::models::ItemSlot {
            name: "雪刃虎".into(),
            pet_aptitude: 11,
            ..Default::default()
        };

        // Act
        let result = validate_item(&item);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_legacy_spring_pool_becomes_a_seven_day_buff() {
        // Arrange
        let mut item = crate::models::ItemSlot {
            name: "雪刃虎".into(),
            pet_spring: 1_200,
            ..Default::default()
        };

        // Act
        let changed = migrate_legacy_spring(&mut item, 20_000);

        // Assert
        assert!(changed);
        assert_eq!((item.pet_spring, item.pet_spring_expires_day), (0, 20_007));
    }

    #[test]
    fn migration_keeps_a_later_expiry_and_ignores_empty_pools() {
        // Arrange
        let mut later = crate::models::ItemSlot {
            pet_spring: 5,
            pet_spring_expires_day: 20_010,
            ..Default::default()
        };
        let mut empty = crate::models::ItemSlot::default();

        // Act
        let changed = [
            migrate_legacy_spring(&mut later, 20_000),
            migrate_legacy_spring(&mut empty, 20_000),
        ];

        // Assert
        assert_eq!(changed, [true, false]);
        assert_eq!(later.pet_spring_expires_day, 20_010);
        assert_eq!(empty.pet_spring_expires_day, 0);
    }

    #[test]
    fn the_spring_buff_lasts_through_its_expiry_day() {
        // Arrange
        let expires_day = 20_007;

        // Act
        let active = [19_999, 20_007, 20_008].map(|today| spring_active(expires_day, today));

        // Assert
        assert_eq!(active, [true, true, false]);
        assert!(!spring_active(0, 0));
    }

    #[test]
    fn trial_ids_round_trip() {
        // Arrange
        let ids: Vec<&str> = Trial::ALL.iter().map(|trial| trial.id()).collect();

        // Act
        let parsed: Vec<Option<Trial>> = ids.iter().map(|id| Trial::from_id(id)).collect();

        // Assert
        assert_eq!(parsed, [Some(Trial::BeastValley), Some(Trial::WindTerrace)]);
    }
}
