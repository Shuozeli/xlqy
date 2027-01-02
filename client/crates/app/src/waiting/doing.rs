//! What the notice says while a command waits for the server.

use xlqy_core::afk::AfkAction;
use xlqy_core::assistant::basic::ExchangeCommand;
use xlqy_core::equipment_inlay::EquipmentInlayRequest;
use xlqy_core::equipment_recycle::EquipmentRecycleRequest;
use xlqy_core::equipment_refine::EquipmentRefineRequest;
use xlqy_core::equipment_upgrade::EquipmentUpgradeRequest;
use xlqy_core::mailbox::MailboxAction;
use xlqy_core::tr;
use xlqy_core::v3_ui::V3ActionRequest;
use xlqy_core::welfare::WelfareAction;
use xlqy_core::{ShopItemService, VendingCommand};

use crate::command::{ClientCommand, DialogueResponseKind, TeamCommand};

/// The text for a click in a window whose result only the server knows.
/// `None`: the client asks by itself, the window has a text of its own, or
/// the command belongs to the world and not to a window.
pub fn doing(command: &ClientCommand) -> Option<&'static str> {
    use ClientCommand as C;
    Some(match command {
        C::Mailbox(MailboxAction::Claim(_) | MailboxAction::ClaimAll) => tr!("正在领取…"),
        C::Mailbox(MailboxAction::DeleteRead) => tr!("正在删除…"),
        C::Welfare(WelfareAction::Status) => return None,
        C::Welfare(WelfareAction::OpenAmbassador(_)) => tr!("正在打开…"),
        C::Welfare(_) => tr!("正在领取…"),
        C::OpenShop { .. } | C::OpenCashShopMenu => tr!("正在打开…"),
        C::BuyItem { .. } | C::BuyVendingItem { .. } => tr!("正在购买…"),
        C::SellItem { .. } => tr!("正在出售…"),
        C::ItemService {
            service: ShopItemService::Repair,
            ..
        } => tr!("正在修理…"),
        C::StoreBatch { .. } | C::MoveItem { .. } | C::MoveBagItem { .. } | C::SplitItem { .. } => {
            tr!("正在移动…")
        }
        C::TransferStoreGold { .. } => tr!("正在存取…"),
        C::SortBag => tr!("正在整理…"),
        C::Equip { .. } | C::Unequip { .. } => tr!("正在更换装备…"),
        C::Craft { .. } => tr!("正在制作…"),
        C::Vending { command, .. } => vending(*command)?,
        // 用户资料 says by itself that it waits (`player_sheet`).
        C::FriendInspect { .. }
        | C::Team(
            TeamCommand::InspectAttributes { .. }
            | TeamCommand::InspectCoordinates { .. }
            | TeamCommand::InspectEquipment { .. },
        ) => return None,
        C::Team(_) => tr!("正在处理…"),
        C::GuildInspect { .. } => tr!("正在读取…"),
        C::EquipmentUpgrade(request) => match request {
            EquipmentUpgradeRequest::Confirm { .. } => tr!("正在处理…"),
            EquipmentUpgradeRequest::Preview { .. } | EquipmentUpgradeRequest::Close => return None,
        },
        C::EquipmentRefine(request) => match request {
            EquipmentRefineRequest::Roll { .. }
            | EquipmentRefineRequest::Keep
            | EquipmentRefineRequest::Discard => tr!("正在处理…"),
            EquipmentRefineRequest::Preview { .. } | EquipmentRefineRequest::Close => return None,
        },
        C::EquipmentInlay(request) => match request {
            EquipmentInlayRequest::Inlay { .. } => tr!("正在处理…"),
            EquipmentInlayRequest::Preview | EquipmentInlayRequest::Close => return None,
        },
        C::EquipmentRecycle(request) => match request {
            EquipmentRecycleRequest::Recycle { .. } | EquipmentRecycleRequest::Decompose { .. } => {
                tr!("正在回收…")
            }
            EquipmentRecycleRequest::SetAuto { .. } => tr!("正在保存…"),
            EquipmentRecycleRequest::Preview { .. } | EquipmentRecycleRequest::Close => return None,
        },
        C::V3(action) => v3(action)?,
        C::Afk(request) => match request.action {
            AfkAction::Status => return None,
            AfkAction::SetOffline => tr!("正在保存…"),
            AfkAction::PickDailyReward => tr!("正在领取…"),
            AfkAction::SellMaterial => tr!("正在出售…"),
            AfkAction::ChooseDaily | AfkAction::DropDaily | AfkAction::DeliverDaily => tr!("正在处理…"),
        },
        C::AssistantLearning(_) => tr!("正在学习…"),
        C::AssistantExchange(ExchangeCommand::Start(_)) => tr!("正在开始…"),
        C::AssistantExchange(ExchangeCommand::Stop) => tr!("正在停止…"),
        C::DialogueResponse { kind, .. } => match kind {
            DialogueResponseKind::Choose | DialogueResponseKind::SubmitInput => tr!("正在处理…"),
            _ => return None,
        },
        C::CraftPrompt { .. }
        | C::ItemCommand { .. }
        | C::DropItem { .. }
        | C::UseBagItem { .. }
        | C::UseBagItems { .. }
        | C::UpgradeSkill { .. }
        | C::AllocateStat { .. }
        | C::SetPortrait { .. }
        | C::TaskCommand { .. }
        | C::Trade { .. }
        | C::TradeRequest { .. }
        | C::TradeInvitationDecision { .. }
        | C::FriendAdd { .. }
        | C::FriendRemove { .. }
        | C::FriendInvitationDecision { .. }
        | C::FriendRelationSet { .. }
        | C::GuildCreate { .. }
        | C::GuildApply { .. }
        | C::GuildApplicationDecision { .. }
        | C::GuildInvite { .. }
        | C::GuildInvitationDecision { .. }
        | C::GuildPublishNotice { .. }
        | C::GuildDeleteNotice { .. }
        | C::GuildAssignRank { .. }
        | C::GuildAssignTitle { .. }
        | C::GuildKick { .. }
        | C::GuildLeave { .. }
        | C::GuildTransferMaster { .. }
        | C::GuildDissolve { .. }
        | C::GuildDonate { .. } => tr!("正在处理…"),
        C::Mailbox(MailboxAction::Status | MailboxAction::Read(_))
        | C::AssistantStatistics(_)
        | C::Companion(_)
        | C::RequestRanking(_)
        | C::RequestPlayerLog(_)
        | C::SetLocale(_)
        | C::Feedback(_)
        | C::SetMount { .. }
        | C::Sit
        | C::SetPkMode { .. }
        | C::Revive { .. }
        | C::Quit
        | C::Chat { .. }
        | C::UseQuickItem { .. }
        | C::AssignQuickSkill { .. }
        | C::ClearQuickSkill { .. }
        | C::Attack { .. }
        | C::ForcedAttack { .. }
        | C::Pickup { .. }
        | C::ResourceAction { .. }
        | C::UseSkill { .. }
        | C::TalkToNpc { .. } => return None,
    })
}

fn vending(command: VendingCommand) -> Option<&'static str> {
    Some(match command {
        VendingCommand::Unspecified => return None,
        VendingCommand::View | VendingCommand::ViewWords => tr!("正在打开…"),
        VendingCommand::Buy => tr!("正在购买…"),
        VendingCommand::PostWord => tr!("正在发送…"),
        VendingCommand::DeleteWord => tr!("正在删除…"),
        VendingCommand::SetAdvertisement
        | VendingCommand::Start
        | VendingCommand::Stop
        | VendingCommand::SetPrice => tr!("正在处理…"),
    })
}

fn v3(action: &V3ActionRequest) -> Option<&'static str> {
    use V3ActionRequest as A;
    Some(match action {
        A::Status => return None,
        A::GachaPull | A::GachaPull10 => tr!("正在抽奖…"),
        A::SecretRealmTravel(_) | A::TowerChallenge | A::LandScrollTravel(_) => tr!("正在传送…"),
        A::OneClickRecycle | A::RecycleSingleEquip(_) => tr!("正在回收…"),
        A::UpdateEquipFilter { .. } | A::UpdateEquipFilterRule(_) => tr!("正在保存…"),
        A::FilterPurify { .. } | A::AlchemyCraft { .. } => tr!("正在制作…"),
        A::ListEquipToStall(_) | A::ListStackToStall { .. } => tr!("正在上架…"),
        A::WearEquipment(_) => tr!("正在更换装备…"),
        A::RevertBody => tr!("正在解除变身…"),
        A::MaterialRepair(_) => tr!("正在修理…"),
        A::SummonV3Pet(_)
        | A::TempEnchant24h { .. }
        | A::TempEnchantOrdinary(_)
        | A::EquipTitle(_) => tr!("正在处理…"),
    })
}
