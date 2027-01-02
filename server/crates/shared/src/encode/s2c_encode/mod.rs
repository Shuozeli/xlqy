//! Server → Client FlatBuffers encoding facade.

mod inventory_economy;
mod social_task;
mod world_combat;

use super::enum_maps::*;
use flatbuffers::FlatBufferBuilder;

/// Encode an `S2cMsg` as a size-prefixed `S2cWrapper` FlatBuffers blob.
pub fn encode_s2c(msg: &S2cMsg) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(512);
    build_s2c_into(&mut fbb, msg);
    fbb.finished_data().to_vec()
}

fn build_s2c_into(fbb: &mut FlatBufferBuilder, msg: &S2cMsg) {
    let (msg_type, union_val) = match msg {
        S2cMsg::LoginOk { .. }
        | S2cMsg::LoginFail { .. }
        | S2cMsg::EnterMap { .. }
        | S2cMsg::MapPkMode { .. }
        | S2cMsg::StateUpdate { .. }
        | S2cMsg::MoveResult { .. }
        | S2cMsg::MoveAck { .. }
        | S2cMsg::AttrUpdate { .. }
        | S2cMsg::NpcUpdate { .. }
        | S2cMsg::NpcDied { .. }
        | S2cMsg::NpcSpawned { .. }
        | S2cMsg::NpcVisibility { .. }
        | S2cMsg::NpcChanged { .. }
        | S2cMsg::NpcDespawned { .. }
        | S2cMsg::PlayerRun { .. }
        | S2cMsg::PlayerJump { .. }
        | S2cMsg::StageCleared { .. }
        | S2cMsg::PlayerStand { .. }
        | S2cMsg::EntityMovement { .. }
        | S2cMsg::ActorMotionPlan { .. }
        | S2cMsg::ActorRunReaffirmed { .. }
        | S2cMsg::ActorMotionStopped { .. }
        | S2cMsg::PlayerSit { .. }
        | S2cMsg::ActionResult { .. }
        | S2cMsg::SkillPresentation { .. }
        | S2cMsg::ScreenFade { .. }
        | S2cMsg::MapPresentation { .. }
        | S2cMsg::Kick { .. }
        | S2cMsg::PkUpdate { .. }
        | S2cMsg::PlayerHit { .. }
        | S2cMsg::CreateCharResult { .. }
        | S2cMsg::DeleteCharResult { .. }
        | S2cMsg::DiagnosticLogRequest { .. }
        | S2cMsg::SelectCharFail { .. }
        | S2cMsg::DuelResult { .. }
        | S2cMsg::LevelUp { .. }
        | S2cMsg::PlayerRenamed { .. }
        | S2cMsg::SkillList { .. } => {
            world_combat::build_s2c(fbb, msg)
        }
        S2cMsg::Inventory { .. }
        | S2cMsg::MountAppearance { .. }
        | S2cMsg::EquipmentUpgradePreview(..)
        | S2cMsg::EquipmentUpgradeResult(..)
        | S2cMsg::EquipmentRefineState(..)
        | S2cMsg::EquipmentInlayState(..)
        | S2cMsg::EquipmentRecycleState(..)
        | S2cMsg::GoldUpdate { .. }
        | S2cMsg::FloorItem { .. }
        | S2cMsg::ShopList { .. }
        | S2cMsg::ShopResult { .. }
        | S2cMsg::VendingView { .. }
        | S2cMsg::VendingResult { .. }
        | S2cMsg::VendingWords { .. }
        | S2cMsg::TradeInvitation { .. }
        | S2cMsg::TradeState { .. }
        | S2cMsg::CraftResult { .. }
        | S2cMsg::AssistantSnapshot { .. }
        | S2cMsg::AssistantStateChanged { .. }
        | S2cMsg::AssistantControlResult { .. }
        | S2cMsg::AssistantConfigChanged { .. } => {
            inventory_economy::build_s2c(fbb, msg)
        }
        S2cMsg::VisibleTaskLogDeleted { .. }
        | S2cMsg::TaskPanel { .. }
        | S2cMsg::Chat { .. }
        | S2cMsg::ChatShown { .. }
        | S2cMsg::ItemReceived { .. }
        | S2cMsg::SystemLine { .. }
        | S2cMsg::DialogueNode { .. }
        | S2cMsg::TaskSnapshot { .. }
        | S2cMsg::TeamUpdate { .. }
        | S2cMsg::TeamInvitation { .. }
        | S2cMsg::TeamApplication { .. }
        | S2cMsg::QuestResult { .. }
        | S2cMsg::FriendList { .. }
        | S2cMsg::FriendProfile { .. }
        | S2cMsg::FriendInvitation { .. }
        | S2cMsg::FriendRelations { .. }
        | S2cMsg::GuildInfo { .. }
        | S2cMsg::GuildUpdate { .. }
        | S2cMsg::GuildMemberDelta { .. }
        | S2cMsg::GuildNoticeDelta { .. }
        | S2cMsg::GuildInvitation { .. }
        | S2cMsg::GuildApplication { .. }
        | S2cMsg::GuildCommandResult { .. }
        | S2cMsg::MarryResult { .. }
        | S2cMsg::AscendResult { .. }
        | S2cMsg::TopTen { .. } => {
            social_task::build_s2c(fbb, msg)
        }
    };
    let wrapper = S2cWrapper::create(
        fbb,
        &S2cWrapperArgs {
            msg_type,
            msg: Some(union_val),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);
}
