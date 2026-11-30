use super::*;
use xlqy_core::{
    ranking::{RankingCategory, RankingEvent},
    UiEvent, WindowId,
};

#[test]
fn callbacks_are_ordered_and_session_reset_discards_queued_old_reply() {
    // Arrange
    reset();
    drain();
    open();
    receive(RankingCategory::Guild, Vec::new());
    // Act
    let events = drain();
    // Assert
    assert!(
        matches!(events.as_slice(), [UiEvent::OpenWindow(WindowId::TopTen),
        UiEvent::Ranking(RankingEvent::Received { category: RankingCategory::Guild, rows })] if rows.is_empty())
    );

    // Arrange
    receive(RankingCategory::Level, Vec::new());
    // Act
    reset();
    let events = drain();
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::Ranking(RankingEvent::Reset)]
    ));

    // Arrange / Act: a failing port must release the owning category request.
    send(RankingCategory::Wealth, |_| Err("offline"));
    let events = drain();
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::Ranking(RankingEvent::Failed(Some(
            RankingCategory::Wealth
        )))]
    ));

    // Arrange
    let mut encoded = Vec::new();
    // Act
    send(RankingCategory::Level, |bytes| {
        encoded = bytes.to_vec();
        Ok(())
    });
    // Assert
    assert!(!encoded.is_empty());
    assert!(drain().is_empty());
}
