use super::boot_record::BootRecord;

fn record(seq: u64, fallback: u64) -> BootRecord {
    BootRecord {
        seq,
        fallback,
        ..BootRecord::default()
    }
}

#[test]
fn a_fallback_older_than_the_apk_logic_is_forgotten() {
    // Arrange: a 3.0 app installed over a 2.0 app that had updated to 56.
    let mut record = record(58, 56);

    // Act
    record.forget_fallback_before(57);

    // Assert
    assert_eq!((record.seq, record.fallback), (58, 0));
}

#[test]
fn a_fallback_newer_than_the_apk_logic_is_kept() {
    // Arrange
    let mut record = record(59, 58);

    // Act
    record.forget_fallback_before(57);

    // Assert
    assert_eq!((record.seq, record.fallback), (59, 58));
}
