use super::*;
use crate::waiting::WaitStage;

/// The notices for `pending`, `ms` after the click.
fn shown(pending: AssistantPending, reconnecting: bool, ms: u64) -> AssistantNotes {
    let mut waits = AssistantWaits::new();
    waits.follow(pending, false, 0);
    waits.follow(pending, reconnecting, ms)
}

#[test]
fn every_change_names_itself() {
    // Arrange
    let stop = AssistantPending { run: AssistantAsked::Stop, ..Default::default() };
    let start = AssistantPending { run: AssistantAsked::Start, ..Default::default() };
    let save = AssistantPending { saving: true, ..Default::default() };
    let clear = AssistantPending { statistics: StatisticsChange::Clear, ..Default::default() };

    // Act
    let notes = [stop, start, save, clear].map(|pending| shown(pending, false, 200));

    // Assert
    let doing = [notes[0].run, notes[1].run, notes[2].saving, notes[3].statistics]
        .map(|note| note.unwrap().doing);
    assert_eq!(doing, ["正在停止…", "正在开始…", "正在保存…", "正在重置…"]);
}

#[test]
fn nothing_pending_shows_nothing() {
    // Arrange, Act
    let notes = shown(AssistantPending::default(), true, 9_000);

    // Assert
    assert_eq!(notes, AssistantNotes::default());
}

#[test]
fn the_veil_covers_a_save_only_until_the_network_is_slow() {
    // Arrange
    let save = AssistantPending { saving: true, ..Default::default() };

    // Act
    let notes = [200, 5_000].map(|ms| shown(save, false, ms));

    // Assert
    assert!(notes[0].veil().is_some() && notes[0].line().is_none());
    assert!(notes[1].veil().is_none());
    assert_eq!(notes[1].line().unwrap().stage, WaitStage::Slow);
}

#[test]
fn reading_the_settings_has_no_veil() {
    // Arrange
    let load = AssistantPending { loading: true, ..Default::default() };

    // Act
    let notes = shown(load, false, 200);

    // Assert
    assert_eq!(notes.veil(), None);
    assert_eq!(notes.loading.unwrap().doing, "正在读取…");
}

#[test]
fn a_reconnect_promises_a_stop_and_a_save_but_never_a_start() {
    // Arrange
    let of = |run, saving| AssistantPending { run, saving, ..Default::default() };
    let pending = [
        of(AssistantAsked::Stop, false),
        of(AssistantAsked::Nothing, true),
        of(AssistantAsked::Start, false),
    ];

    // Act
    let texts = pending.map(|pending| shown(pending, true, 200).line().unwrap().text);

    // Assert
    let again = "正在重新连接，连上后会再发一次";
    assert_eq!(texts, [again, again, "正在重新连接…"]);
}
