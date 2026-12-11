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
}

impl Default for TrialProgress {
    fn default() -> Self {
        Self {
            schema_version: TRIAL_PROGRESS_SCHEMA_VERSION,
            day: 0,
            beast_valley_runs: 0,
            wind_terrace_runs: 0,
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

    /// Count one reward run on `today` (the counters of another day reset).
    pub fn record_run(&mut self, trial: Trial, today: i32) {
        if self.day != today {
            self.day = today;
            self.beast_valley_runs = 0;
            self.wind_terrace_runs = 0;
        }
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
