//! Server → Client FlatBuffers decoding facade.

mod social_economy;
mod world_combat;

use super::enum_maps::*;
use anyhow::{anyhow, bail, Result};

/// Decode an `S2cMsg` from a size-prefixed `S2cWrapper` blob (used by the test client).
pub fn decode_s2c(buf: &[u8]) -> Result<S2cMsg> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(buf)
        .map_err(|e| anyhow!("S2cWrapper decode: {e:?}"))?;

    match wrapper.msg_type() {
        AnyS2c::S2cLoginOk
        | AnyS2c::S2cLoginFail
        | AnyS2c::S2cEnterMap
        | AnyS2c::S2cMapPkMode
        | AnyS2c::S2cStateUpdate
        | AnyS2c::S2cMoveResult
        | AnyS2c::S2cMoveAck
        | AnyS2c::S2cChat
        | AnyS2c::S2cLevelUp
        | AnyS2c::S2cNpcDied
        | AnyS2c::S2cKick
        | AnyS2c::S2cNpcUpdate
        | AnyS2c::S2cNpcSpawned
        | AnyS2c::S2cNpcVisibility
        | AnyS2c::S2cNpcChanged
        | AnyS2c::S2cNpcDespawned
        | AnyS2c::S2cPlayerRun
        | AnyS2c::S2cPlayerJump
        | AnyS2c::S2cStageCleared
        | AnyS2c::S2cPlayerStand
        | AnyS2c::S2cEntityMovement
        | AnyS2c::S2cActorMotionPlan
        | AnyS2c::S2cActorRunReaffirmed
        | AnyS2c::S2cActorMotionStopped
        | AnyS2c::S2cPlayerSit
        | AnyS2c::S2cActionResult
        | AnyS2c::S2cSkillPresentation
        | AnyS2c::S2cScreenFade
        | AnyS2c::S2cMapPresentation
        | AnyS2c::S2cVisibleTaskLogDeleted
        | AnyS2c::S2cTaskPanel
        | AnyS2c::S2cPlayerRenamed
        | AnyS2c::S2cFloorItem
        | AnyS2c::S2cAttrUpdate
        | AnyS2c::S2cInventory
        | AnyS2c::S2cEquipmentUpgradePreview
        | AnyS2c::S2cEquipmentUpgradeResult
        | AnyS2c::S2cEquipmentRefineState
        | AnyS2c::S2cEquipmentInlayState
        | AnyS2c::S2cEquipmentRecycleState
        | AnyS2c::S2cMountAppearance
        | AnyS2c::S2cSkillList => world_combat::decode_s2c(wrapper),
        AnyS2c::S2cDialogueNode
        | AnyS2c::S2cTaskSnapshot
        | AnyS2c::S2cVendingView
        | AnyS2c::S2cVendingResult
        | AnyS2c::S2cVendingWords
        | AnyS2c::S2cTradeInvitation
        | AnyS2c::S2cTradeState
        | AnyS2c::S2cCraftResult
        | AnyS2c::S2cGoldUpdate
        | AnyS2c::S2cShopList
        | AnyS2c::S2cShopResult
        | AnyS2c::S2cTeamUpdate
        | AnyS2c::S2cTeamInvitation
        | AnyS2c::S2cTeamApplication
        | AnyS2c::S2cPlayerHit
        | AnyS2c::S2cQuestResult
        | AnyS2c::S2cFriendList
        | AnyS2c::S2cFriendProfile
        | AnyS2c::S2cFriendInvitation
        | AnyS2c::S2cFriendRelations
        | AnyS2c::S2cDuelResult
        | AnyS2c::S2cPkUpdate
        | AnyS2c::S2cGuildInfo
        | AnyS2c::S2cGuildUpdate
        | AnyS2c::S2cGuildMemberDelta
        | AnyS2c::S2cGuildNoticeDelta
        | AnyS2c::S2cGuildInvitation
        | AnyS2c::S2cGuildApplication
        | AnyS2c::S2cGuildCommandResult
        | AnyS2c::S2cMarryResult
        | AnyS2c::S2cAscendResult
        | AnyS2c::S2cTopTen
        | AnyS2c::S2cCreateCharResult
        | AnyS2c::S2cDeleteCharResult
        | AnyS2c::S2cDiagnosticLogRequest
        | AnyS2c::S2cSelectCharFail
        | AnyS2c::S2cAssistantSnapshot
        | AnyS2c::S2cAssistantStateChanged
        | AnyS2c::S2cAssistantControlResult
        | AnyS2c::S2cAssistantConfigChanged => social_economy::decode_s2c(wrapper),
        _ => bail!("unknown S2C msg_type {:?}", wrapper.msg_type()),
    }
}

// ── fbs-client-only frames ───────────────────────────────────────────────────
// The fbs client (xlqy-bevy) consumes initial/resync snapshots, static catalogues,
// heartbeat, and latency pong frames from the FlatBuffers wrapper.
// S2cMsg-oriented consumers should skip these fbs-only frames.

/// True if `buf` is a size-prefixed `S2cWrapper` carrying an fbs-client-only frame
/// (`S2cWorldSnapshot` initial/resync baseline, `S2cCatalogue` static defs, or
/// `S2cHeartbeat` liveness, `S2cPong` latency echo, a `player_log.fbs`
/// 日志 page/append, a `welfare.fbs` 福利 status, a `mailbox.fbs` 邮箱 status,
/// an `afk.fbs` 挂机 status, or an
/// `npc_task_mark.fbs` NPC mark list). S2cMsg-oriented
/// consumers should SKIP such frames.
pub fn is_world_snapshot_frame(buf: &[u8]) -> bool {
    flatbuffers::size_prefixed_root::<S2cWrapper>(buf)
        .map(|w| {
            matches!(
                w.msg_type(),
                AnyS2c::S2cWorldSnapshot
                    | AnyS2c::S2cCatalogue
                    | AnyS2c::S2cHeartbeat
                    | AnyS2c::S2cPong
                    | AnyS2c::S2cResumeToken
                    | AnyS2c::S2cPlayerLogPage
                    | AnyS2c::S2cPlayerLogAppend
                    | AnyS2c::S2cWelfareStatus
                    | AnyS2c::S2cMailboxStatus
                    | AnyS2c::S2cV3State
                    | AnyS2c::S2cAfkStatus
                    | AnyS2c::S2cNpcTaskMarks
            )
        })
        .unwrap_or(false)
}
