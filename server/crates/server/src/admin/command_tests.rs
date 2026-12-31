//! The commands, from their words to their answer.

use clap::Parser;

use super::cli::AdminArgs;
use super::commands::{self, Request};
use super::report::Report;
use super::rig_tests::{Rig, ACCOUNT, ITEM};
use crate::db::admin_log;

const APPLY: [&str; 3] = ["--apply", "--reason", "测试 原因"];

async fn run(rig: &Rig, words: &[&str]) -> anyhow::Result<Report> {
    let args = AdminArgs::try_parse_from(std::iter::once("admin").chain(words.iter().copied()))?;
    let request = Request {
        command: args.command,
        typed: words.join(" "),
        operator: "tester".into(),
    };
    commands::run(&rig.engine, request).await
}

async fn said(rig: &Rig, words: &[&str]) -> String {
    let report = run(rig, words).await.unwrap();
    assert!(!report.failed, "{}", report.text);
    report.text
}

async fn refused(rig: &Rig, words: &[&str]) -> String {
    format!(
        "{:#}",
        run(rig, words).await.err().expect("must be refused")
    )
}

async fn apply(rig: &Rig, words: &[&str]) -> String {
    said(rig, &[words, APPLY.as_slice()].concat()).await
}

/// Two characters with 9 and 5: the first online, the second not.
async fn rig() -> Rig {
    let mut rig = Rig::new().await;
    rig.store("甲", 9);
    rig.store("乙", 5);
    rig.store("丙", 0);
    rig.login("甲").await;
    rig
}

async fn counts(rig: &Rig) -> [u64; 3] {
    [
        rig.stored("甲").await,
        rig.stored("乙").await,
        rig.stored("丙").await,
    ]
}

#[tokio::test]
async fn find_counts_everybody_and_says_where() {
    // Arrange
    let rig = rig().await;

    // Act
    let text = said(&rig, &["find", ITEM]).await;

    // Assert
    assert!(
        text.contains("共 14 个，在 2 个角色身上（查了 3 个角色）"),
        "{text}"
    );
    assert!(text.contains("甲（在线）9：背包第 1 格 ×9"), "{text}");
    assert!(text.contains("乙（离线）5：背包第 1 格 ×5"), "{text}");
}

#[tokio::test]
async fn without_apply_nothing_changes() {
    // Arrange
    let rig = rig().await;

    // Act
    let removed = said(&rig, &["remove", ITEM, "--all"]).await;
    let given = said(&rig, &["give", ITEM, "--count", "2", "--all"]).await;

    // Assert
    assert!(
        removed.contains("预览，还没有改：“馒头”涉及 2 个角色，共 14 个"),
        "{removed}"
    );
    assert!(removed.contains("甲（在线）9 → 0"), "{removed}");
    assert!(given.contains("涉及 3 个角色，共 6 个"), "{given}");
    assert_eq!(counts(&rig).await, [9, 5, 0]);
    assert!(admin_log::changes(&rig.url(), 9).unwrap().is_empty());
    assert!(!rig.folder().join(crate::db::backup::FOLDER).exists());
}

#[tokio::test]
async fn remove_and_undo_and_undo_again() {
    // Arrange
    let mut rig = rig().await;
    let bag = |rig: &Rig, name| rig.stored_character(name).player.inventory.bag[0].clone();
    let had = [bag(&rig, "甲"), bag(&rig, "乙")];

    // Act
    let removed = apply(&rig, &["remove", ITEM, "--all"]).await;
    let without = counts(&rig).await;
    rig.restart().await;
    let undone = apply(&rig, &["undo", "1"]).await;
    let back = counts(&rig).await;
    let again = apply(&rig, &["undo", "1"]).await;

    // Assert
    assert!(
        removed.contains("第 1 号改动：“馒头”改了 2 个角色，共 14 个"),
        "{removed}"
    );
    assert!(removed.contains("全服已经没有“馒头”"), "{removed}");
    assert_eq!(without, [0, 0, 0]);
    assert!(undone.contains("第 2 号改动"), "{undone}");
    assert_eq!(back, [9, 5, 0]);
    assert_eq!([bag(&rig, "甲"), bag(&rig, "乙")], had);
    assert!(again.contains("已经全部撤销过"), "{again}");
    assert_eq!(counts(&rig).await, [9, 5, 0]);
    let twice = refused(&rig, &["undo", "2"]).await;
    assert!(twice.contains("不能再撤销"), "{twice}");
}

#[tokio::test]
async fn give_and_undo() {
    // Arrange
    let rig = rig().await;

    // Act
    let given = apply(&rig, &["give", ITEM, "--count", "2", "--all"]).await;
    let with_gift = counts(&rig).await;
    apply(&rig, &["undo", "1"]).await;

    // Assert
    assert!(given.contains("改了 3 个角色，共 6 个"), "{given}");
    assert_eq!(with_gift, [11, 7, 2]);
    assert_eq!(counts(&rig).await, [9, 5, 0]);
}

#[tokio::test]
async fn an_undo_spares_what_changed_since() {
    // Arrange: 甲 loses 4 of 9 and then earns gold and 2 more.
    let rig = rig().await;
    apply(&rig, &["remove", ITEM, "--character", "甲", "--count", "4"]).await;
    {
        let mut world = rig.world.open();
        let player = world.online.get_mut("甲").unwrap();
        player.gold += 5_000;
        player.inventory.bag[0].as_mut().unwrap().quantity += 2;
    }

    // Act
    apply(&rig, &["undo", "1"]).await;

    // Assert
    let after = rig.stored_character("甲").player;
    assert_eq!(after.gold, 5_100);
    assert_eq!(after.inventory.bag[0].as_ref().unwrap().quantity, 11);
}

#[tokio::test]
async fn the_answer_tells_what_was_really_done() {
    // Arrange: 乙 is planned with 5 and has 6 when it is done.
    let rig = rig().await;
    let planned = said(&rig, &["remove", ITEM, "--character", "乙"]).await;
    rig.store("乙", 6);

    // Act
    let done = apply(&rig, &["remove", ITEM, "--character", "乙"]).await;

    // Assert
    assert!(planned.contains("乙（离线）5 → 0"), "{planned}");
    assert!(done.contains("乙（离线）6 → 0"), "{done}");
}

#[tokio::test]
async fn a_backup_from_before_the_change_is_made_and_logged() {
    // Arrange
    let rig = rig().await;

    // Act
    apply(&rig, &["remove", ITEM, "--all"]).await;

    // Assert
    use std::os::unix::fs::PermissionsExt;
    let folder = rig.folder().join(crate::db::backup::FOLDER);
    let change = admin_log::change(&rig.url(), 1).unwrap().unwrap();
    let backup = folder.join(&change.new.backup);
    let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&folder), mode(&backup)), (0o700, 0o600));
    let copy = format!("sqlite:{}", backup.display());
    let had = crate::db::stored::load(&copy, &super::rig_tests::account("甲"), "甲");
    let had = had.unwrap().unwrap().player;
    assert_eq!(had.inventory.bag[0].as_ref().unwrap().quantity, 9);
    assert_eq!(change.new.reason, "测试 原因");
    assert_eq!(change.new.operator, "tester");
    assert!(change.finished_ms.is_some());
}

#[tokio::test]
async fn nothing_is_changed_when_the_backup_fails() {
    // Arrange: a file is where the folder for backups should be.
    let rig = rig().await;
    std::fs::write(rig.folder().join(crate::db::backup::FOLDER), "").unwrap();

    // Act
    let words = [&["remove", ITEM, "--all"], APPLY.as_slice()].concat();
    let error = refused(&rig, &words).await;

    // Assert
    assert!(error.contains("备份没有做成"), "{error}");
    assert_eq!(counts(&rig).await, [9, 5, 0]);
    assert!(admin_log::changes(&rig.url(), 9).unwrap().is_empty());
}

#[tokio::test]
async fn old_backups_go_and_other_files_stay() {
    // Arrange
    let rig = rig().await;
    let folder = rig.folder().join(crate::db::backup::FOLDER);
    let start = 1_800_000_000_000;
    crate::db::backup::make(&rig.url(), start).unwrap();
    std::fs::write(folder.join("mine.sqlite3"), "").unwrap();

    // Act
    for day in 1..=11 {
        crate::db::backup::make(&rig.url(), start + day * 86_400_000).unwrap();
    }

    // Assert
    let mut left: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left.len(), 11, "{left:?}");
    assert!(left.contains(&"mine.sqlite3".to_owned()));
    assert!(!left[0].contains("20270115"), "{left:?}");
}

#[tokio::test]
async fn slips_are_refused_with_a_hint() {
    // Arrange
    let rig = rig().await;

    // Act
    let misspelt = refused(&rig, &["find", "馒头头"]).await;
    let nonsense = refused(&rig, &["remove", "没有这种东西啊啊", "--all"]).await;
    let nobody = refused(&rig, &["remove", ITEM, "--character", "丁"]).await;
    let too_many = refused(&rig, &["give", ITEM, "--count", "4000000000", "--all"]).await;
    let unknown = refused(&rig, &["undo", "77"]).await;

    // Assert
    assert!(misspelt.contains("馒头"), "{misspelt}");
    assert!(misspelt.contains("你要找的是不是"), "{misspelt}");
    assert!(
        nonsense.contains("没有叫“没有这种东西啊啊”的物品"),
        "{nonsense}"
    );
    assert!(nobody.contains("没有叫“丁”的角色"), "{nobody}");
    assert!(too_many.contains("一次最多发"), "{too_many}");
    assert!(unknown.contains("没有第 77 号改动"), "{unknown}");
}

#[test]
fn the_words_must_say_whom_how_many_and_why() {
    // Arrange
    let bad: [&[&str]; 9] = [
        &["remove", ITEM],
        &["remove", ITEM, "--all", "--character", "甲"],
        &["remove", ITEM, "--all", "--count", "3"],
        &["remove", ITEM, "--character", "甲", "--count", "0"],
        &["remove", ITEM, "--all", "--apply"],
        &["give", ITEM, "--all"],
        &["give", ITEM, "--count", "-1", "--all"],
        &["undo"],
        &["level", "甲", "99"],
    ];

    for words in bad {
        // Act
        let parsed = AdminArgs::try_parse_from(std::iter::once(&"admin").chain(words));

        // Assert
        assert!(parsed.is_err(), "{words:?}");
    }
}

#[tokio::test]
async fn an_account_is_never_shown() {
    // Arrange
    let rig = rig().await;
    let mut all = String::new();

    // Act
    for words in [
        ["show", "甲"].as_slice(),
        &["show", "乙"],
        &["find", ITEM],
        &["remove", ITEM, "--all", "--apply", "--reason", "x"],
        &["undo", "1", "--apply", "--reason", "x"],
        &["history"],
        &["history", "1"],
        &["history", "2"],
    ] {
        all += &said(&rig, words).await;
    }

    // Assert
    assert!(!all.contains(ACCOUNT), "{all}");
    assert!(all.contains("甲（在线）\n  等级 10"), "{all}");
    assert!(all.contains("仙币 100"), "{all}");
    assert!(all.contains("已经全部撤销"), "{all}");
    assert!(all.contains("这是对第 1 号改动的撤销"), "{all}");
}

#[tokio::test]
async fn a_restart_is_announced_and_called_off() {
    // Arrange
    let rig = rig().await;

    // Act
    let none_yet = said(&rig, &["restart-notice", "--cancel"]).await;
    let announced = said(&rig, &["restart-notice", "--in", "60"]).await;
    let called_off = said(&rig, &["restart-notice", "--cancel"]).await;

    // Assert
    assert!(none_yet.contains("本来就没有"), "{none_yet}");
    assert!(announced.contains("1 个角色"), "{announced}");
    assert!(announced.contains("请在 60 秒后停服"), "{announced}");
    assert!(called_off.contains("不停服了"), "{called_off}");
}
