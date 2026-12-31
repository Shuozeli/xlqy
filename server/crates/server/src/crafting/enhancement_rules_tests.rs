use super::*;

/// The 90-level 神器 piece the goals are stated for.
const FACTOR: f64 = 90.0 * 4.0;
const PIECES: f64 = 8.0;

fn rules() -> Vec<EquipmentEnhancementRule> {
    load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
}

/// Mean `(gems, numen)` from no star to `target`, without charms and without
/// the guarantee after 200 points, which only makes it cheaper.
fn mean_cost(rules: &[EquipmentEnhancementRule], target: usize) -> (f64, f64) {
    // step[s]: mean cost from star s to star s + 1.
    let mut step: Vec<(f64, f64)> = Vec::new();
    for rule in &rules[..target] {
        let star = usize::from(rule.star);
        let back = &step[star - usize::from(rule.failure_regress)..];
        let again = back.iter().fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
        let chance = f64::from(rule.success_percent) / 100.0;
        let mean = |once: f64, again: f64| (once + (1.0 - chance) * again) / chance;
        step.push((
            mean(f64::from(rule.gem_quantity), again.0),
            mean(f64::from(rule.numen_factor) * FACTOR, again.1),
        ));
    }
    step.iter().fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
}

#[test]
fn a_set_to_eight_is_about_a_month_and_to_twelve_about_half_a_year() {
    // Arrange
    let rules = rules();
    let days = |target| mean_cost(&rules, target).1 * PIECES / 14_000.0;

    // Act
    let (eight, twelve, sixteen) = (days(8), days(12), days(16));

    // Assert: 元神 of a main player, about 14,000 a day.
    assert!((25.0..45.0).contains(&eight), "{eight}");
    assert!((150.0..270.0).contains(&twelve), "{twelve}");
    assert!(sixteen > 730.0, "{sixteen}");
}

#[test]
fn from_ten_stars_on_a_failure_loses_at_most_one() {
    // Arrange
    let rules = rules();

    // Act
    let worst = rules[10..].iter().map(|rule| rule.failure_regress).max();

    // Assert
    assert_eq!(worst, Some(1));
}

#[test]
fn a_missing_star_is_refused() {
    // Arrange
    let raw = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data").join(PATH)).unwrap();
    let skipped = raw.replace("\"star\": 3,", "\"star\": 4,");

    // Act
    let answers = [raw, skipped].map(|raw| parse(raw.as_bytes()).is_ok());

    // Assert
    assert_eq!(answers, [true, false]);
}
