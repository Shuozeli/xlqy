use super::apply::checked;

#[test]
fn seeded_pools_preserve_omissions_and_enforce_real_maxima_without_silent_clamping() {
    for (value, maximum, alive, expected) in [
        (None, 100, true, Some(None)),
        (Some(1), 100, true, Some(Some(1))),
        (Some(100), 100, true, Some(Some(100))),
        (Some(0), 100, false, Some(Some(0))),
        (Some(0), 100, true, None),
        (Some(101), 100, false, None),
        (Some(u32::MAX), i32::MAX, false, None),
    ] {
        // Arrange / Act
        let result = checked(value, maximum, alive);
        // Assert
        match expected {
            Some(expected) => assert_eq!(result.unwrap(), expected),
            None => assert!(result.is_err()),
        }
    }
}
