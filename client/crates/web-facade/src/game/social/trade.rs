//! 交易 commands: request a nearby player, answer an invitation, offer bag
//! items and gold, 锁定 / 交易 / 取消 (`TradeIntent` through the shared app
//! conversion).

use xlqy_app::ClientCommand;
use xlqy_core::{nearby_players, ServerAction, TradeIntent};

use super::TradeAction;
use crate::WebClient;

/// Source `m_TradeItem` offer slots.
pub const TRADE_SLOTS: u8 = 24;

impl WebClient {
    pub(super) fn trade_command(&self, action: TradeAction) -> Result<ClientCommand, String> {
        let world = self.world().ok_or(xlqy_core::tr!("尚未进入游戏"))?;
        let intent = match action {
            TradeAction::Request { player } => {
                let target = nearby_players(world)
                    .into_iter()
                    .nth(player as usize)
                    .ok_or(xlqy_core::tr!("附近没有这名玩家"))?;
                return Ok(ClientCommand::TradeRequest {
                    target_id: target.id,
                });
            }
            TradeAction::Decision { requester, accept } => {
                world
                    .pending_trade_invitations
                    .iter()
                    .find(|open| open.requester_name == requester)
                    .ok_or(xlqy_core::tr!("没有待处理的交易请求"))?;
                return Ok(ClientCommand::TradeInvitationDecision {
                    partner_name: requester,
                    accept,
                });
            }
            TradeAction::OfferItem { bag_slot } => {
                if world.trade.partner.is_empty() {
                    return Err("没有正在进行的交易".into());
                }
                let offer_slot = (0..TRADE_SLOTS)
                    .find(|slot| {
                        !world
                            .trade
                            .mine
                            .items
                            .iter()
                            .any(|item| item.i == i64::from(*slot) && !item.name.is_empty())
                    })
                    .ok_or(xlqy_core::tr!("交易栏已满"))?;
                TradeIntent::AddItem {
                    bag_slot: u16::try_from(bag_slot).map_err(|_| xlqy_core::tr!("无效的格子"))?,
                    offer_slot,
                }
            }
            TradeAction::RemoveItem { offer_slot } => TradeIntent::RemoveItem {
                offer_slot: u8::try_from(offer_slot).map_err(|_| xlqy_core::tr!("无效的格子"))?,
            },
            TradeAction::Gold { gold } => TradeIntent::SetGold { gold },
            TradeAction::Lock => TradeIntent::Lock,
            TradeAction::Unlock => TradeIntent::Unlock,
            TradeAction::Confirm => TradeIntent::Confirm,
            TradeAction::Cancel => TradeIntent::Cancel,
        };
        ClientCommand::try_from(ServerAction::Trade(intent))
            .map_err(|_| xlqy_core::tr!("无法执行这个操作").to_owned())
    }
}
