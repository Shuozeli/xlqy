//! The real command, run by a local shell instead of ssh, with stand-ins for
//! `journalctl` and `systemctl`. It needs a Linux `/proc`.
#![cfg(target_os = "linux")]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::*;
use xlqy_alert_relay::source::{retry_after, Source};
use xlqy_alert_relay::state::State;

fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

/// A directory with a `journalctl` that runs `journal`.
struct Host(PathBuf);

impl Host {
    fn new(name: &str, journal: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let systemctl = "echo ActiveState=active; echo MainPID=41; echo NRestarts=0; echo MemoryCurrent=1000";
        for (program, script) in [("journalctl", journal), ("systemctl", systemctl)] {
            let path = dir.join(program);
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(dir.join("save"), "").unwrap();
        Self(dir)
    }

    fn source(&self) -> Source {
        let path = format!("PATH={}:{}", self.0.display(), std::env::var("PATH").unwrap());
        Source {
            prefix: ["env", &path, "sh", "-c"].map(str::to_owned).to_vec(),
            unit: "xlqy-server".into(),
            disk_path: "/".into(),
            save_file: self.0.join("save").display().to_string(),
            probe_secs: 1,
        }
    }
}

#[test]
fn the_command_reads_host_and_journal_and_the_end_takes_the_numbers_back() {
    // Arrange
    let line = stats(unix_now() as u64, 41, 1500, 4);
    let host = Host::new("reads", &format!("echo \"$@\" > {}/args\necho '{line}'\nsleep 3",
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("reads").display()));
    let state = Mutex::new(State::default());

    // Act
    let (during, ended) = std::thread::scope(|scope| {
        let following = scope.spawn(|| host.source().follow(&state, unix_now));
        std::thread::sleep(Duration::from_millis(1500));
        let during = state.lock().unwrap().metrics(unix_now());
        (during, following.join().unwrap())
    });

    // Assert
    assert_eq!(value(&during, "xlqy_frames_per_minute"), Some(1500.0));
    assert_eq!(value(&during, "xlqy_service_up"), Some(1.0));
    for name in ["xlqy_host_memory_total_bytes", "xlqy_host_disk_free_bytes", "xlqy_host_load1", "xlqy_save_age_seconds"] {
        assert!(value(&during, name).is_some(), "{name}");
    }
    assert!(format!("{:#}", ended.unwrap_err()).starts_with("the connection to the game host ended"));
    let after = state.lock().unwrap().metrics(unix_now());
    assert_eq!(value(&after, "xlqy_frames_per_minute"), None);
    assert_eq!(value(&after, "xlqy_host_connected"), Some(0.0));
    let args = std::fs::read_to_string(host.0.join("args")).unwrap();
    assert!(args.contains("-u xlqy-server -f --no-tail --since=@"), "{args}");
}

#[test]
fn a_connection_that_never_stands_is_an_end_and_not_a_wait() {
    // Arrange
    let mut source = Host::new("refused", "").source();
    source.prefix = ["sh", "-c", "echo 'someone@192.0.2.1: Permission denied (publickey).' >&2; exit 255"].map(str::to_owned).to_vec();
    let state = Mutex::new(State::default());

    // Act
    let ended = source.follow(&state, unix_now);

    // Assert
    assert_eq!(format!("{:#}", ended.unwrap_err()), "the connection to the game host ended: the key was refused");
}

#[test]
fn the_waits_between_tries_grow_to_two_minutes() {
    // Arrange
    let failures = [1, 2, 3, 6, 1000];

    // Act
    let waits = failures.map(|failures| retry_after(failures).as_secs());

    // Assert
    assert_eq!(waits, [5, 10, 20, 120, 120]);
}
