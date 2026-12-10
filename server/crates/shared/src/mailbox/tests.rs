use super::*;
use crate::encode::{decode_c2s, encode_c2s, is_world_snapshot_frame};
use crate::models::C2sMsg;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn reward_mail(title: &str) -> NewMail {
    NewMail {
        title: title.into(),
        body: "评分S，用时200秒".into(),
        sender: "活动大使".into(),
        source: "wind_terrace.clear:difficulty=普通 grade=S".into(),
        attachments: vec![
            MailAttachment::Item {
                name: "坐骑灵羽".into(),
                count: 4,
            },
            MailAttachment::Gold { amount: 50_000 },
        ],
    }
}

fn notice(title: &str) -> NewMail {
    NewMail {
        attachments: Vec::new(),
        ..reward_mail(title)
    }
}

#[test]
fn delivered_mails_get_growing_ids_and_a_notice_arrives_claimed() {
    // Arrange
    let mut state = MailboxState::default();

    // Act
    let first = state.deliver(reward_mail("御风台通关奖励"), 1_000);
    let second = state.deliver(notice("公告"), 2_000);

    // Assert
    assert_eq!((first, second, state.next_id), (1, 2, 3));
    assert_eq!((state.unclaimed(), state.unread()), (1, 2));
    assert!(!state.mail(1).unwrap().claimed);
    assert!(state.mail(2).unwrap().claimed);
    assert_eq!(state.validate(), Ok(()));
}

#[test]
fn pruning_drops_old_claimed_mails_but_never_an_unclaimed_reward() {
    // Arrange: an old unclaimed reward, an old claimed one, a new claimed one.
    let mut state = MailboxState::default();
    state.deliver(reward_mail("旧奖励"), 0);
    state.deliver(notice("旧公告"), 0);
    state.deliver(notice("新公告"), 40 * DAY_MS);

    // Act
    state.prune(40 * DAY_MS);

    // Assert
    let titles: Vec<&str> = state.mails.iter().map(|mail| mail.title.as_str()).collect();
    assert_eq!(titles, ["旧奖励", "新公告"]);
}

#[test]
fn beyond_the_kept_count_the_oldest_claimed_mails_go_first() {
    // Arrange: one unclaimed reward, then more notices than are kept.
    let mut state = MailboxState::default();
    state.deliver(reward_mail("奖励"), 0);

    // Act
    for i in 0..MAX_KEPT_MAILS + 5 {
        state.deliver(notice(&format!("公告{i}")), i as i64);
    }

    // Assert
    assert_eq!(state.mails.len(), MAX_KEPT_MAILS);
    assert_eq!(state.mails[0].title, "奖励");
    assert_eq!(state.mails[1].title, "公告6");
}

#[test]
fn delete_read_keeps_unread_and_unclaimed_mails() {
    // Arrange
    let mut state = MailboxState::default();
    let reward = state.deliver(reward_mail("奖励"), 0);
    let read = state.deliver(notice("已读"), 0);
    state.deliver(notice("未读"), 0);
    state.mail_mut(reward).unwrap().read = true;
    state.mail_mut(read).unwrap().read = true;

    // Act
    let removed = state.delete_read();

    // Assert
    assert_eq!(removed, 1);
    let titles: Vec<&str> = state.mails.iter().map(|mail| mail.title.as_str()).collect();
    assert_eq!(titles, ["奖励", "未读"]);
}

#[test]
fn malformed_records_fail_closed() {
    // Arrange
    let mut version = MailboxState::default();
    version.schema_version = 2;
    let mut order = MailboxState::default();
    order.deliver(notice("一"), 0);
    order.deliver(notice("二"), 0);
    order.mails.swap(0, 1);
    let mut empty = MailboxState::default();
    empty.deliver(notice("空"), 0);
    empty.mails[0].claimed = false;
    let mut zero = MailboxState::default();
    zero.deliver(reward_mail("零"), 0);
    zero.mails[0].attachments[0] = MailAttachment::Item {
        name: "坐骑灵羽".into(),
        count: 0,
    };

    // Act
    let results = [
        version.validate(),
        order.validate(),
        empty.validate(),
        zero.validate(),
    ];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
}

#[test]
fn an_old_save_without_a_mailbox_and_a_stored_one_decode() {
    // Arrange
    let mut state = MailboxState::default();
    state.deliver(reward_mail("奖励"), 5);
    let stored = serde_json::to_string(&state).unwrap();

    // Act
    let back: MailboxState = serde_json::from_str(&stored).unwrap();
    let unknown = serde_json::from_str::<MailboxState>(&stored.replace("\"read\"", "\"seen\""));

    // Assert
    assert_eq!(back, state);
    assert!(unknown.is_err(), "unknown fields fail closed");
}

#[test]
fn the_status_frame_round_trips_newest_first() {
    // Arrange
    let mut state = MailboxState::default();
    state.deliver(reward_mail("第一封"), 1_000);
    state.deliver(notice("第二封"), 2_000);
    let status = MailboxStatus::of(&state, MailboxResult::Claimed, "领取成功".into());

    // Act
    let frame = codec::status_frame(&status);
    let back = codec::decode_status_frame(&frame).expect("status frame");

    // Assert
    assert_eq!(back, status);
    assert_eq!(back.mails[0].title, "第二封");
    assert_eq!(
        back.mails[1].rewards[0],
        MailRewardView {
            kind: MailRewardKind::Item,
            name: "坐骑灵羽".into(),
            count: 4
        }
    );
    assert_eq!(back.mails[1].rewards[1].kind, MailRewardKind::Gold);
    assert!(is_world_snapshot_frame(&frame), "world consumers skip it");
}

#[test]
fn the_request_round_trips_and_unknown_actions_are_refused() {
    // Arrange
    let msg = C2sMsg::MailboxRequest {
        action: MailboxAction::Claim,
        mail_id: 42,
    };
    let mut bad = encode_c2s(&C2sMsg::MailboxRequest {
        action: MailboxAction::ClaimAll,
        mail_id: 0,
    });

    // Act
    let back = decode_c2s(&encode_c2s(&msg)).expect("request");
    let at = bad
        .iter()
        .rposition(|byte| *byte == MailboxAction::ClaimAll as u8)
        .unwrap();
    bad[at] = 9;
    let refused = decode_c2s(&bad);

    // Assert
    assert!(matches!(
        back,
        C2sMsg::MailboxRequest {
            action: MailboxAction::Claim,
            mail_id: 42
        }
    ));
    assert!(refused.is_err());
}
