//! Source `KsSpc::m_Recover[4]` reserve banks.
//!
//! The selected Windows server stores these four signed integers with the
//! character and consumes them during `SpcOnTimer`, after ordinary recovery
//! effects. A full pool leaves its reserve untouched.

use xlqy3_shared::models::PlayerState;

pub const LIFE: usize = 0;
pub const THEW: usize = 1;
pub const MANA: usize = 2;
pub const DANDER: usize = 3;
pub const COUNT: usize = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickOutcome {
    pub consumed: [i32; COUNT],
    pub pool_changed: [bool; COUNT],
}

impl TickOutcome {
    pub fn changed(self) -> bool {
        self.consumed.iter().any(|value| *value != 0)
    }

    #[cfg(test)]
    pub fn life_changed(self) -> bool {
        self.pool_changed[LIFE]
    }
}

/// Exact `AddSpcRecover` signed addition for a valid source kind.
///
/// The Windows switch silently ignores an unknown kind. Valid calls publish
/// even when `value` is zero, so the caller receives `Some(false)` rather than
/// treating that case as an invalid host call.
pub fn add(player: &mut PlayerState, kind: i32, value: i32) -> Option<bool> {
    let index = usize::try_from(kind).ok().filter(|index| *index < COUNT)?;
    let before = player.pools.recovery_reserves[index];
    player.pools.recovery_reserves[index] = before.wrapping_add(value);
    Some(player.pools.recovery_reserves[index] != before)
}

pub fn get(player: &PlayerState, kind: i32) -> Option<i32> {
    let index = usize::try_from(kind).ok().filter(|index| *index < COUNT)?;
    Some(player.pools.recovery_reserves[index])
}

/// Consume one source one-second reserve slice after normal recovery effects.
#[cfg(test)]
pub fn tick(player: &mut PlayerState) -> TickOutcome {
    tick_with_maxima(
        player,
        [
            player.derived.life_max,
            player.derived.thew_max,
            player.derived.mana_max,
            player.derived.dander_max,
        ],
    )
}

/// Consume one source one-second reserve slice against an already rebuilt
/// GetSpcState maximum set. The session uses this form so passive and active
/// skill maxima participate without being written back into equipment bases.
pub fn tick_with_maxima(player: &mut PlayerState, maxima: [i32; COUNT]) -> TickOutcome {
    let mut outcome = TickOutcome::default();
    for index in 0..COUNT {
        let reserve = player.pools.recovery_reserves[index];
        let current = match index {
            LIFE => player.pools.life,
            THEW => player.pools.thew,
            MANA => player.pools.mana,
            DANDER => player.pools.dander,
            _ => unreachable!(),
        };
        let maximum = maxima[index];
        let missing = maximum.wrapping_sub(current);
        if reserve <= 0 || missing <= 0 {
            continue;
        }

        let consumed = reserve.min(missing);
        player.pools.recovery_reserves[index] = reserve.wrapping_sub(consumed);
        let after = crate::effects::source_add_resource(current, consumed, maximum);
        match index {
            LIFE => player.pools.life = after,
            THEW => player.pools.thew = after,
            MANA => player.pools.mana = after,
            DANDER => player.pools.dander = after,
            _ => unreachable!(),
        }
        outcome.consumed[index] = consumed;
        outcome.pool_changed[index] = after != current;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_tick_consumes_only_each_missing_pool_and_retains_full_reserves() {
        let mut player = PlayerState {
            pools: xlqy3_shared::models::PlayerPools {
                life: 90,
                thew: 100,
                mana: 45,
                dander: 8,
                recovery_reserves: [20, 30, 5, 3],
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                thew_max: 100,
                mana_max: 50,
                dander_max: 10,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        let outcome = tick(&mut player);
        assert_eq!(outcome.consumed, [10, 0, 5, 2]);
        assert_eq!(outcome.pool_changed, [true, false, true, true]);
        assert_eq!(
            (
                player.pools.life,
                player.pools.thew,
                player.pools.mana,
                player.pools.dander
            ),
            (100, 100, 50, 10)
        );
        assert_eq!(player.pools.recovery_reserves, [10, 30, 0, 1]);
        assert!(outcome.changed());
        assert!(outcome.life_changed());

        let mut skill_extended = PlayerState {
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                thew: 100,
                mana: 100,
                dander: 100,
                recovery_reserves: [30, 0, 0, 0],
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                thew_max: 100,
                mana_max: 100,
                dander_max: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let outcome = tick_with_maxima(&mut skill_extended, [150, 100, 100, 100]);
        assert_eq!(outcome.consumed, [30, 0, 0, 0]);
        assert_eq!(skill_extended.pools.life, 130);
        assert_eq!(skill_extended.derived.life_max, 100);
    }

    #[test]
    fn source_add_wraps_and_invalid_kinds_are_silent_noops() {
        let mut player = PlayerState {
            pools: xlqy3_shared::models::PlayerPools {
                recovery_reserves: [i32::MAX, 0, -5, 0],
                ..Default::default()
            },
            ..PlayerState::default()
        };
        assert_eq!(add(&mut player, 0, 1), Some(true));
        assert_eq!(player.pools.recovery_reserves[LIFE], i32::MIN);
        assert_eq!(add(&mut player, 1, 0), Some(false));
        let before = player.pools.recovery_reserves;
        assert_eq!(add(&mut player, -1, 99), None);
        assert_eq!(add(&mut player, 4, 99), None);
        assert_eq!(player.pools.recovery_reserves, before);
        assert_eq!(get(&player, 2), Some(-5));
        assert_eq!(get(&player, 7), None);
    }
}
