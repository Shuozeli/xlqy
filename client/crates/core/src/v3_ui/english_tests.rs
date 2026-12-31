//! An English player: names stay the Chinese keys, only what is shown changes.

use super::*;
use crate::i18n::{counted_name, with_ui_locale, Locale};

#[test]
fn money_is_written_without_wan_and_yi() {
    // Arrange
    let amounts = [0, 999, 300_000, 150_000_000];
    let large = [
        9_999_999,
        12_345_678,
        150_000_000,
        1_234_567_890,
        5_000_000_000_000,
    ];

    // Act
    let (exact, compact) = with_ui_locale(Locale::En, || {
        (
            amounts.map(format_money_zh),
            large.map(format_compact_money_zh),
        )
    });

    // Assert
    assert_eq!(exact, ["0", "999", "300,000", "150,000,000"]);
    assert_eq!(compact, ["9,999,999", "12.34M", "150M", "1.23B", "5T"]);
}

#[test]
fn money_in_chinese_counts_in_wan_and_yi() {
    // Arrange
    let large = [
        9_999_999,
        12_345_678,
        50_000_000,
        123_450_000,
        1_230_000_000_000,
    ];

    // Act
    let compact = with_ui_locale(Locale::ZhCn, || large.map(format_compact_money_zh));

    // Assert
    assert_eq!(
        compact,
        ["9,999,999", "1234.56万", "5000万", "1亿2345万", "1.23万亿"]
    );
}

#[test]
fn an_item_is_sorted_by_its_name_and_not_by_its_translation() {
    // Arrange
    let names = [
        "秘境卷轴",
        "强化宝石",
        "单宠灵泉露",
        "雪刃虎",
        "小还丹",
        "寒铁矿",
        "手帕",
    ];
    let sort = || names.map(|name| classify_bag_item(name, crate::ItemKind::Unknown));

    // Act
    let (chinese, english) = (
        with_ui_locale(Locale::ZhCn, sort),
        with_ui_locale(Locale::En, sort),
    );

    // Assert
    assert_eq!(english, chinese);
    assert!(!english.contains(&V3ItemCategory::Misc));
}

#[test]
fn several_of_an_item_are_counted_the_way_the_language_does() {
    // Arrange
    let count = |locale, n| with_ui_locale(locale, || counted_name("甲", n));

    // Act
    let shown = [
        count(Locale::ZhCn, 1),
        count(Locale::ZhCn, 3),
        count(Locale::En, 3),
    ];

    // Assert
    assert_eq!(shown, ["甲", "甲×3", "甲 x3"]);
}
