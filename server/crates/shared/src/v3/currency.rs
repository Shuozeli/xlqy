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

/// The amount [`format_money_zh`] wrote; nothing for any other text.
pub fn parse_money_zh(text: &str) -> Option<u64> {
    let mut rest = text;
    let mut amount = 0_u64;
    for (unit, worth) in [('亿', 100_000_000_u64), ('万', 10_000), ('千', 1_000)] {
        if let Some((count, tail)) = rest.split_once(unit) {
            amount = amount.checked_add(count.parse::<u64>().ok()?.checked_mul(worth)?)?;
            rest = tail;
        }
    }
    if !rest.is_empty() {
        amount = amount.checked_add(rest.parse().ok()?)?;
    }
    (format_money_zh(amount) == text).then_some(amount)
}

/// `1234567` -> `"1,234,567"`: how an English text writes an amount.
pub fn format_money_commas(amount: u64) -> String {
    let digits = amount.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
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
    fn an_amount_in_words_is_read_back_and_other_texts_are_not() {
        // Arrange
        let amounts = [0, 850, 3_500, 125_350, 150_000_000, 3_000_000_001, u64::MAX];

        // Act
        let read = amounts.map(|amount| parse_money_zh(&format_money_zh(amount)));
        let others = ["", "万", "千里", "5 万", "05", "12000万", "+5", "三千"].map(parse_money_zh);

        // Assert
        assert_eq!(read, amounts.map(Some));
        assert_eq!(others, [None; 8]);
    }

    #[test]
    fn an_english_amount_has_commas() {
        // Arrange
        let amounts = [0, 999, 1_000, 1_234_567];

        // Act
        let shown = amounts.map(format_money_commas);

        // Assert
        assert_eq!(shown, ["0", "999", "1,000", "1,234,567"]);
    }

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
