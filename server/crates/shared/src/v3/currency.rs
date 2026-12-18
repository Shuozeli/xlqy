//! Single-currency 「钱」 arithmetic and Chinese `亿 / 万 / 千` formatting.

/// Default upper cap (`10^18` = 100 京), safely within both Rust `u64` and
/// SQLite signed 64-bit `INTEGER` (`i64::MAX` ≈ `9.22 × 10^18`).
pub const DEFAULT_MAX_MONEY: u64 = 1_000_000_000_000_000_000;

/// Visual magnitude tier used by Web/Desktop/Godot UIs to color-code amounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyColorTier {
    /// `< 1,000`
    Plain,
    /// `1,000 ..= 9,999`
    Thousand,
    /// `10,000 ..= 99,999,999`
    Wan,
    /// `>= 100,000,000`
    Yi,
}

pub fn money_color_tier(amount: u64) -> MoneyColorTier {
    if amount >= 100_000_000 {
        MoneyColorTier::Yi
    } else if amount >= 10_000 {
        MoneyColorTier::Wan
    } else if amount >= 1_000 {
        MoneyColorTier::Thousand
    } else {
        MoneyColorTier::Plain
    }
}

/// Format a `u64` amount of 「钱」 into readable Chinese `亿 / 万 / 千` units
/// so players never miscount zeros in stalls or direct trade.
///
/// Examples:
/// - `0` -> `"0"`
/// - `850` -> `"850"`
/// - `3_500` -> `"3千500"`
/// - `20_000` -> `"2万"`
/// - `125_000` -> `"12万5千"`
/// - `125_350` -> `"12万5千350"`
/// - `150_000_000` -> `"1亿5000万"`
/// - `1_000_000_000` -> `"10亿"`
pub fn format_money_zh(amount: u64) -> String {
    if amount == 0 {
        return "0".to_string();
    }

    let yi = amount / 100_000_000;
    let rem_after_yi = amount % 100_000_000;
    let wan = rem_after_yi / 10_000;
    let rem_after_wan = rem_after_yi % 10_000;
    let qian = rem_after_wan / 1_000;
    let tail = rem_after_wan % 1_000;

    let mut out = String::new();
    if yi > 0 {
        out.push_str(&format!("{yi}亿"));
    }
    if wan > 0 {
        out.push_str(&format!("{wan}万"));
    }
    if qian > 0 {
        out.push_str(&format!("{qian}千"));
    }
    if tail > 0 {
        out.push_str(&format!("{tail}"));
    }
    out
}

/// Format with the 「钱」 unit suffix (e.g. `"1亿5000万 钱"`).
pub fn format_money_zh_with_unit(amount: u64, unit: &str) -> String {
    format!("{} {}", format_money_zh(amount), unit)
}

/// Add `amount` to `balance`, clamped to `max_balance`. Returns actual credit.
pub fn credit_money(balance: &mut u64, amount: u64, max_balance: u64) -> u64 {
    let cap = max_balance.min(i64::MAX as u64);
    let before = (*balance).min(cap);
    let after = before.saturating_add(amount).min(cap);
    *balance = after;
    after.saturating_sub(before)
}

/// Attempt to spend `cost` from `balance` without underflow.
pub fn spend_money(balance: &mut u64, cost: u64) -> bool {
    match balance.checked_sub(cost) {
        Some(next) => {
            *balance = next;
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_chinese_units_clearly() {
        assert_eq!(format_money_zh(0), "0");
        assert_eq!(format_money_zh(850), "850");
        assert_eq!(format_money_zh(3_000), "3千");
        assert_eq!(format_money_zh(3_500), "3千500");
        assert_eq!(format_money_zh(100_000), "10万");
        assert_eq!(format_money_zh(125_000), "12万5千");
        assert_eq!(format_money_zh(125_350), "12万5千350");
        assert_eq!(format_money_zh(150_000_000), "1亿5000万");
        assert_eq!(format_money_zh(3_000_000_000), "30亿");
        assert_eq!(format_money_zh_with_unit(300_000, "钱"), "30万 钱");
    }

    #[test]
    fn u64_money_handles_well_past_2_1b_without_overflow() {
        let mut bal = 2_100_000_000_u64;
        let credited = credit_money(&mut bal, 50_000_000_000, DEFAULT_MAX_MONEY);
        assert_eq!(credited, 50_000_000_000);
        assert_eq!(bal, 52_100_000_000);
        assert_eq!(money_color_tier(bal), MoneyColorTier::Yi);
        assert!(spend_money(&mut bal, 50_000_000_000));
        assert_eq!(bal, 2_100_000_000);
        assert!(!spend_money(&mut bal, 3_000_000_000));
        assert_eq!(bal, 2_100_000_000);
    }

    #[test]
    fn credit_clamps_to_sqlite_safe_cap() {
        let mut bal = 10_u64;
        let credited = credit_money(&mut bal, u64::MAX, DEFAULT_MAX_MONEY);
        assert_eq!(bal, DEFAULT_MAX_MONEY);
        assert_eq!(credited, DEFAULT_MAX_MONEY - 10);
    }
}
