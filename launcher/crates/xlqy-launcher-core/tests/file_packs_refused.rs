//! 从文件安装 (docs/file-packs.md): damaged, foreign and changed files are
//! refused, and the installed game stays.

mod common;

use std::fs;
use std::path::PathBuf;

use common::packs::*;
use common::*;
use xlqy_dist_core::filepack::{FilePack, PackKind};
use xlqy_dist_core::release_packs::Art;
use xlqy_launcher_core::error::{kind_of, zh_message, Kind};
use xlqy_launcher_core::filepacks::{beside, open_pack, prepare};
use xlqy_launcher_core::ops::{self};
use xlqy_launcher_core::progress::Progress;

#[test]
fn one_changed_byte_is_refused_and_the_installed_game_stays() {
    // Arrange
    let mut f = Fixture::new();
    f.installed("game", 1);
    f.publish(2);
    let packs = f.packs(2, Art::New("2026-12"), Some(1), "packs");
    let update = of(&packs, PackKind::Update);
    let broken = copy_with(&update, "broken.xlqy", |bytes| *bytes.last_mut().unwrap() ^= 1);
    let (cfg, net) = (f.config("game", NOWHERE), Network::default());

    // Act
    let error = install(&cfg, &[open_pack(&broken).unwrap()], &net).unwrap_err();

    // Assert
    assert_eq!(kind_of(&error), Kind::PackFile);
    assert!(zh_message(&error).starts_with("「broken.xlqy」里有损坏的数据"), "{error:#}");
    assert_eq!(current(&cfg), Some(1));
    assert!(whole(&cfg, &f.builds[0]));
    // What was good is kept: the network has to send one blob.
    let online = Network::default();
    ops::update(&f.online("game", 2), &online, &Progress::default()).unwrap();
    assert_eq!(online.blobs(), 1);
    assert!(whole(&cfg, &f.builds[1]));
}

#[test]
fn files_that_are_none_are_refused_with_a_sentence() {
    // Arrange
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let program = of(&packs, PackKind::Program);
    let size = fs::metadata(&program.path).unwrap().len() as usize;
    let other = if cfg!(windows) { "macos-arm64" } else { "windows-x64" };
    let cases = [
        (copy_with(&program, "half.xlqy", |b| b.truncate(size / 2)), "没有下载完整"),
        (copy_with(&program, "start.xlqy", |b| b.truncate(30)), "没有下载完整"),
        (copy_with(&program, "photo.xlqy", |b| b[0] = b'P'), "不是仙侣奇缘3"),
        (copy_with(&program, "empty.xlqy", Vec::clear), "不是仙侣奇缘3"),
        (copy_with(&program, "longer.xlqy", |b| b.push(0)), "已经损坏"),
        (program.path.with_file_name("gone.xlqy"), "无法读取"),
        (foreign(&program, other), "这台电脑请选名字里带"),
    ];

    for (path, words) in cases {
        // Act
        let error = open_pack(&path).unwrap_err();

        // Assert
        assert_eq!(kind_of(&error), Kind::PackFile);
        assert!(zh_message(&error).contains(words), "{}: {error:#}", path.display());
    }
}

#[test]
fn a_setup_leaves_files_for_the_other_system_alone() {
    // Arrange: all files of a release in one folder.
    let f = Fixture::new();
    let packs = f.packs(1, Art::New("2026-12"), None, "packs");
    let program = of(&packs, PackKind::Program);
    foreign(&program, if cfg!(windows) { "macos-arm64" } else { "windows-x64" });

    // Act
    let found = beside(&program.path.with_file_name("setup.exe"));

    // Assert
    let mut ours: Vec<_> = packs.iter().map(|pack| pack.path.clone()).collect();
    ours.sort();
    assert_eq!(found, ours);
}

/// The pack with the other platform in its index (same length: the platform
/// names have eleven letters each).
fn foreign(pack: &FilePack, platform: &str) -> PathBuf {
    let ours = xlqy_launcher_core::current_platform().as_str();
    assert_eq!(ours.len(), platform.len());
    copy_with(pack, "foreign.xlqy", |bytes| {
        let at = bytes.windows(ours.len()).position(|w| w == ours.as_bytes()).unwrap();
        bytes[at..at + ours.len()].copy_from_slice(platform.as_bytes());
    })
}

#[test]
fn a_file_signed_by_somebody_else_is_refused() {
    // Arrange
    let f = Fixture::new();
    let other = Fixture::new();
    let packs = other.packs(1, Art::New("2026-12"), None, "packs");
    let cfg = f.config("game", NOWHERE);

    // Act
    let error = prepare(&cfg, &packs, &Network::default(), &Progress::default()).unwrap_err();

    // Assert
    assert_eq!(kind_of(&error), Kind::PackFile);
    assert!(zh_message(&error).contains("没有我们的签名"), "{error:#}");
    assert_eq!(current(&cfg), None);
}

#[test]
fn a_changed_signed_file_is_refused() {
    // Arrange: the last byte of the channel pointer, whatever it was.
    let f = Fixture::new();
    let program = of(&f.packs(1, Art::New("2026-12"), None, "packs"), PackKind::Program);
    let span = program.file(&format!("v1/channels/{CHANNEL}.xsg")).unwrap();
    let broken = copy_with(&program, "changed.xlqy", |b| b[(span.offset + span.length / 2) as usize] ^= 1);
    let cfg = f.config("game", NOWHERE);

    // Act
    let error = prepare(&cfg, &[open_pack(&broken).unwrap()], &Network::default(), &Progress::default()).unwrap_err();

    // Assert
    assert!(zh_message(&error).contains("没有我们的签名"), "{error:#}");
}
