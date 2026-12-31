use super::*;
use crate::{reduce, UiEvent};

fn writing(text: &str) -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Feedback));
    reduce(&mut model, UiEvent::Feedback(FeedbackEvent::Edit(text.into())));
    model
}

fn send(model: &mut UiModel) -> Vec<ServerAction> {
    let details = "电脑版 3.0.2".to_owned();
    reduce(model, UiEvent::Feedback(FeedbackEvent::Send { details }))
}

#[test]
fn sending_asks_the_server_once_with_the_trimmed_text() {
    // Arrange
    let mut model = writing("  背包打不开\n");

    // Act
    let first = send(&mut model);
    let second = send(&mut model);

    // Assert
    let request = FeedbackRequest { text: "背包打不开".into(), details: "电脑版 3.0.2".into() };
    assert_eq!(first, [ServerAction::Feedback(request)]);
    assert!(second.is_empty());
    assert!(project(&model).sending);
}

#[test]
fn an_empty_text_cannot_be_sent() {
    // Arrange
    let mut model = writing(" \n ");

    // Act
    let sent = send(&mut model);

    // Assert
    assert!(sent.is_empty());
    assert!(!project(&model).can_send);
}

#[test]
fn a_text_stops_at_the_limit() {
    // Act
    let model = writing(&"字".repeat(MAX_CHARS + 3));

    // Assert
    assert_eq!(project(&model).chars, MAX_CHARS);
}

#[test]
fn the_text_goes_away_only_when_it_is_kept() {
    // Arrange
    let answers = [FeedbackAnswer::Stored, FeedbackAnswer::NotStored, FeedbackAnswer::TooSoon];

    // Act
    let drafts = answers.map(|answer| {
        let mut model = writing("卡住了");
        send(&mut model);
        reduce(&mut model, UiEvent::Feedback(FeedbackEvent::Answer(answer)));
        (project(&model).draft, project(&model).answer)
    });

    // Assert
    let expected = [("", answers[0]), ("卡住了", answers[1]), ("卡住了", answers[2])]
        .map(|(draft, answer)| (draft.to_owned(), Some(answer)));
    assert_eq!(drafts, expected);
}

#[test]
fn a_lost_connection_keeps_the_text_and_lets_it_be_sent_again() {
    // Arrange
    let mut model = writing("卡住了");
    send(&mut model);

    // Act
    reduce(&mut model, UiEvent::Feedback(FeedbackEvent::Reset));

    // Assert
    let view = project(&model);
    assert_eq!((view.draft.as_str(), view.can_send), ("卡住了", true));
    assert_eq!(view.answer, Some(FeedbackAnswer::NotStored));
}
