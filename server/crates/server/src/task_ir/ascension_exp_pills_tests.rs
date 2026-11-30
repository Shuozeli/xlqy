//! 一次/二次/三次飞升丹 lose their 经验丹 grants (user decision 2026-11-22).

use super::ascension_exp_pills::scripts;
use super::TaskIrCatalogue;
use std::path::Path;

fn catalogue() -> TaskIrCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    TaskIrCatalogue::load(&data).expect("task IR")
}

fn gives(catalogue: &TaskIrCatalogue, script: &str) -> Vec<String> {
    catalogue
        .script(script)
        .expect(script)
        .instructions
        .iter()
        .filter(|instruction| instruction.op == "host_call" && instruction.host_name == "GiveItem")
        .filter_map(|instruction| instruction.arguments.first()?.string().map(str::to_owned))
        .collect()
}

#[test]
fn ascension_pill_scripts_grant_no_exp_pills() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let granted = scripts()
        .map(|script| (script, gives(&catalogue, script)))
        .collect::<Vec<_>>();

    // Assert
    for (script, names) in granted {
        assert!(
            !names.iter().any(|name| name == "经验丹"),
            "{script}: {names:?}"
        );
    }
}

#[test]
fn ascension_pill_scripts_keep_their_other_grants() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let first = gives(&catalogue, r"task\特殊道具\一次飞升丹.txt");
    let second = gives(&catalogue, r"task\物品\二次飞升丹.txt");
    let third = gives(&catalogue, r"task\物品\三次飞升丹.txt");
    let fourth = gives(&catalogue, r"task\物品\四次飞升丹.txt");

    // Assert: the 飞升礼包 boxes are skipped at run time (REMOVED_ASCENSION_PACKS).
    assert_eq!(first, ["二次飞升丹", "二次飞升丹"]);
    assert_eq!(second, ["飞升礼包", "三次飞升丹", "飞升礼包", "三次飞升丹"]);
    assert_eq!(
        third,
        ["三次飞升礼包", "四次飞升丹", "三次飞升礼包", "四次飞升丹"]
    );
    assert_eq!(fourth, ["四次飞升礼包", "强化宝石"]);
}

#[test]
fn removed_grants_become_comments_on_their_source_lines() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let script = catalogue.script(r"task\物品\三次飞升丹.txt").unwrap();

    // Assert
    let comments = script
        .instructions
        .iter()
        .filter(|instruction| instruction.op == "comment" && instruction.raw.contains("经验丹"))
        .map(|instruction| instruction.source_line)
        .collect::<Vec<_>>();
    assert_eq!(comments, [26, 41]);
    assert_eq!(script.operation_counts.get("comment"), Some(&2));
}
