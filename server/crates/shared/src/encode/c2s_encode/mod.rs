//! Client → Server FlatBuffers encoding facade.

mod gameplay;
mod social_economy;

use super::enum_maps::*;
use flatbuffers::FlatBufferBuilder;

/// Encode a `C2sMsg` as a size-prefixed `C2sWrapper` blob (used by the test client).
pub fn encode_c2s(msg: &C2sMsg) -> Vec<u8> {
    encode_c2s_with_catalogue_hash(msg, 0)
}

/// [`encode_c2s`] with the appended `catalogue_hash` of a login, register,
/// resume or set-locale message (0 = no catalogue asset, the field is then
/// absent exactly as from an older client); other messages ignore it.
pub fn encode_c2s_with_catalogue_hash(msg: &C2sMsg, catalogue_hash: u64) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(256);
    build_c2s_into(&mut fbb, msg, catalogue_hash);
    fbb.finished_data().to_vec()
}

fn build_c2s_into(fbb: &mut FlatBufferBuilder, msg: &C2sMsg, catalogue_hash: u64) {
    let (msg_type, union_val) = match msg {
        C2sMsg::Login { .. }
        | C2sMsg::Register { .. }
        | C2sMsg::SelectChar { .. }
        | C2sMsg::MapRequest { .. }
        | C2sMsg::PathRequest { .. }
        | C2sMsg::Move { .. }
        | C2sMsg::MoveCommand { .. }
        | C2sMsg::Run { .. }
        | C2sMsg::Stand { .. }
        | C2sMsg::Sit
        | C2sMsg::SetMount { .. }
        | C2sMsg::CompanionAttack { .. }
        | C2sMsg::CompanionMove { .. }
        | C2sMsg::CombatObject { .. }
        | C2sMsg::EquipmentUpgrade { .. }
        | C2sMsg::EquipmentRefine { .. }
        | C2sMsg::EquipmentInlay { .. }
        | C2sMsg::EquipmentRecycle { .. }
        | C2sMsg::Ping { .. }
        | C2sMsg::Resume { .. }
        | C2sMsg::RevokeResume { .. }
        | C2sMsg::PlayerLogRequest { .. }
        | C2sMsg::WelfareRequest { .. }
        | C2sMsg::AfkRequest { .. }
        | C2sMsg::MailboxRequest { .. }
        | C2sMsg::Feedback { .. }
        | C2sMsg::V3Action { .. }
        | C2sMsg::SetLocale { .. }
        | C2sMsg::Jump { .. }
        | C2sMsg::Attack { .. }
        | C2sMsg::ForcedAttack { .. }
        | C2sMsg::DebugActorBars { .. }
        | C2sMsg::DebugSkillFixture { .. }
        | C2sMsg::AssistantSnapshotRequest { .. }
        | C2sMsg::AssistantStatisticsRefresh { .. }
        | C2sMsg::AssistantStatisticsClear { .. }
        | C2sMsg::AssistantStatisticsImport { .. }
        | C2sMsg::AssistantStart { .. }
        | C2sMsg::AssistantStop { .. }
        | C2sMsg::AssistantUpdateConfig { .. }
        | C2sMsg::AssistantExchange { .. }
        | C2sMsg::TalkToNpc { .. }
        | C2sMsg::ResourceAction { .. }
        | C2sMsg::QuestAction { .. }
        | C2sMsg::DialogueResponse { .. }
        | C2sMsg::ScreenFadeComplete { .. }
        | C2sMsg::TaskCommand { .. }
        | C2sMsg::QuestionCommand { .. }
        | C2sMsg::AllocStat { .. }
        | C2sMsg::UsePortal { .. }
        | C2sMsg::SetPortrait { .. }
        | C2sMsg::SetPkMode { .. }
        | C2sMsg::Revive { .. }
        | C2sMsg::UseSkill { .. }
        | C2sMsg::SkillCommand { .. }
        | C2sMsg::Quit
        | C2sMsg::CreateChar { .. }
        | C2sMsg::DeleteChar { .. } => {
            gameplay::build_c2s(fbb, msg, catalogue_hash)
        }
        C2sMsg::Chat { .. }
        | C2sMsg::Pickup { .. }
        | C2sMsg::Equip { .. }
        | C2sMsg::Unequip { .. }
        | C2sMsg::UseItem { .. }
        | C2sMsg::UseItemMany { .. }
        | C2sMsg::DropItem { .. }
        | C2sMsg::Craft { .. }
        | C2sMsg::CraftPrompt { .. }
        | C2sMsg::OpenShop { .. }
        | C2sMsg::BuyItem { .. }
        | C2sMsg::SellItem { .. }
        | C2sMsg::TransferStoreGold { .. }
        | C2sMsg::DiscardGold { .. }
        | C2sMsg::ItemService { .. }
        | C2sMsg::ItemCommand { .. }
        | C2sMsg::VendingCommand { .. }
        | C2sMsg::BuyVendingItem { .. }
        | C2sMsg::TradeCommand { .. }
        | C2sMsg::MoveItem { .. }
        | C2sMsg::SortBag
        | C2sMsg::StoreBatch { .. }
        | C2sMsg::SplitItem { .. }
        | C2sMsg::TeamInvite { .. }
        | C2sMsg::TeamAccept { .. }
        | C2sMsg::TeamLeave
        | C2sMsg::TeamKick { .. }
        | C2sMsg::TeamControl { .. }
        | C2sMsg::FriendAdd { .. }
        | C2sMsg::FriendRemove { .. }
        | C2sMsg::FriendInspect { .. }
        | C2sMsg::FriendDecision { .. }
        | C2sMsg::FriendRelationSet { .. }
        | C2sMsg::Duel { .. }
        | C2sMsg::GuildInspect { .. }
        | C2sMsg::GuildCreate { .. }
        | C2sMsg::GuildApply { .. }
        | C2sMsg::GuildApplicationDecision { .. }
        | C2sMsg::GuildInvite { .. }
        | C2sMsg::GuildInvitationDecision { .. }
        | C2sMsg::GuildPublishNotice { .. }
        | C2sMsg::GuildDeleteNotice { .. }
        | C2sMsg::GuildAssignRank { .. }
        | C2sMsg::GuildAssignTitle { .. }
        | C2sMsg::GuildLeave { .. }
        | C2sMsg::GuildKick { .. }
        | C2sMsg::GuildTransferMaster { .. }
        | C2sMsg::GuildDissolve { .. }
        | C2sMsg::GuildDonate { .. }
        | C2sMsg::Marry { .. }
        | C2sMsg::MarryAccept { .. }
        | C2sMsg::Divorce
        | C2sMsg::Ascend { .. }
        | C2sMsg::TopTenRequest { .. } => {
            social_economy::build_c2s(fbb, msg)
        }
    };
    let wrapper = C2sWrapper::create(
        fbb,
        &C2sWrapperArgs {
            msg_type,
            msg: Some(union_val),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);
}
