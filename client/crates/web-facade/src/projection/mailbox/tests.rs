use super::*;
use xlqy_core::mailbox::{MailReward, MailRow, MailboxStatus, REWARD_GOLD, REWARD_ITEM};

#[test]
fn nothing_received_yet_is_an_empty_quiet_mailbox() {
    // Arrange
    let state = MailboxState {
        status: None,
        pending: true,
    };

    // Act
    let view = project_mailbox(&state);

    // Assert
    assert!(!view.loaded && !view.attention && view.pending);
    assert!(view.mail_ids.is_empty());
}

#[test]
fn projection_flattens_mails_and_joins_reward_labels() {
    // Arrange
    let state = MailboxState {
        status: Some(MailboxStatus {
            unclaimed: 1,
            unread: 2,
            mails: vec![
                MailRow {
                    id: 12,
                    title: "御风台通关奖励".to_owned(),
                    sender: "活动大使".to_owned(),
                    sent_ms: 1_764_500_000_000,
                    rewards: vec![
                        MailReward {
                            kind: REWARD_ITEM,
                            name: "坐骑灵羽".to_owned(),
                            count: 4,
                        },
                        MailReward {
                            kind: REWARD_GOLD,
                            name: "仙币".to_owned(),
                            count: 500,
                        },
                    ],
                    ..MailRow::default()
                },
                MailRow {
                    id: 11,
                    title: "欢迎".to_owned(),
                    ..MailRow::default()
                },
            ],
            ..MailboxStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_mailbox(&state);

    // Assert
    assert!(view.loaded && view.attention);
    assert_eq!((view.unclaimed, view.unread), (1, 2));
    assert_eq!(view.mail_ids, [12.0, 11.0]);
    assert_eq!(view.mail_sent_ms[0], 1_764_500_000_000.0);
    assert_eq!(view.mail_claimable, [1, 0]);
    assert_eq!(view.mail_read, [0, 0]);
    assert_eq!(view.mail_rewards, ["坐骑灵羽×4、仙币×500", ""]);
}

#[test]
fn a_read_and_claimed_mailbox_needs_no_attention() {
    // Arrange
    let state = MailboxState {
        status: Some(MailboxStatus {
            mails: vec![MailRow {
                id: 1,
                read: true,
                claimed: true,
                ..MailRow::default()
            }],
            ..MailboxStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_mailbox(&state);

    // Assert
    assert!(view.loaded && !view.attention);
    assert_eq!(
        (view.mail_read.as_slice(), view.mail_claimed.as_slice()),
        (&[1u8][..], &[1u8][..])
    );
}
