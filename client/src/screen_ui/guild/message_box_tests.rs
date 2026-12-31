//! KmMessageBox (MessageBox.cpp) for confirms and notices, not KmInputBox.
use crate::screen_ui::root::SourcePlane;
use crate::ui;
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

fn confirm(msg: &str) -> ui::ModalView {
    ui::ModalView::Confirm {
        owner: ui::ModalOwner::Craft,
        msg: msg.into(),
    }
}

fn render(modal: &ui::ModalView, input: Vec<egui::Event>) -> (Vec<ui::UiEvent>, UiRenderTree) {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let (mut events, mut interactive, mut trace) = (Vec::new(), Vec::new(), UiRenderTree::default());
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |ui| {
            super::draw(ui.ctx(), plane, None, None, Some(modal), &mut interactive, &mut events, &mut trace);
        },
    );
    (events, trace)
}

fn rect(trace: &UiRenderTree, id: &str) -> Option<(i32, i32, i32, i32)> {
    let rect = trace.nodes.iter().find(|node| node.id == id)?.rect?;
    Some((rect.x / 100, rect.y / 100, rect.width / 100, rect.height / 100))
}

#[test]
fn a_confirm_uses_the_message_box_without_an_edit_field() {
    // Arrange
    let modal = confirm("确定开始销毁这个物品吗？");

    // Act
    let (_, trace) = render(&modal, Vec::new());

    // Assert: 消息提示.img at (240, 180), buttons at window (60|186, 122).
    assert_eq!(rect(&trace, "modal"), Some((240, 180, 317, 157)));
    assert_eq!(rect(&trace, "modal.input"), None);
    assert_eq!(rect(&trace, "modal.confirm"), Some((300, 302, 74, 20)));
    assert_eq!(rect(&trace, "modal.cancel"), Some((426, 302, 74, 20)));
    assert_eq!(rect(&trace, "modal.prompt").map(|r| (r.0, r.1)), Some((280, 230)));
}

#[test]
fn an_input_prompt_keeps_the_input_box() {
    // Arrange
    let modal = ui::ModalView::Input {
        owner: ui::ModalOwner::Craft,
        prompt: "输入制造数量：".into(),
        draft: String::new(),
        money: false,
    };

    // Act
    let (_, trace) = render(&modal, Vec::new());

    // Assert: 输入窗口.img at (300, 250) with its edit box.
    assert_eq!(rect(&trace, "modal"), Some((300, 250, 201, 109)));
    assert!(rect(&trace, "modal.input").is_some());
}

#[test]
fn return_confirms_the_message_box() {
    // Arrange
    let modal = confirm("确定要销毁这件物品吗？");
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };

    // Act
    let (events, _) = render(&modal, vec![enter]);

    // Assert
    assert!(matches!(events.as_slice(), [ui::UiEvent::ModalConfirm]));
}

#[test]
fn a_long_message_wraps_at_240_pixels_into_at_most_three_lines() {
    // Arrange: 25 hanzi = 300 px.
    let message = "一二三四五六七八九十一二三四五六七八九十一二三四五";

    // Act
    let lines = super::message_box::lines(message);

    // Assert: 20 hanzi per 240 px line.
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].chars().count(), 20);
}

#[test]
fn a_color_tag_paints_the_friend_name_green() {
    // Arrange: Friend.cpp:104 "确定删除好友<color=0,255,0>%s</color>吗？".
    let message = "确定删除好友<color=0,255,0>岳灵珊</color>吗？";

    // Act
    let lines = super::message_box::colored_lines(message);

    // Assert: white text, the name in KmDotFont's parsed colour, no tags.
    let white = egui::Color32::WHITE;
    let green = egui::Color32::from_rgb(0, 255, 0);
    assert_eq!(
        lines,
        vec![vec![
            ("确定删除好友".to_owned(), white),
            ("岳灵珊".to_owned(), green),
            ("吗？".to_owned(), white),
        ]]
    );
}

#[test]
fn multiline_feud_confirm_renders_all_lines_inside_expanded_panel() {
    let modal = confirm(xlqy_core::pk_mode::feud_confirm_text());
    let (_, trace) = render(&modal, Vec::new());

    let panel = rect(&trace, "modal").expect("modal panel");
    let ok = rect(&trace, "modal.confirm").expect("ok button");
    let cancel = rect(&trace, "modal.cancel").expect("cancel button");
    let prompt_nodes = trace
        .nodes
        .iter()
        .filter(|n| n.id == "modal.prompt" || n.id.starts_with("modal.prompt."))
        .count();

    assert!(panel.3 > 200, "expanded height expected, got {panel:?}");
    assert!(prompt_nodes >= 7, "all feud warning lines must render, got {prompt_nodes}");
    assert!(ok.1 + ok.3 < panel.1 + panel.3);
    assert!(cancel.1 + cancel.3 < panel.1 + panel.3);
}
