mod support;

use support::*;
use xlqy_alert_relay::line::{parse, Line, Said};
use xlqy_alert_relay::reason::Reason;

fn said(raw: &str) -> Said {
    match parse(raw) {
        Line::Journal { said, .. } => said,
        other => panic!("{raw}: {other:?}"),
    }
}

#[test]
fn a_minute_line_gives_its_numbers_in_seconds() {
    // Arrange
    let raw = stats(T0, 41, 1500, 4);

    // Act
    let line = parse(&raw);

    // Assert
    let Line::Journal { micros, pid, said: Said::Stats(stats) } = line else { panic!("{line:?}") };
    assert_eq!((micros, pid), (T0 * 1_000_000 + 250_000, Some(41)));
    assert_eq!((stats.frames, stats.online, stats.npcs), (1500.0, 4.0, Some(8909.0)));
    assert_eq!((stats.longest_work_secs, stats.latest_frame_secs), (0.009634, 0.003893));
}

#[test]
fn colours_do_not_matter() {
    // Arrange
    let plain = stats(T0, 41, 1500, 4);
    let coloured = plain
        .replace(" INFO ", "\u{1b}[32m INFO\u{1b}[0m ")
        .replace("frames=", "\u{1b}[3mframes\u{1b}[0m\u{1b}[2m=\u{1b}[0m");

    // Act
    let lines = (parse(&plain), parse(&coloured));

    // Assert
    assert_eq!(lines.0, lines.1);
}

#[test]
fn the_waits_of_the_workers_come_in_every_unit() {
    // Arrange
    let raw = workers(T0, 41);

    // Act
    let said = said(&raw);

    // Assert
    let Said::Workers(workers) = said else { panic!("{said:?}") };
    assert!((workers.half_wait_secs - 56.215e-6).abs() < 1e-12);
    assert_eq!((workers.most_wait_secs, workers.longest_wait_secs), (0.0015, 2.0));
    assert_eq!((workers.jobs, workers.failed, workers.clients_refused), (242.0, 1.0, 4.0));
}

#[test]
fn lines_that_are_cut_or_changed_are_never_a_number() {
    // Arrange
    let whole = stats(T0, 41, 1500, 4);
    let broken = [
        whole[..whole.find("latest_frame_us").unwrap()].to_owned(),
        whole.replace("frames=1500", "frames=many"),
        whole.replace("online=4", "online=-4"),
        workers(T0, 41).replace("56.215µs", "56.215"),
        probe(T0, 41).replace("  end=1", ""),
        probe(T0, 41).replace("now=1800000000", "now="),
    ];

    // Act
    let lines = broken.map(|raw| parse(&raw));

    // Assert
    for line in lines {
        assert_eq!(line, Line::Unreadable);
    }
}

#[test]
fn what_is_no_entry_is_ignored() {
    // Arrange
    let others = ["", "-- Boot 12ab --", "garbage", "12.5 host server[1]: x", "    a second line of a message"];

    // Act
    let lines = others.map(parse);

    // Assert
    assert!(lines.iter().all(|line| *line == Line::Ignored), "{lines:?}");
}

#[test]
fn trouble_becomes_a_level_and_a_reason() {
    // Arrange
    let expected = [
        (" WARN xlqy3_server::ws::session_handler: [ws] source Sleep timer: selected revive command requires a dead player", false, Reason::Timer),
        ("ERROR xlqy3_server::storage_snapshot::saver: SAVING FAILED; the server stops and storage stays at the last good save error=x", true, Reason::SaveFailed),
        (" WARN xlqy3_server::world: the world tick fell behind; dropped frames dropped=3", false, Reason::FramesDropped),
        (" WARN xlqy3_server::runtime::watchdog: the game thread does not answer; every player is stalled silent_ms=5000", false, Reason::GameThreadSilent),
        ("ERROR xlqy3_server::ws: [ws] session panicked; released the character without a save", true, Reason::ReleasedUnsaved),
        (" WARN xlqy3_server::nobody_knows: something new", false, Reason::Other),
    ];

    for (message, error, reason) in expected {
        // Act
        let said = said(&journal(T0, 41, message));

        // Assert
        assert_eq!(said, Said::Trouble { error, reason }, "{message}");
    }
}

#[test]
fn the_end_of_the_process_is_trouble_too() {
    // Arrange
    let raw = [
        format!("{T0}.000001 host server[41]: thread 'main' panicked at src/x.rs:1:1:"),
        format!("{T0}.000001 host server[41]: Error: saving failed: disk full"),
        format!("{T0}.000001 host systemd[1]: xlqy-server.service: Main process exited, code=exited, status=1/FAILURE"),
    ];

    // Act
    let reasons = raw.map(|raw| said(&raw));

    // Assert
    let expected = [Reason::Panic, Reason::ProcessExit, Reason::ProcessExit];
    assert_eq!(reasons, expected.map(|reason| Said::Trouble { error: true, reason }));
}

#[test]
fn a_player_who_is_called_error_is_no_trouble() {
    // Arrange
    let raw = journal(T0, 41, r#" INFO xlqy3_server::activity_log: [act] "ERROR" presence map="WARN" x=1 y=2"#);

    // Act
    let line = parse(&raw);

    // Assert
    assert_eq!(line, Line::Ignored);
}

#[test]
fn a_probe_inside_another_line_is_still_read() {
    // Arrange
    let raw = format!("1800000000.25 host ser{}", probe(T0, 41));

    // Act
    let line = parse(&raw);

    // Assert
    let Line::Probe(probe) = line else { panic!("{line:?}") };
    assert_eq!((probe.pid, probe.service_active, probe.memory_available), (Some(41), Some(true), Some(512_000.0)));
}

#[test]
fn every_reason_has_its_own_short_label() {
    // Arrange
    let mut labels: Vec<&str> = Reason::ALL.iter().map(|reason| reason.label()).collect();

    // Act
    labels.sort_unstable();
    labels.dedup();

    // Assert
    assert_eq!(labels.len(), Reason::ALL.len());
    assert!(labels.iter().all(|label| label.len() <= 20));
}
