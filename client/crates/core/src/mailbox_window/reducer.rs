use super::MailboxEvent;
use crate::mailbox::MailboxAction;
use crate::welfare::WelfareAction;
use crate::{ServerAction, UiModel, WindowId};

/// The page of the 活动大使 with the input for a 礼包码.
const GIFT_CODE_PAGE: &str = "gift_code";

/// `window` was just toggled or opened: an open 邮箱 starts with a fresh
/// status request and no stale result line.
pub(crate) fn opened(model: &mut UiModel, window: WindowId, out: &mut Vec<ServerAction>) {
    if window == WindowId::Mailbox && model.is_open(WindowId::Mailbox) {
        model.mailbox.notice.clear();
        out.push(ServerAction::Mailbox(MailboxAction::Status));
    }
}

pub(crate) fn reduce_event(model: &mut UiModel, event: MailboxEvent) -> Vec<ServerAction> {
    let open = model.is_open(WindowId::Mailbox);
    let state = &mut model.mailbox;
    let request = match event {
        MailboxEvent::Status(status) => {
            state.apply(*status);
            None
        }
        MailboxEvent::Select(id) if open => state.select(id),
        MailboxEvent::Claim(id) if open => state
            .mail(id)
            .is_some_and(|mail| mail.claimable())
            .then_some(MailboxAction::Claim(id)),
        MailboxEvent::ClaimAll if open => Some(MailboxAction::ClaimAll),
        MailboxEvent::DeleteRead if open => Some(MailboxAction::DeleteRead),
        MailboxEvent::GiftCode if open => {
            let page = WelfareAction::OpenAmbassador(GIFT_CODE_PAGE.into());
            return vec![ServerAction::Welfare(page)];
        }
        MailboxEvent::Page(page) => {
            state.set_page(page);
            None
        }
        MailboxEvent::Reset => {
            *state = Default::default();
            model.win_mut(WindowId::Mailbox).set_open(false);
            model.z_order.retain(|id| *id != WindowId::Mailbox);
            None
        }
        MailboxEvent::Select(_)
        | MailboxEvent::Claim(_)
        | MailboxEvent::ClaimAll
        | MailboxEvent::DeleteRead
        | MailboxEvent::GiftCode => None,
    };
    request.map(ServerAction::Mailbox).into_iter().collect()
}
