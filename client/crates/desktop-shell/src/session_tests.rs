use super::*;
use crate::store::tests::TemporaryDirectory;

/// A package with a shell script as its server.
fn package(name: &str, server: &str) -> TemporaryDirectory {
    use std::os::unix::fs::PermissionsExt;
    let package = TemporaryDirectory::new(name);
    for directory in ["bin", "data/tasks", "assets"] {
        std::fs::create_dir_all(package.path().join(directory)).unwrap();
    }
    for file in ["assets/asset-registry.json", "data/tasks/task_ir.json"] {
        std::fs::write(package.path().join(file), "{}").unwrap();
    }
    let program = package.path().join("bin/server");
    std::fs::write(&program, format!("#!/bin/sh\n{server}\n")).unwrap();
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    package
}

fn settings(package: &TemporaryDirectory, args: &[&str]) -> ShellSettings {
    let path = |name: &str| package.path().join(name).display().to_string();
    ShellSettings {
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        environment: Environment::from_pairs(&[
            ("XLQY_USER_DATA_DIR", &path("user")),
            ("XLQY_LOG_DIR", &path("logs")),
            ("XLQY_INUSE_FILE", &path("version/.inuse")),
        ]),
        cwd: package.path().to_path_buf(),
        resources: package.path().to_path_buf(),
        data_name: crate::TRIAL_NAME.into(),
        default_server_url: "wss://game.example.com/ws".into(),
        version: "0.0.0".into(),
        capture_output: false,
    }
}

#[test]
fn offline_play_runs_the_packaged_server_with_its_own_save() {
    // Arrange
    let package = package(
        "session-offline",
        "echo \"args $* storage $XLQY_STORAGE_URL origins [$XLQY_WEB_ORIGINS]\"; read line; echo \"$line\"",
    );

    // Act
    let shell = DesktopShell::start(settings(&package, &["--offline"]), |_| {}).unwrap();
    shell.stop();

    // Assert
    let log = std::fs::read_to_string(package.path().join("logs/xlqy.log")).unwrap();
    let save = package.path().join("user/save/save-3.0.sqlite3");
    assert!(log.contains("--desktop-local --strict-accounts --ws-plain-bind 127.0.0.1:"));
    assert!(log.contains(&format!("storage sqlite:{} origins []", save.display())));
    assert!(log.contains("[server] shutdown"), "{log}");
    assert!(
        log.contains("game server stopped (exit status: 0)"),
        "{log}"
    );
    assert!(!log.contains("unexpectedly"), "{log}");
}

#[test]
fn a_crashed_server_is_reported_to_the_game() {
    // Arrange
    let package = package("session-crash", "exit 9");
    let (send, receive) = std::sync::mpsc::channel();

    // Act
    let _shell = DesktopShell::start(settings(&package, &["--offline"]), move |status| {
        let _ = send.send(status.to_owned());
    })
    .unwrap();

    // Assert
    let status = receive.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(status, "exit status: 9");
}

#[test]
fn online_play_starts_no_server_and_stopping_frees_the_window_slot() {
    // Arrange
    let package = package("session-online", "exit 1");
    let first = DesktopShell::start(settings(&package, &[]), |_| panic!("no server")).unwrap();

    // Act
    let second = DesktopShell::start(settings(&package, &[]), |_| {}).unwrap();
    first.stop();
    let third = DesktopShell::start(settings(&package, &[]), |_| {}).unwrap();

    // Assert
    assert!(first.local_server.is_none());
    assert_eq!((first.slot, second.slot, third.slot), (0, 1, 0));
}

#[test]
fn a_package_without_its_server_is_refused_offline() {
    // Arrange
    let package = package("session-missing", "exit 0");
    std::fs::remove_file(package.path().join("bin/server")).unwrap();

    // Act
    let refused = DesktopShell::start(settings(&package, &["--offline"]), |_| {});

    // Assert
    assert!(refused.err().unwrap().0.contains("程序文件缺失"));
}
