use super::origins::{deadline_ms, parse_mirrors, Origins, RETURN_TO_PRIMARY_MS};
use super::retry::Outcome;

fn two_origins() -> Origins {
    Origins::new(
        "https://primary.test/",
        &["https://mirror.test/web".to_owned()],
    )
}

#[test]
fn mirror_list_is_parsed_trimmed_and_limited_to_absolute_http_urls() {
    // Arrange
    let content =
        " https://mirror.test/web/ , ftp://bad.test, , http://lan.test:8080 ,relative/path";

    // Act
    let mirrors = parse_mirrors(Some(content));

    // Assert
    assert_eq!(mirrors, ["https://mirror.test/web", "http://lan.test:8080"]);
    assert!(parse_mirrors(None).is_empty());
}

#[test]
fn the_primary_is_listed_once_and_first() {
    // Arrange
    let mirrors = [
        "https://primary.test".to_owned(),
        "https://mirror.test".to_owned(),
    ];

    // Act
    let origins = Origins::new("https://primary.test/", &mirrors);

    // Assert
    assert_eq!(origins.len(), 2);
    assert_eq!(origins.base(0), "https://primary.test");
    assert_eq!(origins.base(1), "https://mirror.test");
}

#[test]
fn a_single_origin_is_used_for_every_attempt() {
    // Arrange
    let origins = Origins::new("https://primary.test", &[]);

    // Act
    let picks: Vec<_> = (0..4).map(|attempt| origins.pick(attempt, 0)).collect();

    // Assert
    assert_eq!(picks, [0, 0, 0, 0]);
}

#[test]
fn each_retry_moves_to_the_next_origin() {
    // Arrange
    let origins = two_origins();

    // Act
    let picks: Vec<_> = (0..4).map(|attempt| origins.pick(attempt, 0)).collect();

    // Assert
    assert_eq!(picks, [0, 1, 0, 1]);
}

#[test]
fn a_mirror_success_makes_new_requests_start_on_the_mirror() {
    // Arrange
    let mut origins = two_origins();

    // Act
    origins.succeeded(1, 1_000);

    // Assert
    assert_eq!(origins.pick(0, 2_000), 1);
    assert_eq!(origins.pick(1, 2_000), 0);
}

#[test]
fn requests_return_to_the_primary_after_a_while_on_the_mirror() {
    // Arrange
    let mut origins = two_origins();
    origins.succeeded(1, 1_000);

    // Act
    let pick = origins.pick(0, 1_000 + RETURN_TO_PRIMARY_MS);

    // Assert
    assert_eq!(pick, 0);
}

#[test]
fn a_primary_success_clears_the_mirror_preference() {
    // Arrange
    let mut origins = two_origins();
    origins.succeeded(1, 1_000);

    // Act
    origins.succeeded(0, 1_500);

    // Assert
    assert_eq!(origins.pick(0, 1_600), 0);
}

#[test]
fn a_missing_file_on_a_mirror_is_retried_elsewhere_but_final_on_the_primary() {
    // Arrange
    let origins = two_origins();

    // Act
    let on_mirror = origins.outcome_for_retry(1, Outcome::Missing);
    let on_primary = origins.outcome_for_retry(0, Outcome::Missing);
    let alone = Origins::new("https://primary.test", &[]).outcome_for_retry(0, Outcome::Missing);

    // Assert
    assert_eq!(on_mirror, Outcome::Transient);
    assert_eq!(on_primary, Outcome::Missing);
    assert_eq!(alone, Outcome::Missing);
}

#[test]
fn deadlines_grow_with_the_expected_size_and_are_bounded() {
    // Arrange
    let sizes = [None, Some(0), Some(1024 * 1024), Some(u64::MAX)];

    // Act
    let deadlines: Vec<_> = sizes.into_iter().map(deadline_ms).collect();

    // Assert
    assert_eq!(deadlines[0], 30_000);
    assert_eq!(deadlines[1], 20_000);
    assert!(deadlines[2] > 20_000 && deadlines[2] < 80_000);
    assert_eq!(deadlines[3], 300_000);
}
