//! Phase 2: dialogue nodes, quest log records, quest results and script
//! messages at the send boundary, and the English dialogue page layout.

use super::dialogue::english_dialogue_pages;
use super::outbound::{localize_frame, DISPLAY_FRAMES};
use super::*;
use crate::encode::{decode_s2c, encode_s2c};
use crate::models::*;

/// The first compiled English entry of `domain` whose source and target
/// satisfy `wanted` (the tests follow the shipped catalog, not fixed text).
fn entry(domain: &str, wanted: impl Fn(&CompiledEntry) -> bool) -> &'static CompiledEntry {
    ENTRIES
        .iter()
        .find(|e| e.locale == "en" && e.domain == domain && wanted(e))
        .unwrap_or_else(|| panic!("no English {domain} entry matches"))
}

fn plain(source: &str) -> bool {
    !source.contains('<') && !source.contains('%') && source.trim() == source
}

fn node(text: &str, speaker: &str, choices: Vec<DialogueChoice>, kind: DialogueNodeKind) -> S2cMsg {
    S2cMsg::DialogueNode {
        interaction_id: "i-1".into(),
        node_id: "Main_3".into(),
        npc_id: "npc-7".into(),
        kind,
        speaker: speaker.into(),
        portrait: "head/npc/001.img".into(),
        text: text.into(),
        choices,
        input_max_bytes: 0,
        requires_response: true,
        allow_cancel: true,
        password_input: false,
        presentation: DialoguePresentation {
            portrait_kind: DialoguePortraitKind::Explicit,
            speaker_text: format!("{speaker}："),
            resolved_portrait: "head/npc/001.img".into(),
            portrait_loaded: true,
            pages: vec![DialoguePage {
                source_start: 0,
                source_end: 4,
                plain_text: text.into(),
                glyphs: vec![DialogueGlyph {
                    source_offset: 0,
                    x: 0,
                    line: 0,
                    advance: 12,
                    font_index: 1,
                    color_rgb: 0x00ff_ffff,
                }],
            }],
        },
    }
}

fn choice(id: &str, label: &str) -> DialogueChoice {
    DialogueChoice {
        id: id.into(),
        label: label.into(),
        columns: Vec::new(),
        source_ordinal: 0,
    }
}

fn record(requirement: &str) -> TaskLifecycleRecord {
    TaskLifecycleRecord {
        id: "除妖".into(),
        title: "除妖".into(),
        status: TaskLifecycleStatus::Active,
        step: 1,
        requirement_text: requirement.into(),
        npc_names: vec!["陈老汉".into()],
        ..TaskLifecycleRecord::default()
    }
}

fn snapshot(records: Vec<TaskLifecycleRecord>) -> S2cMsg {
    S2cMsg::TaskSnapshot {
        transition_seq: 3,
        server_time_epoch_seconds: 1_700_000_000,
        records,
        objectives: vec![TaskObjectiveRecord {
            id: "除妖:1".into(),
            task_id: "除妖".into(),
            kind: TaskObjectiveKind::Kill,
            target: "魔物".into(),
            required: 15,
            progress: 2,
            ..TaskObjectiveRecord::default()
        }],
        variables: vec![("除妖".into(), 1)],
        strings: Vec::new(),
        source_logs: vec![("除妖".into(), 1)],
        source_kill_counts: vec![("魔物".into(), 2)],
        timers: Vec::new(),
        first_inventory_counts: Vec::new(),
    }
}

fn glyph_text(page: &DialoguePage, text: &str) -> String {
    page.glyphs
        .iter()
        .map(|g| char::from(text.as_bytes()[usize::from(g.source_offset)]))
        .collect()
}

#[test]
fn english_pages_wrap_at_words_within_51_cells_and_4_lines() {
    // Arrange
    let text = "The old monk said the mountain path is dangerous at night, so travel \
                with a lantern and keep to the river until you reach the bridge near \
                Seven Star Cave, where the bandits wait for careless travellers who \
                carry silver and jade, and then return to me with the bandit leader's \
                seal so that I can show it to the magistrate tomorrow morning.";

    // Act
    let pages = english_dialogue_pages(text, 310);

    // Assert
    assert!(pages.len() >= 2, "{pages:?}");
    for page in &pages {
        assert!(page
            .glyphs
            .iter()
            .all(|g| g.line < 4 && g.x + 6 <= 310 && g.advance == 6));
        for line in 0..4 {
            let row: Vec<_> = page.glyphs.iter().filter(|g| g.line == line).collect();
            assert!(row.len() <= 51);
            // Every line starts a word: the byte before its first glyph is a
            // space (or the line starts the text).
            if let Some(first) = row.first() {
                let at = usize::from(first.source_offset);
                assert!(
                    at == 0 || text.as_bytes()[at - 1] == b' ',
                    "line {line} breaks a word"
                );
                assert_eq!(first.x, 0);
            }
        }
    }
    assert_eq!(pages[0].source_start, 0);
    assert_eq!(usize::from(pages.last().unwrap().source_end), text.len());
    for pair in pages.windows(2) {
        assert_eq!(pair[0].source_end, pair[1].source_start);
    }
    let shown: String = pages.iter().map(|p| glyph_text(p, text)).collect();
    assert_eq!(shown.replace(' ', ""), text.replace(' ', ""));
}

#[test]
fn english_pages_without_portrait_use_70_cells() {
    // Arrange
    let text = "word ".repeat(40);

    // Act
    let pages = english_dialogue_pages(text.trim_end(), 422);

    // Assert
    let first_line = pages[0].glyphs.iter().filter(|g| g.line == 0).count();
    assert!(first_line > 51 && first_line <= 70, "{first_line}");
}

#[test]
fn english_pages_keep_colour_tags_and_line_breaks() {
    // Arrange
    let text = "Find <color=255,128,0>Old Chen</color> in Hangzhou.<BR>Hurry!";

    // Act
    let pages = english_dialogue_pages(text, 310);

    // Assert
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    assert_eq!(page.plain_text, "Find Old Chen in Hangzhou.\nHurry!");
    let orange: String = page
        .glyphs
        .iter()
        .filter(|g| g.color_rgb == 0x00ff_8000)
        .map(|g| char::from(text.as_bytes()[usize::from(g.source_offset)]))
        .collect();
    assert_eq!(orange, "Old Chen");
    let hurry = page
        .glyphs
        .iter()
        .find(|g| text.as_bytes()[usize::from(g.source_offset)] == b'H' && g.line == 1);
    assert!(hurry.is_some_and(|g| g.x == 0 && g.color_rgb == 0x00ff_ffff));
    assert!(page
        .glyphs
        .iter()
        .all(|g| g.font_index == u16::from(text.as_bytes()[usize::from(g.source_offset)]) + 719));
}

#[test]
fn english_pages_break_a_word_longer_than_a_line() {
    // Arrange
    let text = "x".repeat(60);

    // Act
    let pages = english_dialogue_pages(&text, 310);

    // Assert
    assert_eq!(pages[0].glyphs.iter().filter(|g| g.line == 0).count(), 51);
    assert_eq!(pages[0].glyphs.iter().filter(|g| g.line == 1).count(), 9);
}

#[test]
fn english_dialogue_node_translates_text_choices_speaker_and_pages() {
    // Arrange
    let line = entry("dialogue", |e| plain(e.source) && e.target.len() > 120);
    let option = entry("dialogue.choices", |e| plain(e.source));
    let speaker = entry("glossary", |e| e.kind == "npc" && plain(e.source));
    let msg = node(
        line.source,
        speaker.source,
        vec![choice("c-0", option.source)],
        DialogueNodeKind::Line,
    );

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::DialogueNode {
        node_id,
        speaker: wire_speaker,
        text,
        choices,
        presentation,
        ..
    } = sent
    else {
        panic!("dialogue node expected");
    };
    assert_eq!(node_id, "Main_3");
    assert_eq!(
        wire_speaker, speaker.source,
        "the speaker identity stays Chinese"
    );
    assert_eq!(text, line.target);
    assert_eq!(choices[0].id, "c-0");
    assert_eq!(choices[0].label, option.target);
    assert_eq!(presentation.speaker_text, format!("{}:", speaker.target));
    assert_eq!(presentation.pages, english_dialogue_pages(line.target, 310));
    assert!(presentation
        .pages
        .iter()
        .all(|p| p.glyphs.iter().all(|g| g.advance == 6)));
}

#[test]
fn english_protagonist_speaker_keeps_the_player_name() {
    // Arrange
    let line = entry("dialogue", |e| plain(e.source));
    let mut msg = node(line.source, "主角", Vec::new(), DialogueNodeKind::Line);
    if let S2cMsg::DialogueNode { presentation, .. } = &mut msg {
        presentation.speaker_text = "金创药：".into(); // a player named like an item
    }

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::DialogueNode { presentation, .. } = sent else {
        panic!()
    };
    assert_eq!(presentation.speaker_text, "金创药:");
}

#[test]
fn english_choice_table_columns_keep_alignment_spaces() {
    // Arrange
    let column = entry("script.choice_tables", |e| {
        e.source.starts_with("     ") && !e.source.contains('%')
    });
    let mut row = choice("row-0", column.source);
    row.columns = vec![column.source.into(), "100".into()];
    let msg = node("", "", vec![row], DialogueNodeKind::ChoiceTable);

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::DialogueNode { choices, .. } = sent else {
        panic!()
    };
    assert_eq!(choices[0].columns[0], column.target);
    assert!(choices[0].columns[0].starts_with("     "));
    assert_eq!(choices[0].columns[1], "100");
    assert_eq!(choices[0].id, "row-0");
}

#[test]
fn chinese_session_display_frames_are_byte_identical() {
    // Arrange
    let line = entry("dialogue", |e| plain(e.source));
    let task = entry("tasks.text", |e| plain(e.source));
    let frames = [
        encode_s2c(&node(
            line.source,
            "陈老汉",
            vec![choice("c", "好的")],
            DialogueNodeKind::Line,
        )),
        encode_s2c(&snapshot(vec![record(task.source)])),
        encode_s2c(&S2cMsg::QuestResult {
            npc_name: "陈老汉".into(),
            messages: vec![line.source.into()],
            items: vec![("金创药".into(), 2)],
            exp: 10,
            gold_delta: 5,
            gold: 100,
        }),
    ];

    // Act
    let sent: Vec<Vec<u8>> = frames
        .iter()
        .map(|f| localize_frame(Locale::ZhCn, f.clone()))
        .collect();

    // Assert
    assert_eq!(sent, frames.to_vec());
}

#[test]
fn display_frames_round_trip_byte_for_byte() {
    // Arrange
    let frames = [
        encode_s2c(&node(
            "你好",
            "陈老汉",
            vec![choice("c", "好的")],
            DialogueNodeKind::Choice,
        )),
        encode_s2c(&snapshot(vec![record("去杭州")])),
        encode_s2c(&S2cMsg::QuestResult {
            npc_name: "陈老汉".into(),
            messages: vec!["多谢".into()],
            items: vec![("金创药".into(), 2)],
            exp: 10,
            gold_delta: -5,
            gold: 100,
        }),
        encode_s2c(&super::panels_tests::state_update(vec![
            "金刚护体".into(),
            "等级 3/10".into(),
        ])),
    ];

    // Act
    let again: Vec<Vec<u8>> = frames
        .iter()
        .map(|f| encode_s2c(&decode_s2c(f).unwrap()))
        .collect();

    // Assert
    assert_eq!(again, frames.to_vec());
    assert_eq!(DISPLAY_FRAMES.len(), frames.len());
}

#[test]
fn english_task_snapshot_translates_log_texts_and_keeps_identities() {
    // Arrange
    let requirement = entry("tasks.text", |e| {
        plain(e.source) && e.source.chars().count() > 6
    });
    let msg = snapshot(vec![record(requirement.source)]);

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::TaskSnapshot {
        records,
        objectives,
        ..
    } = sent
    else {
        panic!()
    };
    assert_eq!(records[0].requirement_text, requirement.target);
    assert_eq!(records[0].id, "除妖");
    assert_eq!(
        records[0].title, "除妖",
        "titles are identities; clients use the name table"
    );
    assert_eq!(records[0].npc_names, vec!["陈老汉".to_owned()]);
    assert_eq!(objectives[0].target, "魔物");
}

#[test]
fn english_quest_result_translates_lines() {
    // Arrange
    let line = entry("dialogue", |e| plain(e.source));
    let msg = S2cMsg::QuestResult {
        npc_name: "陈老汉".into(),
        messages: vec![line.source.into()],
        items: vec![("金创药".into(), 1)],
        exp: 1,
        gold_delta: 0,
        gold: 0,
    };

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, encode_s2c(&msg))).unwrap();

    // Assert
    let S2cMsg::QuestResult {
        messages, items, ..
    } = sent
    else {
        panic!()
    };
    assert_eq!(messages, vec![line.target.to_owned()]);
    assert_eq!(items, vec![("金创药".to_owned(), 1)]);
}

#[test]
fn server_template_arguments_show_glossary_names() {
    // Arrange
    let template =
        lookup(Locale::En, "server.messages", "你得到了{}，数量：{}").expect("item gain message");
    let item = display_name(Locale::En, "金创药").expect("glossary item");
    let formatted = crate::tr!("你得到了{}，数量：{}", "金创药", 2);

    // Act
    let text = localize_system_text(Locale::En, &formatted).expect("translated");

    // Assert
    let expected = text::render_template(template.source, template.target, &[item, "2"]).unwrap();
    assert_eq!(text, expected);
    assert!(text.contains(item) && !text::contains_cjk(&text), "{text}");
}

#[test]
fn script_message_player_name_argument_is_never_substituted() {
    // Arrange: SendMsgToWorld formats %s with the acting player's name, even
    // when that name happens to be a glossary name.
    let template = entry("script.messages", |e| {
        e.source.matches("%s").count() == 1 && literal_hanzi(e.source) >= 4
    });
    let formatted = template.source.replacen("%s", "金创药", 1);

    // Act
    let text = localize_system_text(Locale::En, &formatted).expect("translated");

    // Assert
    assert_eq!(text, template.target.replacen("%s", "金创药", 1));
}

#[test]
fn person_name_arguments_are_never_substituted() {
    // Arrange: a killer may be a player named like an NPC (王五).
    let formatted = "你被『王五』杀死了";

    // Act
    let text = localize_system_text(Locale::En, formatted).expect("translated");

    // Assert
    assert!(text.contains("王五"), "{text}");
}

#[test]
fn untranslated_dialogue_stays_chinese_and_is_counted() {
    // Arrange
    let before = missing_total("dialogue");
    let msg = node(
        "这句台词没有任何译文啊啊啊",
        "陈老汉",
        Vec::new(),
        DialogueNodeKind::Line,
    );
    let bytes = encode_s2c(&msg);

    // Act
    let sent = decode_s2c(&localize_frame(Locale::En, bytes)).unwrap();

    // Assert
    let S2cMsg::DialogueNode {
        text, presentation, ..
    } = sent
    else {
        panic!()
    };
    assert_eq!(text, "这句台词没有任何译文啊啊啊");
    assert_eq!(
        presentation.pages[0].glyphs[0].advance, 12,
        "Chinese pages are kept"
    );
    assert!(missing_total("dialogue") > before);
}
