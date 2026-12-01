//! 邮箱: every page action goes out as one `C2sMailboxRequest`, and the
//! server's status frames (answers and pushes) reach the projected view.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::mailbox::MailboxAction;

use super::*;
use crate::game::mail_id_from_js;
use crate::projection::project_mailbox;
use crate::testing::finish;
use crate::GameEvent;

/// (action, mail_id) of a size-prefixed `C2sMailboxRequest`.
fn mailbox_request(frame: &[u8]) -> (u8, u64) {
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
    let request = wrapper
        .msg_as_c2s_mailbox_request()
        .expect("mailbox request");
    (request.action().0, request.mail_id())
}

struct Mail {
    id: u64,
    title: &'static str,
    read: bool,
    claimed: bool,
    /// (kind, name, count)
    rewards: &'static [(u8, &'static str, u64)],
}

/// A server-shaped `S2cMailboxStatus` frame.
fn status_frame(result: u8, message: &str, unclaimed: u16, unread: u16, mails: &[Mail]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let rows: Vec<_> = mails
        .iter()
        .map(|mail| {
            let rewards: Vec<_> = mail
                .rewards
                .iter()
                .map(|(kind, name, count)| {
                    let name = b.create_string(name);
                    p::MailReward::create(
                        &mut b,
                        &p::MailRewardArgs {
                            kind: p::MailRewardKind(*kind),
                            name: Some(name),
                            count: *count,
                        },
                    )
                })
                .collect();
            let rewards = b.create_vector(&rewards);
            let title = b.create_string(mail.title);
            let body = b.create_string("评分S，奖励随信附上。");
            let sender = b.create_string("活动大使");
            p::MailRow::create(
                &mut b,
                &p::MailRowArgs {
                    id: mail.id,
                    title: Some(title),
                    body: Some(body),
                    sender: Some(sender),
                    sent_ms: 1_764_500_000_000,
                    read: mail.read,
                    claimed: mail.claimed,
                    rewards: Some(rewards),
                },
            )
        })
        .collect();
    let mails = b.create_vector(&rows);
    let message = b.create_string(message);
    let status = p::S2cMailboxStatus::create(
        &mut b,
        &p::S2cMailboxStatusArgs {
            result: p::MailboxResult(result),
            message: Some(message),
            unclaimed,
            unread,
            mails: Some(mails),
        },
    );
    finish(b, p::AnyS2c::S2cMailboxStatus, status.as_union_value())
}

const TOWER: Mail = Mail {
    id: 7,
    title: "通天塔通关奖励",
    read: false,
    claimed: false,
    rewards: &[(0, "坐骑灵羽", 4), (1, "仙币", 2_000), (5, "塔中仙", 1)],
};

const NOTICE: Mail = Mail {
    id: 3,
    title: "系统通知",
    read: true,
    claimed: true,
    rewards: &[],
};

/// The mailbox requests the client sent since the last drain.
fn requests(client: &mut WebClient) -> Vec<(u8, u64)> {
    drain(client)
        .iter()
        .map(|frame| mailbox_request(frame))
        .collect()
}

#[test]
fn open_asks_for_the_status() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Status));

    // Assert
    assert_eq!(requests(&mut client), [(0, 0)]);
    assert!(client.game().mailbox().pending());
}

#[test]
fn read_names_the_mail() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Read(7)));

    // Assert
    assert_eq!(requests(&mut client), [(1, 7)]);
    assert!(client.game().mailbox().pending());
}

#[test]
fn claim_names_the_mail() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Claim(7)));

    // Assert
    assert_eq!(requests(&mut client), [(2, 7)]);
    assert!(client.game().mailbox().pending());
}

#[test]
fn claim_all_goes_out_without_a_mail() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::ClaimAll));

    // Assert
    assert_eq!(requests(&mut client), [(3, 0)]);
    assert!(client.game().mailbox().pending());
}

#[test]
fn delete_read_goes_out_without_a_mail() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::DeleteRead));

    // Assert
    assert_eq!(requests(&mut client), [(4, 0)]);
    assert!(client.game().mailbox().pending());
}

#[test]
fn a_claim_of_mail_zero_sends_nothing() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Claim(0)));

    // Assert
    assert!(requests(&mut client).is_empty());
    assert!(!client.game().mailbox().pending());
}

#[test]
fn a_second_claim_waits_for_the_answer() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Mailbox(MailboxAction::ClaimAll));
    drain(&mut client);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Claim(7)));
    game(&mut client, GameEvent::Mailbox(MailboxAction::DeleteRead));

    // Assert
    assert!(requests(&mut client).is_empty());
    assert!(client.game().mailbox().pending());
}

#[test]
fn open_still_goes_out_while_a_claim_is_pending() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Mailbox(MailboxAction::ClaimAll));
    drain(&mut client);

    // Act
    game(&mut client, GameEvent::Mailbox(MailboxAction::Status));

    // Assert
    assert_eq!(requests(&mut client), [(0, 0)]);
}

#[test]
fn a_pushed_status_reaches_the_view_without_a_request() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let push = status_frame(0, "", 1, 1, &[TOWER, NOTICE]);

    // Act
    client.on_message(&push);

    // Assert
    let view = project_mailbox(client.game().mailbox());
    assert!(view.loaded && view.attention && !view.pending);
    assert_eq!((view.unclaimed, view.unread), (1, 1));
    assert_eq!(view.mail_ids, [7.0, 3.0]);
    assert_eq!(view.mail_titles, ["通天塔通关奖励", "系统通知"]);
    assert_eq!(view.mail_senders, ["活动大使", "活动大使"]);
    assert_eq!(
        view.mail_sent_ms,
        [1_764_500_000_000.0, 1_764_500_000_000.0]
    );
    assert_eq!(view.mail_read, [0, 1]);
    assert_eq!(view.mail_claimed, [0, 1]);
    assert_eq!(view.mail_claimable, [1, 0]);
    assert_eq!(view.mail_rewards, ["坐骑灵羽×4、仙币×2000、「塔中仙」", ""]);
    assert!(drain(&mut client).is_empty());
}

#[test]
fn a_claim_answer_ends_the_wait_and_shows_its_message() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Mailbox(MailboxAction::Claim(7)));
    drain(&mut client);
    let claimed = Mail {
        read: true,
        claimed: true,
        ..TOWER
    };
    let answer = status_frame(1, "领取成功：坐骑灵羽×4", 0, 0, &[claimed]);

    // Act
    client.on_message(&answer);

    // Assert
    let view = project_mailbox(client.game().mailbox());
    assert!(!view.pending && !view.attention);
    assert_eq!(
        (view.result, view.message.as_str()),
        (1, "领取成功：坐骑灵羽×4")
    );
    assert_eq!(view.mail_claimable, [0]);
    assert!(notices(&client).contains(&"领取成功：坐骑灵羽×4".to_owned()));
}

#[test]
fn js_mail_ids_must_be_whole_numbers_from_one() {
    // Arrange
    let ids = [
        7.0,
        1.0,
        9_007_199_254_740_992.0,
        0.0,
        -3.0,
        2.5,
        f64::NAN,
        f64::INFINITY,
        1e300,
    ];

    // Act
    let parsed: Vec<Option<u64>> = ids.iter().map(|id| mail_id_from_js(*id)).collect();

    // Assert
    assert_eq!(
        parsed,
        [
            Some(7),
            Some(1),
            Some(9_007_199_254_740_992),
            None,
            None,
            None,
            None,
            None,
            None
        ]
    );
}
