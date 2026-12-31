//! System lines for shop, trade and stall result reasons (SHOP-04/05).

use crate::S2cKind;
use xlqy_core::WorldSnapshot;

/// Shop, trade and stall refusals carry the reason the source client showed
/// as a system line (Shop.cpp, ItemShop.cpp, Trade.cpp, SaleItem.cpp,
/// BuyItem.cpp and the GameServer `SendMsgToSpc` texts). Successful results
/// carry an empty reason.
pub(crate) fn record_result_reason(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    use xlqy_core::action_feedback::record_local_rejection;
    match event {
        S2cKind::ShopResult(result) if !result.reason.is_empty() => {
            record_local_rejection(world, &result.reason)
        }
        S2cKind::VendingResult(result) if !result.reason.is_empty() => {
            record_local_rejection(world, &result.reason)
        }
        // Guild refusals are GameServer `SendMsgToSpc` lines in the system
        // log (Menpai.cpp shows no result inside the window).
        S2cKind::GuildCommandResult(result) if !result.ok && !result.reason.is_empty() => {
            record_local_rejection(world, &result.reason)
        }
        // SaleItem.cpp:261-263 RecvBuySaleItem: the seller's 「%s购买了%d个%s」.
        S2cKind::VendingResult(result)
            if result.ok
                && result.command == xlqy_core::VendingCommand::Buy
                && !result.buyer_name.is_empty() =>
        {
            let buyer = &result.buyer_name;
            let quantity = result.quantity;
            let item = xlqy_core::i18n::display_name(&result.item_name);
            let text = xlqy_core::tr!(fmt "{buyer}购买了{quantity}个{item}");
            xlqy_core::action_feedback::push_system_line(world, text);
            true
        }
        S2cKind::TradeState(trade) => match trade.reason.as_str() {
            // Transitions, not refusals. `invitation-declined` is the
            // decliner's own echo: only the requester sees a line.
            "" | "accepted" | "committing" | "completed" | "cancelled" | "invitation-declined" => {
                false
            }
            // GameServer GameMain.cpp:11697-11699 RefuseTrade.
            "declined" => {
                let partner = &trade.former_partner;
                let text = xlqy_core::tr!(fmt "{partner}拒绝与你交易");
                record_local_rejection(world, &text)
            }
            reason => record_local_rejection(world, reason),
        },
        _ => false,
    }
}
