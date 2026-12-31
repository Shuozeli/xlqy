use super::*;
use xlqy_core::mailbox::{MailReward, MailRow, MailboxStatus, RESULT_CLAIMED, RESULT_FAILED, REWARD_ITEM};
use xlqy_core::mailbox_window::{project, PAGE_ROWS};
use xlqy_core::{reduce, UiModel};

fn mail(id: u64, read: bool, rewards: usize) -> MailRow {
    MailRow {
        id,
        title: format!("御风台（普通）通关奖励{id}"),
        body: "恭喜通关，奖励已随邮件送达。".into(),
        sender: "活动大使".into(),
        sent_ms: 1_796_011_200_000 + id as i64 * 60_000,
        read,
        claimed: rewards == 0,
        rewards: (0..rewards)
            .map(|index| MailReward { kind: REWARD_ITEM, name: format!("坐骑灵羽{index}"), count: 4 })
            .collect(),
    }
}

fn status(mails: Vec<MailRow>) -> MailboxStatus {
    MailboxStatus {
        unclaimed: mails.iter().filter(|mail| mail.claimable()).count() as u16,
        unread: mails.iter().filter(|mail| !mail.read).count() as u16,
        mails,
        ..MailboxStatus::default()
    }
}

fn sample() -> MailboxStatus {
    status(vec![mail(3, false, 2), mail(2, true, 0), mail(1, true, 1)])
}

/// The projection of an open 邮箱 after `status` arrived and the clicks of
/// `selected` were reduced.
fn view_of(status: Option<MailboxStatus>, selected: &[u64]) -> MailboxView {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ToggleWindow(WindowId::Mailbox));
    if let Some(status) = status {
        reduce(&mut model, UiEvent::Mailbox(MailboxEvent::Status(Box::new(status))));
    }
    for id in selected {
        reduce(&mut model, UiEvent::Mailbox(MailboxEvent::Select(*id)));
    }
    project(&model)
}

fn render(context: &egui::Context, view: &MailboxView, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() },
        |_| {
            draw(context, SourcePlane::from_viewport(bounds), Some(view), &mut interactive, &mut events, &mut trace);
            context.move_to_top(crate::screen_ui::root::window_layer_id(WindowId::Mailbox));
        },
    );
    (trace, events)
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> &'a xlqy_testkit::UiRenderNode {
    trace.nodes.iter().find(|node| node.id == id).unwrap_or_else(|| panic!("{id} not painted"))
}

fn texts(trace: &UiRenderTree, id: &str) -> Vec<String> {
    node(trace, id)
        .paint
        .iter()
        .filter_map(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn click(view: &MailboxView, id: &str) -> Vec<UiEvent> {
    let context = egui::Context::default();
    let (trace, _) = render(&context, view, Vec::new());
    let rect = node(&trace, id).rect.clone().expect("rect");
    let point = egui::pos2(
        (rect.x as f32 + rect.width as f32 / 2.0) / 100.0,
        (rect.y as f32 + rect.height as f32 / 2.0) / 100.0,
    );
    render(&context, view, vec![egui::Event::PointerMoved(point)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        events.extend(render(&context, view, vec![button]).1);
    }
    events
}

#[test]
fn the_sheet_sits_left_of_the_hud_shortcut_and_mailbox_column() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(sample()), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    let rect = node(&trace, PARENT).rect.clone().unwrap();
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (4000, 5600, 50000, 42000));
    assert!(SHEET.0 + SHEET.2 < 570.0, "clear of the 活动 column and the 邮箱 button");
    assert_eq!(node(&trace, PARENT).interaction.as_deref(), Some("screen_input_capture"));
}

#[test]
fn an_empty_mailbox_says_there_is_no_mail() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(status(Vec::new())), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "mailbox.empty"), ["暂无邮件"]);
    assert!(!trace.nodes.iter().any(|node| node.id.starts_with("mailbox.row.")));
}

#[test]
fn before_the_first_status_the_window_says_it_is_loading() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(None, &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "mailbox.empty"), ["正在读取邮件…"]);
}

#[test]
fn rows_show_title_time_and_the_unread_and_claimable_marks() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(sample()), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(
        texts(&trace, "mailbox.row.3"),
        ["御风台（普通）通关奖励3", "11-30 12:03", "unread", "claimable"]
    );
    assert_eq!(texts(&trace, "mailbox.row.2"), ["御风台（普通）通关奖励2", "11-30 12:02"]);
    assert_eq!(texts(&trace, "mailbox.detail.hint"), ["选择左侧邮件查看内容"]);
}

#[test]
fn clicking_a_row_selects_that_mail() {
    // Arrange
    let view = view_of(Some(sample()), &[]);

    // Act
    let events = click(&view, "mailbox.row.1");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::Select(1))]));
}

#[test]
fn the_selected_mail_shows_its_title_and_reward_pills() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(sample()), &[3]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "mailbox.detail.title"), ["御风台（普通）通关奖励3"]);
    assert_eq!(texts(&trace, "mailbox.detail.reward.0"), ["坐骑灵羽0×4"]);
    assert_eq!(texts(&trace, "mailbox.detail.reward.1"), ["坐骑灵羽1×4"]);
    assert_eq!(texts(&trace, "mailbox.claim"), ["领取"]);
    assert_eq!(node(&trace, "mailbox.claim").interaction.as_deref(), Some("typed_ui_event"));
}

#[test]
fn claim_on_a_mail_whose_attachments_wait_claims_it() {
    // Arrange
    let view = view_of(Some(sample()), &[3]);

    // Act
    let events = click(&view, "mailbox.claim");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::Claim(3))]));
}

#[test]
fn a_claimed_mail_shows_a_disabled_claimed_button() {
    // Arrange
    let context = egui::Context::default();
    let mut claimed = mail(4, true, 1);
    claimed.claimed = true;
    let view = view_of(Some(status(vec![claimed])), &[4]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "mailbox.claim"), ["已领取"]);
    assert_eq!(node(&trace, "mailbox.claim").interaction.as_deref(), Some("disabled"));
}

#[test]
fn a_mail_without_attachments_offers_no_claim_button() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(sample()), &[2]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert!(!trace.nodes.iter().any(|node| node.id == "mailbox.claim"));
}

#[test]
fn claim_all_sends_the_one_click_claim() {
    // Arrange
    let view = view_of(Some(sample()), &[]);

    // Act
    let events = click(&view, "mailbox.claim-all");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::ClaimAll)]));
}

#[test]
fn delete_read_sends_the_delete_request() {
    // Arrange
    let view = view_of(Some(sample()), &[]);

    // Act
    let events = click(&view, "mailbox.delete-read");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::DeleteRead)]));
}

#[test]
fn the_gift_code_button_works_in_an_empty_mailbox() {
    // Arrange
    let view = view_of(Some(status(Vec::new())), &[]);

    // Act
    let events = click(&view, "mailbox.gift-code");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::GiftCode)]));
}

#[test]
fn footer_actions_are_disabled_when_they_have_nothing_to_do() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(status(vec![mail(5, false, 0)])), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    for id in ["mailbox.claim-all", "mailbox.delete-read"] {
        assert_eq!(node(&trace, id).interaction.as_deref(), Some("disabled"), "{id}");
    }
}

#[test]
fn the_close_button_closes_the_window() {
    // Arrange
    let view = view_of(Some(sample()), &[]);

    // Act
    let events = click(&view, "mailbox.close");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::CloseWindow(WindowId::Mailbox)]));
}

#[test]
fn the_server_result_line_shows_above_the_footer() {
    // Arrange
    let context = egui::Context::default();
    let answer = MailboxStatus {
        result: RESULT_FAILED,
        message: "领取失败，邮件保留，请整理背包后再试".into(),
        ..sample()
    };
    let view = view_of(Some(answer), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "mailbox.notice"), ["领取失败，邮件保留，请整理背包后再试"]);
    assert_eq!(view.notice_tone, NoticeTone::Failure);
}

#[test]
fn no_result_line_is_painted_before_any_answer() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(MailboxStatus { result: RESULT_CLAIMED, ..sample() }), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert!(!trace.nodes.iter().any(|node| node.id == "mailbox.notice"));
}

#[test]
fn a_long_mailbox_pages_with_the_next_button() {
    // Arrange
    let mails = (1..=PAGE_ROWS as u64 + 1).rev().map(|id| mail(id, true, 0)).collect();
    let view = view_of(Some(status(mails)), &[]);

    // Act
    let events = click(&view, "mailbox.page.next");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::Page(1))]));
}

#[test]
fn a_single_page_has_no_pager() {
    // Arrange
    let context = egui::Context::default();
    let view = view_of(Some(sample()), &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert!(!trace.nodes.iter().any(|node| node.id.starts_with("mailbox.page")));
}

#[test]
fn more_rewards_than_pills_end_with_a_count_of_the_rest() {
    // Arrange
    let rewards: Vec<String> = (0..8).map(|index| format!("奖励{index}")).collect();

    // Act
    let labels = detail::pill_labels(&rewards);

    // Assert
    assert_eq!(labels, ["奖励0", "奖励1", "奖励2", "奖励3", "奖励4", "等3项"]);
}
