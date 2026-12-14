use super::*;

const NOW_TICK: u64 = 100;

/// `(name, bytes, tick, seconds since the last use)`.
fn drop_list(entries: &[(&'static str, usize, u64, u64)], budget: usize) -> Vec<&'static str> {
    let start = Instant::now();
    let now = start + Duration::from_secs(1_000);
    let uses = entries.iter().map(|&(name, bytes, tick, age)| {
        let at = now - Duration::from_secs(age);
        (name, Use { bytes, tick, at })
    });
    victims(uses, budget, NOW_TICK - 2, now)
}

#[test]
fn an_idle_texture_goes_even_under_budget() {
    // Arrange
    let entries = [("old", 10, 1, 61), ("recent", 10, 50, 59)];

    // Act
    let dropped = drop_list(&entries, 1_000);

    // Assert
    assert_eq!(dropped, ["old"]);
}

#[test]
fn over_budget_the_least_recently_used_go_first() {
    // Arrange
    let entries = [("b", 10, 20, 2), ("a", 10, 10, 3), ("c", 10, 30, 1)];

    // Act
    let dropped = drop_list(&entries, 20);

    // Assert
    assert_eq!(dropped, ["a"]);
}

#[test]
fn what_is_on_screen_stays_with_no_budget_at_all() {
    // Arrange
    let entries = [("screen", 10, NOW_TICK, 0), ("hidden", 10, 90, 1)];

    // Act
    let dropped = drop_list(&entries, 0);

    // Assert
    assert_eq!(dropped, ["hidden"]);
}

#[test]
fn meminfo_gives_available_and_total() {
    // Arrange
    let text = "MemTotal:        7498120 kB\nMemFree:  414468 kB\nMemAvailable:     875656 kB\n";

    // Act
    let parsed = parse_meminfo(text);

    // Assert
    assert_eq!(parsed, Some((875_656, 7_498_120)));
}

#[test]
fn low_memory_lasts_until_an_eighth_is_free() {
    // Arrange
    let total = 8_000;

    // Act
    let states = [
        is_low(false, 900, total),
        is_low(false, 700, total),
        is_low(true, 900, total),
        is_low(true, 1_100, total),
    ];

    // Assert
    assert_eq!(states, [false, true, true, false]);
}
