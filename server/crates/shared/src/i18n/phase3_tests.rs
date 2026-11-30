//! Phase 3 follow-ups: the remaining quest display fields, identities that
//! must never be localized, the in-game locale handle and the choice-row
//! width of the shipped catalog.

use super::outbound::localize_frame;
use super::*;
use crate::encode::{decode_s2c, encode_s2c};
use crate::models::*;

/// Visible song12 cells of an English text (colour tags take no cell).
fn cells(text: &str) -> usize {
    let mut rest = text;
    let mut count = 0;
    while let Some(first) = rest.chars().next() {
        if rest.starts_with("<color=") {
            if let Some(end) = rest.find('>') {
                rest = &rest[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("</color>") {
            rest = after;
            continue;
        }
        count += 1;
        rest = &rest[first.len_utf8()..];
    }
    count
}

#[test]
fn english_quest_result_shows_the_npc_display_name() {
    // Arrange
    let shown = display_name(Locale::En, "陈老汉").expect("glossary NPC");
    let msg = S2cMsg::QuestResult {
        npc_name: "陈老汉".into(),
        messages: Vec::new(),
        items: vec![("金创药".into(), 1)],
        exp: 1,
        gold_delta: 0,
        gold: 0,
    };

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::QuestResult {
        npc_name, items, ..
    } = sent
    else {
        panic!()
    };
    assert_eq!(npc_name, shown);
    assert_eq!(
        items,
        vec![("金创药".to_owned(), 1)],
        "item names stay identities"
    );
}

#[test]
fn chinese_quest_result_npc_name_is_byte_identical() {
    // Arrange
    let frame = encode_s2c(&S2cMsg::QuestResult {
        npc_name: "陈老汉".into(),
        messages: vec!["多谢".into()],
        items: Vec::new(),
        exp: 0,
        gold_delta: 0,
        gold: 0,
    });

    // Act
    let sent = localize_frame(Locale::ZhCn, frame.clone());

    // Assert
    assert_eq!(sent, frame);
}

#[test]
fn task_panel_value_is_an_identity_and_never_localized() {
    // Arrange: the Shop value is the catalogue id the client sends back in
    // `OpenShop`; translating it would open no shop.
    let frame = encode_s2c(&S2cMsg::TaskPanel {
        kind: TaskPanelKind::Shop,
        value: "杂货店".into(),
        npc_id: "npc-7".into(),
    });

    // Act
    let sent = localize_frame(Locale::En, frame.clone());

    // Assert
    assert_eq!(sent, frame);
}

#[test]
fn session_locale_handle_is_shared_by_its_clones() {
    // Arrange
    let writer = SessionLocale::default();
    let session_loop = writer.clone();

    // Act
    session_loop.set(Locale::En);

    // Assert
    assert_eq!(writer.get(), Locale::En);
    assert_eq!(SessionLocale::new(Locale::ZhCn).get(), Locale::ZhCn);
}

#[test]
fn set_locale_round_trips_on_the_wire() {
    // Arrange
    let msg = C2sMsg::SetLocale {
        locale: RequestedLocale::of(Locale::En),
    };

    // Act
    let decoded = crate::encode::decode_c2s(&crate::encode::encode_c2s(&msg)).unwrap();

    // Assert
    assert!(
        matches!(decoded, C2sMsg::SetLocale { locale } if locale.resolve() == Some(Locale::En)),
        "{decoded:?}"
    );
}

#[test]
fn every_english_dialogue_choice_fits_the_51_cell_choice_row() {
    // Arrange: a compact choice row is one 310 px line of 6 px cells.
    let choices = ENTRIES
        .iter()
        .filter(|entry| entry.locale == "en" && entry.domain == "dialogue.choices");

    // Act
    let over: Vec<_> = choices
        .filter(|entry| cells(entry.target) > 51)
        .map(|entry| (entry.source, entry.target))
        .collect();

    // Assert
    assert!(over.is_empty(), "choice rows over 51 cells: {over:?}");
}
