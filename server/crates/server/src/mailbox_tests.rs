use std::path::Path;
use std::sync::OnceLock;

use xlqy3_shared::mailbox::{MailAttachment, MailboxAction, MailboxResult};
use xlqy3_shared::models::PlayerState;

use super::{perform, send_rewards};
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

const DAY: i32 = 20_400;
const NOW: i64 = 1_800_000_000_000;

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("items")
    })
}

fn bag_count(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == name)
        .map(|slot| u32::from(slot.quantity))
        .sum()
}

fn rewards() -> Vec<RewardEntry> {
    vec![
        RewardEntry::Item {
            name: "坐骑灵羽".into(),
            count: 4,
        },
        RewardEntry::Gold { amount: 50_000 },
    ]
}

/// A character with one 御风台 reward mail.
fn mailed() -> PlayerState {
    let mut player = PlayerState {
        name: "甲".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 60,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    send_rewards(
        &mut player,
        "御风台（普通）通关奖励".into(),
        "评分S".into(),
        "wind_terrace.clear:difficulty=普通 grade=S".into(),
        &rewards(),
        NOW,
    );
    player
}

#[test]
fn rewards_wait_in_the_mailbox_instead_of_the_bag() {
    // Arrange
    let mut player = PlayerState {
        name: "甲".into(),
        ..PlayerState::default()
    };
    let gold = player.wallet.gold;

    // Act
    let line = send_rewards(
        &mut player,
        "御风台（普通）通关奖励".into(),
        "评分S".into(),
        "wind_terrace.clear:difficulty=普通 grade=S".into(),
        &rewards(),
        NOW,
    );

    // Assert
    assert_eq!(
        line.as_deref(),
        Some("御风台（普通）通关奖励已发到邮箱：坐骑灵羽×4、仙币×50000")
    );
    assert_eq!(
        (player.wallet.gold, bag_count(&player, "坐骑灵羽")),
        (gold, 0)
    );
    assert_eq!(player.mailbox.unclaimed(), 1);
    let mail = &player.mailbox.mails[0];
    assert_eq!(mail.sender, "活动大使");
    assert_eq!(
        mail.attachments,
        [
            MailAttachment::Item {
                name: "坐骑灵羽".into(),
                count: 4
            },
            MailAttachment::Gold { amount: 50_000 }
        ]
    );
}

#[test]
fn no_rewards_send_no_mail() {
    // Arrange
    let mut player = PlayerState::default();

    // Act
    let line = send_rewards(
        &mut player,
        "空".into(),
        String::new(),
        "x".into(),
        &[],
        NOW,
    );

    // Assert
    assert!(line.is_none());
    assert!(player.mailbox.mails.is_empty());
}

#[test]
fn claiming_a_mail_grants_its_rewards_once_and_ledgers_them_as_mail() {
    // Arrange
    let mut player = mailed();
    let gold = player.wallet.gold;
    let id = player.mailbox.mails[0].id;

    // Act
    let first = perform(&mut player, items(), MailboxAction::Claim, id, DAY, NOW);
    let second = perform(&mut player, items(), MailboxAction::Claim, id, DAY, NOW);

    // Assert
    assert_eq!(
        (first.result, first.granted),
        (MailboxResult::Claimed, true)
    );
    assert_eq!(first.message, "领取成功：坐骑灵羽×4、仙币×50000");
    assert_eq!(
        (second.result, second.granted),
        (MailboxResult::NothingToClaim, false)
    );
    assert_eq!(bag_count(&player, "坐骑灵羽"), 4);
    assert_eq!(player.wallet.gold, gold + 50_000);
    let mail = &player.mailbox.mails[0];
    assert!(mail.claimed && mail.read);
    let ledger: Vec<&str> = player
        .welfare
        .pending_grants
        .iter()
        .map(|g| g.source.as_str())
        .collect();
    assert_eq!(ledger, ["mail:wind_terrace.clear:difficulty=普通 grade=S"]);
}

#[test]
fn claim_all_takes_every_waiting_mail() {
    // Arrange
    let mut player = mailed();
    send_rewards(
        &mut player,
        "通天塔".into(),
        String::new(),
        "tower.first_clear:floor=3".into(),
        &[RewardEntry::Gold { amount: 1_000 }],
        NOW,
    );
    let gold = player.wallet.gold;

    // Act
    let handled = perform(&mut player, items(), MailboxAction::ClaimAll, 0, DAY, NOW);

    // Assert
    assert_eq!(handled.result, MailboxResult::Claimed);
    assert!(
        handled.message.starts_with("领取了2封邮件："),
        "{}",
        handled.message
    );
    assert_eq!(player.wallet.gold, gold + 51_000);
    assert_eq!(player.mailbox.unclaimed(), 0);
}

#[test]
fn a_failed_grant_keeps_the_mail_and_the_player_unchanged() {
    // Arrange: an attachment the catalogue does not know.
    let mut player = mailed();
    player.mailbox.mails[0]
        .attachments
        .push(MailAttachment::Item {
            name: "不存在的物品".into(),
            count: 1,
        });
    let before = player.clone();
    let id = player.mailbox.mails[0].id;

    // Act
    let handled = perform(&mut player, items(), MailboxAction::Claim, id, DAY, NOW);

    // Assert
    assert_eq!(
        (handled.result, handled.granted),
        (MailboxResult::Failed, false)
    );
    assert_eq!(handled.message, "领取失败，邮件保留，请整理背包后再试");
    assert_eq!(player.mailbox, before.mailbox);
    assert_eq!(
        (player.wallet.gold, bag_count(&player, "坐骑灵羽")),
        (before.wallet.gold, 0)
    );
}

#[test]
fn reading_and_deleting_read_mails() {
    // Arrange
    let mut player = mailed();
    send_rewards(
        &mut player,
        "第二封".into(),
        String::new(),
        "x".into(),
        &[RewardEntry::Gold { amount: 1 }],
        NOW,
    );
    let (reward, other) = (player.mailbox.mails[0].id, player.mailbox.mails[1].id);
    perform(&mut player, items(), MailboxAction::Claim, other, DAY, NOW);

    // Act
    let read = perform(&mut player, items(), MailboxAction::Read, reward, DAY, NOW);
    let unknown = perform(&mut player, items(), MailboxAction::Read, 999, DAY, NOW);
    let deleted = perform(&mut player, items(), MailboxAction::DeleteRead, 0, DAY, NOW);

    // Assert: the read but unclaimed reward stays; the claimed one goes.
    assert_eq!(read.result, MailboxResult::Ok);
    assert_eq!(unknown.result, MailboxResult::UnknownMail);
    assert_eq!(
        (deleted.result, deleted.message.as_str()),
        (MailboxResult::Deleted, "删除了1封已读邮件")
    );
    let ids: Vec<u64> = player.mailbox.mails.iter().map(|mail| mail.id).collect();
    assert_eq!(ids, [reward]);
}

#[test]
fn claim_all_with_nothing_waiting_is_refused() {
    // Arrange
    let mut player = PlayerState::default();

    // Act
    let handled = perform(&mut player, items(), MailboxAction::ClaimAll, 0, DAY, NOW);

    // Assert
    assert_eq!(
        (handled.result, handled.message.as_str()),
        (MailboxResult::NothingToClaim, "没有可领取的邮件")
    );
}
