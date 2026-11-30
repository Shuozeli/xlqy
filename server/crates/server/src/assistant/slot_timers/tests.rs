use super::*;

#[test]
fn source_initial_credit_and_one_callback_increment_are_exact() {
    // Arrange
    let mut timers = SlotTimers::default();
    let slot = TimerIndex::for_slot(false, 0);
    assert!(timers.ready(slot, 10_000_000));
    assert!(!timers.ready(slot, 10_000_001));
    timers.consume(slot);
    // Assert
    assert!(!timers.ready(slot, 1_000));
    // Act: the authoritative MainLoop ticket, not the wall-clock boundary,
    // authorizes this increment.
    timers.advance_callback();
    // Assert
    assert!(timers.ready(slot, 1_000));
    assert!(!timers.ready(slot, 2_000));
}

#[test]
fn consuming_one_slot_does_not_consume_another_slot_for_the_same_skill() {
    // Arrange: identity is exclusively a slot index, never a skill ID.
    let mut timers = SlotTimers::default();
    let first = TimerIndex::for_slot(false, 0);
    let second = TimerIndex::for_slot(false, 1);
    // Act
    timers.consume(first);
    // Assert
    assert!(!timers.ready(first, 3_000));
    assert!(timers.ready(second, 3_000));
}

#[test]
fn sixth_attack_and_first_support_share_the_original_counter() {
    // Arrange
    let mut timers = SlotTimers::default();
    let attack = TimerIndex::for_slot(false, 5);
    let support = TimerIndex::for_slot(true, 0);
    // Act
    timers.consume(attack);
    // Assert
    assert_eq!(attack, support);
    assert!(!timers.ready(support, 30_000));
    assert!(timers.ready(TimerIndex::for_slot(true, 1), 30_000));
}

#[test]
fn two_admitted_callbacks_add_two_not_more_credits() {
    // Arrange: callback admission/deduplication is tested by main_loop/tests.
    let mut timers = SlotTimers::default();
    let slot = TimerIndex::for_slot(false, 0);
    timers.consume(slot);
    // Act
    timers.advance_callback();
    timers.advance_callback();
    // Assert
    assert!(timers.ready(slot, 2_000));
    assert!(!timers.ready(slot, 3_000));
}
