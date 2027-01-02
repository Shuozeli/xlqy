mod items_economy;
mod social_system;
mod world_combat;

use super::s2c_kind::S2cKind;
use crate::proto::wrapper::xlqy3::proto as p;

/// Decode ONE plain (already de-framed) s2c wrapper payload into an [`S2cKind`].
pub fn decode_s2c(payload: &[u8]) -> S2cKind {
    // server s2c payloads are size-prefixed (encode_s2c / encode_world_snapshot)
    let w = match flatbuffers::size_prefixed_root::<p::S2cWrapper>(payload) {
        Ok(wrapper) => wrapper,
        Err(error) => {
            let head = &payload[..payload.len().min(12)];
            return S2cKind::Invalid(format!(
                "len={} head={head:?} error={error:?}",
                payload.len()
            ));
        }
    };
    let message_kind = w.msg_type().0;
    match w.msg_type() {
        p::AnyS2c::S2cEnterMap
        | p::AnyS2c::S2cWorldSnapshot
        | p::AnyS2c::S2cHeartbeat
        | p::AnyS2c::S2cPong
        | p::AnyS2c::S2cMapPresentation
        | p::AnyS2c::S2cLevelUp
        | p::AnyS2c::S2cMapResource
        | p::AnyS2c::S2cPathResponse
        | p::AnyS2c::S2cStateUpdate
        | p::AnyS2c::S2cNpcVisibility
        | p::AnyS2c::S2cNpcSpawned
        | p::AnyS2c::S2cNpcChanged
        | p::AnyS2c::S2cNpcDespawned
        | p::AnyS2c::S2cNpcUpdate
        | p::AnyS2c::S2cNpcDied
        | p::AnyS2c::S2cPlayerRun
        | p::AnyS2c::S2cPlayerStand
        | p::AnyS2c::S2cPlayerJump
        | p::AnyS2c::S2cPlayerSit
        | p::AnyS2c::S2cMoveAck
        | p::AnyS2c::S2cEntityMovement
        | p::AnyS2c::S2cActorMotionPlan
        | p::AnyS2c::S2cActorRunReaffirmed
        | p::AnyS2c::S2cActorMotionStopped
        | p::AnyS2c::S2cActionResult
        | p::AnyS2c::S2cPlayerHit
        | p::AnyS2c::S2cSkillPresentation
        | p::AnyS2c::S2cMoveResult => {
            world_combat::decode(w, message_kind)
        }
        p::AnyS2c::S2cMountAppearance
        | p::AnyS2c::S2cInventory
        | p::AnyS2c::S2cCraftResult
        | p::AnyS2c::S2cGoldUpdate
        | p::AnyS2c::S2cFloorItem
        | p::AnyS2c::S2cShopList
        | p::AnyS2c::S2cShopResult
        | p::AnyS2c::S2cVendingView
        | p::AnyS2c::S2cVendingResult
        | p::AnyS2c::S2cEquipmentUpgradePreview
        | p::AnyS2c::S2cEquipmentUpgradeResult
        | p::AnyS2c::S2cEquipmentRefineState
        | p::AnyS2c::S2cEquipmentInlayState
        | p::AnyS2c::S2cEquipmentRecycleState
        | p::AnyS2c::S2cVendingWords
        | p::AnyS2c::S2cTradeInvitation
        | p::AnyS2c::S2cTradeState
        | p::AnyS2c::S2cAssistantSnapshot
        | p::AnyS2c::S2cAssistantStateChanged
        | p::AnyS2c::S2cAssistantControlResult
        | p::AnyS2c::S2cAssistantConfigChanged
        | p::AnyS2c::S2cAttrUpdate
        | p::AnyS2c::S2cCatalogue
        | p::AnyS2c::S2cSkillList => {
            items_economy::decode(w, message_kind)
        }
        p::AnyS2c::S2cLoginOk
        | p::AnyS2c::S2cKick
        | p::AnyS2c::S2cLoginFail
        | p::AnyS2c::S2cCreateCharResult
        | p::AnyS2c::S2cDeleteCharResult
        | p::AnyS2c::S2cSelectCharFail
        | p::AnyS2c::S2cDialogueNode
        | p::AnyS2c::S2cChat
        | p::AnyS2c::S2cTaskSnapshot
        | p::AnyS2c::S2cTaskPanel
        | p::AnyS2c::S2cTopTen
        | p::AnyS2c::S2cTeamUpdate
        | p::AnyS2c::S2cTeamInvitation
        | p::AnyS2c::S2cTeamApplication
        | p::AnyS2c::S2cFriendList
        | p::AnyS2c::S2cFriendProfile
        | p::AnyS2c::S2cFriendInvitation
        | p::AnyS2c::S2cFriendRelations
        | p::AnyS2c::S2cGuildInfo
        | p::AnyS2c::S2cGuildMemberDelta
        | p::AnyS2c::S2cGuildNoticeDelta
        | p::AnyS2c::S2cGuildInvitation
        | p::AnyS2c::S2cGuildApplication
        | p::AnyS2c::S2cGuildCommandResult
        | p::AnyS2c::S2cGuildUpdate
        | p::AnyS2c::S2cMapPkMode
        | p::AnyS2c::S2cPkUpdate
        | p::AnyS2c::S2cResourceError
        | p::AnyS2c::S2cScreenFade => {
            social_system::decode(w, message_kind)
        }
        _ => S2cKind::Other(message_kind),
    }
}
