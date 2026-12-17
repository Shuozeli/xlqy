use std::collections::hash_map::DefaultHasher;

use super::*;
use crate::ui::{Convo, DialogueChoice, DialogueNodeKind, DialoguePage, DialoguePresentation};

const REGISTRY: &[(&str, &str)] = &[
    (
        "head/主角/女主角/037.img",
        "assets/ui/dialogue/heads/hero_f000.png",
    ),
    (
        "head/城镇/老人/009.img",
        "assets/ui/dialogue/heads/elder_f000.png",
    ),
];

fn head(resolved: &str, loaded: bool) -> DialoguePresentation {
    DialoguePresentation {
        resolved_portrait: resolved.into(),
        portrait_loaded: loaded,
        ..Default::default()
    }
}

fn line(speaker: &str, speaker_text: &str) -> Convo {
    Convo {
        interaction_id: "talk-1".into(),
        node_id: "node-1".into(),
        kind: DialogueNodeKind::Line,
        speaker: speaker.into(),
        portrait: speaker.into(),
        presentation: DialoguePresentation {
            speaker_text: speaker_text.into(),
            pages: vec![DialoguePage {
                plain_text: "一句话".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn fingerprint(convo: &Convo) -> u64 {
    let mut h = DefaultHasher::new();
    hash_convo(Some(convo), &DialogueState::default(), &mut h);
    h.finish()
}

#[test]
fn npc_head_is_found_whatever_the_source_path_spelling() {
    // Arrange: the scripts write `\head\城镇\老人\009.Img`.
    let spellings = ["head/城镇/老人/009.Img", r"\HEAD\城镇\老人\009.img"];

    // Act
    let uris = spellings.map(|path| portrait_uri(&head(path, true), REGISTRY));

    // Assert
    assert_eq!(uris, ["assets/ui/dialogue/heads/elder_f000.png"; 2]);
}

#[test]
fn a_players_line_shows_the_head_the_server_resolved() {
    // Arrange: the raw portrait is only 主角; the resolved one names the head.
    let presentation = head("head/主角/女主角/037.img", true);

    // Act
    let uri = portrait_uri(&presentation, REGISTRY);

    // Assert
    assert_eq!(uri, "assets/ui/dialogue/heads/hero_f000.png");
}

#[test]
fn a_node_without_a_loaded_or_known_head_has_no_uri() {
    // Arrange
    let nodes = [
        DialoguePresentation::default(),
        head("head/城镇/老人/009.img", false),
        head("头像", true),
    ];

    // Act
    let uris = nodes.map(|presentation| portrait_uri(&presentation, REGISTRY));

    // Assert
    assert_eq!(uris, ["", "", ""]);
}

#[test]
fn a_players_line_is_named_after_the_player() {
    // Arrange
    let convo = line("主角心声", "青岚：");

    // Act
    let json = project_convo(Some(&convo), &DialogueState::default()).unwrap();

    // Assert
    assert_eq!(json["speaker"], "青岚");
    assert_eq!(json["text"], "一句话");
}

#[test]
fn a_node_without_presentation_keeps_its_raw_speaker() {
    // Arrange: choice tables and input boxes carry no presentation.
    let convo = line("新手指导员", "");

    // Act
    let json = project_convo(Some(&convo), &DialogueState::default()).unwrap();

    // Assert
    assert_eq!(json["speaker"], "新手指导员");
    assert_eq!(json["portraitUri"], "");
}

#[test]
fn a_changed_head_or_choice_node_publishes_the_dialogue_again() {
    // Arrange
    let mut choice = line("主角", "青岚：");
    choice.choices = vec![DialogueChoice {
        label: "需要".into(),
        ..Default::default()
    }];
    let mut other_head = choice.clone();
    other_head.presentation.resolved_portrait = "head/主角/女主角/037.img".into();
    let mut next_node = choice.clone();
    next_node.node_id = "node-2".into();
    next_node.choices[0].label = "不需要".into();

    // Act
    let prints = [&choice, &other_head, &next_node].map(fingerprint);

    // Assert
    assert_ne!(prints[0], prints[1]);
    assert_ne!(prints[0], prints[2]);
    assert_eq!(prints[0], fingerprint(&choice));
}

/// Every head of the source art decodes at its source size. Reads the built
/// APK named by `XLQY_TEST_APK`, so it also proves the heads are packed.
#[test]
#[ignore = "needs a built APK: XLQY_TEST_APK"]
fn the_apk_holds_every_registered_head() {
    // Arrange
    let apk = std::env::var("XLQY_TEST_APK").expect("XLQY_TEST_APK");
    let store = crate::apk_pack::NativeAssetStore::new(Some(std::path::Path::new(&apk)), None);

    // Act
    let bad: Vec<&str> = assets::DIALOGUE_PORTRAITS
        .iter()
        .filter(|(_, uri)| {
            let size = store
                .read_relative(uri)
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|img| (img.width(), img.height()));
            !matches!(size, Some((w, h)) if w > 0 && h > 0)
        })
        .map(|(path, _)| *path)
        .collect();

    // Assert
    assert!(!assets::DIALOGUE_PORTRAITS.is_empty());
    assert_eq!(bad, Vec::<&str>::new());
}

/// An open node of `kind` the server waits on.
fn waiting(kind: DialogueNodeKind, allow_cancel: bool) -> Convo {
    Convo {
        kind,
        allow_cancel,
        requires_response: true,
        ..line("主角", "")
    }
}

#[test]
fn closing_never_answers_or_hides_a_plain_choice() {
    // Arrange: 不了 looks like a way out; ✕ must not pick it.
    let mut choice = waiting(DialogueNodeKind::Choice, false);
    choice.choices = vec![DialogueChoice { label: "不了".into(), ..Default::default() }];
    // Act
    let event = close_event(&choice).is_some();
    let shown = project_convo(Some(&choice), &DialogueState::default()).unwrap();
    // Assert
    assert!(!event);
    assert_eq!(shown["canClose"], false);
}

#[test]
fn closing_uses_the_answer_the_server_takes() {
    // Arrange
    let nodes = [
        waiting(DialogueNodeKind::Line, false),
        waiting(DialogueNodeKind::ChoiceTable, true),
        waiting(DialogueNodeKind::Input, true),
        waiting(DialogueNodeKind::Choice, true),
        Convo { requires_response: false, ..waiting(DialogueNodeKind::ChoiceTable, true) },
    ];
    // Act
    let events = nodes.each_ref().map(|node| match close_event(node) {
        Some(ui::UiEvent::DialogueClose) => "close",
        Some(ui::UiEvent::DialogueCancel) => "cancel",
        Some(_) => "other",
        None => "none",
    });
    // Assert
    assert_eq!(events, ["close", "cancel", "cancel", "close", "none"]);
}

#[test]
fn only_a_table_row_sends_its_cells() {
    // Arrange
    let mut table = waiting(DialogueNodeKind::ChoiceTable, true);
    table.choices = vec![DialogueChoice {
        label: "1.".into(),
        columns: vec!["1.".into(), "新手任务".into(), "10级".into()],
        ..Default::default()
    }];
    let choice = Convo { kind: DialogueNodeKind::Choice, ..table.clone() };
    // Act
    let shown = [&table, &choice]
        .map(|convo| project_convo(Some(convo), &DialogueState::default()).unwrap());
    // Assert
    assert_eq!(shown[0]["choices"][0]["columns"], json!(["1.", "新手任务", "10级"]));
    assert_eq!(shown[1]["choices"][0]["columns"], json!([]));
}
