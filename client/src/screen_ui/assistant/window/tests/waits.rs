//! What the window shows and allows while the server has not answered.

use super::*;
use xlqy_app::{WaitNote, WaitStage};
use xlqy_testkit::UiPaintTrace;

const POSITION: [i32; 2] = [182, 117];
const SLOW: &str = "网络有点慢，还在等服务器…";

/// Settings that are being saved for `stage`.
fn saving(stage: WaitStage) -> crate::assistant::AssistantServerStatus {
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    server.config_editor.saving = true;
    let text = if stage == WaitStage::Answering { "正在保存…" } else { SLOW };
    server.notes.saving = Some(WaitNote { stage, doing: "正在保存…", text });
    server
}

fn text_of(trace: &UiRenderTree, id: &str) -> Option<String> {
    let node = trace.nodes.iter().find(|node| node.id == id)?;
    node.paint.iter().find_map(|paint| match paint {
        UiPaintTrace::Text { value, .. } => Some(value.clone()),
        _ => None,
    })
}

/// The events of a click on control `id`.
fn click(
    server: &crate::assistant::AssistantServerStatus,
    tab: AssistantTab,
    id: &str,
) -> Vec<UiEvent> {
    let context = egui::Context::default();
    let (trace, _) = render_tab(&context, POSITION, Vec::new(), server, tab);
    let rect = trace.nodes.iter().find(|node| node.id == id).unwrap().rect.clone().unwrap();
    let pos = egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    );
    render_tab(&context, POSITION, vec![egui::Event::PointerMoved(pos)], server, tab);
    [true, false]
        .into_iter()
        .flat_map(|pressed| {
            let button = egui::PointerButton::Primary;
            let event =
                egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            render_tab(&context, POSITION, vec![event], server, tab).1
        })
        .collect()
}

#[test]
fn a_save_lays_a_veil_over_the_settings_pages_only() {
    // Arrange
    let server = saving(WaitStage::Answering);

    // Act
    let veils = [AssistantTab::Chat, AssistantTab::Skills, AssistantTab::Items].map(|tab| {
        let (trace, _) =
            render_tab(&egui::Context::default(), POSITION, Vec::new(), &server, tab);
        text_of(&trace, "assistant.veil")
    });

    // Assert
    let covered = Some("正在保存…".to_owned());
    assert_eq!(veils, [covered.clone(), covered, None]);
}

#[test]
fn a_slow_answer_gives_the_page_back_and_says_why() {
    // Arrange
    let server = saving(WaitStage::Slow);

    // Act
    let (trace, _) = render_tab(
        &egui::Context::default(),
        POSITION,
        Vec::new(),
        &server,
        AssistantTab::Chat,
    );

    // Assert
    assert_eq!(text_of(&trace, "assistant.veil"), None);
    assert_eq!(text_of(&trace, "assistant.wait").as_deref(), Some(SLOW));
}

#[test]
fn a_waiting_window_can_be_closed_and_its_pages_turned_but_saves_nothing_twice() {
    // Arrange
    let server = saving(WaitStage::Answering);
    let turn = format!("assistant.tab.{}", AssistantTab::Skills.title());

    // Act
    let [close, cross, tab, again] =
        ["assistant.close", "assistant.title.close", turn.as_str(), "assistant.save"]
            .map(|id| click(&server, AssistantTab::Chat, id));

    // Assert
    assert!(matches!(close[..], [UiEvent::CloseWindow(xlqy_core::WindowId::Assistant)]));
    assert!(matches!(cross[..], [UiEvent::CloseWindow(xlqy_core::WindowId::Assistant)]));
    assert!(matches!(tab[..], [UiEvent::AssistantTab(AssistantTab::Skills)]));
    assert!(again.is_empty());
}

#[test]
fn a_refusal_shows_its_reason() {
    // Arrange
    let mut server = saving(WaitStage::Answering);
    server.config_editor.pending_request_id = Some(5);
    server.apply_control_receipt(5, 3, "invalid-config".into());
    server.notes = Default::default();

    // Act
    let (trace, _) = render_tab(
        &egui::Context::default(),
        POSITION,
        Vec::new(),
        &server,
        AssistantTab::Chat,
    );

    // Assert
    let reason = xlqy_core::action_feedback::rejection_message("invalid-config");
    assert_eq!(text_of(&trace, "assistant.veil"), None);
    assert_eq!(text_of(&trace, "assistant.refusal"), Some(reason));
}

#[test]
fn an_unanswered_window_without_a_notice_looks_as_before() {
    // Arrange: the first moments after a click.
    let mut server = saving(WaitStage::Answering);
    server.notes = Default::default();

    // Act
    let (trace, _) = render_tab(
        &egui::Context::default(),
        POSITION,
        Vec::new(),
        &server,
        AssistantTab::Chat,
    );

    // Assert
    for id in ["assistant.veil", "assistant.wait", "assistant.refusal"] {
        assert_eq!(text_of(&trace, id), None, "{id}");
    }
}
