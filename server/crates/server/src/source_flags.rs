//! Authoritative implementation of the Windows server's `KsSpc::m_Flags`.
//!
//! Values are remaining seconds, but `SpcOnTimer` changes them only at each
//! character's online-minute boundary. Automatic rewards are tested after the
//! 60-second subtraction, which makes a value of exactly 60 expire without a
//! final reward tick.

use anyhow::{anyhow, Result};
use xlqy3_shared::formulas::add_exp;
use xlqy3_shared::models::PlayerState;

pub(crate) const COUNT: usize = 20;
pub(crate) const DOUBLE_EXP: usize = 0;
pub(crate) const DOUBLE_NUMEN: usize = 1;
pub(crate) const AUTO_EXP: usize = 2;
pub(crate) const AUTO_NUMEN: usize = 3;
pub(crate) const DOUBLE_FAVOR: usize = 4;
#[allow(dead_code)] // Consumed when authoritative pet combat EXP lands in PET.
pub(crate) const DOUBLE_PET_EXP: usize = 5;
pub(crate) const DOUBLE_LIVE_EXP: usize = 6;
pub(crate) const HIDE: usize = 7;
pub(crate) const FORBID_CHAT: usize = 8;
pub(crate) const PUNISH: usize = 9;
pub(crate) const BLOCK: usize = 10;
pub(crate) const DOUBLE_ATTACK: usize = 11;
pub(crate) const DOUBLE_DEFENCE: usize = 12;
pub(crate) const DOUBLE_PLAYER_DAMAGE: usize = 13;
pub(crate) const DOUBLE_LIFE: usize = 14;
pub(crate) const TRIPLE_EXP: usize = 15;
pub(crate) const TRIPLE_NUMEN: usize = 16;
pub(crate) const DOUBLE_AUTO_EXP: usize = 17;
pub(crate) const DOUBLE_AUTO_NUMEN: usize = 18;

/// `SendSpcFlags`/`SendSpcFlagTime` identities that call
/// `KmMenu::NewSysSkill`, in the source's ascending flag-index order.
pub(crate) const STATUS_FLAGS: [(usize, &str); 15] = [
    (DOUBLE_EXP, xlqy3_shared::tr!("双倍经验")),
    (DOUBLE_NUMEN, xlqy3_shared::tr!("双倍元神")),
    (AUTO_EXP, xlqy3_shared::tr!("挂机经验")),
    (AUTO_NUMEN, xlqy3_shared::tr!("挂机元神")),
    (DOUBLE_FAVOR, xlqy3_shared::tr!("双倍好感")),
    (DOUBLE_PET_EXP, xlqy3_shared::tr!("双倍宠物")),
    (DOUBLE_LIVE_EXP, xlqy3_shared::tr!("双倍熟练")),
    (DOUBLE_ATTACK, xlqy3_shared::tr!("双倍攻击")),
    (DOUBLE_DEFENCE, xlqy3_shared::tr!("双倍防御")),
    (DOUBLE_PLAYER_DAMAGE, xlqy3_shared::tr!("双倍伤害")),
    (DOUBLE_LIFE, xlqy3_shared::tr!("双倍生命")),
    (TRIPLE_EXP, xlqy3_shared::tr!("三倍经验")),
    (TRIPLE_NUMEN, xlqy3_shared::tr!("三倍元神")),
    (DOUBLE_AUTO_EXP, xlqy3_shared::tr!("双挂经验")),
    (DOUBLE_AUTO_NUMEN, xlqy3_shared::tr!("双挂元神")),
];

const AUTO_REWARD_BY_ASCENSION: [i32; 6] = [100, 200, 300, 400, 500, 500];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Change {
    pub changed: bool,
    /// A flag whose active edge affects derived attributes changed state.
    pub attributes_changed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MinuteOutcome {
    pub changed: bool,
    pub attributes_changed: bool,
    pub exp_added: i64,
    pub numen_added: i32,
    pub leveled_up: bool,
}

pub(crate) fn index(value: i64) -> Result<usize> {
    let value =
        usize::try_from(value).map_err(|_| anyhow!("source flag index {value} is negative"))?;
    anyhow::ensure!(
        value < COUNT,
        "source flag index {value} is outside 0..{COUNT}"
    );
    Ok(value)
}

pub(crate) fn active(player: &PlayerState, flag: usize) -> bool {
    player.clocks.source_flags.get(flag).copied().unwrap_or(0) > 0
}

pub(crate) fn get(player: &PlayerState, flag: i64) -> Result<i32> {
    Ok(player.clocks.source_flags[index(flag)?])
}

/// Both source task hosts named `SetFlagTime` and `AddFlagTime` call this same
/// additive server function. Negative totals clamp to zero.
pub(crate) fn add(player: &mut PlayerState, flag: i64, seconds: i64) -> Result<Change> {
    let flag = index(flag)?;
    let before = player.clocks.source_flags[flag];
    let after = i64::from(before)
        .checked_add(seconds)
        .ok_or_else(|| anyhow!("source flag time addition overflow"))?
        .clamp(0, i64::from(i32::MAX));
    let after = i32::try_from(after).expect("source flag time was clamped to i32");
    player.clocks.source_flags[flag] = after;
    Ok(Change {
        changed: after != before,
        attributes_changed: matches!(flag, DOUBLE_ATTACK | DOUBLE_DEFENCE | DOUBLE_LIFE)
            && (before > 0) != (after > 0),
    })
}

pub(crate) fn combat_exp(player: &PlayerState, value: i64) -> i64 {
    value.saturating_mul(if active(player, TRIPLE_EXP) {
        3
    } else if active(player, DOUBLE_EXP) {
        2
    } else {
        1
    })
}

pub(crate) fn combat_numen(player: &PlayerState, value: i32) -> i32 {
    value.saturating_mul(if active(player, TRIPLE_NUMEN) {
        3
    } else if active(player, DOUBLE_NUMEN) {
        2
    } else {
        1
    })
}

pub(crate) fn favor(player: &PlayerState, value: i32) -> i32 {
    value.saturating_mul(if active(player, DOUBLE_FAVOR) { 2 } else { 1 })
}

pub(crate) fn live_exp(player: &PlayerState, value: i32) -> i32 {
    value.saturating_mul(if active(player, DOUBLE_LIVE_EXP) {
        2
    } else {
        1
    })
}

pub(crate) fn player_damage(player: &PlayerState, value: i32) -> i32 {
    value.saturating_mul(if active(player, DOUBLE_PLAYER_DAMAGE) {
        2
    } else {
        1
    })
}

/// Execute the minute portion of `SpcOnTimer`. Call only after incrementing
/// `online_time_secs` to a multiple of 60.
pub(crate) fn tick_minute(player: &mut PlayerState) -> MinuteOutcome {
    let before_attribute_flags = [
        active(player, DOUBLE_ATTACK),
        active(player, DOUBLE_DEFENCE),
        active(player, DOUBLE_LIFE),
    ];
    let mut outcome = MinuteOutcome::default();
    for value in &mut player.clocks.source_flags {
        if *value > 0 {
            *value = value.saturating_sub(60).max(0);
            outcome.changed = true;
        }
    }
    let after_attribute_flags = [
        active(player, DOUBLE_ATTACK),
        active(player, DOUBLE_DEFENCE),
        active(player, DOUBLE_LIFE),
    ];
    outcome.attributes_changed = before_attribute_flags != after_attribute_flags;

    let base = AUTO_REWARD_BY_ASCENSION
        [usize::from(player.profile.asc_class as u8).min(AUTO_REWARD_BY_ASCENSION.len() - 1)];
    let exp = i64::from(base)
        .saturating_mul(i64::from(active(player, AUTO_EXP)))
        .saturating_add(i64::from(base * 2) * i64::from(active(player, DOUBLE_AUTO_EXP)));
    let numen = (base / 10)
        .saturating_mul(i32::from(active(player, AUTO_NUMEN)))
        .saturating_add((base / 5).saturating_mul(i32::from(active(player, DOUBLE_AUTO_NUMEN))));
    if exp > 0 {
        let before = player.progress.exp;
        let (leveled, _) = add_exp(player, exp);
        outcome.exp_added = player.progress.exp.saturating_sub(before);
        outcome.leveled_up = leveled;
        outcome.changed = true;
        outcome.attributes_changed |= leveled;
    }
    if numen > 0 {
        let before = player.progress.numen;
        player.progress.numen = player.progress.numen.saturating_add(numen).max(0);
        outcome.numen_added = player.progress.numen.saturating_sub(before);
        outcome.changed |= outcome.numen_added != 0;
    }
    outcome
}

/// Migrate the temporary web implementation that stored counters under
/// `task_vars["source_flag:<index>"]`. Returns whether anything changed.
pub(crate) fn migrate_task_vars(player: &mut PlayerState) -> bool {
    let keys: Vec<String> = player
        .quests
        .task_vars
        .keys()
        .filter(|key| key.starts_with("source_flag:"))
        .cloned()
        .collect();
    let mut changed = false;
    for key in keys {
        let Some(raw_index) = key.strip_prefix("source_flag:") else {
            continue;
        };
        let Ok(flag) = raw_index.parse::<usize>() else {
            continue;
        };
        if flag >= COUNT {
            continue;
        }
        if let Some(value) = player.quests.task_vars.remove(&key) {
            player.clocks.source_flags[flag] = value.max(0);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additive_hosts_clamp_and_validate_indices() {
        let mut player = PlayerState::default();
        assert!(add(&mut player, 0, 90).unwrap().changed);
        assert_eq!(get(&player, 0).unwrap(), 90);
        add(&mut player, 0, -100).unwrap();
        assert_eq!(get(&player, 0).unwrap(), 0);
        assert!(add(&mut player, -1, 1).is_err());
        assert!(get(&player, 20).is_err());
    }

    #[test]
    fn minute_decrements_before_automatic_rewards() {
        let mut player = PlayerState::default();
        player.clocks.source_flags[AUTO_EXP] = 60;
        player.clocks.source_flags[AUTO_NUMEN] = 120;
        let outcome = tick_minute(&mut player);
        assert_eq!(player.clocks.source_flags[AUTO_EXP], 0);
        assert_eq!(player.clocks.source_flags[AUTO_NUMEN], 60);
        assert_eq!(outcome.exp_added, 0);
        assert_eq!(outcome.numen_added, 10);
    }

    #[test]
    fn triple_reward_flags_take_precedence_over_double_flags() {
        let mut player = PlayerState::default();
        player.clocks.source_flags[DOUBLE_EXP] = 1;
        player.clocks.source_flags[TRIPLE_EXP] = 1;
        player.clocks.source_flags[DOUBLE_NUMEN] = 1;
        player.clocks.source_flags[TRIPLE_NUMEN] = 1;
        assert_eq!(combat_exp(&player, 7), 21);
        assert_eq!(combat_numen(&player, 7), 21);
    }

    #[test]
    fn independent_reward_and_damage_flags_use_source_multipliers() {
        let mut player = PlayerState::default();
        player.clocks.source_flags[DOUBLE_FAVOR] = 1;
        player.clocks.source_flags[DOUBLE_LIVE_EXP] = 1;
        player.clocks.source_flags[DOUBLE_PLAYER_DAMAGE] = 1;
        assert_eq!(favor(&player, 7), 14);
        assert_eq!(live_exp(&player, 7), 14);
        assert_eq!(player_damage(&player, 7), 14);
    }

    #[test]
    fn temporary_task_var_keys_migrate_once() {
        let mut player = PlayerState::default();
        player.quests.task_vars.insert("source_flag:17".into(), 125);
        player.quests.task_vars.insert("source_flag:99".into(), 9);
        assert!(migrate_task_vars(&mut player));
        assert_eq!(player.clocks.source_flags[17], 125);
        assert!(!player.quests.task_vars.contains_key("source_flag:17"));
        assert_eq!(player.quests.task_vars["source_flag:99"], 9);
        assert!(!migrate_task_vars(&mut player));
    }

    #[test]
    fn status_flag_projection_matches_send_spc_flags_order() {
        assert_eq!(
            STATUS_FLAGS,
            [
                (0, "双倍经验"),
                (1, "双倍元神"),
                (2, "挂机经验"),
                (3, "挂机元神"),
                (4, "双倍好感"),
                (5, "双倍宠物"),
                (6, "双倍熟练"),
                (11, "双倍攻击"),
                (12, "双倍防御"),
                (13, "双倍伤害"),
                (14, "双倍生命"),
                (15, "三倍经验"),
                (16, "三倍元神"),
                (17, "双挂经验"),
                (18, "双挂元神"),
            ]
        );
    }
}
