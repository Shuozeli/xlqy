use super::*;

const SPARE: usize = 0;
const NEEDED: usize = 1;
const PLAYING: usize = 2;

fn deadline() -> Deadline<3> {
    Deadline::new([Rule::Spare, Rule::Missing, Rule::Playing])
}

/// A frame whose own work took `own` ms from the refresh on.
fn after_own_work(own: f64) -> Deadline<3> {
    let mut deadline = deadline();
    deadline.begin_frame([true; 3]);
    deadline.set_own(own);
    deadline.set_elapsed(own);
    deadline
}

/// Run units of `class` that take `unit` ms until one does not fit; the
/// age of the frame then.
fn fill(deadline: &mut Deadline<3>, class: usize, own: f64, unit: f64) -> f64 {
    let mut now = own;
    while deadline.allows(class) && now < own + 100.0 {
        now += unit;
        deadline.spend(unit);
        deadline.ran(class, unit);
        deadline.set_elapsed(now);
    }
    now
}

#[test]
fn spare_work_uses_the_wait_for_the_next_refresh_and_no_more() {
    for own in [1.0, 5.0, 9.0, 12.0] {
        // Arrange
        let mut deadline = after_own_work(own);

        // Act
        let end = fill(&mut deadline, SPARE, own, 0.5);

        // Assert
        assert!(end <= REFRESH_MS, "own {own}: ended at {end}");
        assert!(end > REFRESH_MS - TAIL_MS - 1.1, "own {own}: ended at {end}");
    }
}

#[test]
fn spare_work_is_small_when_the_next_frame_is_already_due() {
    for own in [20.0, 34.0, 40.0, 52.0, 70.0, 95.0] {
        // Arrange
        let mut deadline = after_own_work(own);

        // Act
        let end = fill(&mut deadline, SPARE, own, 0.5);

        // Assert
        assert!(end > own && end <= own + SPARE_MS, "own {own}: ended at {end}");
    }
}

#[test]
fn one_long_unit_is_forgotten_after_a_while() {
    // Arrange
    let mut deadline = deadline();
    deadline.ran(SPARE, 40.0);

    // Act
    let mut frames = 0;
    loop {
        deadline.begin_frame([false; 3]);
        deadline.set_own(5.0);
        deadline.set_elapsed(5.0);
        if deadline.allows(SPARE) {
            break;
        }
        frames += 1;
    }

    // Assert
    assert!((10..60).contains(&frames), "{frames}");
}

#[test]
fn spare_work_waits_while_needed_work_took_the_frames_share() {
    // Arrange
    let mut deadline = after_own_work(30.0);

    // Act
    deadline.spend(SPARE_MS);

    // Assert
    assert!(!deadline.allows(SPARE) && deadline.allows(NEEDED));
}

#[test]
fn needed_work_uses_the_room_of_a_frame_but_never_brings_it_to_fifty_ms() {
    for own in [5.0, 20.0, 34.0, 40.0] {
        for class in [NEEDED, PLAYING] {
            // Arrange
            let mut deadline = after_own_work(own);

            // Act
            let end = fill(&mut deadline, class, own, 0.7);

            // Assert
            assert!(end > own + NEEDED_MS && end < LONG_FRAME_MS, "own {own}: ended at {end}");
        }
    }
}

#[test]
fn needed_work_gets_its_share_of_a_frame_without_room() {
    // Arrange
    let mut deadline = after_own_work(48.0);
    let spare = deadline.allows(SPARE);

    // Act
    let end = fill(&mut deadline, NEEDED, 48.0, 0.5);

    // Assert
    assert!(!spare);
    assert_eq!(end, 48.0 + NEEDED_MS);
}

#[test]
fn a_long_needed_unit_runs_alone_in_a_frame_without_room() {
    // Arrange
    let mut deadline = after_own_work(48.0);
    deadline.ran(NEEDED, 9.0);

    // Act
    let end = fill(&mut deadline, NEEDED, 48.0, 9.0);

    // Assert
    assert_eq!(end, 57.0);
}

#[test]
fn a_frame_that_is_long_by_itself_is_open_to_what_is_missing_on_screen() {
    // Arrange
    let mut deadline = after_own_work(LONG_FRAME_MS + 10.0);

    // Act
    deadline.spend(NEEDED_MS + 1.0);

    // Assert
    assert!(deadline.allows(NEEDED) && deadline.left_ms(NEEDED).is_infinite());
}

#[test]
fn work_that_started_late_still_counts_against_the_next_frame() {
    // Arrange: own work of 40 ms after a refresh the page was late for; the
    // frame is long already, but what runs now delays the next one, which
    // would be short.
    let mut deadline = after_own_work(40.0);
    deadline.set_elapsed(LONG_FRAME_MS + 3.0);

    // Act
    deadline.spend(6.0);

    // Assert
    assert!(!deadline.allows(NEEDED));
}

#[test]
fn a_long_unit_is_not_started_where_a_short_one_still_is() {
    // Arrange: needed work had its share, and 8 ms are left.
    let mut deadline = after_own_work(LONG_FRAME_MS - MARGIN_MS - 8.0 - NEEDED_MS);
    deadline.spend(NEEDED_MS);
    deadline.ran(NEEDED, 2.0);
    let short = deadline.allows(NEEDED);

    // Act
    deadline.ran(NEEDED, 12.0);

    // Assert
    assert!(short && !deadline.allows(NEEDED));
}

#[test]
fn a_class_kept_out_for_a_few_frames_gets_one_unit_anyway() {
    // Arrange: every frame is nearly 50 ms old when its own work is done.
    let mut deadline = after_own_work(49.5);
    let mut kept_out = 0;

    // Act
    while !deadline.allows(SPARE) {
        kept_out += 1;
        deadline.begin_frame([true; 3]);
        deadline.set_own(49.5);
        deadline.set_elapsed(49.5);
    }
    deadline.ran(SPARE, 0.5);

    // Assert
    assert_eq!(kept_out, PATIENCE);
    assert!(!deadline.allows(SPARE), "one unit, not the rest of them");
}

#[test]
fn a_class_with_nothing_to_do_does_not_save_up_a_turn() {
    // Arrange
    let mut deadline = deadline();
    for _ in 0..10 {
        deadline.begin_frame([false; 3]);
    }

    // Act
    deadline.begin_frame([true; 3]);
    deadline.set_own(49.5);
    deadline.set_elapsed(49.5);

    // Assert
    assert!(!deadline.allows(SPARE));
}

#[test]
fn what_already_has_a_picture_gets_only_its_share_of_a_long_frame() {
    // Arrange
    let mut deadline = after_own_work(60.0);

    // Act
    let end = fill(&mut deadline, PLAYING, 60.0, 0.5);

    // Assert
    assert_eq!(end, 60.0 + NEEDED_MS);
}
