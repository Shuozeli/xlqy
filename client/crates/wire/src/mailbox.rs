//! `mailbox.fbs` ⇄ `xlqy_core::mailbox`: 邮箱 requests out, complete status
//! frames in. The status frame is outside `S2cKind` (`decode_s2c` reports it
//! as `Other`), so clients without a mailbox view ignore it.

use xlqy_core::mailbox::{MailReward, MailRow, MailboxAction, MailboxStatus};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is a 邮箱 status frame.
pub fn is_mailbox_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cMailboxStatus.0
}

/// Size-prefixed `C2sWrapper { C2sMailboxRequest }`.
pub fn encode_mailbox_request(action: &MailboxAction) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(48);
    let body = p::C2sMailboxRequest::create(
        &mut b,
        &p::C2sMailboxRequestArgs {
            action: p::MailboxAction(action.wire_value()),
            mail_id: action.mail_id(),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sMailboxRequest,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

/// Decode a size-prefixed `S2cMailboxStatus`; `None` for anything else or a
/// frame that fails verification.
pub fn decode_mailbox_frame(frame: &[u8]) -> Option<MailboxStatus> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let s = w.msg_as_s2c_mailbox_status()?;
    Some(MailboxStatus {
        result: s.result().0,
        message: text(s.message()),
        unclaimed: s.unclaimed(),
        unread: s.unread(),
        mails: s
            .mails()
            .map(|mails| {
                mails
                    .iter()
                    .map(|mail| MailRow {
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
                                    .map(|reward| MailReward {
                                        kind: reward.kind().0,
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

#[cfg(test)]
#[path = "mailbox_tests.rs"]
mod tests;
