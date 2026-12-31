//! 钱 in words and colours.

/// Format a `u64` amount of single currency 「钱」 into Chinese `亿 / 万 / 千`,
/// or with thousands commas in another language.
pub fn format_money_zh(amount: u64) -> String {
    if amount == 0 {
        return "0".to_string();
    }
    if !counts_in_wan() {
        return format_money_commas(amount);
    }
    let yi = amount / 100_000_000;
    let rem_yi = amount % 100_000_000;
    let wan = rem_yi / 10_000;
    let rem_wan = rem_yi % 10_000;
    let qian = rem_wan / 1_000;
    let tail = rem_wan % 1_000;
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

/// Only Chinese counts in 万 and 亿.
fn counts_in_wan() -> bool {
    crate::i18n::ui_locale() == crate::i18n::Locale::ZhCn
}

/// `12.34` of a unit, without closing zeros: `1234`/100 -> `12.34`.
fn two_places(hundredths: u64) -> String {
    let (whole, rest) = (hundredths / 100, hundredths % 100);
    match rest {
        0 => whole.to_string(),
        rest if rest % 10 == 0 => format!("{whole}.{}", rest / 10),
        rest => format!("{whole}.{rest:02}"),
    }
}

/// Format an integer with ASCII thousands commas (e.g. `99960` -> `"99,960"`).
pub fn format_money_commas(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut parts = Vec::new();
    while n > 0 {
        if n >= 1000 {
            parts.push(format!("{:03}", n % 1000));
        } else {
            parts.push(format!("{n}"));
        }
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

/// Compact, bounded-width money readout for tight HUD/bag/shop slots so text
/// never overflows its recessed box at any magnitude from `0` to `u64::MAX`:
/// - `< 10_000_000` (under 1000万): exact commas (`99,960`, `1,250,000`)
/// - `10_000_000..100_000_000`: compact `万` (`1234.56万`, `5000万`)
/// - `100_000_000..1_000_000_000_000`: compact `亿/万` (`1亿2345万`, `1亿`)
/// - `>= 1_000_000_000_000`: compact `万亿` (`1.23万亿`)
pub fn format_compact_money_zh(amount: u64) -> String {
    if amount < 10_000_000 {
        return format_money_commas(amount);
    }
    if !counts_in_wan() {
        // `12.34M`, `1.23B`, `1.23T`.
        let (unit, letter) = match amount {
            1_000_000_000_000.. => (1_000_000_000_000, "T"),
            1_000_000_000.. => (1_000_000_000, "B"),
            _ => (1_000_000, "M"),
        };
        return format!("{}{letter}", two_places(amount / (unit / 100)));
    }
    if amount < 100_000_000 {
        return format!("{}万", two_places(amount / 100));
    }
    if amount < 1_000_000_000_000 {
        let yi = amount / 100_000_000;
        let wan = (amount % 100_000_000) / 10_000;
        return if wan == 0 {
            format!("{yi}亿")
        } else {
            format!("{yi}亿{wan}万")
        };
    }
    format!("{}万亿", two_places(amount / 10_000_000_000))
}

/// RGB tier color for 「钱」 magnitudes (plain / 千 / 万 / 亿).
pub fn money_tier_rgb(amount: u64) -> [u8; 3] {
    if amount >= 100_000_000 {
        [255, 143, 61] // 亿档：橙金高亮
    } else if amount >= 10_000 {
        [236, 198, 116] // 万档：明金
    } else if amount >= 1_000 {
        [242, 235, 184] // 千档：浅金
    } else {
        [245, 240, 227] // 常规白
    }
}

/// Live Chinese readout shown next to a stall price input box so players never
/// miscount zeros (e.g. `"150000000"` -> `"1亿5000万 钱"`).
pub fn stall_price_input_readout(raw_input: &str) -> String {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return crate::tr!("请输入单价（钱）").to_string();
    }
    match trimmed.parse::<u64>() {
        Ok(val) => crate::tr!("{} 钱（0% 交易税）", format_money_zh(val)),
        Err(_) => crate::tr!("价格格式无效").to_string(),
    }
}
