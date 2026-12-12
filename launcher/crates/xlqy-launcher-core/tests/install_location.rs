//! Install location (安装位置), 移动游戏目录 and uninstall at a custom game
//! root, against local `file://` sites (throwaway keys). Design §4.8, §4.10.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use common::*;
use xlqy_dist_core::model::{Manifest, Product};
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::launch::{launch, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::location::RealDisk;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::relocate::{self, Crash, Hooks, Method, NoHooks, RealVolumes, Step, Volumes};
use xlqy_launcher_core::settings;
use xlqy_launcher_core::setup::{run_setup, uninstall, UninstallOptions};
use xlqy_launcher_core::transport::DefaultTransport;
use xlqy_launcher_core::verify::verify_tree;
use xlqy_launcher_core::xsf;

fn launcher_tree(dir: &Path) {
    let exe = dir.join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "#!/bin/sh\necho launcher\n").unwrap();
}

/// Game build 1 (with an actor sheet, so the XSF step runs) and launcher
/// build 1, a per-user install base and a chosen game folder on "drive D".
struct Fixture {
    _dir: tempfile::TempDir,
    work: PathBuf,
    publisher: Publisher,
    game1: Manifest,
    site_url: String,
    paths: InstallPaths,
    chosen: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().to_path_buf();
        write_tree_with_big_sheet(&work.join("tree1"));
        launcher_tree(&work.join("launcher"));
        let mut publisher = Publisher::new(&work);
        let game1 = publisher.publish(&work.join("tree1"), 1, &[]);
        publisher.publish_as(Product::Launcher, &work.join("launcher"), 1, &[], LAUNCHER_EXE_REL);
        let site_url = publisher.assemble(&work.join("site1"));
        let paths = InstallPaths::under(&work.join("home"));
        let chosen = work.join("D盘").join("游戏").join("仙侣奇缘2");
        Self { _dir: dir, work, publisher, game1, site_url, paths, chosen }
    }

    fn setup_config(&self) -> Config {
        config(&self.paths.game_root(), vec![self.site_url.clone()], self.publisher.roots())
    }

    /// Setup with the chosen folder, then the game install (the hand-off).
    fn install_into_chosen(&self) -> Config {
        run_setup(&self.paths, &self.setup_config(), Some(&self.chosen), &DefaultTransport::new(), &Progress::default())
            .unwrap();
        let cfg = self.window_config();
        ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
        cfg
    }

    /// What the launcher window uses: everything from the saved settings
    /// (fast test retries).
    fn window_config(&self) -> Config {
        let s = settings::load(&self.paths.settings_file()).unwrap();
        let mut cfg = Config::from_settings(&s, self.publisher.roots(), 1);
        let fast = config(&cfg.root, Vec::new(), self.publisher.roots());
        cfg.download = fast.download;
        cfg.fetch = fast.fetch;
        cfg
    }

    fn configured_root(&self) -> PathBuf {
        settings::load(&self.paths.settings_file()).unwrap().install_dir
    }

    fn move_to(&self, to: &Path, volumes: &dyn Volumes, progress: &Progress, hooks: &dyn Hooks) -> Result<relocate::Moved> {
        let req = relocate::Request {
            settings_file: &self.paths.settings_file(),
            to: to.to_path_buf(),
            launcher_owned: self.paths.launcher_owned(),
            threads: 4,
        };
        relocate::move_game(&req, &RealDisk, volumes, progress, hooks)
    }

    fn saves(&self) -> PathBuf {
        let save = self.paths.game_user_data.join("save").join("save.sqlite3");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, b"player progress").unwrap();
        save
    }
}

/// Pretends the target is on another volume, so the copy path runs even
/// inside one temp dir.
struct OtherVolume;
impl Volumes for OtherVolume {
    fn volume_of(&self, path: &Path) -> Option<String> {
        Some(if path.to_string_lossy().contains("E盘") { "e".into() } else { "d".into() })
    }
}

/// Cancels through the shared progress after `n` copied files.
struct CancelAfter<'a>(&'a Progress, usize);
impl Hooks for CancelAfter<'_> {
    fn at(&self, step: Step) -> Result<()> {
        if step == Step::CopyingFile(self.1) {
            self.0.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Simulated process death at `step`.
struct DieAt(Step);
impl Hooks for DieAt {
    fn at(&self, step: Step) -> Result<()> {
        if step == self.0 {
            return Err(anyhow::Error::new(Crash(step)));
        }
        Ok(())
    }
}

/// `XLQY_TEST_OUT` is process-wide: one launch at a time.
static LAUNCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Launch the stand-in game and wait; returns the content dir the game was
/// pointed at. (The Windows stand-in writes its output in the console code
/// page, so a Chinese path there is not UTF-8: use the launch result.)
fn launch_content_dir(layout: &Layout, out: &Path) -> PathBuf {
    let _one = LAUNCH.lock().unwrap_or_else(|p| p.into_inner());
    std::env::set_var("XLQY_TEST_OUT", out);
    let launched = launch(layout, &LaunchOptions { extra_args: Vec::new(), wait: true }).unwrap();
    assert_eq!(launched.exit_code, Some(0));
    assert!(out.is_file(), "the game ran");
    launched.content_dir.expect("content dir passed to the game")
}

#[test]
fn setup_into_a_chosen_folder_then_update_repair_xsf_and_launch_all_use_it() {
    // Arrange
    let mut f = Fixture::new();
    let cfg = f.install_into_chosen();
    let tree2 = f.work.join("tree2");
    write_tree_with_big_sheet(&tree2);
    fs::write(tree2.join("content/data/version.txt"), "v2").unwrap();
    let game2 = f.publisher.publish(&tree2, 2, &[]);
    let site2 = f.publisher.assemble(&f.work.join("site2"));
    let mut cfg2 = f.window_config();
    cfg2.base_urls = vec![site2];

    // Act
    let (_, updated) = ops::update(&cfg2, &DefaultTransport::new(), &Progress::default()).unwrap();
    let damaged = Layout::new(&f.chosen).version_dir(2).join("content/data/version.txt");
    fs::remove_file(&damaged).unwrap();
    let repaired = ops::verify(&cfg2, Some(&DefaultTransport::new()), &Progress::default()).unwrap();
    let launched = launch_content_dir(&cfg2.layout(), &f.work.join("args.txt"));

    // Assert
    assert_eq!(cfg.root, f.chosen);
    assert_eq!(f.configured_root(), f.chosen);
    assert_eq!(updated.to, 2);
    assert_eq!(repaired.repaired, 1);
    assert_eq!(fs::read_to_string(&damaged).unwrap(), "v2");
    let version = Layout::new(&f.chosen).version_dir(2);
    assert!(xsf::index_path(&version).is_file(), "xsf packs in the chosen folder");
    assert!(verify_tree(&version, &game2, true, 4, None).is_empty());
    assert_eq!(launched, version.join("content"));
    assert!(!f.paths.game_root().exists(), "nothing goes to the default game root");
}

#[test]
fn setup_refuses_a_non_empty_folder_and_another_folder_over_an_install() {
    // Arrange
    let f = Fixture::new();
    let busy = f.work.join("Documents");
    fs::create_dir_all(&busy).unwrap();
    fs::write(busy.join("letter.txt"), b"mine").unwrap();
    f.install_into_chosen();

    // Act
    let non_empty = run_setup(&f.paths, &f.setup_config(), Some(&busy), &DefaultTransport::new(), &Progress::default());
    let elsewhere = run_setup(
        &f.paths,
        &f.setup_config(),
        Some(&f.work.join("E盘/XLQY")),
        &DefaultTransport::new(),
        &Progress::default(),
    );

    // Assert
    let text = format!("{:#}", elsewhere.unwrap_err());
    assert!(text.contains("移动游戏目录"), "{text}");
    assert!(non_empty.is_err());
    assert_eq!(fs::read(busy.join("letter.txt")).unwrap(), b"mine");
    assert_eq!(f.configured_root(), f.chosen);
}

#[test]
fn a_move_cancelled_midway_then_a_full_move_leaves_a_verified_launchable_game() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let saves = f.saves();
    let target = f.work.join("E盘").join("新位置");
    let progress = Progress::default();

    // Act
    let cancelled = f.move_to(&target, &OtherVolume, &progress, &CancelAfter(&progress, 5)).unwrap_err();
    let cancelled_state = (f.configured_root(), target.exists(), Layout::new(&f.chosen).state_file().exists());
    progress.begin();
    let moved = f.move_to(&target, &OtherVolume, &progress, &NoHooks).unwrap();
    let cfg = f.window_config();
    let report = ops::verify(&cfg, None, &Progress::default()).unwrap();
    let launched = launch_content_dir(&cfg.layout(), &f.work.join("args-moved.txt"));

    // Assert
    assert_eq!(kind_of(&cancelled), Kind::Cancelled);
    assert_eq!(cancelled_state, (f.chosen.clone(), false, true), "cancel left the old folder in use");
    assert_eq!(moved.method, Method::Copy);
    assert!(moved.bytes > 0);
    assert_eq!(cfg.root, target);
    assert!(report.bad.is_empty());
    assert!(!f.chosen.exists(), "old folder removed after the switch");
    let version = Layout::new(&target).version_dir(1);
    assert!(verify_tree(&version, &f.game1, true, 4, None).is_empty());
    assert!(xsf::index_path(&version).is_file());
    assert_eq!(launched, version.join("content"));
    assert_eq!(fs::read(&saves).unwrap(), b"player progress", "saves never move or vanish");
    assert!(!relocate::journal_path(&f.paths.settings_file()).exists());
}

#[test]
fn a_move_on_the_same_volume_is_a_rename() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let target = f.work.join("D盘").join("别处");

    // Act
    let moved = f.move_to(&target, &RealVolumes, &Progress::default(), &NoHooks).unwrap();

    // Assert
    assert_eq!(moved.method, Method::Rename);
    assert_eq!(f.configured_root(), target);
    assert_eq!(ops::status(&Layout::new(&target)).unwrap().current.unwrap().build_seq, 1);
    assert!(ops::verify(&f.window_config(), None, &Progress::default()).unwrap().bad.is_empty());
    assert!(!f.chosen.exists());
}

#[test]
fn a_move_killed_while_copying_is_undone_at_the_next_start() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let target = f.work.join("E盘").join("XLQY");
    let err = f.move_to(&target, &OtherVolume, &Progress::default(), &DieAt(Step::CopyingFile(3))).unwrap_err();

    // Act
    let recovered = relocate::recover(&f.paths.settings_file()).unwrap();

    // Assert
    assert!(err.downcast_ref::<Crash>().is_some());
    assert!(matches!(recovered, relocate::Recovered::RolledBack(_)), "{recovered:?}");
    assert_eq!(f.configured_root(), f.chosen);
    assert!(!target.exists());
    assert!(ops::verify(&f.window_config(), None, &Progress::default()).unwrap().bad.is_empty());
}

#[test]
fn a_move_killed_after_the_switch_is_finished_at_the_next_start() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let target = f.work.join("E盘").join("XLQY");
    f.move_to(&target, &OtherVolume, &Progress::default(), &DieAt(Step::OldPartlyDeleted)).unwrap_err();

    // Act
    let recovered = relocate::recover(&f.paths.settings_file()).unwrap();

    // Assert
    assert!(matches!(recovered, relocate::Recovered::Finished(_)), "{recovered:?}");
    assert_eq!(f.configured_root(), target);
    assert!(!f.chosen.exists());
    assert!(ops::verify(&f.window_config(), None, &Progress::default()).unwrap().bad.is_empty());
}

#[test]
fn a_running_game_refuses_move_and_uninstall() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let version = Layout::new(&f.chosen).version_dir(1);
    let _game = xlqy_launcher_core::running::hold_in_use(&version).unwrap();

    // Act
    let moved = f.move_to(&f.work.join("E盘/XLQY"), &OtherVolume, &Progress::default(), &NoHooks);
    let removed = uninstall(&f.paths, &UninstallOptions::default());

    // Assert
    assert_eq!(kind_of(&moved.unwrap_err()), Kind::GameRunning);
    assert_eq!(kind_of(&removed.unwrap_err()), Kind::GameRunning);
    assert!(version.is_dir());
    assert!(f.paths.installed_launcher().exists());
}

#[test]
fn uninstall_removes_the_game_at_its_custom_folder_and_keeps_saves_by_default() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let saves = f.saves();
    let neighbour = f.chosen.parent().unwrap().join("其他游戏.txt");
    fs::write(&neighbour, b"not ours").unwrap();

    // Act
    let report = uninstall(&f.paths, &UninstallOptions::default()).unwrap();

    // Assert
    assert!(!f.chosen.exists(), "custom game root removed");
    assert!(report.removed.contains(&f.chosen));
    assert!(!f.paths.data_dir.exists());
    assert!(!f.paths.installed_launcher().exists());
    assert_eq!(fs::read(&saves).unwrap(), b"player progress");
    assert_eq!(report.saves_kept, Some(f.paths.game_user_data.clone()));
    assert_eq!(fs::read(&neighbour).unwrap(), b"not ours");
}

#[test]
fn uninstall_with_delete_saves_removes_the_saves_too() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let saves = f.saves();

    // Act
    let report = uninstall(&f.paths, &UninstallOptions { delete_saves: true }).unwrap();

    // Assert
    assert!(!saves.exists());
    assert!(!f.paths.game_user_data.exists());
    assert_eq!(report.saves_kept, None);
    assert!(!f.chosen.exists());
}

#[test]
fn uninstall_keeps_files_the_player_put_into_the_game_folder() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let screenshot = f.chosen.join("截图.png");
    fs::write(&screenshot, b"png").unwrap();

    // Act
    uninstall(&f.paths, &UninstallOptions::default()).unwrap();

    // Assert
    assert_eq!(fs::read(&screenshot).unwrap(), b"png");
    for owned in ["versions", "staging", "state", "logs"] {
        assert!(!f.chosen.join(owned).exists(), "{owned}");
    }
}

#[test]
fn uninstall_after_an_interrupted_move_removes_both_ends() {
    // Arrange
    let f = Fixture::new();
    f.install_into_chosen();
    let target = f.work.join("E盘").join("XLQY");
    f.move_to(&target, &OtherVolume, &Progress::default(), &DieAt(Step::CopyingFile(2))).unwrap_err();

    // Act
    uninstall(&f.paths, &UninstallOptions::default()).unwrap();

    // Assert
    assert!(!f.chosen.exists());
    assert!(!target.exists());
    assert!(!target.with_file_name("XLQY.xlqy-moving").exists());
    assert!(!f.paths.data_dir.exists());
}
