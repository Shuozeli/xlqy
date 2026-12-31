//! 从文件安装 (docs/file-packs.md): asset, program and update packs made by
//! `xlqy_dist_core::release_packs` out of a local site, in every order, with
//! and without a network.

mod common;

use std::fs;
use std::path::Path;

use common::packs::*;
use xlqy_dist_core::filepack::{FilePack, PackKind};
use xlqy_dist_core::model::{Manifest, Product};
use xlqy_dist_core::release_packs::Art;
use xlqy_launcher_core::error::{kind_of, zh_message, Kind};
use xlqy_launcher_core::filepacks::{beside, check_installed, install_prepared, prepare, Step};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self};
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::setup::run_setup_from;

#[test]
fn both_files_install_without_a_network_in_either_order() {
    // Arrange
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let (art, program) = (of(&packs, PackKind::Assets), of(&packs, PackKind::Program));
    for (root, chosen) in [("a", [art.clone(), program.clone()]), ("b", [program, art])] {
        let (cfg, net) = (f.config(root, NOWHERE), Network::default());

        // Act
        let (prepared, report) = install(&cfg, &chosen, &net).unwrap();

        // Assert
        assert_eq!((prepared.step, prepared.missing_bytes), (Step::Install, 0));
        assert_eq!(net.urls.lock().unwrap().len(), 0);
        assert_eq!((report.blobs_seeded, report.blobs_fetched), (f.builds[0].blobs.len(), 0));
        assert!(whole(&cfg, &f.builds[0]));
        assert!(!Layout::new(&cfg.root).blob_cache().exists());
    }
}

#[test]
fn the_files_share_nothing_and_hold_everything() {
    // Arrange
    let f = Fixture::new();

    // Act
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");

    // Assert
    let (art, program) = (of(&packs, PackKind::Assets), of(&packs, PackKind::Program));
    for blob in &f.builds[0].blobs {
        let found = [&art, &program].iter().filter(|pack| pack.blob(&blob.sha256).is_some()).count();
        assert_eq!(found, 1);
    }
    assert!(art.names().all(|name| name.starts_with("v1/blobs/")));
    assert!(fs::metadata(&art.path).unwrap().len() > 9_000_000);
}

#[test]
fn lists_beside_the_art_are_in_the_program_file() {
    // Arrange: the same pictures, another catalogue.
    let mut f = Fixture::new();
    let catalogue = f.work.join("tree/content/assets/catalogue");
    fs::create_dir_all(&catalogue).unwrap();
    fs::write(catalogue.join("zh-cn.fbs"), b"names of 1").unwrap();
    f.publish(2);
    let blob_of = |m: &Manifest| {
        let entry = m.entries.iter().find(|entry| entry.path.ends_with("zh-cn.fbs")).unwrap();
        m.blobs[entry.segments[0].blob_index as usize].sha256
    };

    // Act
    let packs = f.packs(2, Art::New("2026-12"), Some(1), "packs");

    // Assert
    let sha256 = blob_of(&f.builds[1]);
    assert!(of(&packs, PackKind::Assets).blob(&sha256).is_none());
    assert!(of(&packs, PackKind::Program).blob(&sha256).is_some());
    assert!(of(&packs, PackKind::Update).blob(&sha256).is_some());
}

#[test]
fn a_program_file_alone_says_what_is_missing_and_downloads_only_that() {
    // Arrange
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let (art, program) = (of(&packs, PackKind::Assets), of(&packs, PackKind::Program));
    let (cfg, net) = (f.online("game", 1), Network::default());

    // Act
    let (prepared, report) = install(&cfg, &[program], &net).unwrap();

    // Assert
    let art_bytes: u64 = f.builds[0].blobs.iter().filter(|b| art.blob(&b.sha256).is_some()).map(|b| b.stored_length).sum();
    assert_eq!(prepared.missing_bytes, art_bytes);
    assert_eq!(report.bytes_fetched, art_bytes);
    assert!(whole(&cfg, &f.builds[0]));
}

#[test]
fn an_asset_file_alone_downloads_the_rest() {
    // Arrange
    let f = Fixture::new();
    let art = of(&f.packs(1, Art::New("2026-12"), None, "packs"), PackKind::Assets);
    let (cfg, net) = (f.online("game", 1), Network::default());

    // Act
    let (prepared, report) = install(&cfg, &[art.clone()], &net).unwrap();

    // Assert
    assert!(prepared.missing_bytes > 0);
    assert_eq!(report.bytes_fetched, prepared.missing_bytes);
    assert_eq!(net.blobs(), f.builds[0].blobs.iter().filter(|b| art.blob(&b.sha256).is_none()).count());
    assert!(whole(&cfg, &f.builds[0]));
}

#[test]
fn an_asset_file_without_a_network_asks_for_the_program_file() {
    // Arrange
    let f = Fixture::new();
    let art = of(&f.packs(1, Art::New("2026-12"), None, "packs"), PackKind::Assets);
    let cfg = f.config("game", NOWHERE);

    // Act
    let error = prepare(&cfg, &[art], &Network::default(), &Progress::default()).unwrap_err();

    // Assert
    assert!(zh_message(&error).starts_with("素材包已经选好"), "{error:#}");
    assert_eq!(current(&cfg), None);
}

#[test]
fn an_update_file_updates_the_build_before_without_a_network() {
    // Arrange
    let mut f = Fixture::new();
    f.installed("game", 1);
    f.publish(2);
    let art = of(&f.packs(1, Art::New("2026-12"), None, "packs1"), PackKind::Assets);
    let packs = f.packs(2, Art::Existing(&art.path), Some(1), "packs2");
    let update = of(&packs, PackKind::Update);
    let (cfg, net) = (f.config("game", NOWHERE), Network::default());

    // Act
    let (prepared, report) = install(&cfg, &[update.clone()], &net).unwrap();

    // Assert
    assert_eq!(prepared.missing_bytes, 0);
    assert_eq!((report.from, report.to, net.urls.lock().unwrap().len()), (Some(1), 2, 0));
    assert!(whole(&cfg, &f.builds[1]));
    let size = |pack: &FilePack| fs::metadata(&pack.path).unwrap().len();
    assert!(size(&update) < size(&of(&packs, PackKind::Program)));
}

#[test]
fn an_old_asset_file_and_a_new_program_file_are_enough_for_a_new_installation() {
    // Arrange: build 2 has four pictures that the asset file lacks.
    let mut f = Fixture::new();
    let art = of(&f.packs(1, Art::New("2026-12"), None, "packs1"), PackKind::Assets);
    f.publish(2);
    let program = of(&f.packs(2, Art::Existing(&art.path), None, "packs2"), PackKind::Program);
    let (cfg, net) = (f.config("game", NOWHERE), Network::default());

    // Act
    let (prepared, _) = install(&cfg, &[art, program], &net).unwrap();

    // Assert
    assert_eq!(prepared.missing_bytes, 0);
    assert!(whole(&cfg, &f.builds[1]));
}

#[test]
fn a_file_older_than_the_installed_build_changes_nothing() {
    // Arrange
    let mut f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    f.publish(2);
    let cfg = f.installed("game", 2);
    let state = Layout::new(&cfg.root).state_file();
    let before = fs::read(&state).unwrap();

    // Act
    let prepared = prepare(&cfg, &packs, &Network::default(), &Progress::default()).unwrap();

    // Assert
    assert_eq!((prepared.step, prepared.missing_bytes), (Step::Nothing, 0));
    assert_eq!(fs::read(&state).unwrap(), before);
}

#[test]
fn a_file_older_than_the_channel_installs_and_the_channel_is_not_forgotten() {
    // Arrange: build 1 installed, build 3 was seen online, the file has build 2.
    let mut f = Fixture::new();
    f.installed("game", 1);
    f.publish(2);
    let packs = f.packs(2, Art::New("2026-12"), None, "packs");
    f.publish(3);
    let newest = f.online("game", 3);
    ops::check_pointer(&newest, &Network::default(), &Progress::default()).unwrap();

    // Act
    install(&f.config("game", NOWHERE), &packs, &Network::default()).unwrap();

    // Assert
    assert_eq!(current(&newest), Some(2));
    let stale = ops::check_pointer(&f.online("game", 2), &Network::default(), &Progress::default());
    assert_eq!(kind_of(&stale.unwrap_err()), Kind::Signature);
    let (_, report) = ops::update(&newest, &Network::default(), &Progress::default()).unwrap();
    assert_eq!((report.from, report.to), (Some(2), 3));
}

#[test]
fn a_file_of_the_installed_build_repairs_it_without_a_network() {
    // Arrange
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let cfg = f.installed("game", 1);
    let version = Layout::new(&cfg.root).version_dir(1);
    for broken in ["content/data/version.txt", "content/assets/ui/sprite07.png"] {
        fs::remove_file(version.join(broken)).unwrap();
    }
    let offline = f.config("game", NOWHERE);

    // Act
    let prepared = prepare(&offline, &packs, &Network::default(), &Progress::default()).unwrap();
    let report = check_installed(&offline, &packs, &Network::default(), &Progress::default()).unwrap();

    // Assert
    assert_eq!(prepared.step, Step::Check);
    assert_eq!((report.repaired, report.blobs_fetched), (2, 0));
    assert!(whole(&cfg, &f.builds[0]));
}

#[test]
fn a_cancelled_copy_goes_on_where_it_stopped() {
    // Arrange: cancelled while the first blobs are copied.
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let (cfg, net) = (f.config("game", NOWHERE), Network::default());
    let prepared = prepare(&cfg, &packs, &net, &Progress::default()).unwrap();
    let progress = Progress::default();
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while progress.blobs_done.load(std::sync::atomic::Ordering::Relaxed) < 3 {
                std::hint::spin_loop();
            }
            progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        install_prepared(&cfg, &packs, &prepared, &net, &progress)
    });
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert_eq!(current(&cfg), None);

    // Act
    let (again, report) = install(&cfg, &packs, &net).unwrap();

    // Assert
    assert!(report.blobs_from_cache >= 3, "{report:?}");
    assert!(again.pack_bytes < prepared.pack_bytes);
    assert!(whole(&cfg, &f.builds[0]));
}

#[test]
fn a_setup_with_files_installs_itself_when_no_server_answers() {
    // Arrange
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let program = f.work.join(if cfg!(windows) { "XLQY-Setup.exe" } else { "XLQY 安装程序.app" });
    let exe = if cfg!(windows) { program.clone() } else { program.join("Contents/MacOS/xlqy-launcher") };
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "this launcher").unwrap();
    let paths = InstallPaths::under(&f.work.join("home"));
    let mut cfg = f.config("unused", NOWHERE);
    let net = Network::default();

    // Act
    let setup = run_setup_from(&paths, &cfg, None, Some(&program), &net, &Progress::default()).unwrap();
    cfg.root = paths.game_root();
    install(&cfg, &packs, &net).unwrap();

    // Assert
    assert_eq!(setup.launcher.build_seq, xlqy_launcher_core::roots::LAUNCHER_BUILD_SEQ);
    assert_eq!(fs::read(paths.app_dir.join(LAUNCHER_EXE_REL)).unwrap(), b"this launcher");
    assert!(paths.settings_file().exists());
    assert!(whole(&cfg, &f.builds[0]));
}

#[test]
fn a_setup_with_files_takes_the_launcher_of_the_channel_when_it_can() {
    // Arrange
    let mut f = Fixture::new();
    let exe = f.work.join("launcher").join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "channel launcher").unwrap();
    f.publisher.manifests.clear();
    f.publisher.publish_as(Product::Launcher, &f.work.join("launcher"), 1, &[], LAUNCHER_EXE_REL);
    f.publisher.assemble(&f.work.join("site9"));
    let paths = InstallPaths::under(&f.work.join("home"));

    // Act
    run_setup_from(&paths, &f.online("unused", 9), None, Some(Path::new("/nothing")), &Network::default(), &Progress::default())
        .unwrap();

    // Assert
    assert_eq!(fs::read(paths.app_dir.join(LAUNCHER_EXE_REL)).unwrap(), b"channel launcher");
}

#[test]
fn files_beside_a_setup_are_found() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    for name in ["仙侣奇缘3-素材包-2026-12.xlqy", "B.XLQY", "其他.zip"] {
        fs::write(dir.path().join(name), "x").unwrap();
    }
    let setups = [dir.path().join("XLQY-Setup.exe"), dir.path().join("安装程序.app/Contents/MacOS/xlqy-launcher")];

    for setup in setups {
        // Act
        let found = beside(&setup);

        // Assert
        assert_eq!(found.len(), 2, "{found:?}");
    }
}
