//! KmUiEditBox ListUp/ListDown: Up/Down in a focused chat editor.
use xlqy_core::{reduce, ChatHistoryKind, UiEvent, UiModel};

fn model_with_history() -> UiModel {
    let mut model = UiModel::default();
    // Most recent first, exactly as KmUiEditBox::AddToList keeps m_List.
    model.chat_draft_history = vec!["三".into(), "二".into(), "一".into()];
    model.chat_draft_history_ms = vec![30, 20, 10];
    model.chat_target_history = vec!["乙".into(), "甲".into()];
    model
}

fn recall(model: &mut UiModel, kind: ChatHistoryKind, older: bool) {
    let out = reduce(model, UiEvent::ChatHistoryRecall { kind, older });
    assert!(out.is_empty(), "history recall is local editor state");
}

#[test]
fn repeated_up_walks_back_through_every_sent_line_and_wraps() {
    // Arrange
    let mut model = model_with_history();
    let mut shown = Vec::new();

    // Act
    for _ in 0..4 {
        recall(&mut model, ChatHistoryKind::Draft, true);
        shown.push(model.chat_draft.clone());
    }

    // Assert
    assert_eq!(shown, ["三", "二", "一", "三"]);
}

#[test]
fn down_rotates_the_oldest_line_back_to_the_head() {
    // Arrange
    let mut model = model_with_history();

    // Act
    recall(&mut model, ChatHistoryKind::Draft, false);

    // Assert
    assert_eq!(model.chat_draft, "一");
    assert_eq!(model.chat_draft_history, ["一", "三", "二"]);
    assert_eq!(model.chat_draft_history_ms, [10, 30, 20]);
}

#[test]
fn up_then_down_returns_to_the_same_line() {
    // Arrange
    let mut model = model_with_history();
    recall(&mut model, ChatHistoryKind::Draft, true);
    recall(&mut model, ChatHistoryKind::Draft, true);

    // Act
    recall(&mut model, ChatHistoryKind::Draft, false);

    // Assert: ListDown re-shows the line ListUp just moved to the tail.
    assert_eq!(model.chat_draft, "二");
}

#[test]
fn recipient_editor_recalls_its_own_history_only() {
    // Arrange
    let mut model = model_with_history();
    model.chat_draft = "未发送".into();

    // Act
    recall(&mut model, ChatHistoryKind::Target, true);

    // Assert
    assert_eq!(model.chat_target, "乙");
    assert_eq!(model.chat_draft, "未发送");
    assert_eq!(model.chat_draft_history, ["三", "二", "一"]);
}

#[test]
fn empty_history_keeps_the_current_text() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_draft = "正在输入".into();

    // Act
    recall(&mut model, ChatHistoryKind::Draft, true);

    // Assert
    assert_eq!(model.chat_draft, "正在输入");
}
