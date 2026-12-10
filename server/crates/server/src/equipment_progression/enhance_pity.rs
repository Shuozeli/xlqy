//! 强化保底 (design §7.4, decision 15, 2026-11-19; not in the original).
//!
//! Each failed 强化 adds that star's success percentage (at least 1) to the
//! character's pity points; at [`THRESHOLD`] points the next 强化 succeeds
//! whatever the roll, and any success resets the points. A low-odds star
//! therefore needs more failures (a 40% star at most 5 failures in a row,
//! a 10% star 20, a 1% star 200) — about twice the expected attempts. The
//! points are saved with the character and shown after every attempt.
use xlqy3_shared::equipment_progression::EquipmentProgress;

/// Points at which the next enhancement is guaranteed.
pub(crate) const THRESHOLD: u32 = 200;

/// Whether the next enhancement succeeds regardless of the roll.
pub(crate) fn guaranteed(progress: &EquipmentProgress) -> bool {
    progress.enhance_pity_points >= THRESHOLD
}

/// Account one attempt at a star whose success chance is `success_percent`.
pub(crate) fn record(progress: &mut EquipmentProgress, succeeded: bool, success_percent: u32) {
    progress.enhance_pity_points = if succeeded {
        0
    } else {
        progress
            .enhance_pity_points
            .saturating_add(success_percent.max(1))
            .min(THRESHOLD)
    };
}

/// Shown when the guarantee decided the attempt.
pub(crate) const GUARANTEED_MESSAGE: &str = "强化保底生效，本次强化必定成功";

/// The points line shown after a failed attempt.
pub(crate) fn status_message(progress: &EquipmentProgress) -> String {
    if guaranteed(progress) {
        xlqy3_shared::tr!(fmt "强化保底：{THRESHOLD}/{THRESHOLD}，下一次强化必定成功")
    } else {
        xlqy3_shared::tr!(
            "强化保底：{}/{THRESHOLD}（满了下一次强化必定成功）",
            progress.enhance_pity_points
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_accumulate_the_star_chance_until_the_guarantee() {
        // Arrange
        let mut progress = EquipmentProgress::default();

        // Act
        for _ in 0..4 {
            record(&mut progress, false, 40);
        }
        let before_fifth = guaranteed(&progress);
        record(&mut progress, false, 40);

        // Assert
        assert!(!before_fifth);
        assert_eq!(progress.enhance_pity_points, THRESHOLD);
        assert!(guaranteed(&progress));
        assert_eq!(
            status_message(&progress),
            "强化保底：200/200，下一次强化必定成功"
        );
    }

    #[test]
    fn a_success_resets_the_points() {
        // Arrange
        let mut progress = EquipmentProgress {
            enhance_pity_points: 150,
            ..EquipmentProgress::default()
        };

        // Act
        record(&mut progress, true, 10);

        // Assert
        assert_eq!(progress.enhance_pity_points, 0);
    }

    #[test]
    fn a_zero_percent_failure_still_counts_one_point() {
        // Arrange
        let mut progress = EquipmentProgress::default();

        // Act
        record(&mut progress, false, 0);

        // Assert
        assert_eq!(progress.enhance_pity_points, 1);
    }
}
