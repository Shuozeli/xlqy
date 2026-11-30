use super::*;

#[test]
fn source_magic_direction_selects_the_original_sixteen_direction_rows() {
    // Arrange
    let rays = [
        (0, 100),
        (-100, 50),
        (-100, 0),
        (-100, -50),
        (0, -100),
        (100, -50),
        (100, 0),
        (100, 50),
    ];

    // Act
    let rows = rays.map(|(dx, dy)| source_magic_direction(dx, dy, 16));
    let eight_direction_row = source_magic_direction(100, 50, 8);

    // Assert
    assert_eq!(rows, [0, 2, 4, 6, 8, 10, 12, 14]);
    assert_eq!(eight_direction_row, 0);
}
