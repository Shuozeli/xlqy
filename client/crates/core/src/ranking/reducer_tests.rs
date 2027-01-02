use super::*;
use crate::{
    build_view, reduce, ChatChannel, ServerAction, UiEvent, UiModel, WindowId, WorldSnapshot,
};

fn row(name: &str) -> RankingRow {
    RankingRow {
        cells: [name.into(), "男".into(), "道士".into(), "80".into()],
    }
}

#[test]
fn opening_independent_window_requests_level_without_closing_assistant() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    // Act
    let effects = reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
    // Assert
    assert!(matches!(
        effects.as_slice(),
        [ServerAction::RequestRanking(RankingCategory::Level)]
    ));
    assert!(model.is_open(WindowId::Assistant));
    assert_eq!(model.z_order.last(), Some(&WindowId::Assistant));
    assert!(
        build_view(&model, &WorldSnapshot::default())
            .ranking
            .unwrap()
            .loading
    );
}

#[test]
fn cached_reopen_has_no_network_request() {
    // Arrange
    let mut model = UiModel::default();
    model
        .ranking
        .receive(RankingCategory::Level, vec![row("甲")])
        .unwrap();
    // Act
    let effects = reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
    // Assert
    assert!(effects.is_empty());
    assert_eq!(
        build_view(&model, &WorldSnapshot::default())
            .ranking
            .unwrap()
            .rows[0],
        row("甲")
    );
}

#[test]
fn clicking_name_changes_only_name_box_not_channel_or_draft() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_channel = ChatChannel::default();
    model.chat_draft = "未发送".into();
    model
        .ranking
        .receive(RankingCategory::Level, vec![row("甲")])
        .unwrap();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
    let channel = model.chat_channel;
    // Act
    let effects = reduce(&mut model, UiEvent::Ranking(RankingEvent::SelectRow(0)));
    // Assert
    assert!(effects.is_empty());
    assert_eq!(model.chat_target, "甲");
    assert_eq!(model.chat_draft, "未发送");
    assert_eq!(model.chat_channel, channel);
}

#[test]
fn closed_window_ignores_pointer_intents() {
    for event in [
        RankingEvent::SelectRow(0),
        RankingEvent::SelectCategory(RankingCategory::Guild),
    ] {
        // Arrange
        let mut model = UiModel::default();
        let before = model.ranking.clone();
        // Act
        let effects = reduce(&mut model, UiEvent::Ranking(event));
        // Assert
        assert!(effects.is_empty());
        assert_eq!(model.ranking, before);
    }
}

#[test]
fn malformed_reply_unblocks_retry_and_preserves_good_rows() {
    // Arrange
    let mut model = UiModel::default();
    model
        .ranking
        .receive(RankingCategory::Level, vec![row("甲")])
        .unwrap();
    // Act
    let effects = reduce(
        &mut model,
        UiEvent::Ranking(RankingEvent::Received {
            category: RankingCategory::Level,
            rows: vec![row("")],
        }),
    );
    // Assert
    assert!(effects.is_empty());
    assert_eq!(model.ranking.view().rows, vec![row("甲")]);
    assert!(!model.ranking.view().loading);
    assert!(model.chat_notice.is_some());
}

#[test]
fn session_reset_closes_window_and_discards_previous_players_cache() {
    // Arrange
    let mut model = UiModel::default();
    model
        .ranking
        .receive(RankingCategory::Level, vec![row("旧角色")])
        .unwrap();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
    // Act
    let effects = reduce(&mut model, UiEvent::Ranking(RankingEvent::Reset));
    // Assert
    assert!(effects.is_empty());
    assert!(!model.is_open(WindowId::TopTen));
    assert!(!model.z_order.contains(&WindowId::TopTen));
    assert_eq!(model.ranking, RankingState::default());
}

#[test]
fn typed_decode_failure_clears_pending_and_retry_sends_again() {
    for category in [None, Some(RankingCategory::Level)] {
        // Arrange
        let mut model = UiModel::default();
        reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
        // Act
        reduce(&mut model, UiEvent::Ranking(RankingEvent::Failed(category)));
        // Assert
        assert!(!model.ranking.view().loading);
        assert!(model.chat_notice.is_some());
        // Act: explicit user retry
        let effects = reduce(
            &mut model,
            UiEvent::Ranking(RankingEvent::SelectCategory(RankingCategory::Level)),
        );
        // Assert
        assert!(matches!(
            effects.as_slice(),
            [ServerAction::RequestRanking(RankingCategory::Level)]
        ));
    }
}

#[test]
fn original_scroll_can_reach_empty_tail_but_never_exceeds_count() {
    for (event, expected) in [
        (
            RankingEvent::ScrollCategories(99),
            (RankingCategory::ALL.len(), 0),
        ),
        (RankingEvent::ScrollRows(99), (0, 1)),
    ] {
        // Arrange
        let mut model = UiModel::default();
        model
            .ranking
            .receive(RankingCategory::Level, vec![row("甲")])
            .unwrap();
        reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
        // Act
        let effects = reduce(&mut model, UiEvent::Ranking(event));
        // Assert
        assert!(effects.is_empty());
        assert_eq!(
            (model.ranking.category_scroll, model.ranking.row_scroll),
            expected
        );
    }
}
