//! 邮箱 rules (design `docs/mailbox.md`, 2026-11-30): rewards of the activity
//! dungeons (通天塔 floor clears, 扫荡 and weekly settlement; 灵兽谷 and
//! 御风台 clears) arrive as mail attachments instead of going straight into
//! the bag, and wait there until the player claims them.
//!
//! The durable mailbox lives on the character (`PlayerState::mailbox`,
//! `xlqy3_shared::mailbox`). A claim grants through the single reward helper
//! ([`grant_reward_on`]) with the ledger source `mail:<original source>`, so the
//! ledger, the weekly 元宝 cap and a full bag behave like every other grant.

use xlqy3_shared::mailbox::{
    codec, MailAttachment, MailRewardView, MailboxAction, MailboxResult, MailboxStatus, NewMail,
};
use xlqy3_shared::models::PlayerState;

use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward_on, RewardEntry, RewardSource};

/// The durable twin of each reward.
pub(crate) fn attachments(rewards: &[RewardEntry]) -> Vec<MailAttachment> {
    rewards
        .iter()
        .map(|reward| match reward {
            RewardEntry::Numen { amount } => MailAttachment::Numen { amount: *amount },
            RewardEntry::Gold { amount } => MailAttachment::Gold { amount: *amount },
            RewardEntry::Yuanbao { amount } => MailAttachment::Yuanbao { amount: *amount },
            RewardEntry::Item { name, count } => MailAttachment::Item {
                name: name.clone(),
                count: *count,
            },
            RewardEntry::RandomInlayGem { count } => MailAttachment::RandomInlayGem { count: *count },
            RewardEntry::Title { title } => MailAttachment::Title {
                title: title.clone(),
            },
        })
        .collect()
}

fn entries(attachments: &[MailAttachment]) -> Vec<RewardEntry> {
    attachments
        .iter()
        .map(|attachment| match attachment {
            MailAttachment::Numen { amount } => RewardEntry::Numen { amount: *amount },
            MailAttachment::Gold { amount } => RewardEntry::Gold { amount: *amount },
            MailAttachment::Yuanbao { amount } => RewardEntry::Yuanbao { amount: *amount },
            MailAttachment::Item { name, count } => RewardEntry::Item {
                name: name.clone(),
                count: *count,
            },
            MailAttachment::RandomInlayGem { count } => RewardEntry::RandomInlayGem { count: *count },
            MailAttachment::Title { title } => RewardEntry::Title {
                title: title.clone(),
            },
        })
        .collect()
}

/// `坐骑灵羽×4、钱×50000` (the panels' reward-list form).
pub(crate) fn describe(attachments: &[MailAttachment]) -> String {
    let parts: Vec<String> = attachments
        .iter()
        .map(|attachment| {
            let view = MailRewardView::of(attachment);
            match attachment {
                MailAttachment::Title { .. } => xlqy3_shared::tr!("称号「{}」", view.name),
                _ => format!("{}×{}", view.name, view.count),
            }
        })
        .collect();
    if parts.is_empty() {
        xlqy3_shared::tr!("无").into()
    } else {
        parts.join("、")
    }
}

/// Mail `rewards` (reward-ledger `source`) to `player`. Returns the chat
/// line that tells where they went. Empty rewards send nothing.
pub(crate) fn send_rewards(
    player: &mut PlayerState,
    title: String,
    body: String,
    source: String,
    rewards: &[RewardEntry],
    now_ms: i64,
) -> Option<String> {
    if rewards.is_empty() {
        return None;
    }
    let attachments = attachments(rewards);
    let list = describe(&attachments);
    player.mailbox.deliver(
        NewMail {
            title: title.clone(),
            body,
            sender: xlqy3_shared::tr!("活动大使").into(),
            source,
            attachments,
        },
        now_ms,
    );
    Some(xlqy3_shared::tr!(fmt "{title}已发到邮箱：{list}"))
}

/// What a request did.
pub(crate) struct Handled {
    pub(crate) result: MailboxResult,
    pub(crate) message: String,
    /// Something was granted (refresh the bag, gold and state).
    pub(crate) granted: bool,
}

/// Claim one mail's attachments; the player is unchanged on failure.
fn claim(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    id: u64,
    day: i32,
) -> Result<String, String> {
    let mail = player.mailbox.mail(id).ok_or_else(|| xlqy3_shared::tr!("邮件不存在").to_owned())?;
    let rewards = entries(&mail.attachments);
    let source = RewardSource {
        kind: "mail",
        detail: mail.source.clone(),
        day,
    };
    let terms = crate::holiday_gifts::terms_of(&mail.source);
    let granted = terms.and_then(|terms| grant_reward_on(player, items, &source, &rewards, terms));
    let outcome = granted.map_err(|error| {
        tracing::warn!(%error, mail = id, player = %player.name, "mail claim failed");
        xlqy3_shared::tr!("领取失败，邮件保留，请整理背包后再试").to_owned()
    })?;
    if let Some(mail) = player.mailbox.mail_mut(id) {
        mail.claimed = true;
        mail.read = true;
    }
    Ok(outcome.describe())
}

/// `C2sMailboxRequest` rules. `day` is the reward-ledger day.
pub(crate) fn perform(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    action: MailboxAction,
    mail_id: u64,
    day: i32,
    now_ms: i64,
) -> Handled {
    player.mailbox.prune(now_ms);
    let lapsed = crate::holiday_gifts::lapse(&mut player.mailbox, day);
    let refused = |result, message: &str| Handled {
        result,
        message: message.to_owned(),
        granted: false,
    };
    match action {
        MailboxAction::Status => refused(MailboxResult::Ok, ""),
        MailboxAction::Read => match player.mailbox.mail_mut(mail_id) {
            Some(mail) => {
                mail.read = true;
                refused(MailboxResult::Ok, "")
            }
            None => refused(MailboxResult::UnknownMail, xlqy3_shared::tr!("邮件不存在")),
        },
        MailboxAction::Claim => match player.mailbox.mail(mail_id) {
            None => refused(MailboxResult::UnknownMail, xlqy3_shared::tr!("邮件不存在")),
            Some(mail) if lapsed.contains(&mail.id) => {
                refused(MailboxResult::NothingToClaim, xlqy3_shared::tr!("这份礼物已经过期，不能领了"))
            }
            Some(mail) if !mail.claimable() => {
                refused(MailboxResult::NothingToClaim, xlqy3_shared::tr!("这封邮件没有可领取的奖励"))
            }
            Some(_) => match claim(player, items, mail_id, day) {
                Ok(list) => Handled {
                    result: MailboxResult::Claimed,
                    message: xlqy3_shared::tr!(fmt "领取成功：{list}"),
                    granted: true,
                },
                Err(reason) => refused(MailboxResult::Failed, &reason),
            },
        },
        MailboxAction::ClaimAll => {
            let ids: Vec<u64> = player
                .mailbox
                .mails
                .iter()
                .filter(|mail| mail.claimable())
                .map(|mail| mail.id)
                .collect();
            if ids.is_empty() {
                return refused(MailboxResult::NothingToClaim, xlqy3_shared::tr!("没有可领取的邮件"));
            }
            let mut lists = Vec::new();
            for id in &ids {
                match claim(player, items, *id, day) {
                    Ok(list) => lists.push(list),
                    Err(reason) if lists.is_empty() => {
                        return refused(MailboxResult::Failed, &reason);
                    }
                    // Keep what was claimed; the rest stays in the mailbox.
                    Err(reason) => {
                        return Handled {
                            result: MailboxResult::Claimed,
                            message: xlqy3_shared::tr!(
                                "领取了{}封邮件：{}。{reason}",
                                lists.len(),
                                lists.join("、")
                            ),
                            granted: true,
                        };
                    }
                }
            }
            Handled {
                result: MailboxResult::Claimed,
                message: xlqy3_shared::tr!("领取了{}封邮件：{}", lists.len(), lists.join("、")),
                granted: true,
            }
        }
        MailboxAction::DeleteRead => {
            let removed = player.mailbox.delete_read();
            Handled {
                result: MailboxResult::Deleted,
                message: xlqy3_shared::tr!(fmt "删除了{removed}封已读邮件"),
                granted: false,
            }
        }
    }
}

/// `C2sMailboxRequest`: apply it and answer with one complete status frame
/// (a claim also refreshes the bag, gold and state through the 福利 writer).
pub(crate) fn request_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    action: MailboxAction,
    mail_id: u64,
) -> crate::rewards::session::Outcome {
    let handled = {
        let w = &mut *world;
        let now = w.simulation_clock.unix_time_ms();
        let day = crate::inventory::source_local_day_at(now);
        perform(player, &w.data.items, action, mail_id, day, now as i64)
    };
    crate::rewards::session::Outcome {
        frames: vec![status_frame(player, handled.result, handled.message)],
        granted: handled.granted,
        tower: None,
    }
}

/// The complete status frame of `player`'s mailbox.
pub(crate) fn status_frame(player: &PlayerState, result: MailboxResult, message: String) -> Vec<u8> {
    codec::status_frame(&MailboxStatus::of(&player.mailbox, result, message))
}

#[cfg(test)]
#[path = "mailbox_tests.rs"]
mod tests;
