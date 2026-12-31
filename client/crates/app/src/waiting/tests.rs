use super::*;

const SAVE: WaitFor = WaitFor { doing: "正在保存…", sent_again: true };
const START: WaitFor = WaitFor { doing: "正在开始…", sent_again: false };

/// The notice at `now_ms` of a request that waits since 1000.
fn after(ms: u64) -> Option<WaitNote> {
    let mut waiting = Waiting::new();
    waiting.follow(Some(SAVE), false, 1_000);
    waiting.follow(Some(SAVE), false, 1_000 + ms)
}

#[test]
fn an_answer_at_once_shows_nothing() {
    // Arrange, Act
    let shown = [after(0), after(149)];

    // Assert
    assert_eq!(shown, [None, None]);
}

#[test]
fn a_waiting_request_says_what_is_being_done() {
    // Arrange, Act
    let shown = [after(150), after(4_999)];

    // Assert
    let note = WaitNote { stage: WaitStage::Answering, doing: "正在保存…", text: "正在保存…" };
    assert_eq!(shown, [Some(note), Some(note)]);
}

#[test]
fn after_five_seconds_the_network_is_slow() {
    // Arrange, Act
    let note = after(5_000).unwrap();

    // Assert
    assert_eq!(note.stage, WaitStage::Slow);
    assert_eq!([note.doing, note.text], ["正在保存…", "网络有点慢，还在等服务器…"]);
}

#[test]
fn the_answer_takes_the_notice_away() {
    // Arrange
    let mut waiting = Waiting::new();
    waiting.follow(Some(SAVE), false, 0);
    waiting.follow(Some(SAVE), false, 6_000);

    // Act
    let answered = waiting.follow(None, false, 6_001);

    // Assert: and the next request starts from the beginning.
    assert_eq!(answered, None);
    assert_eq!(waiting.follow(Some(SAVE), false, 6_002), None);
}

#[test]
fn another_request_counts_from_its_own_click() {
    // Arrange
    let mut waiting = Waiting::new();
    waiting.follow(Some(START), false, 0);

    // Act
    let next = waiting.follow(Some(SAVE), false, 4_900);

    // Assert
    assert_eq!(next, None);
    assert_eq!(waiting.follow(Some(SAVE), false, 5_100).unwrap().stage, WaitStage::Answering);
}

#[test]
fn a_reconnect_promises_only_what_is_sent_again() {
    // Arrange
    let mut waiting = Waiting::new();

    // Act
    let texts = [SAVE, START].map(|request| waiting.follow(Some(request), true, 0).unwrap().text);

    // Assert
    assert_eq!(texts, ["正在重新连接，连上后会再发一次", "正在重新连接…"]);
}

#[test]
fn after_the_reconnect_the_wait_starts_again() {
    // Arrange
    let mut waiting = Waiting::new();
    waiting.follow(Some(SAVE), false, 0);
    waiting.follow(Some(SAVE), true, 20_000);

    // Act
    let shown = [30_000, 30_150].map(|now| waiting.follow(Some(SAVE), false, now));

    // Assert
    assert_eq!(shown[0], None);
    assert_eq!(shown[1].unwrap().stage, WaitStage::Answering);
}
