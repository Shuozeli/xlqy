//! Launcher self-update and setup mode against local `file://` sites
//! (throwaway keys). Design §4.2, §4.8, §5.1.

mod common;

use std::fs;
use std::path::Path;

use common::{config, Publisher};
use xlqy_dist_core::model::Product;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_APP, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::selfupdate::{self, launcher_config, Applied};
use xlqy_launcher_core::setup::{run_setup, uninstall, UninstallOptions};
use xlqy_launcher_core::transport::DefaultTransport;

/// A launcher payload whose executable prints `build=<n>`.
fn launcher_tree(dir: &Path, build: u64) {
    let exe = dir.join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, format!("#!/bin/sh\necho build={build}\n")).unwrap();
    if cfg!(not(windows)) {
        let res = dir.join(LAUNCHER_APP).join("Contents/Resources");
        fs::create_dir_all(&res).unwrap();
        fs::write(res.join("icon.icns"), vec![build as u8; 1000]).unwrap();
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    publisher: Publisher,
    paths: InstallPaths,
    base: String,
    work: std::path::PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().to_path_buf();
        let publisher = Publisher::new(&work);
        let paths = InstallPaths::under(&work.join("home"));
        Self { _dir: dir, publisher, paths, base: String::new(), work }
    }

    /// Publish launcher `build` and assemble the site.
    fn publish(&mut self, build: u64) {
        let tree = self.work.join(format!("payload{build}"));
        launcher_tree(&tree, build);
        self.publisher.publish_as(Product::Launcher, &tree, build, &[], LAUNCHER_EXE_REL);
        let site = self.work.join(format!("site{build}"));
        self.base = self.publisher.assemble(&site);
    }

    fn game_config(&self) -> xlqy_launcher_core::ops::Config {
        config(&self.paths.game_root(), vec![self.base.clone()], self.publisher.roots())
    }

    fn stage(&self) -> anyhow::Result<selfupdate::Staged> {
        let cfg = launcher_config(&self.paths, &self.game_config());
        selfupdate::stage(&cfg, &DefaultTransport::new(), &Progress::default())
    }

    fn installed_text(&self) -> String {
        fs::read_to_string(self.paths.installed_exe()).unwrap()
    }
}

#[test]
fn newer_staged_launcher_replaces_the_installed_one() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    selfupdate::place(&f.paths, &f.stage().unwrap()).unwrap();
    f.publish(2);
    let staged = f.stage().unwrap();

    // Act
    let applied = selfupdate::apply(&f.paths, &staged, 1).unwrap();

    // Assert
    assert_eq!(applied, Applied::Swapped { from: 1, to: 2 });
    assert!(f.installed_text().contains("build=2"));
    let leftovers = selfupdate::post_update(&f.paths).unwrap();
    assert!(leftovers.iter().all(|p| !p.exists()));
    let names: Vec<_> = fs::read_dir(&f.paths.app_dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from(LAUNCHER_APP)]);
}

#[test]
fn same_build_is_up_to_date() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(3);
    let staged = f.stage().unwrap();
    selfupdate::place(&f.paths, &staged).unwrap();

    // Act
    let applied = selfupdate::apply(&f.paths, &staged, 3).unwrap();

    // Assert
    assert_eq!(applied, Applied::UpToDate(3));
}

#[test]
fn older_staged_launcher_is_never_applied() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    let staged = f.stage().unwrap();

    // Act
    let err = selfupdate::apply(&f.paths, &staged, 2).unwrap_err();

    // Assert
    assert_eq!(kind_of(&err), Kind::Downgrade);
    assert!(!f.paths.installed_launcher().exists());
}

#[test]
fn tampered_staged_tree_is_rejected_and_installed_kept() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    selfupdate::place(&f.paths, &f.stage().unwrap()).unwrap();
    f.publish(2);
    let staged = f.stage().unwrap();
    let victim = staged.dir.join(LAUNCHER_EXE_REL);
    let mut perms = fs::metadata(&victim).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&victim, perms).unwrap();
    fs::write(&victim, "#!/bin/sh\necho evil\n").unwrap();

    // Act
    let err = selfupdate::apply(&f.paths, &staged, 1).unwrap_err();

    // Assert
    assert_eq!(kind_of(&err), Kind::Integrity);
    assert!(f.installed_text().contains("build=1"));
}

#[test]
fn setup_refuses_a_launcher_older_than_itself() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    let mut cfg = f.game_config();
    cfg.launcher_build_seq = 5;

    // Act
    let err = run_setup(&f.paths, &cfg, None, &DefaultTransport::new(), &Progress::default()).unwrap_err();

    // Assert
    assert_eq!(kind_of(&err), Kind::Downgrade);
    assert!(!f.paths.installed_launcher().exists());
}

#[test]
fn setup_then_uninstall_removes_everything_but_saves() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    let saves = f.work.join("home/Saves/save.sqlite3");
    fs::create_dir_all(saves.parent().unwrap()).unwrap();
    fs::write(&saves, b"save").unwrap();
    let report = run_setup(&f.paths, &f.game_config(), None, &DefaultTransport::new(), &Progress::default()).unwrap();
    fs::create_dir_all(f.paths.game_root().join("versions/1")).unwrap();

    // Act
    let removed = uninstall(&f.paths, &UninstallOptions::default()).unwrap();

    // Assert
    assert_eq!(report.launcher.build_seq, 1);
    assert!(!removed.removed.is_empty());
    assert!(!f.paths.installed_launcher().exists());
    assert!(!f.paths.data_dir.exists());
    for s in &report.shortcuts {
        assert!(!s.exists(), "{}", s.display());
    }
    assert_eq!(fs::read(&saves).unwrap(), b"save");
}

#[test]
fn setup_writes_settings_pointing_at_the_game_root() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);

    // Act
    let report = run_setup(&f.paths, &f.game_config(), None, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    let s = xlqy_launcher_core::settings::load(&f.paths.settings_file()).unwrap();
    assert_eq!(s.install_dir, f.paths.game_root());
    assert_eq!(s.base_urls, vec![f.base.clone()]);
    assert!(report.installed_exe.exists());
    assert_eq!(report.shortcuts.len(), if cfg!(windows) { 2 } else { 0 });
    uninstall(&f.paths, &UninstallOptions::default()).unwrap();
}

#[test]
fn foreign_root_key_is_reported_before_any_download() {
    // Arrange
    let mut f = Fixture::new();
    f.publish(1);
    let other = xlqy_dist_core::keys::generate_signing_key().unwrap();
    let mut cfg = launcher_config(&f.paths, &f.game_config());
    cfg.roots = xlqy_dist_core::envelope::TrustedKeys { keys: vec![other.verifying_key()], threshold: 1 };

    // Act
    let err = selfupdate::stage(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap_err();

    // Assert
    assert_eq!(kind_of(&err), Kind::RootMismatch);
    assert!(xlqy_launcher_core::error::zh_message(&err).contains("官网"));
    assert!(!f.paths.launcher_root().join("staging").exists());
    assert!(!f.paths.launcher_root().join("versions").exists());
}

#[test]
fn rerunning_setup_keeps_the_players_install_dir_and_language() {
    // Arrange: an existing install moved to a custom folder, English UI.
    let mut f = Fixture::new();
    f.publish(1);
    let custom = f.work.join("D/XLQY");
    let mut old = xlqy_launcher_core::settings::Settings::default();
    old.install_dir = custom.clone();
    old.locale = Some("en".into());
    fs::create_dir_all(f.paths.launcher_root()).unwrap();
    xlqy_launcher_core::settings::save(&f.paths.settings_file(), &old).unwrap();

    // Act: a newer Setup downloaded from the site runs over it.
    run_setup(&f.paths, &f.game_config(), None, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    let s = xlqy_launcher_core::settings::load(&f.paths.settings_file()).unwrap();
    assert_eq!((s.install_dir, s.locale.as_deref()), (custom, Some("en")));
    assert_eq!(s.base_urls, vec![f.base.clone()]);
}
