use super::*;
use crate::mailbox::{
    MailReward, MailRow, MailboxAction, MailboxStatus, RESULT_CLAIMED, RESULT_FAILED, RESULT_OK,
    REWARD_GOLD, REWARD_ITEM, REWARD_TITLE,
};
use crate::{build_view, reduce, ServerAction, UiEvent, UiModel, WindowId, WorldSnapshot};

/// 2026-11-30 12:00 UTC+8.
const NOON_MS: i64 = 1_796_011_200_000;

fn reward(kind: u8, name: &str, count: u64) -> MailReward {
    MailReward { kind, name: name.into(), count }
}

fn mail(id: u64, read: bool, rewards: Vec<MailReward>) -> MailRow {
    MailRow {
        id,
        title: format!("邮件{id}"),
        body: "通关奖励已送达。".into(),
        sender: "活动大使".into(),
        sent_ms: NOON_MS + id as i64 * 60_000,
        read,
        claimed: rewards.is_empty(),
        rewards,
    }
}

fn status(mails: Vec<MailRow>) -> MailboxStatus {
    MailboxStatus {
        result: RESULT_OK,
        message: String::new(),
        unclaimed: mails.iter().filter(|mail| mail.claimable()).count() as u16,
        unread: mails.iter().filter(|mail| !mail.read).count() as u16,
        mails,
    }
}

fn sample() -> MailboxStatus {
    status(vec![
        mail(3, false, vec![reward(REWARD_ITEM, "坐骑灵羽", 4), reward(REWARD_GOLD, "仙币", 50_000)]),
        mail(2, true, Vec::new()),
        mail(1, true, vec![reward(REWARD_TITLE, "御风使者", 1)]),
    ])
}

fn event(event: MailboxEvent) -> UiEvent {
    UiEvent::Mailbox(event)
}

fn open_model(status: MailboxStatus) -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ToggleWindow(WindowId::Mailbox));
    reduce(&mut model, event(MailboxEvent::Status(Box::new(status))));
    model
}

#[test]
fn toggling_the_window_open_requests_a_fresh_status_and_clears_the_last_result() {
    // Arrange
    let mut model = UiModel::default();
    model.mailbox.notice = "领取成功".into();

    // Act
    let sent = reduce(&mut model, UiEvent::ToggleWindow(WindowId::Mailbox));

    // Assert
    assert!(model.is_open(WindowId::Mailbox));
    assert_eq!(sent, vec![ServerAction::Mailbox(MailboxAction::Status)]);
    assert!(model.mailbox.notice.is_empty());
}

#[test]
fn toggling_the_open_window_closes_it_without_a_request() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, UiEvent::ToggleWindow(WindowId::Mailbox));

    // Assert
    assert!(!model.is_open(WindowId::Mailbox));
    assert!(sent.is_empty());
}

#[test]
fn a_pushed_status_is_kept_while_the_window_is_closed() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Status(Box::new(sample()))));

    // Assert
    assert!(sent.is_empty());
    assert!(!model.is_open(WindowId::Mailbox));
    assert_eq!(model.mailbox.status, Some(sample()));
}

#[test]
fn selecting_an_unread_mail_shows_it_and_marks_it_read_on_the_server() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Select(3)));

    // Assert
    assert_eq!(model.mailbox.selected, Some(3));
    assert_eq!(sent, vec![ServerAction::Mailbox(MailboxAction::Read(3))]);
}

#[test]
fn selecting_a_read_mail_only_shows_it() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Select(2)));

    // Assert
    assert_eq!(model.mailbox.selected, Some(2));
    assert!(sent.is_empty());
}

#[test]
fn selecting_an_unknown_mail_changes_nothing() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Select(99)));

    // Assert
    assert_eq!(model.mailbox.selected, None);
    assert!(sent.is_empty());
}

#[test]
fn claim_is_sent_for_a_mail_whose_attachments_wait() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Claim(1)));

    // Assert
    assert_eq!(sent, vec![ServerAction::Mailbox(MailboxAction::Claim(1))]);
}

#[test]
fn claim_of_a_mail_with_nothing_to_claim_sends_nothing() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Claim(2)));

    // Assert
    assert!(sent.is_empty());
}

#[test]
fn claim_all_sends_the_one_click_claim() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::ClaimAll));

    // Assert
    assert_eq!(sent, vec![ServerAction::Mailbox(MailboxAction::ClaimAll)]);
}

#[test]
fn delete_read_sends_the_delete_request() {
    // Arrange
    let mut model = open_model(sample());

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::DeleteRead));

    // Assert
    assert_eq!(sent, vec![ServerAction::Mailbox(MailboxAction::DeleteRead)]);
}

#[test]
fn window_intents_are_ignored_while_the_window_is_closed() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, event(MailboxEvent::Status(Box::new(sample()))));
    let intents = [
        MailboxEvent::Select(3),
        MailboxEvent::Claim(1),
        MailboxEvent::ClaimAll,
        MailboxEvent::DeleteRead,
    ];

    // Act
    let sent: Vec<ServerAction> = intents
        .into_iter()
        .flat_map(|intent| reduce(&mut model, event(intent)))
        .collect();

    // Assert
    assert!(sent.is_empty());
    assert_eq!(model.mailbox.selected, None);
}

#[test]
fn a_status_without_the_selected_mail_clears_the_selection() {
    // Arrange
    let mut model = open_model(sample());
    reduce(&mut model, event(MailboxEvent::Select(2)));
    let after_delete = status(vec![mail(3, false, Vec::new())]);

    // Act
    reduce(&mut model, event(MailboxEvent::Status(Box::new(after_delete))));

    // Assert
    assert_eq!(model.mailbox.selected, None);
}

#[test]
fn an_answer_with_a_message_becomes_the_result_line_and_a_silent_push_keeps_it() {
    // Arrange
    let mut model = open_model(sample());
    let claimed = MailboxStatus {
        result: RESULT_CLAIMED,
        message: "领取成功：坐骑灵羽×4".into(),
        ..status(vec![mail(3, true, Vec::new())])
    };
    reduce(&mut model, event(MailboxEvent::Status(Box::new(claimed))));

    // Act
    reduce(&mut model, event(MailboxEvent::Status(Box::new(sample()))));

    // Assert
    assert_eq!(model.mailbox.notice, "领取成功：坐骑灵羽×4");
    assert_eq!(model.mailbox.notice_result, RESULT_CLAIMED);
}

#[test]
fn reset_forgets_the_mailbox_and_closes_the_window() {
    // Arrange
    let mut model = open_model(sample());
    reduce(&mut model, event(MailboxEvent::Select(3)));

    // Act
    let sent = reduce(&mut model, event(MailboxEvent::Reset));

    // Assert
    assert!(sent.is_empty());
    assert_eq!(model.mailbox, MailboxState::default());
    assert!(!model.is_open(WindowId::Mailbox));
    assert!(!model.z_order.contains(&WindowId::Mailbox));
}

#[test]
fn the_window_lists_mails_newest_first_with_unread_and_claimable_marks() {
    // Arrange
    let model = open_model(sample());

    // Act
    let view = project(&model);

    // Assert
    let marks: Vec<(u64, bool, bool)> =
        view.rows.iter().map(|row| (row.id, row.unread, row.claimable)).collect();
    assert_eq!(marks, [(3, true, true), (2, false, false), (1, false, true)]);
    assert_eq!(view.rows[0].time, "11-30 12:03");
    assert_eq!((view.unclaimed, view.unread, view.total), (2, 1, 3));
    assert!(view.loaded && view.can_claim_all && view.can_delete_read);
}

#[test]
fn the_selected_mail_shows_its_body_sender_and_reward_labels() {
    // Arrange
    let mut model = open_model(sample());
    reduce(&mut model, event(MailboxEvent::Select(3)));

    // Act
    let view = project(&model);

    // Assert
    let detail = view.detail.expect("selected mail");
    assert_eq!(detail.title, "邮件3");
    assert_eq!(detail.sender, "活动大使");
    assert_eq!(detail.rewards, ["坐骑灵羽×4", "仙币×50000"]);
    assert!(detail.claimable);
    assert!(view.rows[0].selected);
}

#[test]
fn a_long_list_pages_and_the_page_stays_in_range() {
    // Arrange
    let mails = (1..=PAGE_ROWS as u64 + 2).rev().map(|id| mail(id, true, Vec::new())).collect();
    let mut model = open_model(status(mails));

    // Act
    reduce(&mut model, event(MailboxEvent::Page(5)));

    // Assert
    let view = project(&model);
    assert_eq!((view.page, view.pages), (1, 2));
    assert_eq!(view.rows.iter().map(|row| row.id).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn an_empty_mailbox_offers_neither_footer_action() {
    // Arrange
    let model = open_model(status(Vec::new()));

    // Act
    let view = project(&model);

    // Assert
    assert!(view.loaded && view.rows.is_empty() && view.detail.is_none());
    assert_eq!(view.pages, 1);
    assert!(!view.can_claim_all && !view.can_delete_read);
}

#[test]
fn result_lines_are_toned_by_their_result() {
    // Arrange
    let results = [RESULT_OK, RESULT_CLAIMED, RESULT_FAILED];

    // Act
    let tones: Vec<NoticeTone> = results
        .into_iter()
        .map(|result| {
            let mut model = UiModel::default();
            model.mailbox.notice_result = result;
            project(&model).notice_tone
        })
        .collect();

    // Assert
    assert_eq!(tones, [NoticeTone::Info, NoticeTone::Success, NoticeTone::Failure]);
}

#[test]
fn the_hud_badge_counts_waiting_rewards_before_unread_mail() {
    // Arrange
    let rewards = open_model(sample());
    let unread_only = open_model(status(vec![mail(5, false, Vec::new()), mail(4, false, Vec::new())]));

    // Act
    let badges = [hud_button(&rewards).badge, hud_button(&unread_only).badge];

    // Assert
    assert_eq!(badges, [2, 2]);
    assert!(hud_button(&rewards).attention && hud_button(&rewards).open);
}

#[test]
fn the_hud_button_is_quiet_without_waiting_or_unread_mail() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, event(MailboxEvent::Status(Box::new(status(vec![mail(1, true, Vec::new())])))));

    // Act
    let hud = hud_button(&model);

    // Assert
    assert_eq!(hud, MailboxHud { attention: false, badge: 0, open: false });
}

#[test]
fn the_view_state_carries_the_mailbox_only_while_its_window_is_open() {
    // Arrange
    let mut model = open_model(sample());
    let world = WorldSnapshot::default();
    let open = build_view(&model, &world).mailbox;
    reduce(&mut model, UiEvent::CloseWindow(WindowId::Mailbox));

    // Act
    let closed = build_view(&model, &world).mailbox;

    // Assert
    assert_eq!(open.map(|view| view.total), Some(3));
    assert!(closed.is_none());
}

#[test]
fn a_negative_arrival_time_formats_as_the_epoch() {
    // Arrange
    let before_epoch = -5_000;

    // Act
    let text = mail_time_text(before_epoch);

    // Assert
    assert_eq!(text, "01-01 08:00");
}

#[test]
fn the_gift_code_button_opens_the_input_only_from_the_open_window() {
    // Arrange
    let mut shut = UiModel::default();
    let mut open = open_model(sample());

    // Act
    let from_shut = reduce(&mut shut, event(MailboxEvent::GiftCode));
    let from_open = reduce(&mut open, event(MailboxEvent::GiftCode));

    // Assert
    assert_eq!(from_shut, vec![]);
    let page = crate::welfare::WelfareAction::OpenAmbassador("gift_code".into());
    assert_eq!(from_open, vec![ServerAction::Welfare(page)]);
}
