use super::*;
use crate::assistant::{snapshot, state_changed, Phase, Runtime};

fn told_of(runtime: &Runtime) -> AssistantTold {
    let mut told = AssistantTold::default();
    told.news(&whole(runtime), Instant::now());
    told
}

fn whole(runtime: &Runtime) -> S2cMsg {
    snapshot(runtime, &Default::default())
}

#[test]
fn a_snapshot_goes_out_again_only_with_news_or_after_a_while() {
    // Arrange
    let start = Instant::now();
    let mut runtime = Runtime::default();
    let mut told = AssistantTold::default();
    let mut news = |runtime: &Runtime, after| told.news(&whole(runtime), start + after);

    // Act
    let first = news(&runtime, Duration::ZERO);
    let same = news(&runtime, Duration::from_millis(100));
    runtime.statistics.kills = 1;
    runtime.refresh_statistics();
    let a_kill = news(&runtime, Duration::from_millis(200));
    let after_a_while = news(&runtime, Duration::from_millis(200) + AGAIN);

    // Assert
    assert_eq!((first, same), (News::Whole, News::Nothing));
    assert_eq!((a_kill, after_a_while), (News::Whole, News::Whole));
}

#[test]
fn what_the_small_message_told_is_no_news() {
    // Arrange
    let mut runtime = Runtime::default();
    let mut told = told_of(&runtime);
    runtime.phase = Phase::Searching;
    runtime.revision += 1;
    let reason = AssistantRuntimeStopReason::None;

    // Act
    told.sent(&state_changed(&runtime, &Default::default(), reason, 1));
    let news = told.news(&whole(&runtime), Instant::now());

    // Assert
    assert_eq!(news, News::Nothing);
}

#[test]
fn another_skill_goes_out_as_the_small_message() {
    // Arrange
    let mut runtime = Runtime::default();
    let mut told = told_of(&runtime);
    runtime.current_skill_id = "道家/剑术/001".into();

    // Act
    let news = told.news(&whole(&runtime), Instant::now());
    let sent = small(whole(&runtime), 7);

    // Assert
    assert_eq!(news, News::Small);
    assert!(doing(&sent) == doing(&whole(&runtime)));
    assert!(matches!(
        sent,
        S2cMsg::AssistantStateChanged {
            changed_at_server_ms: 7,
            ..
        }
    ));
}

#[test]
fn a_start_that_no_message_told_goes_out_whole() {
    // Arrange
    let mut runtime = Runtime::default();
    let mut told = told_of(&runtime);
    runtime.phase = Phase::Searching;
    runtime.revision += 1;

    // Act
    let news = told.news(&whole(&runtime), Instant::now());

    // Assert
    assert_eq!(news, News::Whole);
}

#[test]
fn the_whole_follows_the_answer_to_an_order() {
    // Arrange
    let runtime = Runtime::default();
    let mut told = told_of(&runtime);
    let answer = S2cMsg::AssistantConfigChanged {
        config_revision: 2,
        config_version: 1,
        validated_config: Default::default(),
        changed_at_server_ms: 0,
    };

    // Act
    told.sent(&answer);
    let news = told.news(&whole(&runtime), Instant::now());

    // Assert
    assert_eq!(news, News::Whole);
}
