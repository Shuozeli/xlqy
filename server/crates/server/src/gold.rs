//! Source `AddSpcGold` / `AddSpcStoreGold` (GameMain.cpp:6407-6431).
//!
//! Every change to carried or stored gold adds the signed amount and clamps
//! the balance to `0..=MAX_GOLD`. The source never refuses or warns at the
//! cap; the excess is simply not credited. Every grant, sale and transfer
//! goes through [`add_gold`] so no path can push a balance past the cap.

/// Dynamic XLQY 3.0 maximum carried/stored money (from `world_tables.fbs` v3 economy,
/// default `10^18` = 100 京, safely within both `u64` and SQLite `i64::MAX`).
pub fn max_money() -> u64 {
    crate::v3_config::current()
        .economy
        .currency
        .max_balance
        .min(i64::MAX as u64)
}

/// Legacy alias retained for callers expecting a constant cap; prefer [`max_money`].
pub const SOURCE_MAX_GOLD: u64 = xlqy3_shared::v3::currency::DEFAULT_MAX_MONEY;

/// Add `delta` to `balance`, clamped to `0..=max_money()`, and return the
/// change actually applied (negative for a debit).
pub fn add_gold(balance: &mut u64, delta: i128) -> i128 {
    let cap = max_money();
    let before = i128::from(*balance);
    let after = (before + delta).clamp(0, i128::from(cap));
    *balance = u64::try_from(after).expect("clamped to 0..=max_money");
    after - before
}

/// Credit `amount` and return what was actually credited (0 at the cap).
pub fn credit_gold(balance: &mut u64, amount: u64) -> u64 {
    u64::try_from(add_gold(balance, i128::from(amount)).max(0)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credit_below_the_cap_is_added_in_full() {
        // Arrange
        let mut gold = 1_000;

        // Act
        let credited = credit_gold(&mut gold, 500);

        // Assert
        assert_eq!((gold, credited), (1_500, 500));
    }

    #[test]
    fn a_credit_past_the_cap_stops_at_max_gold() {
        // Arrange
        let mut gold = SOURCE_MAX_GOLD - 10;

        // Act
        let credited = credit_gold(&mut gold, 1_000);

        // Assert
        assert_eq!((gold, credited), (SOURCE_MAX_GOLD, 10));
    }

    #[test]
    fn a_huge_credit_never_overflows() {
        // Arrange
        let mut gold = 5;

        // Act
        let credited = credit_gold(&mut gold, u64::MAX);

        // Assert
        assert_eq!((gold, credited), (SOURCE_MAX_GOLD, SOURCE_MAX_GOLD - 5));
    }

    #[test]
    fn a_debit_stops_at_zero() {
        // Arrange
        let mut gold = 30;

        // Act
        let change = add_gold(&mut gold, -100);

        // Assert
        assert_eq!((gold, change), (0, -30));
    }

    #[test]
    fn a_balance_already_over_the_cap_is_clamped_on_the_next_change() {
        // Arrange: a balance written before every path was capped.
        let mut gold = SOURCE_MAX_GOLD + 7;

        // Act
        let credited = credit_gold(&mut gold, 3);

        // Assert
        assert_eq!((gold, credited), (SOURCE_MAX_GOLD, 0));
    }
}
