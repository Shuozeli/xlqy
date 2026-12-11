//! `mailbox.fbs` frames. The status frame is built directly (like 福利), so
//! it never passes through the legacy `S2cMsg` model.

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

use super::state::{MailAttachment, MailboxState};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum MailboxAction {
    #[default]
    Status = 0,
    Read = 1,
    Claim = 2,
    ClaimAll = 3,
    DeleteRead = 4,
}

impl MailboxAction {
    /// Unknown wire values are refused (the request fails to decode).
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Status),
            1 => Some(Self::Read),
            2 => Some(Self::Claim),
            3 => Some(Self::ClaimAll),
            4 => Some(Self::DeleteRead),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum MailboxResult {
    #[default]
    Ok = 0,
    Claimed = 1,
    NothingToClaim = 2,
    UnknownMail = 3,
    Failed = 4,
    Deleted = 5,
}

impl MailboxResult {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Claimed,
            2 => Self::NothingToClaim,
            3 => Self::UnknownMail,
            4 => Self::Failed,
            5 => Self::Deleted,
            _ => Self::Ok,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum MailRewardKind {
    #[default]
    Item = 0,
    Gold = 1,
    Numen = 2,
    Yuanbao = 3,
    RandomGem = 4,
    Title = 5,
}

impl MailRewardKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Gold,
            2 => Self::Numen,
            3 => Self::Yuanbao,
            4 => Self::RandomGem,
            5 => Self::Title,
            _ => Self::Item,
        }
    }
}

/// One attachment as shown: `name` × `count`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailRewardView {
    pub kind: MailRewardKind,
    pub name: String,
    pub count: u64,
}

impl MailRewardView {
    pub fn of(attachment: &MailAttachment) -> Self {
        let (kind, name, count) = match attachment {
            MailAttachment::Item { name, count } => {
                (MailRewardKind::Item, name.clone(), u64::from(*count))
            }
            MailAttachment::Gold { amount } => {
                (MailRewardKind::Gold, crate::tr!("仙币").to_owned(), *amount)
            }
            MailAttachment::Numen { amount } => (
                MailRewardKind::Numen,
                crate::tr!("元神").to_owned(),
                u64::try_from(*amount).unwrap_or(0),
            ),
            MailAttachment::Yuanbao { amount } => (
                MailRewardKind::Yuanbao,
                crate::tr!("仙侣元宝").to_owned(),
                *amount,
            ),
            MailAttachment::RandomInlayGem { count } => (
                MailRewardKind::RandomGem,
                crate::tr!("随机镶嵌宝石").to_owned(),
                u64::from(*count),
            ),
            MailAttachment::Title { title } => (MailRewardKind::Title, title.clone(), 1),
        };
        Self { kind, name, count }
    }
}

/// One mail as shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailView {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub sender: String,
    pub sent_ms: i64,
    pub read: bool,
    pub claimed: bool,
    pub rewards: Vec<MailRewardView>,
}

/// The complete 邮箱 status (`S2cMailboxStatus`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailboxStatus {
    pub result: MailboxResult,
    pub message: String,
    pub unclaimed: u16,
    pub unread: u16,
    /// Newest first.
    pub mails: Vec<MailView>,
}

impl MailboxStatus {
    pub fn of(state: &MailboxState, result: MailboxResult, message: String) -> Self {
        Self {
            result,
            message,
            unclaimed: u16::try_from(state.unclaimed()).unwrap_or(u16::MAX),
            unread: u16::try_from(state.unread()).unwrap_or(u16::MAX),
            mails: state
                .mails
                .iter()
                .rev()
                .map(|mail| MailView {
                    id: mail.id,
                    title: mail.title.clone(),
                    body: mail.body.clone(),
                    sender: mail.sender.clone(),
                    sent_ms: mail.sent_ms,
                    read: mail.read,
                    claimed: mail.claimed,
                    rewards: mail.attachments.iter().map(MailRewardView::of).collect(),
                })
                .collect(),
        }
    }
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: MailboxAction,
    mail_id: u64,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let request = p::C2sMailboxRequest::create(
        b,
        &p::C2sMailboxRequestArgs {
            action: p::MailboxAction(action as u8),
            mail_id,
        },
    );
    (p::AnyC2s::C2sMailboxRequest, request.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let request = wrapper
        .msg_as_c2s_mailbox_request()
        .ok_or_else(|| anyhow!("missing C2sMailboxRequest"))?;
    let action = MailboxAction::from_u8(request.action().0)
        .ok_or_else(|| anyhow!("unknown mailbox action {}", request.action().0))?;
    Ok(C2sMsg::MailboxRequest {
        action,
        mail_id: request.mail_id(),
    })
}

/// Size-prefixed `S2cWrapper { S2cMailboxStatus }`.
pub fn status_frame(status: &MailboxStatus) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(1024);
    let mails: Vec<_> = status
        .mails
        .iter()
        .map(|mail| {
            let rewards: Vec<_> = mail
                .rewards
                .iter()
                .map(|reward| {
                    let name = b.create_string(&reward.name);
                    p::MailReward::create(
                        &mut b,
                        &p::MailRewardArgs {
                            kind: p::MailRewardKind(reward.kind as u8),
                            name: Some(name),
                            count: reward.count,
                        },
                    )
                })
                .collect();
            let rewards = b.create_vector(&rewards);
            let title = b.create_string(&mail.title);
            let body = b.create_string(&mail.body);
            let sender = b.create_string(&mail.sender);
            p::MailRow::create(
                &mut b,
                &p::MailRowArgs {
                    id: mail.id,
                    title: Some(title),
                    body: Some(body),
                    sender: Some(sender),
                    sent_ms: mail.sent_ms,
                    read: mail.read,
                    claimed: mail.claimed,
                    rewards: Some(rewards),
                },
            )
        })
        .collect();
    let mails = b.create_vector(&mails);
    let message = b.create_string(&status.message);
    let body = p::S2cMailboxStatus::create(
        &mut b,
        &p::S2cMailboxStatusArgs {
            result: p::MailboxResult(status.result as u8),
            message: Some(message),
            unclaimed: status.unclaimed,
            unread: status.unread,
            mails: Some(mails),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMailboxStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a size-prefixed `S2cMailboxStatus` (send-boundary localization,
/// tests and tools; clients use their own wire crate). `None` for any other
/// or unverifiable frame.
pub fn decode_status_frame(frame: &[u8]) -> Option<MailboxStatus> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let status = wrapper.msg_as_s2c_mailbox_status()?;
    let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
    Some(MailboxStatus {
        result: MailboxResult::from_u8(status.result().0),
        message: text(status.message()),
        unclaimed: status.unclaimed(),
        unread: status.unread(),
        mails: status
            .mails()
            .map(|mails| {
                mails
                    .iter()
                    .map(|mail| MailView {
                        id: mail.id(),
                        title: text(mail.title()),
                        body: text(mail.body()),
                        sender: text(mail.sender()),
                        sent_ms: mail.sent_ms(),
                        read: mail.read(),
                        claimed: mail.claimed(),
                        rewards: mail
                            .rewards()
                            .map(|rewards| {
                                rewards
                                    .iter()
                                    .map(|reward| MailRewardView {
                                        kind: MailRewardKind::from_u8(reward.kind().0),
                                        name: text(reward.name()),
                                        count: reward.count(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}
