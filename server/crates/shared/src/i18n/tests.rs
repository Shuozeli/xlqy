//! Runtime lookups against the compiled Phase 0 test catalog
//! (`data/i18n/en/*.json`).

use super::outbound::localize_frame;
use super::*;
use crate::encode::{decode_s2c, encode_s2c};
use crate::models::S2cMsg;

fn system_chat(text: &str) -> S2cMsg {
    S2cMsg::Chat {
        channel: crate::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

fn chat_text(frame: &[u8]) -> String {
    match decode_s2c(frame).expect("decode chat") {
        S2cMsg::Chat { text, .. } => text,
        other => panic!("expected chat, got {other:?}"),
    }
}

#[test]
fn absent_and_chinese_wire_values_resolve_to_chinese() {
    // Arrange
    let values = [RequestedLocale(0), RequestedLocale(1)];

    // Act
    let resolved: Vec<_> = values.iter().map(|value| value.resolve()).collect();

    // Assert
    assert_eq!(resolved, vec![Some(Locale::ZhCn), Some(Locale::ZhCn)]);
}

#[test]
fn english_wire_value_resolves_to_english() {
    // Arrange
    let value = RequestedLocale::of(Locale::En);

    // Act
    let resolved = value.resolve();

    // Assert
    assert_eq!(resolved, Some(Locale::En));
}

#[test]
fn unknown_wire_value_is_unsupported() {
    // Arrange
    let value = RequestedLocale(3);

    // Act
    let resolved = value.resolve();

    // Assert
    assert_eq!(resolved, None);
}

#[test]
fn compiled_table_is_sorted_for_binary_search() {
    // Arrange
    let keys: Vec<_> = ENTRIES.iter().map(|e| (e.locale, e.domain, e.key)).collect();

    // Act
    let mut sorted = keys.clone();
    sorted.sort();

    // Assert
    assert_eq!(keys, sorted);
}

#[test]
fn tr_marker_keeps_the_chinese_literal() {
    // Arrange
    let attacker = "张三";

    // Act
    let plain = crate::tr!("体力不足");
    let formatted = crate::tr!("你被『{}』杀死了", attacker);

    // Assert
    assert_eq!(plain, "体力不足");
    assert_eq!(formatted, "你被『张三』杀死了");
}

#[test]
fn tr_in_english_formats_the_translated_template() {
    // Arrange
    let attacker = "张三";

    // Act
    let text = crate::tr!(in Locale::En; "你被『{}』杀死了", attacker);

    // Assert
    assert_eq!(text, "You were killed by \"张三\".");
}

#[test]
fn tr_in_chinese_is_format_byte_for_byte() {
    // Arrange
    let attacker = "张三";

    // Act
    let text = crate::tr!(in Locale::ZhCn; "你被『{}』杀死了", attacker);

    // Assert
    assert_eq!(text, format!("你被『{}』杀死了", attacker));
}

#[test]
fn missing_entry_falls_back_to_chinese_and_counts() {
    // Arrange
    let before = missing_total("misc");

    // Act
    let text = translate(Locale::En, "misc", "没有这条翻译", "没有这条翻译");

    // Assert
    assert_eq!(text, "没有这条翻译");
    assert!(missing_total("misc") > before);
}

#[test]
fn outdated_entry_falls_back_to_chinese() {
    // Arrange: the key exists but was translated from another source.
    let changed_source = "体力不足了";

    // Act
    let text = translate(Locale::En, "server.messages", "体力不足", changed_source);

    // Assert
    assert_eq!(text, changed_source);
}

#[test]
fn system_text_matches_exact_entries_and_templates() {
    // Arrange
    let exact = "体力不足";
    let formatted = "你被『李四』杀死了";

    // Act
    let exact_en = localize_system_text(Locale::En, exact);
    let formatted_en = localize_system_text(Locale::En, formatted);

    // Assert
    assert_eq!(exact_en.as_deref(), Some("Not enough stamina."));
    assert_eq!(formatted_en.as_deref(), Some("You were killed by \"李四\"."));
}

#[test]
fn display_names_cover_items_and_npcs_for_english_only() {
    // Arrange
    let names = ["金创药", "陈老汉", "没有译名的物品"];

    // Act
    let english = display_name_table(Locale::En, names);
    let chinese = display_name_table(Locale::ZhCn, names);

    // Assert
    assert_eq!(
        english,
        Some(vec![
            ("金创药".to_owned(), "Wound Salve".to_owned()),
            ("陈老汉".to_owned(), "Old Chen".to_owned()),
        ])
    );
    assert_eq!(chinese, None);
}

#[test]
fn chinese_session_frames_are_returned_untouched() {
    // Arrange
    let mut bytes = encode_s2c(&system_chat("体力不足"));
    bytes.extend(encode_s2c(&system_chat("你被『李四』杀死了")));
    let original = bytes.clone();

    // Act
    let sent = localize_frame(Locale::ZhCn, bytes);

    // Assert
    assert_eq!(sent, original);
}

#[test]
fn english_session_gets_coalesced_system_chat_translated() {
    // Arrange
    let mut bytes = encode_s2c(&system_chat("体力不足"));
    let player_chat = S2cMsg::Chat {
        channel: crate::chat_channel::WORLD,
        from: "玩家".into(),
        to: String::new(),
        text: "体力不足".into(),
    };
    let player_frame = encode_s2c(&player_chat);
    bytes.extend(&player_frame);

    // Act
    let sent = localize_frame(Locale::En, bytes);

    // Assert
    let first_len = u32::from_le_bytes(sent[..4].try_into().unwrap()) as usize + 4;
    assert_eq!(chat_text(&sent[..first_len]), "Not enough stamina.");
    // Player content on other channels is never translated.
    assert_eq!(&sent[first_len..], player_frame.as_slice());
}

#[test]
fn english_session_keeps_untranslated_system_chat() {
    // Arrange
    let bytes = encode_s2c(&system_chat("这句系统消息没有译文"));
    let original = bytes.clone();

    // Act
    let sent = localize_frame(Locale::En, bytes);

    // Assert
    assert_eq!(sent, original);
}

#[test]
fn truncated_buffers_are_not_rewritten() {
    // Arrange
    let mut bytes = encode_s2c(&system_chat("体力不足"));
    bytes.truncate(bytes.len() - 1);
    let original = bytes.clone();

    // Act
    let sent = localize_frame(Locale::En, bytes);

    // Assert
    assert_eq!(sent, original);
}

#[test]
fn a_list_of_skill_names_is_translated_name_by_name() {
    // Arrange
    let loaded = "仙侣助手没有可用的攻击技能，已自动加载：飞剑追魂、索命一剑";

    // Act
    let shown = system_text_match(Locale::En, loaded);

    // Assert
    assert_eq!(
        shown.as_deref(),
        Some("The assistant had no attack skill it could use. Loaded automatically: Soul Chase Sword, Soul Reap Slash")
    );
}

#[test]
fn a_list_with_an_unknown_name_stays_as_it_is() {
    // Arrange
    let value = "飞剑追魂、甲乙丙丁";

    // Act
    let names = argument_display_names(Locale::En, value);

    // Assert
    assert_eq!(names, None);
}
