use super::*;

#[test]
fn a_summary_counts_the_late_frames() {
    // Arrange
    let micros = vec![16_000, 16_500, 17_000, 25_000, 50_000];

    // Act
    let out = summary(micros);

    // Assert
    assert_eq!(out["count"], 5);
    assert_eq!(out["p50"], 17.0);
    assert_eq!(out["max"], 50.0);
    assert_eq!(out["over20ms"], 2);
    assert_eq!(out["over33ms"], 1);
}
