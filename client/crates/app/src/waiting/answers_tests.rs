use super::*;
use crate::waiting::{WaitStage, SLOW_MS};
use crate::ClientCommand;

const DOING: &str = "正在领取…";

#[test]
fn a_quick_answer_shows_nothing_and_a_late_one_the_notice() {
    // Arrange
    let mut watch = AnswerWatch::new();
    let ping = watch.sent(DOING, 1_000).expect("a ping");

    // Act
    let notes = [1_149, 1_150, 1_000 + SLOW_MS].map(|now| watch.note(now));
    watch.answered(ping);
    let after = watch.note(1_300);

    // Assert
    assert_eq!(notes[0], None);
    assert_eq!(notes[1].map(|note| (note.stage, note.text)), Some((WaitStage::Answering, DOING)));
    assert_eq!(notes[2].map(|note| note.stage), Some(WaitStage::Slow));
    assert_eq!(after, None);
}

#[test]
fn many_quick_answers_in_a_row_never_add_up_to_a_notice() {
    // Arrange: a click every 100 ms, each answered after 140 ms.
    let mut watch = AnswerWatch::new();
    let first = watch.sent(DOING, 0).unwrap();
    let second = watch.sent(DOING, 100).unwrap();
    watch.answered(first);

    // Act
    let note = watch.note(230);
    watch.answered(second);

    // Assert
    assert_eq!(note, None);
    assert_eq!(watch.note(260), None);
}

#[test]
fn a_later_answer_means_the_earlier_ones_too() {
    // Arrange: the first answer was dropped.
    let mut watch = AnswerWatch::new();
    watch.sent(DOING, 0);
    let second = watch.sent(DOING, 10).unwrap();

    // Act
    watch.answered(second);

    // Assert
    assert_eq!(watch.note(1_000), None);
}

#[test]
fn it_never_pings_more_than_the_server_answers() {
    // Arrange
    let mut watch = AnswerWatch::new();

    // Act: a click every half second for a minute.
    let pings: Vec<u64> =
        (0..120).map(|click| click * 500).filter(|now| watch.sent(DOING, *now).is_some()).collect();

    // Assert: with the ping for the network delay not more than five.
    for (place, at) in pings.iter().enumerate() {
        let within = pings[place..].iter().take_while(|later| **later - at < 10_000).count();
        assert!(within <= 4, "{pings:?}");
    }
    assert!(pings.len() >= 20);
}

#[test]
fn an_answer_that_never_comes_ends_the_notice() {
    // Arrange
    let mut watch = AnswerWatch::new();
    watch.sent(DOING, 0);

    // Act
    let notes = [GIVEN_UP_MS - 1, GIVEN_UP_MS].map(|now| watch.note(now).is_some());

    // Assert
    assert_eq!(notes, [true, false]);
}

#[test]
fn a_lost_connection_forgets_what_waits() {
    // Arrange
    let mut watch = AnswerWatch::new();
    let before = watch.sent(DOING, 0).unwrap();

    // Act
    watch.forget();
    let after = watch.sent(DOING, 1_000).unwrap();
    watch.answered(before);

    // Assert: an old answer is not taken for a new one.
    assert_ne!(before, after);
    assert!(watch.note(1_500).is_some());
}

#[test]
fn clicks_in_windows_have_a_text_and_the_world_has_none() {
    // Arrange
    use xlqy_core::mailbox::MailboxAction;
    use xlqy_core::v3_ui::V3ActionRequest;
    let waits = [
        ClientCommand::Mailbox(MailboxAction::ClaimAll),
        ClientCommand::SortBag,
        ClientCommand::V3(V3ActionRequest::GachaPull),
        ClientCommand::TransferStoreGold { amount: 5 },
    ];
    let silent = [
        ClientCommand::Mailbox(MailboxAction::Status),
        ClientCommand::V3(V3ActionRequest::Status),
        ClientCommand::Sit,
        ClientCommand::Attack { target_id: "1".into() },
    ];

    // Act
    let texts = waits.map(|command| crate::waiting::doing(&command).is_some());
    let none = silent.map(|command| crate::waiting::doing(&command).is_none());

    // Assert
    assert_eq!((texts, none), ([true; 4], [true; 4]));
}
