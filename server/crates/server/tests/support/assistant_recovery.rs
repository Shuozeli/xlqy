//! Independent contract for the source 6+4 browser fixture, not production limits.
//! Keep each slot distinguishable so a reordered save cannot pass by length alone.
pub fn verify<'a>(
    attacks: impl IntoIterator<Item = (Option<u8>, &'a str, u32, bool)>,
    support: impl IntoIterator<Item = (Option<u8>, &'a str, u32, bool)>,
) -> Result<(), String> {
    for (group, slots, count) in [
        ("attack", attacks.into_iter().collect::<Vec<_>>(), 6),
        ("support", support.into_iter().collect::<Vec<_>>(), 4),
    ] {
        if slots.len() != count {
            return Err(format!(
                "{group}: recovered {} slots, expected {count}",
                slots.len()
            ));
        }
        for (index, actual) in slots.into_iter().enumerate() {
            // Assistant.dfm ComboBox81..84 all list 100..600 s, the fourth
            // support row included (b76947121); the browser fixture picks
            // choice `index`, so support slot 4 saves 400 s.
            let expected_interval = if group == "attack" {
                (index as u32 + 1) * 1_000
            } else {
                (index as u32 + 1) * 100_000
            };
            let expected = (
                Some(if group == "attack" {
                    index as u8
                } else {
                    index as u8 + 6
                }),
                "",
                expected_interval,
                false,
            );
            if actual != expected {
                return Err(format!(
                    "{group} slot {}: recovered {actual:?}, expected {expected:?}",
                    index + 1
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slots(support: bool) -> Vec<(Option<u8>, &'static str, u32, bool)> {
        let count = if support { 4 } else { 6 };
        (0..count)
            .map(|i| {
                (
                    Some(if support { i as u8 + 6 } else { i as u8 }),
                    "",
                    if support {
                        (i as u32 + 1) * 100_000
                    } else {
                        (i as u32 + 1) * 1_000
                    },
                    false,
                )
            })
            .collect()
    }

    #[test]
    fn original_six_plus_four_fixture_roundtrips_every_slot() {
        // Arrange
        let attacks = slots(false);
        let support = slots(true);
        // Act
        let result = verify(attacks, support);
        // Assert
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn old_four_attack_slot_recovery_is_rejected() {
        // Arrange
        let mut attacks = slots(false);
        attacks.truncate(4);
        // Act
        let result = verify(attacks, slots(true));
        // Assert
        assert!(result.unwrap_err().contains("expected 6"));
    }

    #[test]
    fn each_slot_rejects_changed_key_identity_interval_or_disabled_state() {
        for support_group in [false, true] {
            for index in 0..if support_group { 4 } else { 6 } {
                for mutation in 0..4 {
                    // Arrange
                    let mut attacks = slots(false);
                    let mut support = slots(true);
                    let slot = if support_group {
                        &mut support[index]
                    } else {
                        &mut attacks[index]
                    };
                    match mutation {
                        0 => slot.0 = slot.0.map(|value| (value + 1) % 10),
                        1 => slot.1 = "legacy-skill-id",
                        2 => slot.2 += 1_000,
                        _ => slot.3 = !slot.3,
                    }
                    // Act
                    let result = verify(attacks, support);
                    // Assert
                    let error = result.unwrap_err();
                    assert!(error.contains(&format!("slot {}:", index + 1)), "{error}");
                }
            }
        }
    }

    #[test]
    fn swapping_source_rows_is_detected_by_quick_slots_and_intervals() {
        for support_group in [false, true] {
            // Arrange
            let mut attacks = slots(false);
            let mut support = slots(true);
            if support_group {
                support.swap(0, 1);
            } else {
                attacks.swap(0, 1);
            }
            // Act
            let result = verify(attacks, support);
            // Assert
            assert!(result.is_err());
        }
    }

    #[test]
    fn missing_or_extra_slots_in_either_group_fail_closed() {
        for support_group in [false, true] {
            for extra in [false, true] {
                // Arrange
                let mut attacks = slots(false);
                let mut support = slots(true);
                let selected = if support_group {
                    &mut support
                } else {
                    &mut attacks
                };
                if extra {
                    selected.push(selected[0]);
                } else {
                    selected.pop();
                }
                // Act
                let result = verify(attacks, support);
                // Assert
                assert!(result.is_err());
            }
        }
    }
}
