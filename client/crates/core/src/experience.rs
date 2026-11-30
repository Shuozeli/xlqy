//! Source level-experience rules shared by every client view.
//!
//! Classes 0-3 store cumulative experience against `level^4` (times
//! `2^class` above class 1); classes 4-5 store per-level experience against
//! the external `升级经验` table (server `formulas::exp_for_next_level_at_class`).
use crate::AscensionClass;

/// Cumulative (classes 0-3) or per-level (classes 4-5) experience at which a
/// character of `level` levels up.
pub fn source_level_experience(level: i64, class: AscensionClass) -> i64 {
    let source_class = class.source_level();
    if source_class >= 4 {
        return HIGH_ASCENSION_EXP
            .get(level.saturating_sub(90).max(0) as usize)
            .copied()
            .unwrap_or(0);
    }
    let base = level.max(0).saturating_pow(4);
    if source_class > 1 {
        base.saturating_mul(1_i64 << source_class)
    } else {
        base
    }
}

/// Status.cpp KmStatus::Update: the experience bar shows progress inside the
/// current level, `(exp - threshold(level-1), threshold(level) - threshold(level-1))`.
/// Returns `(position, maximum)`.
pub fn source_level_progress(level: i64, exp: i64, class: AscensionClass) -> (i64, i64) {
    if class.source_level() >= 4 {
        return (exp.max(0), source_level_experience(level, class));
    }
    let previous = source_level_experience(level - 1, class);
    let next = source_level_experience(level, class);
    (
        exp.saturating_sub(previous).max(0),
        next.saturating_sub(previous).max(0),
    )
}

const HIGH_ASCENSION_EXP: [i64; 61] = [
    50_000_000,
    55_000_000,
    60_000_000,
    65_000_000,
    70_000_000,
    75_000_000,
    80_000_000,
    85_000_000,
    90_000_000,
    100_000_000,
    120_000_000,
    140_000_000,
    160_000_000,
    180_000_000,
    200_000_000,
    220_000_000,
    240_000_000,
    260_000_000,
    280_000_000,
    300_000_000,
    350_000_000,
    400_000_000,
    450_000_000,
    500_000_000,
    550_000_000,
    600_000_000,
    700_000_000,
    800_000_000,
    900_000_000,
    1_000_000_000,
    1_100_000_000,
    1_200_000_000,
    1_300_000_000,
    1_400_000_000,
    1_500_000_000,
    1_600_000_000,
    1_700_000_000,
    1_800_000_000,
    1_900_000_000,
    2_000_000_000,
    2_100_000_000,
    2_200_000_000,
    2_300_000_000,
    2_400_000_000,
    2_500_000_000,
    2_600_000_000,
    2_700_000_000,
    2_800_000_000,
    2_900_000_000,
    3_000_000_000,
    3_100_000_000,
    3_200_000_000,
    3_300_000_000,
    3_400_000_000,
    3_500_000_000,
    3_600_000_000,
    3_700_000_000,
    3_800_000_000,
    3_900_000_000,
    4_000_000_000,
    5_000_000_000,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_level_up_shows_an_empty_bar() {
        // Arrange
        let exp = 10_i64.pow(4);

        // Act
        let progress = source_level_progress(11, exp, AscensionClass::Mortal);

        // Assert
        assert_eq!(progress, (0, 11_i64.pow(4) - 10_i64.pow(4)));
    }

    #[test]
    fn ascended_classes_scale_both_thresholds() {
        // Arrange
        let exp = 10_i64.pow(4) * 4 + 100;

        // Act
        let progress = source_level_progress(11, exp, AscensionClass::Second);

        // Assert
        assert_eq!(progress, (100, (11_i64.pow(4) - 10_i64.pow(4)) * 4));
    }

    #[test]
    fn high_ascension_uses_per_level_experience() {
        // Arrange
        let exp = 1_000;

        // Act
        let progress = source_level_progress(91, exp, AscensionClass::Fourth);

        // Assert
        assert_eq!(progress, (1_000, 55_000_000));
    }
}
