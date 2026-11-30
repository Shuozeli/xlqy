use serde::{Deserialize, Serialize};

/// Durable layout version of [`WelfareState`]. The server's save decoder
/// rejects any other value.
pub const SCHEMA_VERSION: u32 = 1;

/// 满级经验转元神 (design decision 3): experience gained while standing at the
/// stage cap converts at this rate, the remainder carried per character.
pub const EXP_PER_NUMEN: i64 = 100_000;

/// One grant made by the rewards systems, waiting (in memory only) for the
/// session to commit before it is written to the durable reward ledger.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewardGrant {
    /// Stable source code, e.g. `activity_chest:80`, `sign_in`, `exp_to_numen`.
    pub source: String,
    pub day: i32,
    pub gold: i64,
    pub numen: i64,
    pub item_gold: i64,
    /// Item name and quantity.
    pub items: Vec<(String, u32)>,
}

/// Per-character 福利 state, stored in the player save.
///
/// Daily fields belong to `day` (server local calendar day number) and are
/// cleared when the day changes; `week_item_gold` belongs to `week` (the day
/// number of that week's Monday); the 签到 mask belongs to `sign_month`
/// (YYYYMM). Every field is written on save; a missing struct (saves made
/// before 2026-11-19) decodes as [`WelfareState::default`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WelfareState {
    pub schema_version: u32,
    /// Calendar day of the daily counters; 0 before the first use.
    pub day: i32,
    /// 活跃度 today, capped at 100.
    pub points: u16,
    /// 循环任务 completions (`Day/循环活动`, at most 10) already converted.
    pub cycle_counted: u8,
    /// Online seconds today (counted on the minute boundary).
    pub online_secs: u32,
    pub online_points: u16,
    pub event_points: u16,
    pub boss_points: u16,
    /// 每日委托 points (hook; the commissions are a later batch).
    pub commission_points: u16,
    /// 通天塔 points (one floor cleared today). Added after schema 1 shipped
    /// in the rewards batch; a schema-1 record written before it lacks the
    /// field and decodes as 0 (nothing earned yet today).
    #[serde(default)]
    pub tower_points: u16,
    /// 灵兽谷 / 御风台 points (one trial cleared today, pet/mount
    /// progression). Absent in older schema-1 records: decodes as 0.
    #[serde(default)]
    pub trial_points: u16,
    /// Bit `t` set when the chest of tier `t` (20/40/60/80/100) was claimed.
    pub chests_claimed: u8,
    /// 签到 month as YYYYMM; 0 before the first sign-in.
    pub sign_month: u32,
    /// Bit `d - 1` set for each signed day of `sign_month`.
    pub sign_mask: u32,
    /// Bit `m` set when milestone `m` (7/14/21/28 days) was granted.
    pub sign_milestones: u8,
    /// Day number of the Monday that starts the `week_item_gold` week.
    pub week: i32,
    /// 元宝 granted by the rewards systems this week.
    pub week_item_gold: u32,
    /// Batch 4 周活跃: sum of the daily 活跃度 gained in `week` (absent in
    /// older schema-1 records: decodes as 0).
    #[serde(default)]
    pub week_points: u32,
    /// Batch 4: bit `t` set when the 周活跃 chest of tier `t` (300/500/700)
    /// was claimed in `week`.
    #[serde(default)]
    pub week_chests_claimed: u8,
    /// Capped experience carried toward the next 元神 (`< EXP_PER_NUMEN`).
    pub cap_exp_remainder: i64,
    /// 元神 minted from capped experience not yet written to the ledger.
    pub cap_numen_unledgered: i64,
    /// Grants of the current command, flushed to the ledger after commit.
    #[serde(skip)]
    pub pending_grants: Vec<RewardGrant>,
}

impl Default for WelfareState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            day: 0,
            points: 0,
            cycle_counted: 0,
            online_secs: 0,
            online_points: 0,
            event_points: 0,
            boss_points: 0,
            commission_points: 0,
            tower_points: 0,
            trial_points: 0,
            chests_claimed: 0,
            sign_month: 0,
            sign_mask: 0,
            sign_milestones: 0,
            week: 0,
            week_item_gold: 0,
            week_points: 0,
            week_chests_claimed: 0,
            cap_exp_remainder: 0,
            cap_numen_unledgered: 0,
            pending_grants: Vec::new(),
        }
    }
}

impl WelfareState {
    /// Convert positive experience gained at the stage cap. Returns the whole
    /// 元神 minted; the fraction stays in `cap_exp_remainder`.
    pub fn convert_capped_exp(&mut self, gained: i64) -> i64 {
        if gained <= 0 {
            return 0;
        }
        let total = self.cap_exp_remainder.max(0).saturating_add(gained);
        let minted = total / EXP_PER_NUMEN;
        self.cap_exp_remainder = total % EXP_PER_NUMEN;
        self.cap_numen_unledgered = self.cap_numen_unledgered.saturating_add(minted);
        minted
    }

    /// Validate a decoded durable record.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported welfare schema version {} (supported {SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.points > 100
            || self.tower_points > 10
            || self.trial_points > 10
            || self.cycle_counted > 10
            || self.chests_claimed >= 1 << 5
            || self.week_chests_claimed >= 1 << 3
            || self.week_points > 7 * 100
            || self.sign_milestones >= 1 << 4
            || !(0..EXP_PER_NUMEN).contains(&self.cap_exp_remainder)
            || self.cap_numen_unledgered < 0
        {
            return Err("welfare counters are out of range".into());
        }
        Ok(())
    }
}
