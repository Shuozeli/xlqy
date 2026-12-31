use super::*;
use xlqy_core::v3_ui::CombatPowerUiView;

fn with_power(total_cp: u64) -> V3LiveState {
    V3LiveState {
        combat_power: Some(CombatPowerUiView {
            total_cp,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn only_a_change_is_shown_and_not_for_ever() {
    // Arrange
    let mut power = Power::default();
    power.observe(&with_power(31_000), 1.0);
    let at_login = power.is_shown(1.0);

    // Act
    power.observe(&with_power(35_000), 2.0);

    // Assert
    assert!(!at_login);
    assert_eq!(power.report(2.0)["delta"], 4_000);
    assert_eq!(power.report(4.0)["shown"], 35_000);
    assert!(!power.is_shown(5.0));
}
