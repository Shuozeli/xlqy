//! encode.rs — Typed FlatBuffers encode/decode using C2sWrapper / S2cWrapper unions.
//!
//! Every message is wrapped in the appropriate root table so the FlatBuffers
//! union discriminates types natively — no manual tag byte on the wire.
//!
//! NOTE: FlatBufferBuilder is single-threaded and needs `&mut` access.
//! Sub-table WIPOffsets must be created BEFORE the parent table builder is opened.
//! Use explicit for-loops with push() to collect offsets without iterator closures
//! sharing `&mut fbb`.

#![allow(clippy::too_many_arguments)]

use anyhow::{anyhow, bail, Result};
use flatbuffers::{FlatBufferBuilder, WIPOffset};

use crate::map_key::base_map_name as client_map_name;

use crate::models::{
    ActionKind as ModelActionKind, ActionResultKind as ModelActionResultKind,
    ActiveStatusEffect as ModelActiveStatusEffect, AscClass as ModelAscClass,
    AscPath as ModelAscPath, AssistantExchangeKind, BossKind as ModelBossKind, C2sMsg,
    CharBrief as ModelCharBrief, CraftPhase as ModelCraftPhase,
    DialogueChoice as ModelDialogueChoice, DialogueGlyph as ModelDialogueGlyph,
    DialogueNodeKind as ModelDialogueNodeKind, DialoguePage as ModelDialoguePage,
    DialoguePortraitKind as ModelDialoguePortraitKind,
    DialoguePresentation as ModelDialoguePresentation,
    DialogueResponseKind as ModelDialogueResponseKind, EntityInteraction as ModelEntityInteraction,
    EntityKind as ModelEntityKind, EntityMoveKind as ModelEntityMoveKind,
    EntityMovement as ModelEntityMovement, EntityState as ModelEntityState,
    FloorItemView as ModelFloorItem, Gender as ModelGender, GuildDecision as ModelGuildDecision,
    GuildMemberDeltaKind as ModelGuildMemberDeltaKind, GuildMemberView as ModelGuildMemberView,
    GuildNoticeDeltaKind as ModelGuildNoticeDeltaKind, GuildNoticeView as ModelGuildNoticeView,
    GuildOperation as ModelGuildOperation, GuildViewScope as ModelGuildViewScope,
    Inventory as ModelInventory, ItemCommand as ModelItemCommand,
    ItemContainer as ModelItemContainer, ItemService as ModelItemService,
    ItemSlot as ModelItemSlot, MapPresentationKind as ModelMapPresentationKind,
    MonsterGrade as ModelMonsterGrade, MoveAck as ModelMoveAck, MoveAckKind as ModelMoveAckKind,
    MoveCommand as ModelMoveCommand, MoveCommandKind as ModelMoveCommandKind,
    MoveInputKind as ModelMoveInputKind, MovePoint as ModelMovePoint,
    MoveRejectReason as ModelMoveRejectReason, NpcView as ModelNpcView,
    QuestionCommandKind as ModelQuestionCommandKind, S2cMsg, ShopCurrency as ModelShopCurrency,
    ShopItemView as ModelShopItemView, ShopKind as ModelShopKind,
    SkillCommandKind as ModelSkillCommandKind, SkillEntry as ModelSkillEntry,
    SkillPresentationKind as ModelSkillPresentationKind, SystemLineKind,
    TaskCommandKind as ModelTaskCommandKind, TaskLifecycleRecord as ModelTaskLifecycleRecord,
    TaskLifecycleStatus as ModelTaskLifecycleStatus, TaskObjectiveKind as ModelTaskObjectiveKind,
    TaskObjectiveRecord as ModelTaskObjectiveRecord, TaskPanelKind as ModelTaskPanelKind,
    TaskPresentationTimer as ModelTaskPresentationTimer, TeamControlKind as ModelTeamControlKind,
    TeamInspection as ModelTeamInspection, TeamInspectionKind as ModelTeamInspectionKind,
    TeamMember as ModelTeamMember, TopTenRow as ModelTopTenRow, TradeCommand as ModelTradeCommand,
    TradeOfferItem as ModelTradeOfferItem, VendingCommand as ModelVendingCommand,
    VendingListing as ModelVendingListing, VendingWord as ModelVendingWord,
};
use crate::proto::wrapper::xlqy3::proto as assistant_gen;
use crate::proto::wrapper::xlqy3::proto::SystemKind;
use crate::wu_xing::WuXing as RustWuXing;

// ── Generated type aliases ─────────────────────────────────────────────────────

use crate::proto::wrapper::xlqy3::proto::{
    // Enums
    ActionKind as GenActionKind,
    ActionResult as GenActionResult,
    ActiveStatusEffect as GenActiveStatusEffect,
    ActiveStatusEffectArgs as GenActiveStatusEffectArgs,
    AscensionClass as GenAscensionClass,
    BossKind as GenBossKind,
    C2sAllocStat,
    C2sAllocStatArgs,
    C2sAscend,
    C2sAscendArgs,
    C2sAttack,
    C2sAttackArgs,
    C2sBuyItem,
    C2sBuyItemArgs,
    C2sBuyVendingItem,
    C2sBuyVendingItemArgs,
    C2sChat,
    C2sChatArgs,
    C2sCraft,
    C2sCraftArgs,
    C2sCreateChar,
    C2sCreateCharArgs,
    C2sDeleteChar,
    C2sDeleteCharArgs,
    C2sDebugActorBars,
    C2sDebugActorBarsArgs,
    C2sDebugSkillFixture,
    C2sDebugSkillFixtureArgs,
    C2sDialogueResponse,
    C2sDialogueResponseArgs,
    C2sDiscardGold,
    C2sDiscardGoldArgs,
    C2sDivorce,
    C2sDivorceArgs,
    C2sDropItem,
    C2sDropItemArgs,
    C2sDuel,
    C2sDuelArgs,
    C2sEquip,
    C2sEquipArgs,
    C2sFriendAdd,
    C2sFriendAddArgs,
    C2sFriendDecision,
    C2sFriendDecisionArgs,
    C2sFriendInspect,
    C2sFriendInspectArgs,
    C2sFriendRelationSet,
    C2sFriendRelationSetArgs,
    C2sFriendRemove,
    C2sFriendRemoveArgs,
    C2sGuildCreate,
    C2sGuildCreateArgs,
    C2sGuildDonate,
    C2sGuildDonateArgs,
    C2sGuildInvite,
    C2sGuildInviteArgs,
    C2sGuildKick,
    C2sGuildKickArgs,
    C2sGuildLeave,
    C2sGuildLeaveArgs,
    C2sItemCommand,
    C2sItemCommandArgs,
    C2sItemService,
    C2sItemServiceArgs,
    // C2S tables
    C2sLogin,
    C2sLoginArgs,
    C2sMarry,
    C2sMarryAccept,
    C2sMarryAcceptArgs,
    C2sMarryArgs,
    C2sMove,
    C2sMoveArgs,
    C2sMoveCommand,
    C2sMoveCommandArgs,
    C2sMoveItem,
    C2sMoveItemArgs,
    C2sOpenShop,
    C2sOpenShopArgs,
    C2sPickup,
    C2sPickupArgs,
    C2sQuestAction,
    C2sQuestActionArgs,
    C2sQuestionCommand,
    C2sQuestionCommandArgs,
    C2sQuit,
    C2sQuitArgs,
    C2sRegister,
    C2sRegisterArgs,
    C2sResourceAction,
    C2sResourceActionArgs,
    C2sRevive,
    C2sReviveArgs,
    C2sRun,
    C2sRunArgs,
    C2sScreenFadeComplete,
    C2sScreenFadeCompleteArgs,
    C2sSelectChar,
    C2sSelectCharArgs,
    C2sSellItem,
    C2sSellItemArgs,
    C2sSetMount,
    C2sSetMountArgs,
    C2sSetPkMode,
    C2sSetPkModeArgs,
    C2sSetPortrait,
    C2sSetPortraitArgs,
    C2sSit,
    C2sSitArgs,
    C2sSkillCommand,
    C2sSkillCommandArgs,
    C2sSortBag,
    C2sSortBagArgs,
    C2sStoreBatch,
    C2sStoreBatchArgs,
    C2sSplitItem,
    C2sSplitItemArgs,
    C2sStand,
    C2sStandArgs,
    C2sTalkToNpc,
    C2sTalkToNpcArgs,
    C2sTaskCommand,
    C2sTaskCommandArgs,
    C2sTeamAccept,
    C2sTeamAcceptArgs,
    C2sTeamControl,
    C2sTeamControlArgs,
    C2sTeamInvite,
    C2sTeamInviteArgs,
    C2sTeamKick,
    C2sTeamKickArgs,
    C2sTeamLeave,
    C2sTeamLeaveArgs,
    C2sTopTenRequest,
    C2sTopTenRequestArgs,
    C2sTradeCommand,
    C2sTradeCommandArgs,
    C2sTransferStoreGold,
    C2sTransferStoreGoldArgs,
    C2sUnequip,
    C2sUnequipArgs,
    C2sUseItem,
    C2sUseItemArgs,
    C2sUsePortal,
    C2sUsePortalArgs,
    C2sUseSkill,
    C2sUseSkillArgs,
    C2sVendingCommand,
    C2sVendingCommandArgs,
    Channel,
    // Sub-tables
    CharBrief,
    CharBriefArgs,
    CraftPhase as GenCraftPhase,
    DialogueChoice,
    DialogueChoiceArgs,
    DialogueGlyph,
    DialogueGlyphArgs,
    DialogueNodeKind as GenDialogueNodeKind,
    DialoguePage,
    DialoguePageArgs,
    DialoguePortraitKind as GenDialoguePortraitKind,
    DialoguePresentation,
    DialoguePresentationArgs,
    DialogueResponseKind as GenDialogueResponseKind,
    EntityInteraction as GenEntityInteraction,
    EntityKind as GenEntityKind,
    EntityMoveKind as GenEntityMoveKind,
    EntityState as GenEntityState,
    FloorItemView,
    FloorItemViewArgs,
    FriendEntry,
    FriendEntryArgs,
    FriendRelationKind as GenFriendRelationKind,
    Gender,
    GuildMemberView,
    GuildMemberViewArgs,
    Inventory as GenInventory,
    InventoryArgs as GenInventoryArgs,
    ItemCommand as GenItemCommand,
    ItemContainer as GenItemContainer,
    ItemKind as GenItemKind,
    ItemService as GenItemService,
    ItemSlot as GenItemSlot,
    ItemSlotArgs as GenItemSlotArgs,
    MapPresentationKind as GenMapPresentationKind,
    MonsterGrade as GenMonsterGrade,
    MoveAckKind as GenMoveAckKind,
    MoveCommandKind as GenMoveCommandKind,
    MoveInputKind as GenMoveInputKind,
    MovePoint,
    MovePointArgs,
    MoveRejectReason as GenMoveRejectReason,
    MoveResultKind,
    NpcView as GenNpcView,
    NpcViewArgs,
    Profession,
    QuestItem,
    QuestItemArgs,
    QuestionCommandKind as GenQuestionCommandKind,
    S2cActionResult,
    S2cActionResultArgs,
    S2cAscendResult,
    S2cAscendResultArgs,
    S2cAttrUpdate,
    S2cAttrUpdateArgs,
    S2cChat,
    S2cChatArgs,
    S2cCraftResult,
    S2cCraftResultArgs,
    S2cCreateCharResult,
    S2cCreateCharResultArgs,
    S2cDeleteCharResult,
    S2cDeleteCharResultArgs,
    S2cDiagnosticLogRequest,
    S2cDiagnosticLogRequestArgs,
    S2cDialogueNode,
    S2cDialogueNodeArgs,
    S2cDuelResult,
    S2cDuelResultArgs,
    S2cEnterMap,
    S2cEnterMapArgs,
    S2cEntityMovement,
    S2cEntityMovementArgs,
    S2cFloorItem,
    S2cFloorItemArgs,
    S2cFriendInvitation,
    S2cFriendInvitationArgs,
    S2cFriendList,
    S2cFriendListArgs,
    S2cFriendProfile,
    S2cFriendProfileArgs,
    S2cFriendRelations,
    S2cFriendRelationsArgs,
    S2cGoldUpdate,
    S2cGoldUpdateArgs,
    S2cGuildInfo,
    S2cGuildInfoArgs,
    S2cGuildUpdate,
    S2cGuildUpdateArgs,
    S2cInventory,
    S2cInventoryArgs,
    S2cKick,
    S2cKickArgs,
    S2cLevelUp,
    S2cLevelUpArgs,
    S2cLoginFail,
    S2cLoginFailArgs,
    // S2C tables
    S2cLoginOk,
    S2cLoginOkArgs,
    S2cMapPkMode,
    S2cMapPkModeArgs,
    S2cMapPresentation,
    S2cMapPresentationArgs,
    S2cMarryResult,
    S2cMarryResultArgs,
    S2cMoveAck,
    S2cMoveAckArgs,
    S2cMoveResult,
    S2cMoveResultArgs,
    S2cNpcChanged,
    S2cNpcChangedArgs,
    S2cNpcDespawned,
    S2cNpcDespawnedArgs,
    S2cNpcDied,
    S2cNpcDiedArgs,
    S2cNpcSpawned,
    S2cNpcSpawnedArgs,
    S2cNpcUpdate,
    S2cNpcUpdateArgs,
    S2cNpcVisibility,
    S2cNpcVisibilityArgs,
    S2cPkUpdate,
    S2cPkUpdateArgs,
    S2cPlayerHit,
    S2cPlayerHitArgs,
    S2cPlayerRenamed,
    S2cPlayerRenamedArgs,
    S2cPlayerRun,
    S2cPlayerRunArgs,
    S2cPlayerSit,
    S2cPlayerSitArgs,
    S2cPlayerStand,
    S2cPlayerStandArgs,
    S2cQuestResult,
    S2cQuestResultArgs,
    S2cScreenFade,
    S2cScreenFadeArgs,
    S2cSelectCharFail,
    S2cSelectCharFailArgs,
    S2cShopList,
    S2cShopListArgs,
    S2cShopResult,
    S2cShopResultArgs,
    S2cSkillList,
    S2cSkillListArgs,
    S2cSkillPresentation,
    S2cSkillPresentationArgs,
    S2cStateUpdate,
    S2cStateUpdateArgs,
    S2cTaskPanel,
    S2cTaskPanelArgs,
    S2cTaskSnapshot,
    S2cTaskSnapshotArgs,
    S2cTeamApplication,
    S2cTeamApplicationArgs,
    S2cTeamInvitation,
    S2cTeamInvitationArgs,
    S2cTeamUpdate,
    S2cTeamUpdateArgs,
    S2cTopTen,
    S2cTopTenArgs,
    S2cTradeInvitation,
    S2cTradeInvitationArgs,
    S2cTradeState,
    S2cTradeStateArgs,
    S2cVendingResult,
    S2cVendingResultArgs,
    S2cVendingView,
    S2cVendingViewArgs,
    S2cVendingWords,
    S2cVendingWordsArgs,
    S2cVisibleTaskLogDeleted,
    S2cVisibleTaskLogDeletedArgs,
    ShopCurrency as GenShopCurrency,
    ShopEntry,
    ShopEntryArgs,
    ShopKind as GenShopKind,
    SkillCommandKind as GenSkillCommandKind,
    SkillEntry as GenSkillEntry,
    SkillEntryArgs as GenSkillEntryArgs,
    SkillPresentationKind as GenSkillPresentationKind,
    TaskCommandKind as GenTaskCommandKind,
    TaskCount,
    TaskCountArgs,
    TaskLifecycleRecord,
    TaskLifecycleRecordArgs,
    TaskLifecycleStatus as GenTaskLifecycleStatus,
    TaskObjectiveKind as GenTaskObjectiveKind,
    TaskObjectiveRecord,
    TaskObjectiveRecordArgs,
    TaskPanelKind as GenTaskPanelKind,
    TaskPresentationTimer,
    TaskPresentationTimerArgs,
    TaskString,
    TaskStringArgs,
    TaskVar,
    TaskVarArgs,
    TeamControlKind as GenTeamControlKind,
    TeamInspection as GenTeamInspection,
    TeamInspectionArgs,
    TeamInspectionKind as GenTeamInspectionKind,
    TeamMember,
    TeamMemberArgs,
    TopTenRow,
    TopTenRowArgs,
    TradeCommand as GenTradeCommand,
    TradeOfferItem,
    TradeOfferItemArgs,
    VendingCommand as GenVendingCommand,
    VendingListing as GenVendingListing,
    VendingListingArgs as GenVendingListingArgs,
    VendingWord as GenVendingWord,
    VendingWordArgs as GenVendingWordArgs,
    WuXing as GenWuXing,
};
use crate::proto::wrapper::xlqy3::proto::{
    AnyC2s, AnyS2c, C2sWrapper, C2sWrapperArgs, CharBrief as WrapperCharBrief,
    FloorItemView as WrapperFloorItemView, Inventory as WrapperInventory,
    ItemSlot as WrapperItemSlot, NpcView as WrapperNpcView, S2cWrapper, S2cWrapperArgs,
    TaskVar as WrapperTaskVar, TeamInspection as WrapperTeamInspection,
};

// ── helpers ───────────────────────────────────────────────────────────────────

fn wu_xing_to_gen(e: &RustWuXing) -> GenWuXing {
    GenWuXing(*e as u8)
}

fn gender_to_gen(gender: ModelGender) -> Gender {
    Gender(match gender {
        ModelGender::Male => 1,
        ModelGender::Female => 2,
    })
}

fn gen_guild_decision(value: ModelGuildDecision) -> assistant_gen::GuildDecision {
    match value {
        ModelGuildDecision::Reject => assistant_gen::GuildDecision::Reject,
        ModelGuildDecision::Accept => assistant_gen::GuildDecision::Accept,
    }
}

fn model_guild_decision(value: assistant_gen::GuildDecision) -> Result<ModelGuildDecision> {
    match value {
        assistant_gen::GuildDecision::Reject => Ok(ModelGuildDecision::Reject),
        assistant_gen::GuildDecision::Accept => Ok(ModelGuildDecision::Accept),
        _ => bail!("unknown guild decision {}", value.0),
    }
}

fn gen_guild_view_scope(value: ModelGuildViewScope) -> assistant_gen::GuildViewScope {
    match value {
        ModelGuildViewScope::Own => assistant_gen::GuildViewScope::Own,
        ModelGuildViewScope::Other => assistant_gen::GuildViewScope::Other,
    }
}

fn model_guild_view_scope(value: assistant_gen::GuildViewScope) -> Result<ModelGuildViewScope> {
    match value {
        assistant_gen::GuildViewScope::Own => Ok(ModelGuildViewScope::Own),
        assistant_gen::GuildViewScope::Other => Ok(ModelGuildViewScope::Other),
        _ => bail!("unknown guild view scope {}", value.0),
    }
}

fn gen_guild_operation(value: ModelGuildOperation) -> assistant_gen::GuildOperation {
    match value {
        ModelGuildOperation::Inspect => assistant_gen::GuildOperation::Inspect,
        ModelGuildOperation::Create => assistant_gen::GuildOperation::Create,
        ModelGuildOperation::Apply => assistant_gen::GuildOperation::Apply,
        ModelGuildOperation::DecideApplication => assistant_gen::GuildOperation::DecideApplication,
        ModelGuildOperation::Invite => assistant_gen::GuildOperation::Invite,
        ModelGuildOperation::DecideInvitation => assistant_gen::GuildOperation::DecideInvitation,
        ModelGuildOperation::PublishNotice => assistant_gen::GuildOperation::PublishNotice,
        ModelGuildOperation::DeleteNotice => assistant_gen::GuildOperation::DeleteNotice,
        ModelGuildOperation::AssignRank => assistant_gen::GuildOperation::AssignRank,
        ModelGuildOperation::AssignTitle => assistant_gen::GuildOperation::AssignTitle,
        ModelGuildOperation::Kick => assistant_gen::GuildOperation::Kick,
        ModelGuildOperation::Leave => assistant_gen::GuildOperation::Leave,
        ModelGuildOperation::TransferMaster => assistant_gen::GuildOperation::TransferMaster,
        ModelGuildOperation::Dissolve => assistant_gen::GuildOperation::Dissolve,
        ModelGuildOperation::Donate => assistant_gen::GuildOperation::Donate,
    }
}

fn model_guild_operation(value: assistant_gen::GuildOperation) -> Result<ModelGuildOperation> {
    match value {
        assistant_gen::GuildOperation::Inspect => Ok(ModelGuildOperation::Inspect),
        assistant_gen::GuildOperation::Create => Ok(ModelGuildOperation::Create),
        assistant_gen::GuildOperation::Apply => Ok(ModelGuildOperation::Apply),
        assistant_gen::GuildOperation::DecideApplication => {
            Ok(ModelGuildOperation::DecideApplication)
        }
        assistant_gen::GuildOperation::Invite => Ok(ModelGuildOperation::Invite),
        assistant_gen::GuildOperation::DecideInvitation => {
            Ok(ModelGuildOperation::DecideInvitation)
        }
        assistant_gen::GuildOperation::PublishNotice => Ok(ModelGuildOperation::PublishNotice),
        assistant_gen::GuildOperation::DeleteNotice => Ok(ModelGuildOperation::DeleteNotice),
        assistant_gen::GuildOperation::AssignRank => Ok(ModelGuildOperation::AssignRank),
        assistant_gen::GuildOperation::AssignTitle => Ok(ModelGuildOperation::AssignTitle),
        assistant_gen::GuildOperation::Kick => Ok(ModelGuildOperation::Kick),
        assistant_gen::GuildOperation::Leave => Ok(ModelGuildOperation::Leave),
        assistant_gen::GuildOperation::TransferMaster => Ok(ModelGuildOperation::TransferMaster),
        assistant_gen::GuildOperation::Dissolve => Ok(ModelGuildOperation::Dissolve),
        assistant_gen::GuildOperation::Donate => Ok(ModelGuildOperation::Donate),
        _ => bail!("unknown guild operation {}", value.0),
    }
}

fn gen_guild_member_delta_kind(
    value: ModelGuildMemberDeltaKind,
) -> assistant_gen::GuildMemberDeltaKind {
    match value {
        ModelGuildMemberDeltaKind::Upsert => assistant_gen::GuildMemberDeltaKind::Upsert,
        ModelGuildMemberDeltaKind::Remove => assistant_gen::GuildMemberDeltaKind::Remove,
    }
}

fn model_guild_member_delta_kind(
    value: assistant_gen::GuildMemberDeltaKind,
) -> Result<ModelGuildMemberDeltaKind> {
    match value {
        assistant_gen::GuildMemberDeltaKind::Upsert => Ok(ModelGuildMemberDeltaKind::Upsert),
        assistant_gen::GuildMemberDeltaKind::Remove => Ok(ModelGuildMemberDeltaKind::Remove),
        _ => bail!("unknown guild member delta kind {}", value.0),
    }
}

fn gen_guild_notice_delta_kind(
    value: ModelGuildNoticeDeltaKind,
) -> assistant_gen::GuildNoticeDeltaKind {
    match value {
        ModelGuildNoticeDeltaKind::Upsert => assistant_gen::GuildNoticeDeltaKind::Upsert,
        ModelGuildNoticeDeltaKind::Remove => assistant_gen::GuildNoticeDeltaKind::Remove,
    }
}

fn model_guild_notice_delta_kind(
    value: assistant_gen::GuildNoticeDeltaKind,
) -> Result<ModelGuildNoticeDeltaKind> {
    match value {
        assistant_gen::GuildNoticeDeltaKind::Upsert => Ok(ModelGuildNoticeDeltaKind::Upsert),
        assistant_gen::GuildNoticeDeltaKind::Remove => Ok(ModelGuildNoticeDeltaKind::Remove),
        _ => bail!("unknown guild notice delta kind {}", value.0),
    }
}

fn move_command_kind_to_gen(kind: ModelMoveCommandKind) -> GenMoveCommandKind {
    match kind {
        ModelMoveCommandKind::Start => GenMoveCommandKind::Start,
        ModelMoveCommandKind::Checkpoint => GenMoveCommandKind::Checkpoint,
        ModelMoveCommandKind::Stop => GenMoveCommandKind::Stop,
        ModelMoveCommandKind::Cancel => GenMoveCommandKind::Cancel,
        ModelMoveCommandKind::TeleportRequest => GenMoveCommandKind::TeleportRequest,
    }
}

fn move_input_kind_to_gen(kind: ModelMoveInputKind) -> GenMoveInputKind {
    match kind {
        ModelMoveInputKind::Unknown => GenMoveInputKind::Unknown,
        ModelMoveInputKind::ClickToMove => GenMoveInputKind::ClickToMove,
        ModelMoveInputKind::Keyboard => GenMoveInputKind::Keyboard,
        ModelMoveInputKind::AutoPath => GenMoveInputKind::AutoPath,
        ModelMoveInputKind::Scripted => GenMoveInputKind::Scripted,
    }
}

fn move_ack_kind_to_gen(kind: ModelMoveAckKind) -> GenMoveAckKind {
    match kind {
        ModelMoveAckKind::Ack => GenMoveAckKind::Ack,
        ModelMoveAckKind::Stale => GenMoveAckKind::Stale,
        ModelMoveAckKind::Correction => GenMoveAckKind::Correction,
        ModelMoveAckKind::Resync => GenMoveAckKind::Resync,
        ModelMoveAckKind::Rejected => GenMoveAckKind::Rejected,
    }
}

fn move_reject_reason_to_gen(reason: ModelMoveRejectReason) -> GenMoveRejectReason {
    match reason {
        ModelMoveRejectReason::None => GenMoveRejectReason::None,
        ModelMoveRejectReason::StaleSequence => GenMoveRejectReason::StaleSequence,
        ModelMoveRejectReason::InvalidMap => GenMoveRejectReason::InvalidMap,
        ModelMoveRejectReason::Blocked => GenMoveRejectReason::Blocked,
        ModelMoveRejectReason::SpeedLimit => GenMoveRejectReason::SpeedLimit,
        ModelMoveRejectReason::TooFarFromConfirmed => GenMoveRejectReason::TooFarFromConfirmed,
        ModelMoveRejectReason::SessionNotReady => GenMoveRejectReason::SessionNotReady,
    }
}

fn entity_move_kind_to_gen(kind: ModelEntityMoveKind) -> GenEntityMoveKind {
    match kind {
        ModelEntityMoveKind::Start => GenEntityMoveKind::Start,
        ModelEntityMoveKind::Checkpoint => GenEntityMoveKind::Checkpoint,
        ModelEntityMoveKind::Stop => GenEntityMoveKind::Stop,
        ModelEntityMoveKind::Teleport => GenEntityMoveKind::Teleport,
        ModelEntityMoveKind::Despawn => GenEntityMoveKind::Despawn,
    }
}

fn motion_plan_source_to_gen(
    source: crate::models::MotionPlanSource,
) -> assistant_gen::MotionPlanSource {
    match source {
        crate::models::MotionPlanSource::Manual => assistant_gen::MotionPlanSource::Manual,
        crate::models::MotionPlanSource::Assistant => assistant_gen::MotionPlanSource::Assistant,
        crate::models::MotionPlanSource::Scripted => assistant_gen::MotionPlanSource::Scripted,
    }
}

fn motion_stop_reason_to_gen(
    reason: crate::models::MotionStopReason,
) -> assistant_gen::MotionStopReason {
    match reason {
        crate::models::MotionStopReason::Arrived => assistant_gen::MotionStopReason::Arrived,
        crate::models::MotionStopReason::ManualOverride => {
            assistant_gen::MotionStopReason::ManualOverride
        }
        crate::models::MotionStopReason::Replanned => assistant_gen::MotionStopReason::Replanned,
        crate::models::MotionStopReason::Blocked => assistant_gen::MotionStopReason::Blocked,
        crate::models::MotionStopReason::ActorStateChanged => {
            assistant_gen::MotionStopReason::ActorStateChanged
        }
        crate::models::MotionStopReason::MapChanged => assistant_gen::MotionStopReason::MapChanged,
    }
}

fn motion_stop_reason_from_gen(
    reason: assistant_gen::MotionStopReason,
) -> crate::models::MotionStopReason {
    match reason {
        assistant_gen::MotionStopReason::ManualOverride => {
            crate::models::MotionStopReason::ManualOverride
        }
        assistant_gen::MotionStopReason::Replanned => crate::models::MotionStopReason::Replanned,
        assistant_gen::MotionStopReason::Blocked => crate::models::MotionStopReason::Blocked,
        assistant_gen::MotionStopReason::ActorStateChanged => {
            crate::models::MotionStopReason::ActorStateChanged
        }
        assistant_gen::MotionStopReason::MapChanged => crate::models::MotionStopReason::MapChanged,
        _ => crate::models::MotionStopReason::Arrived,
    }
}

fn ascension_class_to_gen(value: ModelAscClass) -> GenAscensionClass {
    match value {
        ModelAscClass::Mortal => GenAscensionClass::Mortal,
        ModelAscClass::First => GenAscensionClass::First,
        ModelAscClass::Second => GenAscensionClass::Second,
        ModelAscClass::Third => GenAscensionClass::Third,
        ModelAscClass::Fourth => GenAscensionClass::Fourth,
        ModelAscClass::Fifth => GenAscensionClass::Fifth,
    }
}

fn ascension_class_from_gen(value: GenAscensionClass) -> Result<ModelAscClass> {
    match value {
        GenAscensionClass::Mortal => Ok(ModelAscClass::Mortal),
        GenAscensionClass::First => Ok(ModelAscClass::First),
        GenAscensionClass::Second => Ok(ModelAscClass::Second),
        GenAscensionClass::Third => Ok(ModelAscClass::Third),
        GenAscensionClass::Fourth => Ok(ModelAscClass::Fourth),
        GenAscensionClass::Fifth => Ok(ModelAscClass::Fifth),
        _ => bail!("invalid ascension class {:?}", value),
    }
}

fn source_ascension_class_to_gen(value: u8) -> GenAscensionClass {
    match value {
        0 => GenAscensionClass::Mortal,
        1 => GenAscensionClass::First,
        2 => GenAscensionClass::Second,
        3 => GenAscensionClass::Third,
        4 => GenAscensionClass::Fourth,
        5 => GenAscensionClass::Fifth,
        _ => GenAscensionClass::AscensionUnspecified,
    }
}

fn system_kind_to_gen(kind: SystemLineKind) -> SystemKind {
    match kind {
        SystemLineKind::Announcement => SystemKind::Announcement,
        SystemLineKind::Refusal => SystemKind::Refusal,
        SystemLineKind::Gain => SystemKind::Gain,
        SystemLineKind::Assistant => SystemKind::Assistant,
        SystemLineKind::Social => SystemKind::Social,
        SystemLineKind::Celebration => SystemKind::Celebration,
    }
}

fn system_kind_from_gen(kind: SystemKind) -> Option<SystemLineKind> {
    Some(match kind {
        SystemKind::Announcement => SystemLineKind::Announcement,
        SystemKind::Refusal => SystemLineKind::Refusal,
        SystemKind::Gain => SystemLineKind::Gain,
        SystemKind::Assistant => SystemLineKind::Assistant,
        SystemKind::Social => SystemLineKind::Social,
        SystemKind::Celebration => SystemLineKind::Celebration,
        _ => return None,
    })
}

fn move_ack_kind_from_gen(kind: GenMoveAckKind) -> ModelMoveAckKind {
    match kind {
        GenMoveAckKind::Ack => ModelMoveAckKind::Ack,
        GenMoveAckKind::Stale => ModelMoveAckKind::Stale,
        GenMoveAckKind::Correction => ModelMoveAckKind::Correction,
        GenMoveAckKind::Resync => ModelMoveAckKind::Resync,
        GenMoveAckKind::Rejected => ModelMoveAckKind::Rejected,
        _ => ModelMoveAckKind::Rejected,
    }
}

fn move_reject_reason_from_gen(reason: GenMoveRejectReason) -> ModelMoveRejectReason {
    match reason {
        GenMoveRejectReason::None => ModelMoveRejectReason::None,
        GenMoveRejectReason::StaleSequence => ModelMoveRejectReason::StaleSequence,
        GenMoveRejectReason::InvalidMap => ModelMoveRejectReason::InvalidMap,
        GenMoveRejectReason::Blocked => ModelMoveRejectReason::Blocked,
        GenMoveRejectReason::SpeedLimit => ModelMoveRejectReason::SpeedLimit,
        GenMoveRejectReason::TooFarFromConfirmed => ModelMoveRejectReason::TooFarFromConfirmed,
        GenMoveRejectReason::SessionNotReady => ModelMoveRejectReason::SessionNotReady,
        _ => ModelMoveRejectReason::SessionNotReady,
    }
}

fn move_command_kind_from_gen(kind: GenMoveCommandKind) -> ModelMoveCommandKind {
    match kind {
        GenMoveCommandKind::Start => ModelMoveCommandKind::Start,
        GenMoveCommandKind::Checkpoint => ModelMoveCommandKind::Checkpoint,
        GenMoveCommandKind::Stop => ModelMoveCommandKind::Stop,
        GenMoveCommandKind::Cancel => ModelMoveCommandKind::Cancel,
        GenMoveCommandKind::TeleportRequest => ModelMoveCommandKind::TeleportRequest,
        _ => ModelMoveCommandKind::Checkpoint,
    }
}

fn move_input_kind_from_gen(kind: GenMoveInputKind) -> ModelMoveInputKind {
    match kind {
        GenMoveInputKind::Unknown => ModelMoveInputKind::Unknown,
        GenMoveInputKind::ClickToMove => ModelMoveInputKind::ClickToMove,
        GenMoveInputKind::Keyboard => ModelMoveInputKind::Keyboard,
        GenMoveInputKind::AutoPath => ModelMoveInputKind::AutoPath,
        GenMoveInputKind::Scripted => ModelMoveInputKind::Scripted,
        _ => ModelMoveInputKind::Unknown,
    }
}

fn entity_move_kind_from_gen(kind: GenEntityMoveKind) -> ModelEntityMoveKind {
    match kind {
        GenEntityMoveKind::Start => ModelEntityMoveKind::Start,
        GenEntityMoveKind::Checkpoint => ModelEntityMoveKind::Checkpoint,
        GenEntityMoveKind::Stop => ModelEntityMoveKind::Stop,
        GenEntityMoveKind::Teleport => ModelEntityMoveKind::Teleport,
        GenEntityMoveKind::Despawn => ModelEntityMoveKind::Despawn,
        _ => ModelEntityMoveKind::Checkpoint,
    }
}

fn model_move_point(point: Option<MovePoint<'_>>) -> ModelMovePoint {
    point
        .map(|point| ModelMovePoint {
            x: point.x(),
            y: point.y(),
        })
        .unwrap_or_default()
}

fn build_move_point<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    point: ModelMovePoint,
) -> WIPOffset<MovePoint<'fbb>> {
    MovePoint::create(
        fbb,
        &MovePointArgs {
            x: point.x,
            y: point.y,
        },
    )
}

// Build a Vec of NpcView offsets without iterator closures (avoids &mut fbb conflict).
fn build_npc_views<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    npcs: &[ModelNpcView],
) -> Vec<WIPOffset<GenNpcView<'fbb>>> {
    let mut out = Vec::with_capacity(npcs.len());
    for n in npcs {
        let id = fbb.create_shared_string(&n.id);
        let template_id = fbb.create_shared_string(&n.template_id);
        let spawn_id = fbb.create_shared_string(&n.spawn_id);
        let chr_file = fbb.create_shared_string(&n.chr_file);
        let name = fbb.create_shared_string(&n.name);
        let menpai = fbb.create_shared_string(&n.menpai);
        let guild_name = fbb.create_shared_string(&n.guild_name);
        let guild_title = fbb.create_shared_string(&n.guild_title);
        let sale_ad = fbb.create_shared_string(&n.sale_ad);
        let owner_name = fbb.create_shared_string(&n.owner_name);
        let active_title = fbb.create_shared_string(&n.active_title);
        let mount_appearance = n
            .mount_appearance
            .as_ref()
            .map(|sprite| crate::mount_appearance::encode_descriptor(fbb, sprite));
        out.push(GenNpcView::create(
            fbb,
            &NpcViewArgs {
                id: Some(id),
                name: Some(name),
                x: n.x,
                y: n.y,
                level: n.level,
                hp: n.hp,
                hp_max: n.hp_max,
                element: wu_xing_to_gen(&n.element),
                monster_grade: GenMonsterGrade(n.monster_grade as u8),
                boss_kind: GenBossKind(n.boss_kind as u8),
                template_id: Some(template_id),
                spawn_id: Some(spawn_id),
                entity_kind: GenEntityKind(n.entity_kind as u8),
                chr_file: Some(chr_file),
                direction: n.direction,
                state: GenEntityState(n.state as u8),
                interaction: GenEntityInteraction(n.interaction as u8),
                anchor_x: n.anchor_x,
                anchor_y: n.anchor_y,
                has_anchor: n.has_anchor,
                home_x: n.home_x,
                home_y: n.home_y,
                profession: n.profession,
                gender: n.gender,
                asc_class: ascension_class_to_gen(n.asc_class),
                menpai: Some(menpai),
                guild_name: Some(guild_name),
                guild_title: Some(guild_title),
                pk: n.pk,
                honor: n.honor,
                mounted: n.mounted,
                mount_id: n.mount_id,
                speed: n.speed,
                flying: n.flying,
                on_sale: n.on_sale,
                sale_ad: Some(sale_ad),
                owner_name: Some(owner_name),
                cloth_appearance: n.cloth_appearance,
                weapon_appearance: n.weapon_appearance,
                cloth_class: n.cloth_class,
                weapon_class: n.weapon_class,
                mount_appearance,
                hidden: n.hidden,
                active_title: Some(active_title),
                active_title_tier: n.active_title_tier,
            },
        ));
    }
    out
}

fn build_status_effects<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    effects: &[ModelActiveStatusEffect],
) -> Vec<WIPOffset<GenActiveStatusEffect<'fbb>>> {
    let mut out = Vec::with_capacity(effects.len());
    for effect in effects {
        let effect_id = fbb.create_string(&effect.effect_id);
        let hint_lines = effect
            .hint
            .iter()
            .map(|line| fbb.create_string(line))
            .collect::<Vec<_>>();
        let hint = fbb.create_vector(&hint_lines);
        out.push(GenActiveStatusEffect::create(
            fbb,
            &GenActiveStatusEffectArgs {
                kind: effect.kind as u8,
                effect_id: Some(effect_id),
                level: effect.level,
                remaining_seconds: effect.remaining_seconds,
                hint: Some(hint),
            },
        ));
    }
    out
}

fn build_item_slots<'fbb, 'a>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    slots: impl IntoIterator<Item=&'a Option<ModelItemSlot>>,
) -> Vec<WIPOffset<GenItemSlot<'fbb>>> {
    // Every empty slot refers to one shared empty ItemSlot table: a player's
    // fixed slots are mostly empty, and FlatBuffers vectors may point
    // at the same table, so readers decode exactly the same values.
    let mut empty = None;
    let slots = slots.into_iter();
    let mut out = Vec::with_capacity(slots.size_hint().0);
    for slot in slots {
        match slot {
            Some(item) => out.push(build_item_slot(fbb, item)),
            None => {
                let shared = *empty
                    .get_or_insert_with(|| build_item_slot(fbb, &ModelItemSlot::default()));
                out.push(shared);
            }
        }
    }
    out
}

/// The declared 灵泉 heal carried beside a pet's buff expiry (zero without
/// a buff, or before the server installed its rules).
pub fn spring_heal_fields(item: &ModelItemSlot) -> (i32, u16) {
    if item.pet_spring_expires_day == 0 {
        return (0, 0);
    }
    crate::pet_mount::spring_display()
        .map_or((0, 0), |display| (display.heal, display.interval_secs))
}

pub(crate) fn build_item_slot<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    item: &ModelItemSlot,
) -> WIPOffset<GenItemSlot<'fbb>> {
    let name = fbb.create_string(&item.name);
    let pet_name = fbb.create_string(&item.pet_name);
    let (inlay_stacks, refine_lines) = crate::equipment_refine::build_item_progression(fbb, item);
    let (spring_heal, spring_interval) = spring_heal_fields(item);
    let v3_innate_affixes = (!item.innate_affixes.is_empty()).then(|| {
        let strs: Vec<_> = item
            .innate_affixes
            .iter()
            .map(|affix| fbb.create_string(&affix.line()))
            .collect();
        fbb.create_vector(&strs)
    });
    let v3_enchant_label = (!item.v3_enchant_label.is_empty())
        .then(|| fbb.create_string(&item.v3_enchant_label));
    GenItemSlot::create(
        fbb,
        &GenItemSlotArgs {
            discard_guard: item.discard_guard(),
            name: Some(name),
            quantity: item.quantity,
            enchant: item.enchant,
            bound: item.bound,
            kind: GenItemKind(item.kind),
            wear: item.wear,
            wear_max: item.wear_max,
            expires_at_day: item.expires_at_day,
            item_class: item.item_class,
            quality: item.quality,
            cash_shop: item.cash_shop,
            wu_xing: wu_xing_to_gen(&item.wu_xing),
            appearance_flags: item.appearance_flags,
            gem_count: item.gem_count,
            pet_name: Some(pet_name),
            pet_level: item.pet_level,
            pet_exp: item.pet_exp,
            pet_life: item.pet_life,
            pet_faith: item.pet_faith,
            sale_price: item.sale_price,
            inlay_stacks,
            refine_lines,
            // The 灵泉值 pool is retired: the timed buff below replaces it.
            pet_spring: 0,
            pet_aptitude: item.pet_aptitude,
            mount_tier: item.mount_tier,
            pet_spring_expires_day: item.pet_spring_expires_day,
            pet_spring_heal: spring_heal,
            pet_spring_interval_secs: spring_interval,
            v3_innate_affixes,
            v3_enchant_label,
            v3_enchant_remaining_secs: item.v3_enchant_remaining_secs,
            // Not used: 灵泉 is `pet_spring_expires_day`.
            v3_pet_spring_remaining_secs: 0,
        },
    )
}

fn build_vending_listings<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    listings: &[ModelVendingListing],
) -> Vec<WIPOffset<GenVendingListing<'fbb>>> {
    let mut out = Vec::with_capacity(listings.len());
    for listing in listings {
        let item = build_item_slot(fbb, &listing.item);
        out.push(GenVendingListing::create(
            fbb,
            &GenVendingListingArgs {
                slot: listing.slot,
                item: Some(item),
                unit_price: listing.unit_price,
            },
        ));
    }
    out
}

fn build_trade_offer_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    offers: &[ModelTradeOfferItem],
) -> Vec<WIPOffset<TradeOfferItem<'fbb>>> {
    let mut out = Vec::with_capacity(offers.len());
    for offer in offers {
        let item = build_item_slot(fbb, &offer.item);
        out.push(TradeOfferItem::create(
            fbb,
            &TradeOfferItemArgs {
                slot: offer.slot,
                item: Some(item),
            },
        ));
    }
    out
}

fn build_skill_entries<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    skills: &[ModelSkillEntry],
) -> Vec<WIPOffset<GenSkillEntry<'fbb>>> {
    let mut out = Vec::with_capacity(skills.len());
    for skill in skills {
        let name = fbb.create_string(&skill.name);
        let skill_id = fbb.create_string(&skill.skill_id);
        out.push(GenSkillEntry::create(
            fbb,
            &GenSkillEntryArgs {
                name: Some(name),
                level: skill.level,
                cooldown_ticks: skill.cooldown_ticks,
                exp: skill.exp,
                skill_id: Some(skill_id),
            },
        ));
    }
    out
}

fn model_item_slot(value: WrapperItemSlot<'_>) -> Option<ModelItemSlot> {
    let name = value.name().unwrap_or("");
    if name.is_empty() {
        return None;
    }
    Some(ModelItemSlot {
        source_instance_id: 0,
        name: name.to_string(),
        quantity: value.quantity(),
        enchant: value.enchant(),
        bound: value.bound(),
        kind: value.kind().0,
        wear: value.wear(),
        wear_max: value.wear_max(),
        expires_at_day: value.expires_at_day(),
        item_class: value.item_class(),
        quality: value.quality(),
        cash_shop: value.cash_shop(),
        wu_xing: RustWuXing::from_u8(value.wu_xing().0),
        appearance_flags: value.appearance_flags(),
        gem_count: value.gem_count(),
        pet_name: value.pet_name().unwrap_or("").to_string(),
        pet_level: value.pet_level(),
        pet_exp: value.pet_exp(),
        pet_life: value.pet_life(),
        pet_faith: value.pet_faith(),
        sale_price: value.sale_price(),
        // Server-only durability accumulator; never on the wire.
        hurt: 0,
        inlay_stacks: crate::equipment_refine::inlay_stacks_from_wire(value.inlay_stacks()),
        refine_lines: crate::equipment_refine::refine_lines_from_wire(value.refine_lines()),
        pet_spring: value.pet_spring(),
        pet_spring_expires_day: value.pet_spring_expires_day(),
        pet_aptitude: value.pet_aptitude(),
        mount_tier: value.mount_tier(),
        item_uid: 0,
        expires_at_ms: 0,
        // The message has only their text, for people to read.
        innate_affixes: Vec::new(),
        v3_enchant_id: String::new(),
        v3_enchant_value: 0,
        v3_enchant_label: value.v3_enchant_label().unwrap_or("").to_owned(),
        v3_enchant_expires_ms: 0,
        v3_enchant_remaining_secs: value.v3_enchant_remaining_secs(),
    })
}

fn model_inventory(value: WrapperInventory<'_>) -> ModelInventory {
    ModelInventory {
        source_item_receipts: Vec::new(),
        source_receipt_context: Default::default(),
        equip: value
            .equip()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag: {
            let mut slots: crate::slot_pages::SlotPages = value
                .bag()
                .into_iter()
                .flat_map(|v| v.iter().map(model_item_slot))
                .collect();
            slots.resize(slots.len().max(ModelInventory::BAG_SLOTS), None);
            slots.into()
        },
        quick: value
            .quick()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag_traversal_order: Vec::new().into(),
        quick_traversal_order: Vec::new().into(),
        craft_traversal_order: Vec::new().into(),
        next_source_instance_id: 1,
        craft: value
            .craft()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        sale: value
            .sale()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        store: {
            let mut slots: crate::slot_pages::SlotPages = value
                .store()
                .into_iter()
                .flat_map(|v| v.iter().map(model_item_slot))
                .collect();
            slots.resize(slots.len().max(ModelInventory::STORE_SLOTS), None);
            slots.into()
        },
        trade: value
            .trade()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        cursor: value.cursor().and_then(model_item_slot),
        // Older overwritten source pick-list nodes are server-private. The
        // browser receives only the Windows client's one visible cursor.
        pending_pick_items: Default::default(),
    }
}

fn model_floor_item(value: WrapperFloorItemView<'_>) -> ModelFloorItem {
    let name = value.name().unwrap_or("").to_string();
    let item = value
        .item()
        .and_then(model_item_slot)
        .unwrap_or_else(|| ModelItemSlot {
            name: name.clone(),
            quantity: 1,
            ..ModelItemSlot::default()
        });
    ModelFloorItem {
        id: value.id().unwrap_or("").to_string(),
        name,
        x: value.x(),
        y: value.y(),
        owner: value.owner().unwrap_or("").to_string(),
        item,
    }
}

fn model_npc_view(n: WrapperNpcView<'_>) -> ModelNpcView {
    ModelNpcView {
        id: n.id().unwrap_or("").to_string(),
        template_id: n.template_id().unwrap_or("").to_string(),
        spawn_id: n.spawn_id().unwrap_or("").to_string(),
        entity_kind: ModelEntityKind::from_u8(n.entity_kind().0),
        chr_file: n.chr_file().unwrap_or("").to_string(),
        direction: n.direction(),
        state: ModelEntityState::from_u8(n.state().0),
        interaction: ModelEntityInteraction::from_u8(n.interaction().0),
        monster_grade: ModelMonsterGrade::from_u8(n.monster_grade().0),
        boss_kind: ModelBossKind::from_u8(n.boss_kind().0),
        anchor_x: n.anchor_x(),
        anchor_y: n.anchor_y(),
        has_anchor: n.has_anchor(),
        home_x: n.home_x(),
        home_y: n.home_y(),
        name: n.name().unwrap_or("").to_string(),
        x: n.x(),
        y: n.y(),
        level: n.level(),
        hp: n.hp(),
        hp_max: n.hp_max(),
        element: RustWuXing::from_u8(n.element().0),
        profession: n.profession(),
        gender: n.gender(),
        asc_class: ascension_class_from_gen(n.asc_class()).unwrap_or_default(),
        menpai: n.menpai().unwrap_or("").to_string(),
        guild_name: n.guild_name().unwrap_or("").to_string(),
        guild_title: n.guild_title().unwrap_or("").to_string(),
        pk: n.pk(),
        honor: n.honor(),
        mounted: n.mounted(),
        mount_id: n.mount_id(),
        speed: n.speed(),
        flying: n.flying(),
        owner_name: n.owner_name().unwrap_or("").to_string(),
        on_sale: n.on_sale(),
        sale_ad: n.sale_ad().unwrap_or("").to_string(),
        cloth_appearance: n.cloth_appearance(),
        weapon_appearance: n.weapon_appearance(),
        cloth_class: n.cloth_class(),
        weapon_class: n.weapon_class(),
        mount_appearance: n.mount_appearance().map(crate::mount_appearance::decode),
        hidden: n.hidden(),
        active_title: n.active_title().unwrap_or("").to_string(),
        active_title_tier: n.active_title_tier(),
    }
}

fn build_floor_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    items: &[ModelFloorItem],
) -> Vec<WIPOffset<FloorItemView<'fbb>>> {
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        let id = fbb.create_shared_string(&i.id);
        let name = fbb.create_shared_string(&i.name);
        let owner = fbb.create_shared_string(&i.owner);
        let item = build_item_slot(fbb, &i.item);
        out.push(FloorItemView::create(
            fbb,
            &FloorItemViewArgs {
                id: Some(id),
                name: Some(name),
                x: i.x,
                y: i.y,
                owner: Some(owner),
                item: Some(item),
            },
        ));
    }
    out
}

fn build_char_brief<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    c: &ModelCharBrief,
) -> WIPOffset<CharBrief<'fbb>> {
    let name = fbb.create_string(&c.name);
    let map = fbb.create_string(client_map_name(&c.map));
    CharBrief::create(
        fbb,
        &CharBriefArgs {
            name: Some(name),
            level: c.level,
            profession: Profession(c.profession as u8),
            // Rust stores the original game's zero-based 0=male/1=female
            // values; the wire schema reserves 0 and uses 1=male/2=female.
            gender: Gender(match c.gender {
                ModelGender::Male => 1,
                ModelGender::Female => 2,
            }),
            map: Some(map),
            portrait: c.portrait,
        },
    )
}

fn build_char_briefs<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    chars: &[ModelCharBrief],
) -> Vec<WIPOffset<CharBrief<'fbb>>> {
    let mut out = Vec::with_capacity(chars.len());
    for c in chars {
        out.push(build_char_brief(fbb, c));
    }
    out
}

fn model_char_brief(c: WrapperCharBrief<'_>) -> ModelCharBrief {
    ModelCharBrief {
        name: c.name().unwrap_or("").to_string(),
        level: c.level(),
        profession: crate::models::Profession::from_u8(c.profession().0),
        gender: if c.gender().0 == 2 {
            ModelGender::Female
        } else {
            ModelGender::Male
        },
        map: c.map().unwrap_or("").to_string(),
        portrait: c.portrait(),
    }
}

fn build_team_members<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    members: &[ModelTeamMember],
) -> Vec<WIPOffset<TeamMember<'fbb>>> {
    let mut out = Vec::with_capacity(members.len());
    for m in members {
        let name = fbb.create_string(&m.name);
        out.push(TeamMember::create(
            fbb,
            &TeamMemberArgs {
                name: Some(name),
                level: m.level,
                profession: Profession(m.profession as u8),
                life: m.life,
                life_max: m.life_max,
                online_client: assistant_gen::ClientKind(m.online_client as u8),
                gender: gender_to_gen(m.gender),
            },
        ));
    }
    out
}

fn build_team_inspection<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    inspection: &ModelTeamInspection,
) -> WIPOffset<GenTeamInspection<'fbb>> {
    let equip_offsets = build_item_slots(fbb, &inspection.equip);
    let equip = fbb.create_vector(&equip_offsets);
    let bag_offsets = build_item_slots(fbb, &inspection.bag);
    let bag = fbb.create_vector(&bag_offsets);
    let name = fbb.create_string(&inspection.name);
    let map_id = fbb.create_string(client_map_name(&inspection.map_id));
    let flower = fbb.create_string(&inspection.flower);
    let partner = fbb.create_string(&inspection.partner);
    let master = fbb.create_string(&inspection.master);
    let prentice = fbb.create_string(&inspection.prentice);
    GenTeamInspection::create(
        fbb,
        &TeamInspectionArgs {
            kind: GenTeamInspectionKind(inspection.kind as u8),
            name: Some(name),
            map_id: Some(map_id),
            x: inspection.x,
            y: inspection.y,
            gender: gender_to_gen(inspection.gender),
            portrait: inspection.portrait,
            profession: Profession(inspection.profession as u8),
            asc_class: source_ascension_class_to_gen(inspection.asc_class),
            asc_path: inspection.asc_path,
            level: inspection.level,
            exp: inspection.exp,
            numen: inspection.numen,
            fame: inspection.fame,
            honor: inspection.honor,
            rank: inspection.rank,
            flower: Some(flower),
            married: inspection.married,
            partner: Some(partner),
            favor: inspection.favor,
            master: Some(master),
            prentice: Some(prentice),
            details_visible: inspection.details_visible,
            strength: inspection.strength,
            celerity: inspection.celerity,
            body: inspection.body,
            soul: inspection.soul,
            base_pts: inspection.base_pts,
            attack_wu_xing: inspection.attack_wu_xing as u8,
            defend_wu_xing: inspection.defend_wu_xing as u8,
            phys_atk: inspection.phys_atk,
            phys_def: inspection.phys_def,
            magic_atk: inspection.magic_atk,
            magic_def: inspection.magic_def,
            fire_atk: inspection.fire_atk,
            fire_def: inspection.fire_def,
            lightning_atk: inspection.lightning_atk,
            lightning_def: inspection.lightning_def,
            ice_atk: inspection.ice_atk,
            ice_def: inspection.ice_def,
            poison_atk: inspection.poison_atk,
            poison_def: inspection.poison_def,
            accuracy: inspection.accuracy,
            dodge: inspection.dodge,
            life: inspection.life,
            life_max: inspection.life_max,
            thew: inspection.thew,
            thew_max: inspection.thew_max,
            mana: inspection.mana,
            mana_max: inspection.mana_max,
            equip: Some(equip),
            bag: Some(bag),
            gold: inspection.gold,
        },
    )
}

fn model_team_inspection(value: WrapperTeamInspection<'_>) -> ModelTeamInspection {
    ModelTeamInspection {
        kind: ModelTeamInspectionKind::from_u8(value.kind().0),
        name: value.name().unwrap_or("").to_string(),
        map_id: value.map_id().unwrap_or("").to_string(),
        x: value.x(),
        y: value.y(),
        gender: if value.gender().0 == 2 {
            ModelGender::Female
        } else {
            ModelGender::Male
        },
        portrait: value.portrait(),
        profession: crate::models::Profession::from_u8(value.profession().0),
        asc_class: ascension_class_from_gen(value.asc_class())
            .map(|value| value as u8)
            .unwrap_or_default(),
        asc_path: value.asc_path(),
        level: value.level(),
        exp: value.exp(),
        numen: value.numen(),
        fame: value.fame(),
        honor: value.honor(),
        rank: value.rank(),
        flower: value.flower().unwrap_or("").to_string(),
        married: value.married(),
        partner: value.partner().unwrap_or("").to_string(),
        favor: value.favor(),
        master: value.master().unwrap_or("").to_string(),
        prentice: value.prentice().unwrap_or("").to_string(),
        details_visible: value.details_visible(),
        strength: value.strength(),
        celerity: value.celerity(),
        body: value.body(),
        soul: value.soul(),
        base_pts: value.base_pts(),
        attack_wu_xing: RustWuXing::from_u8(value.attack_wu_xing()),
        defend_wu_xing: RustWuXing::from_u8(value.defend_wu_xing()),
        phys_atk: value.phys_atk(),
        phys_def: value.phys_def(),
        magic_atk: value.magic_atk(),
        magic_def: value.magic_def(),
        fire_atk: value.fire_atk(),
        fire_def: value.fire_def(),
        lightning_atk: value.lightning_atk(),
        lightning_def: value.lightning_def(),
        ice_atk: value.ice_atk(),
        ice_def: value.ice_def(),
        poison_atk: value.poison_atk(),
        poison_def: value.poison_def(),
        accuracy: value.accuracy(),
        dodge: value.dodge(),
        life: value.life(),
        life_max: value.life_max(),
        thew: value.thew(),
        thew_max: value.thew_max(),
        mana: value.mana(),
        mana_max: value.mana_max(),
        equip: value
            .equip()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag: value
            .bag()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        gold: value.gold(),
    }
}

fn build_shop_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    items: &[ModelShopItemView],
) -> Vec<WIPOffset<ShopEntry<'fbb>>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let item_id = fbb.create_string(&item.item_id);
        let item_name = fbb.create_string(&item.item_name);
        out.push(ShopEntry::create(
            fbb,
            &ShopEntryArgs {
                item_id: Some(item_id),
                item_name: Some(item_name),
                unit_price: item.unit_price,
                currency: GenShopCurrency(item.currency as u8),
                stock: item.stock,
                available: item.available,
                hud_x: item.hud_x,
                hud_y: item.hud_y,
                configured_quantity: item.configured_quantity,
                item_class: item.item_class,
                quality: item.quality,
                wu_xing: wu_xing_to_gen(&item.wu_xing),
                bound: item.bound,
                appearance_flags: item.appearance_flags,
                expires_at_day: item.expires_at_day,
            },
        ));
    }
    out
}

fn build_dialogue_choices<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    choices: &[ModelDialogueChoice],
) -> Vec<WIPOffset<DialogueChoice<'fbb>>> {
    let mut out = Vec::with_capacity(choices.len());
    for choice in choices {
        let id = fbb.create_string(&choice.id);
        let label = fbb.create_string(&choice.label);
        let column_offsets: Vec<_> = choice
            .columns
            .iter()
            .map(|column| fbb.create_string(column))
            .collect();
        let columns = fbb.create_vector(&column_offsets);
        out.push(DialogueChoice::create(
            fbb,
            &DialogueChoiceArgs {
                id: Some(id),
                label: Some(label),
                columns: Some(columns),
                source_ordinal: choice.source_ordinal,
            },
        ));
    }
    out
}

fn build_dialogue_glyphs<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    glyphs: &[ModelDialogueGlyph],
) -> Vec<WIPOffset<DialogueGlyph<'fbb>>> {
    let mut out = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        out.push(DialogueGlyph::create(
            fbb,
            &DialogueGlyphArgs {
                source_offset: glyph.source_offset,
                x: glyph.x,
                line: glyph.line,
                advance: glyph.advance,
                font_index: glyph.font_index,
                color_rgb: glyph.color_rgb,
            },
        ));
    }
    out
}

fn build_dialogue_pages<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    pages: &[ModelDialoguePage],
) -> Vec<WIPOffset<DialoguePage<'fbb>>> {
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        let glyph_offsets = build_dialogue_glyphs(fbb, &page.glyphs);
        let glyphs = fbb.create_vector(&glyph_offsets);
        let plain_text = fbb.create_string(&page.plain_text);
        out.push(DialoguePage::create(
            fbb,
            &DialoguePageArgs {
                source_start: page.source_start,
                source_end: page.source_end,
                plain_text: Some(plain_text),
                glyphs: Some(glyphs),
            },
        ));
    }
    out
}

fn build_dialogue_presentation<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    presentation: &ModelDialoguePresentation,
) -> WIPOffset<DialoguePresentation<'fbb>> {
    let page_offsets = build_dialogue_pages(fbb, &presentation.pages);
    let pages = fbb.create_vector(&page_offsets);
    let speaker_text = fbb.create_string(&presentation.speaker_text);
    let resolved_portrait = fbb.create_string(&presentation.resolved_portrait);
    DialoguePresentation::create(
        fbb,
        &DialoguePresentationArgs {
            portrait_kind: GenDialoguePortraitKind(presentation.portrait_kind as u8),
            speaker_text: Some(speaker_text),
            resolved_portrait: Some(resolved_portrait),
            portrait_loaded: presentation.portrait_loaded,
            pages: Some(pages),
        },
    )
}

fn build_task_records<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    records: &[ModelTaskLifecycleRecord],
) -> Vec<WIPOffset<TaskLifecycleRecord<'fbb>>> {
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let id = fbb.create_string(&record.id);
        let title = fbb.create_string(&record.title);
        let failure_reason = fbb.create_string(&record.failure_reason);
        let task_type = fbb.create_string(&record.task_type);
        let npc_names = record
            .npc_names
            .iter()
            .map(|name| fbb.create_string(name))
            .collect::<Vec<_>>();
        let npc_names = fbb.create_vector(&npc_names);
        let requirement_text = fbb.create_string(&record.requirement_text);
        let description = fbb.create_string(&record.description);
        let reward_text = fbb.create_string(&record.reward_text);
        let activity_map = fbb.create_string(&record.activity_map);
        let hierarchy = record
            .hierarchy
            .iter()
            .map(|level| fbb.create_string(level))
            .collect::<Vec<_>>();
        let hierarchy = fbb.create_vector(&hierarchy);
        out.push(TaskLifecycleRecord::create(
            fbb,
            &TaskLifecycleRecordArgs {
                id: Some(id),
                title: Some(title),
                status: GenTaskLifecycleStatus(record.status as u8),
                step: record.step,
                cycle: record.cycle,
                completion_count: record.completion_count,
                repeatable: record.repeatable,
                failure_reason: Some(failure_reason),
                revision: record.revision,
                task_type: Some(task_type),
                npc_names: Some(npc_names),
                requirement_text: Some(requirement_text),
                description: Some(description),
                reward_text: Some(reward_text),
                activity: record.activity,
                activity_map: Some(activity_map),
                hierarchy: Some(hierarchy),
            },
        ));
    }
    out
}

fn build_task_objectives<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    objectives: &[ModelTaskObjectiveRecord],
) -> Vec<WIPOffset<TaskObjectiveRecord<'fbb>>> {
    let mut out = Vec::with_capacity(objectives.len());
    for objective in objectives {
        let id = fbb.create_string(&objective.id);
        let task_id = fbb.create_string(&objective.task_id);
        let target = fbb.create_string(&objective.target);
        out.push(TaskObjectiveRecord::create(
            fbb,
            &TaskObjectiveRecordArgs {
                id: Some(id),
                task_id: Some(task_id),
                cycle: objective.cycle,
                step: objective.step,
                kind: GenTaskObjectiveKind(objective.kind as u8),
                target: Some(target),
                required: objective.required,
                progress: objective.progress,
                complete: objective.complete,
                revision: objective.revision,
            },
        ));
    }
    out
}

fn build_task_counts<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, u32)],
) -> Vec<WIPOffset<TaskCount<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        out.push(TaskCount::create(
            fbb,
            &TaskCountArgs {
                key: Some(key),
                value: *value,
            },
        ));
    }
    out
}

fn build_task_values<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, i32)],
) -> Vec<WIPOffset<TaskVar<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        out.push(TaskVar::create(
            fbb,
            &TaskVarArgs {
                key: Some(key),
                value: *value,
            },
        ));
    }
    out
}

fn build_task_strings<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, String)],
) -> Vec<WIPOffset<TaskString<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        let value = fbb.create_string(value);
        out.push(TaskString::create(
            fbb,
            &TaskStringArgs {
                key: Some(key),
                value: Some(value),
            },
        ));
    }
    out
}

fn build_task_timers<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    timers: &[ModelTaskPresentationTimer],
) -> Vec<WIPOffset<TaskPresentationTimer<'fbb>>> {
    let mut out = Vec::with_capacity(timers.len());
    for timer in timers {
        let id = fbb.create_string(&timer.id);
        let task_id = fbb.create_string(&timer.task_id);
        let source_key = fbb.create_string(&timer.source_key);
        out.push(TaskPresentationTimer::create(
            fbb,
            &TaskPresentationTimerArgs {
                id: Some(id),
                task_id: Some(task_id),
                cycle: timer.cycle,
                step: timer.step,
                duration_seconds: timer.duration_seconds,
                source_key: Some(source_key),
                started_at_epoch_seconds: timer.started_at_epoch_seconds,
                deadline_epoch_seconds: timer.deadline_epoch_seconds,
                reliability_deviation: timer.reliability_deviation,
                revision: timer.revision,
            },
        ));
    }
    out
}

fn decode_task_values<'a>(
    values: Option<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<WrapperTaskVar<'a>>>>,
) -> Vec<(String, i32)> {
    values
        .map(|values| {
            values
                .iter()
                .map(|value| (value.key().unwrap_or("").to_string(), value.value()))
                .collect()
        })
        .unwrap_or_default()
}

// ── Server → Client ───────────────────────────────────────────────────────────

/// Encode an `S2cMsg` as a size-prefixed `S2cWrapper` FlatBuffers blob.
pub fn encode_s2c(msg: &S2cMsg) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(512);
    build_s2c_into(&mut fbb, msg);
    fbb.finished_data().to_vec()
}

fn build_s2c_into(fbb: &mut FlatBufferBuilder, msg: &S2cMsg) {
    // All string/vector offsets must be created before the struct literal that
    // contains them (FlatBuffers builder is a stack).
    let (msg_type, union_val): (AnyS2c, _) = match msg {
        S2cMsg::LoginOk { chars } => {
            let char_offs = build_char_briefs(fbb, chars);
            let chars_vec = fbb.create_vector(&char_offs);
            let inner = S2cLoginOk::create(
                fbb,
                &S2cLoginOkArgs {
                    chars: Some(chars_vec),
                },
            );
            (AnyS2c::S2cLoginOk, inner.as_union_value())
        }
        S2cMsg::LoginFail { reason } => {
            let r = fbb.create_string(reason);
            let inner = S2cLoginFail::create(fbb, &S2cLoginFailArgs { reason: Some(r) });
            (AnyS2c::S2cLoginFail, inner.as_union_value())
        }
        S2cMsg::EnterMap {
            map_id,
            x,
            y,
            direction,
            npcs,
            items,
            pk_mode,
            portals,
        } => {
            let npc_offs = build_npc_views(fbb, npcs);
            let item_offs = build_floor_items(fbb, items);
            let npcs_vec = fbb.create_vector(&npc_offs);
            let items_vec = fbb.create_vector(&item_offs);
            let portal_offs = portals
                .iter()
                .map(|portal| {
                    let to = fbb.create_string(&portal.to);
                    assistant_gen::MapPortalView::create(
                        fbb,
                        &assistant_gen::MapPortalViewArgs {
                            x: portal.x,
                            y: portal.y,
                            to: Some(to),
                        },
                    )
                })
                .collect::<Vec<_>>();
            let portals_vec = fbb.create_vector(&portal_offs);
            let map_s = fbb.create_string(client_map_name(map_id));
            let inner = S2cEnterMap::create(
                fbb,
                &S2cEnterMapArgs {
                    map_id: Some(map_s),
                    x: *x,
                    y: *y,
                    direction: *direction,
                    npcs: Some(npcs_vec),
                    items: Some(items_vec),
                    pk_mode: *pk_mode,
                    portals: Some(portals_vec),
                },
            );
            (AnyS2c::S2cEnterMap, inner.as_union_value())
        }
        S2cMsg::MapPkMode { map_id, pk_mode } => {
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cMapPkMode::create(
                fbb,
                &S2cMapPkModeArgs {
                    map_id: Some(map_id),
                    pk_mode: *pk_mode,
                },
            );
            (AnyS2c::S2cMapPkMode, inner.as_union_value())
        }
        S2cMsg::StateUpdate {
            life,
            life_max,
            mana,
            mana_max,
            thew,
            thew_max,
            dander,
            dander_max,
            level,
            exp,
            speed,
            mounted,
            mount_id,
            dead,
            item_locked,
            on_sale,
            sale_ad,
            asc_class,
            asc_path,
            profession,
            recover_life,
            recover_thew,
            recover_mana,
            recover_dander,
            status_effects,
            control,
        } => {
            let sale_ad = fbb.create_string(sale_ad);
            let status_effect_offsets = build_status_effects(fbb, status_effects);
            let status_effects = fbb.create_vector(&status_effect_offsets);
            let inner = S2cStateUpdate::create(
                fbb,
                &S2cStateUpdateArgs {
                    life: *life,
                    life_max: *life_max,
                    mana: *mana,
                    mana_max: *mana_max,
                    thew: *thew,
                    thew_max: *thew_max,
                    dander: *dander,
                    dander_max: *dander_max,
                    level: *level,
                    exp: *exp,
                    speed: *speed,
                    mounted: *mounted,
                    mount_id: *mount_id,
                    dead: *dead,
                    item_locked: *item_locked,
                    on_sale: *on_sale,
                    sale_ad: Some(sale_ad),
                    asc_class: ascension_class_to_gen(*asc_class),
                    asc_path: *asc_path as u8,
                    profession: *profession as u8,
                    recover_life: *recover_life,
                    recover_thew: *recover_thew,
                    recover_mana: *recover_mana,
                    recover_dander: *recover_dander,
                    // Retired slot (离线托管 is gone).
                    manage_time_seconds: 0,
                    status_effects: Some(status_effects),
                    speed_seconds: control.speed_seconds,
                    fixup_seconds: control.fixup_seconds,
                    faint_seconds: control.faint_seconds,
                    hide_seconds: control.hide_seconds,
                    find_hide_seconds: control.find_hide_seconds,
                    immunity_seconds: control.immunity_seconds,
                    speed_change: control.speed_change,
                },
            );
            (AnyS2c::S2cStateUpdate, inner.as_union_value())
        }
        S2cMsg::MoveResult { x, y, accepted } => {
            let inner = S2cMoveResult::create(
                fbb,
                &S2cMoveResultArgs {
                    x: *x,
                    y: *y,
                    accepted: *accepted,
                    kind: if *accepted {
                        MoveResultKind::Ack
                    } else {
                        MoveResultKind::Correction
                    },
                },
            );
            (AnyS2c::S2cMoveResult, inner.as_union_value())
        }
        S2cMsg::MoveAck { ack } => {
            let map_id = fbb.create_string(client_map_name(&ack.map_id));
            let position = build_move_point(fbb, ack.position);
            let inner = S2cMoveAck::create(
                fbb,
                &S2cMoveAckArgs {
                    acked_client_move_seq: ack.acked_client_move_seq,
                    server_move_seq: ack.server_move_seq,
                    server_time_ms: ack.server_time_ms,
                    map_id: Some(map_id),
                    kind: move_ack_kind_to_gen(ack.kind),
                    reason: move_reject_reason_to_gen(ack.reason),
                    position: Some(position),
                    direction: ack.direction,
                    speed: ack.speed,
                },
            );
            (AnyS2c::S2cMoveAck, inner.as_union_value())
        }
        S2cMsg::AttrUpdate {
            strength,
            celerity,
            body,
            soul,
            base_pts,
            phys_atk,
            magic_atk,
            phys_def,
            accuracy,
            dodge,
            life_max,
            mana_max,
            thew_max,
            magic_def,
            fight_pts,
            live_pts,
            numen,
            pk,
            fame,
            honor,
            rank,
            flower,
            married,
            partner,
            favor,
            master,
            prentice,
            attack_wu_xing,
            defend_wu_xing,
            fire_atk,
            lightning_atk,
            ice_atk,
            poison_atk,
            fire_def,
            lightning_def,
            ice_def,
            poison_def,
        } => {
            let flower = fbb.create_string(flower);
            let partner = fbb.create_string(partner);
            let master = fbb.create_string(master);
            let prentice = fbb.create_string(prentice);
            let inner = S2cAttrUpdate::create(
                fbb,
                &S2cAttrUpdateArgs {
                    strength: *strength,
                    celerity: *celerity,
                    body: *body,
                    soul: *soul,
                    base_pts: *base_pts,
                    phys_atk: *phys_atk,
                    magic_atk: *magic_atk,
                    phys_def: *phys_def,
                    accuracy: *accuracy,
                    dodge: *dodge,
                    life_max: *life_max,
                    mana_max: *mana_max,
                    thew_max: *thew_max,
                    magic_def: *magic_def,
                    fight_pts: *fight_pts,
                    live_pts: *live_pts,
                    numen: *numen,
                    pk: *pk,
                    fame: *fame,
                    honor: *honor,
                    rank: *rank,
                    flower: Some(flower),
                    married: *married,
                    partner: Some(partner),
                    favor: *favor,
                    master: Some(master),
                    prentice: Some(prentice),
                    attack_wu_xing: wu_xing_to_gen(attack_wu_xing),
                    defend_wu_xing: wu_xing_to_gen(defend_wu_xing),
                    fire_atk: *fire_atk,
                    lightning_atk: *lightning_atk,
                    ice_atk: *ice_atk,
                    poison_atk: *poison_atk,
                    fire_def: *fire_def,
                    lightning_def: *lightning_def,
                    ice_def: *ice_def,
                    poison_def: *poison_def,
                },
            );
            (AnyS2c::S2cAttrUpdate, inner.as_union_value())
        }
        S2cMsg::Inventory {
            inv,
            gold,
            store_gold,
            item_gold,
            cloth_appearance,
            weapon_appearance,
        } => {
            let equip_offsets = build_item_slots(fbb, &inv.equip);
            let bag_end = inv.bag.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
            let bag_offsets = build_item_slots(fbb, inv.bag.iter().take(bag_end));
            let quick_offsets = build_item_slots(fbb, &inv.quick);
            let craft_offsets = build_item_slots(fbb, &inv.craft);
            let sale_offsets = build_item_slots(fbb, &inv.sale);
            let store_end = inv.store.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
            let store_offsets = build_item_slots(fbb, inv.store.iter().take(store_end));
            let trade_offsets = build_item_slots(fbb, &inv.trade);
            let equip = fbb.create_vector(&equip_offsets);
            let bag = fbb.create_vector(&bag_offsets);
            let quick = fbb.create_vector(&quick_offsets);
            let craft = fbb.create_vector(&craft_offsets);
            let sale = fbb.create_vector(&sale_offsets);
            let store = fbb.create_vector(&store_offsets);
            let trade = fbb.create_vector(&trade_offsets);
            let cursor_value = inv.cursor.clone().unwrap_or_default();
            let cursor = build_item_slot(fbb, &cursor_value);
            let inventory = GenInventory::create(
                fbb,
                &GenInventoryArgs {
                    equip: Some(equip),
                    bag: Some(bag),
                    quick: Some(quick),
                    craft: Some(craft),
                    cursor: Some(cursor),
                    sale: Some(sale),
                    store: Some(store),
                    trade: Some(trade),
                },
            );
            let inner = S2cInventory::create(
                fbb,
                &S2cInventoryArgs {
                    inventory: Some(inventory),
                    changes: None,
                    revision: 0,
                    gold: *gold,
                    store_gold: *store_gold,
                    item_gold: *item_gold,
                    cloth_appearance: *cloth_appearance,
                    weapon_appearance: *weapon_appearance,
                },
            );
            (AnyS2c::S2cInventory, inner.as_union_value())
        }
        S2cMsg::MountAppearance { sprite } => {
            let inner = crate::mount_appearance::encode(fbb, sprite.as_ref());
            (AnyS2c::S2cMountAppearance, inner.as_union_value())
        }
        S2cMsg::EquipmentUpgradePreview(_) | S2cMsg::EquipmentUpgradeResult(_) => {
            crate::equipment_upgrade::encode_s2c(fbb, msg)
        }
        S2cMsg::EquipmentRefineState(state) => crate::equipment_refine::encode_s2c(fbb, state),
        S2cMsg::EquipmentInlayState(state) => crate::equipment_inlay::encode_s2c(fbb, state),
        S2cMsg::EquipmentRecycleState(state) => crate::equipment_recycle::encode_s2c(fbb, state),
        S2cMsg::GoldUpdate { gold, store_gold } => {
            let inner = S2cGoldUpdate::create(
                fbb,
                &S2cGoldUpdateArgs {
                    gold: *gold,
                    store_gold: *store_gold,
                },
            );
            (AnyS2c::S2cGoldUpdate, inner.as_union_value())
        }
        S2cMsg::NpcUpdate { id, hp } => {
            let id = fbb.create_string(id);
            let inner = S2cNpcUpdate::create(
                fbb,
                &S2cNpcUpdateArgs {
                    id: Some(id),
                    hp: *hp,
                },
            );
            (AnyS2c::S2cNpcUpdate, inner.as_union_value())
        }
        S2cMsg::NpcDied {
            id,
            name,
            drops,
            life_before_death,
        } => {
            let mut drop_offs = Vec::with_capacity(drops.len());
            for d in drops {
                drop_offs.push(fbb.create_string(d));
            }
            let drops_vec = fbb.create_vector(&drop_offs);
            let id = fbb.create_string(id);
            let name = fbb.create_string(name);
            let inner = S2cNpcDied::create(
                fbb,
                &S2cNpcDiedArgs {
                    id: Some(id),
                    name: Some(name),
                    drops: Some(drops_vec),
                    life_before_death: *life_before_death,
                },
            );
            (AnyS2c::S2cNpcDied, inner.as_union_value())
        }
        S2cMsg::NpcSpawned { npc } => {
            let npc = build_npc_views(fbb, std::slice::from_ref(npc))
                .pop()
                .expect("single NPC view");
            let inner = S2cNpcSpawned::create(fbb, &S2cNpcSpawnedArgs { npc: Some(npc) });
            (AnyS2c::S2cNpcSpawned, inner.as_union_value())
        }
        S2cMsg::NpcVisibility {
            map_id,
            origin_x,
            origin_y,
            npcs,
            items,
        } => {
            let npc_offs = build_npc_views(fbb, npcs);
            let npcs_vec = fbb.create_vector(&npc_offs);
            let item_offs = build_floor_items(fbb, items);
            let items_vec = fbb.create_vector(&item_offs);
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cNpcVisibility::create(
                fbb,
                &S2cNpcVisibilityArgs {
                    map_id: Some(map_id),
                    origin_x: *origin_x,
                    origin_y: *origin_y,
                    npcs: Some(npcs_vec),
                    items: Some(items_vec),
                },
            );
            (AnyS2c::S2cNpcVisibility, inner.as_union_value())
        }
        S2cMsg::NpcChanged { npc } => {
            let npc = build_npc_views(fbb, std::slice::from_ref(npc))
                .pop()
                .expect("single NPC view");
            let inner = S2cNpcChanged::create(fbb, &S2cNpcChangedArgs { npc: Some(npc) });
            (AnyS2c::S2cNpcChanged, inner.as_union_value())
        }
        S2cMsg::NpcDespawned { id } => {
            let id = fbb.create_string(id);
            let inner = S2cNpcDespawned::create(fbb, &S2cNpcDespawnedArgs { id: Some(id) });
            (AnyS2c::S2cNpcDespawned, inner.as_union_value())
        }
        S2cMsg::PlayerRun {
            id,
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            let id = fbb.create_string(id);
            let inner = S2cPlayerRun::create(
                fbb,
                &S2cPlayerRunArgs {
                    id: Some(id),
                    x: *x,
                    y: *y,
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                    speed: *speed,
                },
            );
            (AnyS2c::S2cPlayerRun, inner.as_union_value())
        }
        S2cMsg::PlayerJump {
            entity_id,
            from_x,
            from_y,
            to_x,
            to_y,
        } => crate::jump::encode_s2c(fbb, entity_id, (*from_x, *from_y), (*to_x, *to_y)),
        S2cMsg::StageCleared {
            activity,
            stage,
            stages,
            finished,
            title,
        } => crate::stage_clear::encode_s2c(fbb, *activity, *stage, *stages, *finished, title),
        S2cMsg::PlayerStand {
            id,
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            let id = fbb.create_string(id);
            let contact_name = fbb.create_string(contact_name);
            let inner = S2cPlayerStand::create(
                fbb,
                &S2cPlayerStandArgs {
                    id: Some(id),
                    x: *x,
                    y: *y,
                    direction: *direction,
                    appearance_action: *appearance_action,
                    contact_name: Some(contact_name),
                },
            );
            (AnyS2c::S2cPlayerStand, inner.as_union_value())
        }
        S2cMsg::EntityMovement { movement } => {
            let entity_id = fbb.create_string(&movement.entity_id);
            let map_id = fbb.create_string(client_map_name(&movement.map_id));
            let from = build_move_point(fbb, movement.from);
            let to = build_move_point(fbb, movement.to);
            let inner = S2cEntityMovement::create(
                fbb,
                &S2cEntityMovementArgs {
                    entity_id: Some(entity_id),
                    map_id: Some(map_id),
                    server_move_seq: movement.server_move_seq,
                    server_time_ms: movement.server_time_ms,
                    kind: entity_move_kind_to_gen(movement.kind),
                    from: Some(from),
                    to: Some(to),
                    speed: movement.speed,
                    direction: movement.direction,
                    mounted: movement.mounted,
                },
            );
            (AnyS2c::S2cEntityMovement, inner.as_union_value())
        }
        S2cMsg::ActorMotionPlan { plan } => {
            let actor_id = fbb.create_string(&plan.actor_id);
            let map_id = fbb.create_string(client_map_name(&plan.map_id));
            let from = build_move_point(fbb, plan.from);
            let mut waypoint_offsets = Vec::with_capacity(plan.waypoints.len());
            for point in &plan.waypoints {
                waypoint_offsets.push(build_move_point(fbb, *point));
            }
            let waypoints = fbb.create_vector(&waypoint_offsets);
            let requested_destination = plan
                .requested_destination
                .map(|point| build_move_point(fbb, point));
            let plan = assistant_gen::ActorMotionPlan::create(
                fbb,
                &assistant_gen::ActorMotionPlanArgs {
                    movement_id: plan.movement_id,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_started_at_ms: plan.server_started_at_ms,
                    from: Some(from),
                    waypoints: Some(waypoints),
                    speed: plan.speed,
                    direction: plan.direction,
                    mounted: plan.mounted,
                    source: motion_plan_source_to_gen(plan.source),
                    run_id: plan.run_id,
                    assistant_runtime_revision: plan.assistant_runtime_revision,
                    requested_destination,
                },
            );
            let inner = assistant_gen::S2cActorMotionPlan::create(
                fbb,
                &assistant_gen::S2cActorMotionPlanArgs { plan: Some(plan) },
            );
            (AnyS2c::S2cActorMotionPlan, inner.as_union_value())
        }
        S2cMsg::ActorRunReaffirmed { reaffirmed } => {
            let actor_id = fbb.create_string(&reaffirmed.actor_id);
            let map_id = fbb.create_string(client_map_name(&reaffirmed.map_id));
            let position = build_move_point(fbb, reaffirmed.position);
            let destination = build_move_point(fbb, reaffirmed.destination);
            let inner = assistant_gen::S2cActorRunReaffirmed::create(
                fbb,
                &assistant_gen::S2cActorRunReaffirmedArgs {
                    movement_id: reaffirmed.movement_id,
                    reaffirm_seq: reaffirmed.reaffirm_seq,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_time_ms: reaffirmed.server_time_ms,
                    position: Some(position),
                    destination: Some(destination),
                    speed: reaffirmed.speed,
                    run_id: reaffirmed.run_id,
                    assistant_runtime_revision: reaffirmed.assistant_runtime_revision,
                },
            );
            (AnyS2c::S2cActorRunReaffirmed, inner.as_union_value())
        }
        S2cMsg::ActorMotionStopped {
            movement_id,
            actor_id,
            map_id,
            server_time_ms,
            position,
            direction,
            reason,
        } => {
            let actor_id = fbb.create_string(actor_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let position = build_move_point(fbb, *position);
            let inner = assistant_gen::S2cActorMotionStopped::create(
                fbb,
                &assistant_gen::S2cActorMotionStoppedArgs {
                    movement_id: *movement_id,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_time_ms: *server_time_ms,
                    position: Some(position),
                    direction: *direction,
                    reason: motion_stop_reason_to_gen(*reason),
                },
            );
            (AnyS2c::S2cActorMotionStopped, inner.as_union_value())
        }
        S2cMsg::PlayerSit { id } => {
            let id = fbb.create_string(id);
            let inner = S2cPlayerSit::create(fbb, &S2cPlayerSitArgs { id: Some(id) });
            (AnyS2c::S2cPlayerSit, inner.as_union_value())
        }
        S2cMsg::ActionResult {
            kind,
            result,
            actor_id,
            target_id,
            ability,
            actor_x,
            actor_y,
            target_x,
            target_y,
            direction,
            damage,
            target_life,
            target_life_max,
            critical,
            item_name,
            quantity,
            map_id,
            reason,
            skill_id,
            client_action_id,
        } => {
            let actor_id = fbb.create_string(actor_id);
            let target_id = fbb.create_string(target_id);
            let ability = fbb.create_string(ability);
            let item_name = fbb.create_string(item_name);
            let map_id = fbb.create_string(client_map_name(map_id));
            let reason = fbb.create_string(reason);
            let skill_id = fbb.create_string(skill_id);
            let inner = S2cActionResult::create(
                fbb,
                &S2cActionResultArgs {
                    kind: GenActionKind(*kind as u8),
                    result: GenActionResult(*result as u8),
                    actor_id: Some(actor_id),
                    target_id: Some(target_id),
                    ability: Some(ability),
                    actor_x: *actor_x,
                    actor_y: *actor_y,
                    target_x: *target_x,
                    target_y: *target_y,
                    direction: *direction,
                    damage: *damage,
                    target_life: *target_life,
                    target_life_max: *target_life_max,
                    critical: *critical,
                    item_name: Some(item_name),
                    quantity: *quantity,
                    map_id: Some(map_id),
                    reason: Some(reason),
                    skill_id: Some(skill_id),
                    client_action_id: *client_action_id,
                },
            );
            (AnyS2c::S2cActionResult, inner.as_union_value())
        }
        S2cMsg::SkillPresentation {
            kind,
            cast_id,
            geometry_seed,
            actor_id,
            target_id,
            skill_id,
            level,
            actor_x,
            actor_y,
            target_x,
            target_y,
            direction,
            geometry_phase,
            retire_x,
            retire_y,
            explode,
            map_id,
            timer_carry,
            duration_ms,
        } => {
            let cast_id = fbb.create_string(cast_id);
            let geometry_seed = fbb.create_string(geometry_seed);
            let actor_id = fbb.create_string(actor_id);
            let target_id = fbb.create_string(target_id);
            let skill_id = fbb.create_string(skill_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cSkillPresentation::create(
                fbb,
                &S2cSkillPresentationArgs {
                    kind: GenSkillPresentationKind(*kind as u8),
                    cast_id: Some(cast_id),
                    geometry_seed: Some(geometry_seed),
                    actor_id: Some(actor_id),
                    target_id: Some(target_id),
                    skill_id: Some(skill_id),
                    level: *level,
                    actor_x: *actor_x,
                    actor_y: *actor_y,
                    target_x: *target_x,
                    target_y: *target_y,
                    direction: *direction,
                    geometry_phase: *geometry_phase,
                    retire_x: *retire_x,
                    retire_y: *retire_y,
                    explode: *explode,
                    map_id: Some(map_id),
                    timer_carry: *timer_carry,
                    duration_ms: *duration_ms,
                },
            );
            (AnyS2c::S2cSkillPresentation, inner.as_union_value())
        }
        S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            sequence,
            from_level,
            target_level,
            step_ms,
            first_step_immediate,
            requires_completion,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let fade_id = fbb.create_string(fade_id);
            let sequence = fbb.create_string(sequence);
            let inner = S2cScreenFade::create(
                fbb,
                &S2cScreenFadeArgs {
                    interaction_id: Some(interaction_id),
                    fade_id: Some(fade_id),
                    sequence: Some(sequence),
                    from_level: *from_level,
                    target_level: *target_level,
                    step_ms: *step_ms,
                    first_step_immediate: *first_step_immediate,
                    requires_completion: *requires_completion,
                },
            );
            (AnyS2c::S2cScreenFade, inner.as_union_value())
        }
        S2cMsg::MapPresentation {
            event_id,
            map_id,
            kind,
            definition_id,
        } => {
            let event_id = fbb.create_string(event_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let definition_id = fbb.create_string(definition_id);
            let inner = S2cMapPresentation::create(
                fbb,
                &S2cMapPresentationArgs {
                    event_id: Some(event_id),
                    map_id: Some(map_id),
                    kind: GenMapPresentationKind(*kind as u8),
                    definition_id: Some(definition_id),
                },
            );
            (AnyS2c::S2cMapPresentation, inner.as_union_value())
        }
        S2cMsg::VisibleTaskLogDeleted { event_id, task_id } => {
            let event_id = fbb.create_string(event_id);
            let task_id = fbb.create_string(task_id);
            let inner = S2cVisibleTaskLogDeleted::create(
                fbb,
                &S2cVisibleTaskLogDeletedArgs {
                    event_id: Some(event_id),
                    task_id: Some(task_id),
                },
            );
            (AnyS2c::S2cVisibleTaskLogDeleted, inner.as_union_value())
        }
        S2cMsg::TaskPanel {
            kind,
            value,
            npc_id,
        } => {
            let value = fbb.create_string(value);
            let npc_id = fbb.create_string(npc_id);
            let inner = S2cTaskPanel::create(
                fbb,
                &S2cTaskPanelArgs {
                    kind: GenTaskPanelKind(*kind as u8),
                    value: Some(value),
                    npc_id: Some(npc_id),
                },
            );
            (AnyS2c::S2cTaskPanel, inner.as_union_value())
        }
        S2cMsg::PlayerRenamed {
            old_name,
            new_name,
            self_renamed,
        } => {
            let old_name = fbb.create_string(old_name);
            let new_name = fbb.create_string(new_name);
            let inner = S2cPlayerRenamed::create(
                fbb,
                &S2cPlayerRenamedArgs {
                    old_name: Some(old_name),
                    new_name: Some(new_name),
                    self_renamed: *self_renamed,
                },
            );
            (AnyS2c::S2cPlayerRenamed, inner.as_union_value())
        }
        S2cMsg::Chat {
            channel,
            from,
            to,
            text,
        } => {
            let from_s = fbb.create_string(from);
            let to_s = fbb.create_string(to);
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(*channel),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: None,
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::ChatShown {
            channel,
            from,
            to,
            text,
            item,
        } => {
            let from_s = fbb.create_string(from);
            let to_s = fbb.create_string(to);
            let text_s = fbb.create_string(text);
            let shown = build_item_slot(fbb, item);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(*channel),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: Some(shown),
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::ItemReceived { text } => {
            let from_s = fbb.create_string("");
            let to_s = fbb.create_string("");
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(crate::chat_channel::SYSTEM),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: true,
                    shown: None,
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::SystemLine { kind, text } => {
            let from_s = fbb.create_string("");
            let to_s = fbb.create_string("");
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(crate::chat_channel::SYSTEM),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: None,
                    system_kind: system_kind_to_gen(*kind),
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::SkillList {
            skills,
            quick_skill_ids,
        } => {
            let skill_offsets = build_skill_entries(fbb, skills);
            let skills = fbb.create_vector(&skill_offsets);
            let quick_skill_offsets: Vec<_> = quick_skill_ids
                .iter()
                .map(|skill_id| fbb.create_string(skill_id))
                .collect();
            let quick_skill_ids = fbb.create_vector(&quick_skill_offsets);
            let inner = S2cSkillList::create(
                fbb,
                &S2cSkillListArgs {
                    skills: Some(skills),
                    quick_skill_ids: Some(quick_skill_ids),
                },
            );
            (AnyS2c::S2cSkillList, inner.as_union_value())
        }
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            npc_id,
            kind,
            speaker,
            portrait,
            text,
            choices,
            input_max_bytes,
            requires_response,
            allow_cancel,
            password_input,
            presentation,
        } => {
            let choice_offsets = build_dialogue_choices(fbb, choices);
            let choices = fbb.create_vector(&choice_offsets);
            let presentation = build_dialogue_presentation(fbb, presentation);
            let interaction_id = fbb.create_string(interaction_id);
            let node_id = fbb.create_string(node_id);
            let npc_id = fbb.create_string(npc_id);
            let speaker = fbb.create_string(speaker);
            let portrait = fbb.create_string(portrait);
            let text = fbb.create_string(text);
            let inner = S2cDialogueNode::create(
                fbb,
                &S2cDialogueNodeArgs {
                    interaction_id: Some(interaction_id),
                    node_id: Some(node_id),
                    npc_id: Some(npc_id),
                    kind: GenDialogueNodeKind(*kind as u8),
                    speaker: Some(speaker),
                    portrait: Some(portrait),
                    text: Some(text),
                    choices: Some(choices),
                    input_max_bytes: *input_max_bytes,
                    requires_response: *requires_response,
                    allow_cancel: *allow_cancel,
                    password_input: *password_input,
                    presentation: Some(presentation),
                },
            );
            (AnyS2c::S2cDialogueNode, inner.as_union_value())
        }
        S2cMsg::TaskSnapshot {
            transition_seq,
            server_time_epoch_seconds,
            records,
            objectives,
            variables,
            strings,
            source_logs,
            source_kill_counts,
            timers,
            first_inventory_counts,
        } => {
            let records = build_task_records(fbb, records);
            let records = fbb.create_vector(&records);
            let objectives = build_task_objectives(fbb, objectives);
            let objectives = fbb.create_vector(&objectives);
            let variables = build_task_values(fbb, variables);
            let variables = fbb.create_vector(&variables);
            let source_logs = build_task_values(fbb, source_logs);
            let source_logs = fbb.create_vector(&source_logs);
            let source_kill_counts = build_task_counts(fbb, source_kill_counts);
            let source_kill_counts = fbb.create_vector(&source_kill_counts);
            let strings = build_task_strings(fbb, strings);
            let strings = fbb.create_vector(&strings);
            let timers = build_task_timers(fbb, timers);
            let timers = fbb.create_vector(&timers);
            let first_inventory_counts = build_task_counts(fbb, first_inventory_counts);
            let first_inventory_counts = fbb.create_vector(&first_inventory_counts);
            let inner = S2cTaskSnapshot::create(
                fbb,
                &S2cTaskSnapshotArgs {
                    transition_seq: *transition_seq,
                    server_time_epoch_seconds: *server_time_epoch_seconds,
                    records: Some(records),
                    variables: Some(variables),
                    strings: Some(strings),
                    source_logs: Some(source_logs),
                    objectives: Some(objectives),
                    source_kill_counts: Some(source_kill_counts),
                    timers: Some(timers),
                    first_inventory_counts: Some(first_inventory_counts),
                },
            );
            (AnyS2c::S2cTaskSnapshot, inner.as_union_value())
        }
        S2cMsg::LevelUp { level, base_pts } => {
            let inner = S2cLevelUp::create(
                fbb,
                &S2cLevelUpArgs {
                    level: *level,
                    base_pts: *base_pts,
                },
            );
            (AnyS2c::S2cLevelUp, inner.as_union_value())
        }
        S2cMsg::FloorItem { item, appeared } => {
            let id = fbb.create_string(&item.id);
            let name = fbb.create_string(&item.name);
            let owner = fbb.create_string(&item.owner);
            let instance = build_item_slot(fbb, &item.item);
            let item_off = FloorItemView::create(
                fbb,
                &FloorItemViewArgs {
                    id: Some(id),
                    name: Some(name),
                    x: item.x,
                    y: item.y,
                    owner: Some(owner),
                    item: Some(instance),
                },
            );
            let inner = S2cFloorItem::create(
                fbb,
                &S2cFloorItemArgs {
                    item: Some(item_off),
                    appeared: *appeared,
                },
            );
            (AnyS2c::S2cFloorItem, inner.as_union_value())
        }
        S2cMsg::TeamUpdate {
            leader,
            members,
            exp_mode,
            item_mode,
            inspection,
        } => {
            let member_offs = build_team_members(fbb, members);
            let members_vec = fbb.create_vector(&member_offs);
            let leader_s = fbb.create_string(leader);
            let inspection = inspection
                .as_deref()
                .map(|inspection| build_team_inspection(fbb, inspection));
            let inner = S2cTeamUpdate::create(
                fbb,
                &S2cTeamUpdateArgs {
                    leader: Some(leader_s),
                    members: Some(members_vec),
                    exp_mode: *exp_mode,
                    item_mode: *item_mode,
                    inspection,
                },
            );
            (AnyS2c::S2cTeamUpdate, inner.as_union_value())
        }
        S2cMsg::TeamInvitation { leader, active } => {
            let leader = fbb.create_string(leader);
            let inner = S2cTeamInvitation::create(
                fbb,
                &S2cTeamInvitationArgs {
                    leader: Some(leader),
                    active: *active,
                },
            );
            (AnyS2c::S2cTeamInvitation, inner.as_union_value())
        }
        S2cMsg::TeamApplication { applicant, active } => {
            let applicant = fbb.create_string(applicant);
            let inner = S2cTeamApplication::create(
                fbb,
                &S2cTeamApplicationArgs {
                    applicant: Some(applicant),
                    active: *active,
                },
            );
            (AnyS2c::S2cTeamApplication, inner.as_union_value())
        }
        S2cMsg::ShopList {
            shop_id,
            kind,
            npc_id,
            npc_name,
            items,
        } => {
            let item_offsets = build_shop_items(fbb, items);
            let items = fbb.create_vector(&item_offsets);
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let npc_name = fbb.create_string(npc_name);
            let inner = S2cShopList::create(
                fbb,
                &S2cShopListArgs {
                    shop_id: Some(shop_id),
                    kind: GenShopKind(*kind as u8),
                    npc_id: Some(npc_id),
                    npc_name: Some(npc_name),
                    items: Some(items),
                },
            );
            (AnyS2c::S2cShopList, inner.as_union_value())
        }
        S2cMsg::ShopResult {
            ok,
            reason,
            shop_id,
            item_name,
            quantity,
            currency,
            unit_price,
            total_price,
            gold,
            store_gold,
            item_gold,
        } => {
            let reason = fbb.create_string(reason);
            let shop_id = fbb.create_string(shop_id);
            let item_name = fbb.create_string(item_name);
            let inner = S2cShopResult::create(
                fbb,
                &S2cShopResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    shop_id: Some(shop_id),
                    item_name: Some(item_name),
                    quantity: *quantity,
                    currency: GenShopCurrency(*currency as u8),
                    unit_price: *unit_price,
                    total_price: *total_price,
                    gold: *gold,
                    store_gold: *store_gold,
                    item_gold: *item_gold,
                },
            );
            (AnyS2c::S2cShopResult, inner.as_union_value())
        }
        S2cMsg::VendingView {
            seller_id,
            seller_name,
            advertisement,
            listings,
        } => {
            let listing_offsets = build_vending_listings(fbb, listings);
            let listings = fbb.create_vector(&listing_offsets);
            let seller_id = fbb.create_string(seller_id);
            let seller_name = fbb.create_string(seller_name);
            let advertisement = fbb.create_string(advertisement);
            let inner = S2cVendingView::create(
                fbb,
                &S2cVendingViewArgs {
                    seller_id: Some(seller_id),
                    seller_name: Some(seller_name),
                    advertisement: Some(advertisement),
                    listings: Some(listings),
                },
            );
            (AnyS2c::S2cVendingView, inner.as_union_value())
        }
        S2cMsg::VendingResult {
            command,
            ok,
            reason,
            seller_id,
            slot,
            item_name,
            quantity,
            unit_price,
            total_price,
            gold,
            on_sale,
            advertisement,
            buyer_name,
        } => {
            let reason = fbb.create_string(reason);
            let seller_id = fbb.create_string(seller_id);
            let item_name = fbb.create_string(item_name);
            let advertisement = fbb.create_string(advertisement);
            let buyer_name = fbb.create_string(buyer_name);
            let inner = S2cVendingResult::create(
                fbb,
                &S2cVendingResultArgs {
                    command: GenVendingCommand(*command as u8),
                    ok: *ok,
                    reason: Some(reason),
                    seller_id: Some(seller_id),
                    slot: *slot,
                    item_name: Some(item_name),
                    quantity: *quantity,
                    unit_price: *unit_price,
                    total_price: *total_price,
                    gold: *gold,
                    on_sale: *on_sale,
                    advertisement: Some(advertisement),
                    buyer_name: Some(buyer_name),
                },
            );
            (AnyS2c::S2cVendingResult, inner.as_union_value())
        }
        S2cMsg::VendingWords {
            seller_id,
            seller_name,
            words,
        } => {
            let mut word_offsets = Vec::with_capacity(words.len());
            for row in words {
                let author = fbb.create_string(&row.author);
                let word = fbb.create_string(&row.word);
                word_offsets.push(GenVendingWord::create(
                    fbb,
                    &GenVendingWordArgs {
                        author: Some(author),
                        word: Some(word),
                    },
                ));
            }
            let words = fbb.create_vector(&word_offsets);
            let seller_id = fbb.create_string(seller_id);
            let seller_name = fbb.create_string(seller_name);
            let inner = S2cVendingWords::create(
                fbb,
                &S2cVendingWordsArgs {
                    seller_id: Some(seller_id),
                    seller_name: Some(seller_name),
                    words: Some(words),
                },
            );
            (AnyS2c::S2cVendingWords, inner.as_union_value())
        }
        S2cMsg::TradeInvitation {
            requester_id,
            requester_name,
        } => {
            let requester_id = fbb.create_string(requester_id);
            let requester_name = fbb.create_string(requester_name);
            let inner = S2cTradeInvitation::create(
                fbb,
                &S2cTradeInvitationArgs {
                    requester_id: Some(requester_id),
                    requester_name: Some(requester_name),
                },
            );
            (AnyS2c::S2cTradeInvitation, inner.as_union_value())
        }
        S2cMsg::TradeState {
            active,
            completed,
            session_id,
            partner_name,
            self_items,
            partner_items,
            self_gold,
            partner_gold,
            self_locked,
            partner_locked,
            self_confirmed,
            partner_confirmed,
            reason,
        } => {
            let self_item_offsets = build_trade_offer_items(fbb, self_items);
            let self_items = fbb.create_vector(&self_item_offsets);
            let partner_item_offsets = build_trade_offer_items(fbb, partner_items);
            let partner_items = fbb.create_vector(&partner_item_offsets);
            let session_id = fbb.create_string(session_id);
            let partner_name = fbb.create_string(partner_name);
            let reason = fbb.create_string(reason);
            let inner = S2cTradeState::create(
                fbb,
                &S2cTradeStateArgs {
                    active: *active,
                    completed: *completed,
                    session_id: Some(session_id),
                    partner_name: Some(partner_name),
                    self_items: Some(self_items),
                    partner_items: Some(partner_items),
                    self_gold: *self_gold,
                    partner_gold: *partner_gold,
                    self_locked: *self_locked,
                    partner_locked: *partner_locked,
                    self_confirmed: *self_confirmed,
                    partner_confirmed: *partner_confirmed,
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cTradeState, inner.as_union_value())
        }
        S2cMsg::CraftResult {
            phase,
            ok,
            action,
            operation,
            recipe,
            output,
            quantity,
            consumed,
            reason,
            delay_seconds,
            gold,
            numen,
            skill_name,
            skill_level,
            skill_exp,
            remaining,
        } => {
            let operation = fbb.create_string(operation);
            let recipe = fbb.create_string(recipe);
            let output = fbb.create_string(output);
            let reason = fbb.create_string(reason);
            let skill_name = fbb.create_string(skill_name);
            let consumed_offsets: Vec<_> = consumed
                .iter()
                .map(|value| fbb.create_string(value))
                .collect();
            let consumed = fbb.create_vector(&consumed_offsets);
            let inner = S2cCraftResult::create(
                fbb,
                &S2cCraftResultArgs {
                    ok: *ok,
                    output_item: Some(output),
                    consumed: Some(consumed),
                    reason: Some(reason),
                    phase: GenCraftPhase(*phase as u8),
                    action: *action,
                    operation: Some(operation),
                    recipe: Some(recipe),
                    quantity: *quantity,
                    delay_seconds: *delay_seconds,
                    gold: *gold,
                    numen: *numen,
                    skill_name: Some(skill_name),
                    skill_level: *skill_level,
                    skill_exp: *skill_exp,
                    remaining: *remaining,
                },
            );
            (AnyS2c::S2cCraftResult, inner.as_union_value())
        }
        S2cMsg::Kick { reason } => {
            let r = fbb.create_string(reason);
            let inner = S2cKick::create(fbb, &S2cKickArgs { reason: Some(r) });
            (AnyS2c::S2cKick, inner.as_union_value())
        }
        S2cMsg::PkUpdate {
            pk,
            honor,
            fame,
            feud_lock_remaining_ms,
            is_red,
        } => {
            let inner = S2cPkUpdate::create(
                fbb,
                &S2cPkUpdateArgs {
                    pk: *pk,
                    honor: *honor,
                    fame: *fame,
                    feud_lock_remaining_ms: *feud_lock_remaining_ms,
                    is_red: *is_red,
                },
            );
            (AnyS2c::S2cPkUpdate, inner.as_union_value())
        }
        S2cMsg::PlayerHit {
            target,
            attacker,
            damage,
            element,
            is_crit,
            is_miss,
        } => {
            let target = fbb.create_string(target);
            let attacker = fbb.create_string(attacker);
            let inner = S2cPlayerHit::create(
                fbb,
                &S2cPlayerHitArgs {
                    target_name: Some(target),
                    attacker_name: Some(attacker),
                    damage: *damage,
                    element: wu_xing_to_gen(element),
                    is_crit: *is_crit,
                    is_miss: *is_miss,
                },
            );
            (AnyS2c::S2cPlayerHit, inner.as_union_value())
        }
        S2cMsg::QuestResult {
            npc_name,
            messages,
            items,
            exp,
            gold_delta,
            gold,
        } => {
            let npc_name = fbb.create_string(npc_name);
            let message_offsets: Vec<_> = messages
                .iter()
                .map(|message| fbb.create_string(message))
                .collect();
            let messages = fbb.create_vector(&message_offsets);
            let mut item_offsets = Vec::with_capacity(items.len());
            for (name, quantity) in items {
                let name = fbb.create_string(name);
                item_offsets.push(QuestItem::create(
                    fbb,
                    &QuestItemArgs {
                        name: Some(name),
                        quantity: *quantity,
                    },
                ));
            }
            let items_given = fbb.create_vector(&item_offsets);
            let inner = S2cQuestResult::create(
                fbb,
                &S2cQuestResultArgs {
                    npc_name: Some(npc_name),
                    messages: Some(messages),
                    items_given: Some(items_given),
                    exp_gained: *exp,
                    gold_delta: *gold_delta,
                    gold: *gold,
                },
            );
            (AnyS2c::S2cQuestResult, inner.as_union_value())
        }
        S2cMsg::FriendList { friends } => {
            let mut friend_offsets = Vec::with_capacity(friends.len());
            for friend in friends {
                let name = fbb.create_string(&friend.name);
                let map = fbb.create_string(client_map_name(&friend.map));
                friend_offsets.push(FriendEntry::create(
                    fbb,
                    &FriendEntryArgs {
                        name: Some(name),
                        online: friend.online,
                        map: Some(map),
                        favor: friend.favor,
                        other_favor: friend.other_favor,
                        online_client: assistant_gen::ClientKind(friend.online_client as u8),
                    },
                ));
            }
            let friends = fbb.create_vector(&friend_offsets);
            let inner = S2cFriendList::create(
                fbb,
                &S2cFriendListArgs {
                    friends: Some(friends),
                },
            );
            (AnyS2c::S2cFriendList, inner.as_union_value())
        }
        S2cMsg::FriendProfile {
            name,
            favor,
            level,
            fame,
            partner,
            profession,
            guild,
            relation,
            location,
            portrait,
            gender,
            married,
        } => {
            let name = fbb.create_string(name);
            let partner = fbb.create_string(partner);
            let profession = fbb.create_string(profession);
            let guild = fbb.create_string(guild);
            let relation = fbb.create_string(relation);
            let location = fbb.create_string(client_map_name(location));
            let inner = S2cFriendProfile::create(
                fbb,
                &S2cFriendProfileArgs {
                    name: Some(name),
                    favor: *favor,
                    level: *level,
                    fame: *fame,
                    partner: Some(partner),
                    profession: Some(profession),
                    guild: Some(guild),
                    relation: Some(relation),
                    location: Some(location),
                    portrait: *portrait,
                    gender: gender_to_gen(*gender),
                    married: *married,
                },
            );
            (AnyS2c::S2cFriendProfile, inner.as_union_value())
        }
        S2cMsg::FriendInvitation { requester, active } => {
            let requester = fbb.create_string(requester);
            let inner = S2cFriendInvitation::create(
                fbb,
                &S2cFriendInvitationArgs {
                    requester: Some(requester),
                    active: *active,
                },
            );
            (AnyS2c::S2cFriendInvitation, inner.as_union_value())
        }
        S2cMsg::FriendRelations { enemies, blocked } => {
            let enemy_offsets = enemies
                .iter()
                .map(|name| fbb.create_string(name))
                .collect::<Vec<_>>();
            let blocked_offsets = blocked
                .iter()
                .map(|name| fbb.create_string(name))
                .collect::<Vec<_>>();
            let enemies = fbb.create_vector(&enemy_offsets);
            let blocked = fbb.create_vector(&blocked_offsets);
            let inner = S2cFriendRelations::create(
                fbb,
                &S2cFriendRelationsArgs {
                    enemies: Some(enemies),
                    blocked: Some(blocked),
                },
            );
            (AnyS2c::S2cFriendRelations, inner.as_union_value())
        }
        S2cMsg::DuelResult { winner, loser } => {
            let winner = fbb.create_string(winner);
            let loser = fbb.create_string(loser);
            let inner = S2cDuelResult::create(
                fbb,
                &S2cDuelResultArgs {
                    winner: Some(winner),
                    loser: Some(loser),
                },
            );
            (AnyS2c::S2cDuelResult, inner.as_union_value())
        }
        S2cMsg::GuildInfo {
            revision,
            scope,
            name,
            master,
            level,
            exp,
            fame,
            money,
            members,
            notices,
        } => {
            let name = fbb.create_string(name);
            let master = fbb.create_string(master);
            let mut member_offsets = Vec::with_capacity(members.len());
            for member in members {
                let member_name = fbb.create_string(&member.name);
                let rank = fbb.create_string(&member.rank);
                let title = fbb.create_string(&member.title);
                member_offsets.push(GuildMemberView::create(
                    fbb,
                    &GuildMemberViewArgs {
                        name: Some(member_name),
                        rank: Some(rank),
                        title: Some(title),
                        level: member.level,
                        online: member.online,
                        contribution: member.contribution,
                        online_client: assistant_gen::ClientKind(member.online_client as u8),
                    },
                ));
            }
            let members = fbb.create_vector(&member_offsets);
            let mut notice_offsets = Vec::with_capacity(notices.len());
            for notice in notices {
                let author = fbb.create_string(&notice.author);
                let text = fbb.create_string(&notice.text);
                notice_offsets.push(assistant_gen::GuildNoticeView::create(
                    fbb,
                    &assistant_gen::GuildNoticeViewArgs {
                        id: notice.id,
                        author: Some(author),
                        text: Some(text),
                        created_at_unix_ms: notice.created_at_unix_ms,
                    },
                ));
            }
            let notices = fbb.create_vector(&notice_offsets);
            let inner = S2cGuildInfo::create(
                fbb,
                &S2cGuildInfoArgs {
                    revision: *revision,
                    scope: gen_guild_view_scope(*scope),
                    name: Some(name),
                    master: Some(master),
                    level: *level,
                    exp: *exp,
                    fame: *fame,
                    money: *money,
                    members: Some(members),
                    notices: Some(notices),
                },
            );
            (AnyS2c::S2cGuildInfo, inner.as_union_value())
        }
        S2cMsg::GuildUpdate {
            name,
            level,
            exp,
            fame,
            money,
            member_count,
        } => {
            let name = fbb.create_string(name);
            let inner = S2cGuildUpdate::create(
                fbb,
                &S2cGuildUpdateArgs {
                    name: Some(name),
                    level: *level,
                    exp: *exp,
                    fame: *fame,
                    money: *money,
                    member_count: (*member_count).try_into().unwrap_or(u32::MAX),
                },
            );
            (AnyS2c::S2cGuildUpdate, inner.as_union_value())
        }
        S2cMsg::GuildMemberDelta {
            guild_name,
            revision,
            kind,
            member,
            member_name,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let member_name = fbb.create_string(member_name);
            let member = member.as_ref().map(|member| {
                let name = fbb.create_string(&member.name);
                let rank = fbb.create_string(&member.rank);
                let title = fbb.create_string(&member.title);
                GuildMemberView::create(
                    fbb,
                    &GuildMemberViewArgs {
                        name: Some(name),
                        rank: Some(rank),
                        title: Some(title),
                        level: member.level,
                        online: member.online,
                        contribution: member.contribution,
                        online_client: assistant_gen::ClientKind(member.online_client as u8),
                    },
                )
            });
            let inner = assistant_gen::S2cGuildMemberDelta::create(
                fbb,
                &assistant_gen::S2cGuildMemberDeltaArgs {
                    guild_name: Some(guild_name),
                    revision: *revision,
                    kind: gen_guild_member_delta_kind(*kind),
                    member,
                    member_name: Some(member_name),
                },
            );
            (AnyS2c::S2cGuildMemberDelta, inner.as_union_value())
        }
        S2cMsg::GuildNoticeDelta {
            guild_name,
            revision,
            kind,
            notice,
            notice_id,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let notice = notice.as_ref().map(|notice| {
                let author = fbb.create_string(&notice.author);
                let text = fbb.create_string(&notice.text);
                assistant_gen::GuildNoticeView::create(
                    fbb,
                    &assistant_gen::GuildNoticeViewArgs {
                        id: notice.id,
                        author: Some(author),
                        text: Some(text),
                        created_at_unix_ms: notice.created_at_unix_ms,
                    },
                )
            });
            let inner = assistant_gen::S2cGuildNoticeDelta::create(
                fbb,
                &assistant_gen::S2cGuildNoticeDeltaArgs {
                    guild_name: Some(guild_name),
                    revision: *revision,
                    kind: gen_guild_notice_delta_kind(*kind),
                    notice,
                    notice_id: *notice_id,
                },
            );
            (AnyS2c::S2cGuildNoticeDelta, inner.as_union_value())
        }
        S2cMsg::GuildInvitation {
            request_id,
            guild_name,
            inviter,
            expires_at_unix_ms,
            guild_revision,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let inviter = fbb.create_string(inviter);
            let inner = assistant_gen::S2cGuildInvitation::create(
                fbb,
                &assistant_gen::S2cGuildInvitationArgs {
                    request_id: *request_id,
                    guild_name: Some(guild_name),
                    inviter: Some(inviter),
                    expires_at_unix_ms: *expires_at_unix_ms,
                    guild_revision: *guild_revision,
                },
            );
            (AnyS2c::S2cGuildInvitation, inner.as_union_value())
        }
        S2cMsg::GuildApplication {
            request_id,
            guild_name,
            applicant,
            applicant_level,
            expires_at_unix_ms,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let applicant = fbb.create_string(applicant);
            let inner = assistant_gen::S2cGuildApplication::create(
                fbb,
                &assistant_gen::S2cGuildApplicationArgs {
                    request_id: *request_id,
                    guild_name: Some(guild_name),
                    applicant: Some(applicant),
                    applicant_level: *applicant_level,
                    expires_at_unix_ms: *expires_at_unix_ms,
                },
            );
            (AnyS2c::S2cGuildApplication, inner.as_union_value())
        }
        S2cMsg::GuildCommandResult {
            client_request_id,
            operation,
            ok,
            reason,
            guild_revision,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::S2cGuildCommandResult::create(
                fbb,
                &assistant_gen::S2cGuildCommandResultArgs {
                    client_request_id: *client_request_id,
                    operation: gen_guild_operation(*operation),
                    ok: *ok,
                    reason: Some(reason),
                    guild_revision: *guild_revision,
                },
            );
            (AnyS2c::S2cGuildCommandResult, inner.as_union_value())
        }
        S2cMsg::MarryResult {
            ok,
            partner,
            reason,
        } => {
            let partner = fbb.create_string(partner);
            let reason = fbb.create_string(reason);
            let inner = S2cMarryResult::create(
                fbb,
                &S2cMarryResultArgs {
                    ok: *ok,
                    partner: Some(partner),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cMarryResult, inner.as_union_value())
        }
        S2cMsg::AscendResult {
            ok,
            new_class,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = S2cAscendResult::create(
                fbb,
                &S2cAscendResultArgs {
                    ok: *ok,
                    new_class: GenAscensionClass(*new_class as u8),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cAscendResult, inner.as_union_value())
        }
        S2cMsg::TopTen { category, rows } => {
            let mut row_offsets = Vec::with_capacity(rows.len());
            for row in rows {
                let item0 = fbb.create_string(&row.item0);
                let item1 = fbb.create_string(&row.item1);
                let item2 = fbb.create_string(&row.item2);
                let item3 = fbb.create_string(&row.item3);
                row_offsets.push(TopTenRow::create(
                    fbb,
                    &TopTenRowArgs {
                        item0: Some(item0),
                        item1: Some(item1),
                        item2: Some(item2),
                        item3: Some(item3),
                    },
                ));
            }
            let rows = fbb.create_vector(&row_offsets);
            let inner = S2cTopTen::create(
                fbb,
                &S2cTopTenArgs {
                    category: *category,
                    rows: Some(rows),
                },
            );
            (AnyS2c::S2cTopTen, inner.as_union_value())
        }
        S2cMsg::CreateCharResult {
            ok,
            reason,
            character,
        } => {
            let character = character
                .as_ref()
                .map(|character| build_char_brief(fbb, character));
            let reason = fbb.create_string(reason);
            let inner = S2cCreateCharResult::create(
                fbb,
                &S2cCreateCharResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    character,
                },
            );
            (AnyS2c::S2cCreateCharResult, inner.as_union_value())
        }
        S2cMsg::DeleteCharResult { ok, reason, name } => {
            let reason = fbb.create_string(reason);
            let name = fbb.create_string(name);
            let inner = S2cDeleteCharResult::create(
                fbb,
                &S2cDeleteCharResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    name: Some(name),
                },
            );
            (AnyS2c::S2cDeleteCharResult, inner.as_union_value())
        }
        S2cMsg::DiagnosticLogRequest {
            request_id,
            upload_url,
            token,
            expires_unix_ms,
            max_bytes,
            include,
        } => {
            let request_id = fbb.create_string(request_id);
            let upload_url = fbb.create_string(upload_url);
            let token = fbb.create_string(token);
            let include = fbb.create_string(include);
            let inner = S2cDiagnosticLogRequest::create(
                fbb,
                &S2cDiagnosticLogRequestArgs {
                    request_id: Some(request_id),
                    upload_url: Some(upload_url),
                    token: Some(token),
                    expires_unix_ms: *expires_unix_ms,
                    max_bytes: *max_bytes,
                    include: Some(include),
                },
            );
            (AnyS2c::S2cDiagnosticLogRequest, inner.as_union_value())
        }
        S2cMsg::SelectCharFail { reason } => {
            let reason = fbb.create_string(reason);
            let inner = S2cSelectCharFail::create(
                fbb,
                &S2cSelectCharFailArgs {
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cSelectCharFail, inner.as_union_value())
        }
        S2cMsg::AssistantSnapshot {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            started_at_server_ms,
            config_version,
            validated_config,
            statistics,
            run_checkbox_checked,
        } => {
            let target_entity_id = fbb.create_string(target_entity_id);
            let current_skill_id = fbb.create_string(current_skill_id);
            let validated_config = build_stored_assistant_config(fbb, validated_config);
            let statistics = build_assistant_statistics(fbb, statistics);
            let inner = assistant_gen::S2cAssistantSnapshot::create(
                fbb,
                &assistant_gen::S2cAssistantSnapshotArgs {
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    phase: assistant_phase_to_gen(*phase),
                    reason: assistant_stop_reason_to_gen(*reason),
                    target_entity_id: Some(target_entity_id),
                    current_skill_id: Some(current_skill_id),
                    started_at_server_ms: *started_at_server_ms,
                    config_version: *config_version,
                    validated_config: Some(validated_config),
                    statistics: Some(statistics),
                    active_motion: None,
                    active_skill: None,
                    run_checkbox_checked: *run_checkbox_checked,
                },
            );
            (AnyS2c::S2cAssistantSnapshot, inner.as_union_value())
        }
        S2cMsg::AssistantStateChanged {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            changed_at_server_ms,
            run_checkbox_checked,
        } => {
            let target_entity_id = fbb.create_string(target_entity_id);
            let current_skill_id = fbb.create_string(current_skill_id);
            let inner = assistant_gen::S2cAssistantStateChanged::create(
                fbb,
                &assistant_gen::S2cAssistantStateChangedArgs {
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    phase: assistant_phase_to_gen(*phase),
                    reason: assistant_stop_reason_to_gen(*reason),
                    target_entity_id: Some(target_entity_id),
                    current_skill_id: Some(current_skill_id),
                    changed_at_server_ms: *changed_at_server_ms,
                    run_checkbox_checked: *run_checkbox_checked,
                },
            );
            (AnyS2c::S2cAssistantStateChanged, inner.as_union_value())
        }
        S2cMsg::AssistantControlResult {
            client_request_id,
            run_id,
            runtime_revision,
            config_revision,
            kind,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::S2cAssistantControlResult::create(
                fbb,
                &assistant_gen::S2cAssistantControlResultArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    kind: assistant_control_result_to_gen(*kind),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cAssistantControlResult, inner.as_union_value())
        }
        S2cMsg::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
            changed_at_server_ms,
        } => {
            let validated_config = build_stored_assistant_config(fbb, validated_config);
            let inner = assistant_gen::S2cAssistantConfigChanged::create(
                fbb,
                &assistant_gen::S2cAssistantConfigChangedArgs {
                    config_revision: *config_revision,
                    config_version: *config_version,
                    validated_config: Some(validated_config),
                    changed_at_server_ms: *changed_at_server_ms,
                },
            );
            (AnyS2c::S2cAssistantConfigChanged, inner.as_union_value())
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

// ── Client → Server ───────────────────────────────────────────────────────────

/// Decode a `C2sMsg` from a size-prefixed `C2sWrapper` FlatBuffers blob.
fn stored_assistant_config_from_gen(
    config: assistant_gen::AssistantConfig<'_>,
) -> crate::models::StoredAssistantConfig {
    use crate::models::{
        BossKind, MonsterGrade, StoredAssistantActivityConfig, StoredAssistantActivityKind,
        StoredAssistantBossPolicy, StoredAssistantConfig, StoredAssistantSkillCondition,
        StoredAssistantSkillSlot, StoredAssistantTargetFilter, StoredAssistantTargetPreference,
    };

    let strings = |values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>| {
        values
            .map(|values| values.iter().map(str::to_string).collect())
            .unwrap_or_default()
    };
    let activities = config
        .activities()
        .map(|activities| {
            activities
                .iter()
                .map(|activity| {
                    let filter = activity.filter();
                    StoredAssistantActivityConfig {
                        kind: match activity.kind() {
                            assistant_gen::AssistantActivityKind::Pickup => {
                                StoredAssistantActivityKind::Pickup
                            }
                            assistant_gen::AssistantActivityKind::Skin => {
                                StoredAssistantActivityKind::Skin
                            }
                            assistant_gen::AssistantActivityKind::Gather => {
                                StoredAssistantActivityKind::Gather
                            }
                            assistant_gen::AssistantActivityKind::Mine => {
                                StoredAssistantActivityKind::Mine
                            }
                            _ => StoredAssistantActivityKind::Combat,
                        },
                        enabled: activity.enabled(),
                        filter: filter
                            .map(|filter| StoredAssistantTargetFilter {
                                name_filter_enabled: filter.name_filter_enabled(),
                                include_template_ids: strings(filter.include_template_ids()),
                                exclude_template_ids: strings(filter.exclude_template_ids()),
                                include_exact_names: strings(filter.include_exact_names()),
                                exclude_exact_names: strings(filter.exclude_exact_names()),
                                excluded_monster_grades: filter
                                    .excluded_monster_grades()
                                    .map(|values| {
                                        values
                                            .iter()
                                            .map(|value| MonsterGrade::from_u8(value.0))
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                                boss_policy: match filter.boss_policy() {
                                    assistant_gen::AssistantBossPolicy::ExcludeBosses => {
                                        StoredAssistantBossPolicy::ExcludeBosses
                                    }
                                    assistant_gen::AssistantBossPolicy::OnlyBosses => {
                                        StoredAssistantBossPolicy::OnlyBosses
                                    }
                                    _ => StoredAssistantBossPolicy::Any,
                                },
                                preferences: filter
                                    .preferences()
                                    .map(|preferences| {
                                        preferences
                                            .iter()
                                            .map(|preference| StoredAssistantTargetPreference {
                                                template_id: preference
                                                    .template_id()
                                                    .unwrap_or("")
                                                    .to_string(),
                                                exact_name: preference
                                                    .exact_name()
                                                    .unwrap_or("")
                                                    .to_string(),
                                                monster_grade: MonsterGrade::from_u8(
                                                    preference.monster_grade().0,
                                                ),
                                                boss_kind: BossKind::from_u8(
                                                    preference.boss_kind().0,
                                                ),
                                                priority: preference.priority(),
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let decode_slots = |slots: Option<
        flatbuffers::Vector<
            '_,
            flatbuffers::ForwardsUOffset<assistant_gen::AssistantSkillSlot<'_>>,
        >,
    >| {
        slots
            .map(|slots| {
                slots
                    .iter()
                    .map(|slot| {
                        let condition = slot.condition();
                        StoredAssistantSkillSlot {
                            disabled: slot.disabled(),
                            quick_slot: (slot.quick_slot() != 255).then_some(slot.quick_slot()),
                            skill_id: slot.skill_id().unwrap_or("").to_string(),
                            min_interval_ms: slot.min_interval_ms(),
                            condition: condition
                                .map(|condition| StoredAssistantSkillCondition {
                                    min_nearby_targets: condition.min_nearby_targets(),
                                    target_life_below_percent: condition
                                        .target_life_below_percent(),
                                    actor_life_above_percent: condition.actor_life_above_percent(),
                                    actor_mana_above_percent: condition.actor_mana_above_percent(),
                                    actor_thew_above_percent: condition.actor_thew_above_percent(),
                                    boss_only: condition.boss_only(),
                                    require_buff_absent: condition
                                        .require_buff_absent()
                                        .unwrap_or("")
                                        .to_string(),
                                })
                                .unwrap_or_default(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let efficiency = config
        .efficiency()
        .map(
            |efficiency| crate::models::StoredAssistantEfficiencyConfig {
                enabled: efficiency.enabled(),
                interval_seconds: efficiency.interval_seconds(),
            },
        )
        .unwrap_or_default();
    StoredAssistantConfig {
        activities,
        attack_skills: decode_slots(config.attack_skills()),
        support_skills: decode_slots(config.support_skills()),
        medicine: crate::assistant_medicine::codec::decode(config.medicine()),
        meditation: crate::assistant_meditation::codec::decode(config.meditation()),
        escape: crate::assistant_escape::codec::decode(config.escape()),
        auto_mount: config.auto_mount(),
        chat: crate::assistant_chat::codec::decode(config.chat()),
        auto_team: config.auto_team(),
        auto_repair: config.auto_repair(),
        auto_identify: config.auto_identify(),
        auto_open_package: config.auto_open_package(),
        efficiency,
        show_life: config.show_life(),
        auto_capture: config.auto_capture(),
    }
}

fn resource_request_map(request_id: u64, map: Option<&str>) -> Result<String> {
    if request_id == 0 {
        bail!("resource request ID must be nonzero");
    }
    let map = map.ok_or_else(|| anyhow!("resource request map is missing"))?;
    if map.is_empty() || map.len() > 128 {
        bail!("resource request map must contain 1-128 UTF-8 bytes");
    }
    Ok(map.to_owned())
}

pub fn decode_c2s(buf: &[u8]) -> Result<C2sMsg> {
    let wrapper = flatbuffers::size_prefixed_root::<C2sWrapper>(buf)
        .map_err(|e| anyhow!("C2sWrapper decode: {e:?}"))?;

    match wrapper.msg_type() {
        AnyC2s::C2sCompanionAttack | AnyC2s::C2sCompanionMove | AnyC2s::C2sCombatObject => {
            crate::companion_commands::decode(wrapper)
        }
        AnyC2s::C2sEquipmentUpgrade => crate::equipment_upgrade::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentRefine => crate::equipment_refine::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentInlay => crate::equipment_inlay::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentRecycle => crate::equipment_recycle::decode_c2s(wrapper),
        AnyC2s::C2sPing => crate::latency::decode_c2s(wrapper),
        AnyC2s::C2sResume => crate::resume::decode_c2s(wrapper),
        AnyC2s::C2sRevokeResume => crate::resume::decode_revoke(wrapper),
        AnyC2s::C2sPlayerLogRequest => crate::player_log::codec::decode_c2s(wrapper),
        AnyC2s::C2sWelfareRequest => crate::welfare::codec::decode_c2s(wrapper),
        AnyC2s::C2sMailboxRequest => crate::mailbox::codec::decode_c2s(wrapper),
        AnyC2s::C2sFeedback => crate::feedback::decode_c2s(wrapper),
        AnyC2s::C2sV3Action => crate::v3::codec::decode_c2s(wrapper),
        AnyC2s::C2sAfkRequest => crate::afk::codec::decode_c2s(wrapper),
        AnyC2s::C2sJump => crate::jump::decode_c2s(wrapper),
        AnyC2s::C2sLogin => {
            let m = wrapper
                .msg_as_c2s_login()
                .ok_or_else(|| anyhow!("missing C2sLogin"))?;
            Ok(C2sMsg::Login {
                account: m.account().unwrap_or("").to_string(),
                password: m.password().unwrap_or("").to_string(),
                version: m.version(),
                client_kind: crate::models::ClientKind::from_u8(m.client_kind().0),
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sRegister => {
            let m = wrapper
                .msg_as_c2s_register()
                .ok_or_else(|| anyhow!("missing C2sRegister"))?;
            Ok(C2sMsg::Register {
                account: m.account().unwrap_or("").to_string(),
                password: m.password().unwrap_or("").to_string(),
                version: m.version(),
                client_kind: crate::models::ClientKind::from_u8(m.client_kind().0),
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sSetLocale => {
            let m = wrapper
                .msg_as_c2s_set_locale()
                .ok_or_else(|| anyhow!("missing C2sSetLocale"))?;
            Ok(C2sMsg::SetLocale {
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sSelectChar => {
            let m = wrapper
                .msg_as_c2s_select_char()
                .ok_or_else(|| anyhow!("missing C2sSelectChar"))?;
            Ok(C2sMsg::SelectChar {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sMapRequest => {
            let m = wrapper
                .msg_as_c2s_map_request()
                .ok_or_else(|| anyhow!("missing C2sMapRequest"))?;
            Ok(C2sMsg::MapRequest {
                request_id: m.request_id(),
                map: resource_request_map(m.request_id(), m.map())?,
            })
        }
        AnyC2s::C2sPathRequest => {
            let m = wrapper
                .msg_as_c2s_path_request()
                .ok_or_else(|| anyhow!("missing C2sPathRequest"))?;
            let start = m.start().ok_or_else(|| anyhow!("path start is missing"))?;
            let end = m.end().ok_or_else(|| anyhow!("path end is missing"))?;
            Ok(C2sMsg::PathRequest {
                request_id: m.request_id(),
                map: resource_request_map(m.request_id(), m.map())?,
                start_x: u16::try_from(start.x())
                    .map_err(|_| anyhow!("path start x out of range"))?,
                start_y: u16::try_from(start.y())
                    .map_err(|_| anyhow!("path start y out of range"))?,
                end_x: u16::try_from(end.x()).map_err(|_| anyhow!("path end x out of range"))?,
                end_y: u16::try_from(end.y()).map_err(|_| anyhow!("path end y out of range"))?,
                mounted: m.mounted(),
                strict_source: m.strict_source(),
            })
        }
        AnyC2s::C2sMove => {
            let m = wrapper
                .msg_as_c2s_move()
                .ok_or_else(|| anyhow!("missing C2sMove"))?;
            Ok(C2sMsg::Move {
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
            })
        }
        AnyC2s::C2sMoveCommand => {
            let m = wrapper
                .msg_as_c2s_move_command()
                .ok_or_else(|| anyhow!("missing C2sMoveCommand"))?;
            Ok(C2sMsg::MoveCommand {
                command: ModelMoveCommand {
                    client_move_seq: m.client_move_seq(),
                    client_time_ms: m.client_time_ms(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    kind: move_command_kind_from_gen(m.kind()),
                    input: move_input_kind_from_gen(m.input()),
                    from: model_move_point(m.from()),
                    to: model_move_point(m.to()),
                    speed: m.speed(),
                    direction: m.direction(),
                    mounted: m.mounted(),
                },
            })
        }
        AnyC2s::C2sRun => {
            let m = wrapper
                .msg_as_c2s_run()
                .ok_or_else(|| anyhow!("missing C2sRun"))?;
            Ok(C2sMsg::Run {
                x: m.x(),
                y: m.y(),
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
                speed: m.speed(),
            })
        }
        AnyC2s::C2sStand => {
            let m = wrapper
                .msg_as_c2s_stand()
                .ok_or_else(|| anyhow!("missing C2sStand"))?;
            Ok(C2sMsg::Stand {
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                appearance_action: m.appearance_action(),
                contact_name: m.contact_name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSit => {
            wrapper
                .msg_as_c2s_sit()
                .ok_or_else(|| anyhow!("missing C2sSit"))?;
            Ok(C2sMsg::Sit)
        }
        AnyC2s::C2sSetMount => {
            let m = wrapper
                .msg_as_c2s_set_mount()
                .ok_or_else(|| anyhow!("missing C2sSetMount"))?;
            Ok(C2sMsg::SetMount {
                mounted: m.mounted(),
            })
        }
        AnyC2s::C2sAttack => {
            let m = wrapper
                .msg_as_c2s_attack()
                .ok_or_else(|| anyhow!("missing C2sAttack"))?;
            if m.forced() {
                return Ok(C2sMsg::ForcedAttack {
                    x: m.dest_x(),
                    y: m.dest_y(),
                });
            }
            Ok(C2sMsg::Attack {
                target_id: m.target_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDebugActorBars => {
            let m = wrapper
                .msg_as_c2s_debug_actor_bars()
                .ok_or_else(|| anyhow!("missing C2sDebugActorBars"))?;
            Ok(C2sMsg::DebugActorBars {
                template_id: m.template_id().unwrap_or("").to_string(),
                pet_combat: m.pet_combat(),
                lethal_preview: m.lethal_preview(),
                engage_existing_actor: m.engage_existing_actor(),
                expected_actor_id: m.expected_actor_id().unwrap_or("").to_string(),
                expected_actor_x: m.expected_actor_x(),
                expected_actor_y: m.expected_actor_y(),
            })
        }
        AnyC2s::C2sDebugSkillFixture => {
            let m = wrapper
                .msg_as_c2s_debug_skill_fixture()
                .ok_or_else(|| anyhow!("missing C2sDebugSkillFixture"))?;
            Ok(C2sMsg::DebugSkillFixture {
                skill_id: m.skill_id().unwrap_or("").to_string(),
                level: m.level().max(1),
                player_dead: m.player_dead(),
                player_level: m.player_level().max(1),
                learned: m.learned(),
            })
        }
        AnyC2s::C2sAssistantSnapshotRequest => {
            let message = wrapper
                .msg_as_c2s_assistant_snapshot_request()
                .ok_or_else(|| anyhow!("missing C2sAssistantSnapshotRequest"))?;
            Ok(C2sMsg::AssistantSnapshotRequest {
                client_request_id: message.client_request_id(),
            })
        }
        AnyC2s::C2sAssistantStatisticsRefresh => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_refresh()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsRefresh"))?;
            Ok(C2sMsg::AssistantStatisticsRefresh {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
            })
        }
        AnyC2s::C2sAssistantStatisticsClear => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_clear()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsClear"))?;
            Ok(C2sMsg::AssistantStatisticsClear {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_statistics_sequence: message.expected_statistics_sequence(),
            })
        }
        AnyC2s::C2sAssistantStatisticsImport => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_import()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsImport"))?;
            let statistics = message
                .statistics()
                .ok_or_else(|| anyhow!("missing imported assistant statistics"))?;
            Ok(C2sMsg::AssistantStatisticsImport {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_statistics_sequence: message.expected_statistics_sequence(),
                statistics: assistant_statistics_from_gen(statistics),
            })
        }
        AnyC2s::C2sAssistantStart => {
            let message = wrapper
                .msg_as_c2s_assistant_start()
                .ok_or_else(|| anyhow!("missing C2sAssistantStart"))?;
            Ok(C2sMsg::AssistantStart {
                client_request_id: message.client_request_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_config_revision: message.expected_config_revision(),
            })
        }
        AnyC2s::C2sAssistantStop => {
            let message = wrapper
                .msg_as_c2s_assistant_stop()
                .ok_or_else(|| anyhow!("missing C2sAssistantStop"))?;
            Ok(C2sMsg::AssistantStop {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
            })
        }
        AnyC2s::C2sAssistantUpdateConfig => {
            let message = wrapper
                .msg_as_c2s_assistant_update_config()
                .ok_or_else(|| anyhow!("missing C2sAssistantUpdateConfig"))?;
            let config = message
                .config()
                .ok_or_else(|| anyhow!("missing assistant config"))?;
            Ok(C2sMsg::AssistantUpdateConfig {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_config_revision: message.expected_config_revision(),
                config_version: message.config_version(),
                config: stored_assistant_config_from_gen(config),
            })
        }
        AnyC2s::C2sAssistantExchange => {
            let message = wrapper
                .msg_as_c2s_assistant_exchange()
                .ok_or_else(|| anyhow!("missing C2sAssistantExchange"))?;
            let kind = match message.kind() {
                assistant_gen::AssistantExchangeKind::ImmortalDew => {
                    AssistantExchangeKind::ImmortalDew
                }
                assistant_gen::AssistantExchangeKind::DemonSoul => AssistantExchangeKind::DemonSoul,
                assistant_gen::AssistantExchangeKind::TrialStone => {
                    AssistantExchangeKind::TrialStone
                }
                _ => return Err(anyhow!("invalid AssistantExchangeKind")),
            };
            Ok(C2sMsg::AssistantExchange {
                kind,
                running: message.running(),
            })
        }
        AnyC2s::C2sUseSkill => {
            let m = wrapper
                .msg_as_c2s_use_skill()
                .ok_or_else(|| anyhow!("missing C2sUseSkill"))?;
            Ok(C2sMsg::UseSkill {
                skill_id: m.skill_id().unwrap_or("").to_string(),
                skill_name: m.skill_name().unwrap_or("").to_string(),
                target_type: m.target_type(),
                target_id: m.target_id().unwrap_or("").to_string(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                client_action_id: m.client_action_id(),
            })
        }
        AnyC2s::C2sSkillCommand => {
            let m = wrapper
                .msg_as_c2s_skill_command()
                .ok_or_else(|| anyhow!("missing C2sSkillCommand"))?;
            Ok(C2sMsg::SkillCommand {
                kind: ModelSkillCommandKind::from_u8(m.kind().0),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                slot: m.slot(),
            })
        }
        AnyC2s::C2sChat => {
            let m = wrapper
                .msg_as_c2s_chat()
                .ok_or_else(|| anyhow!("missing C2sChat"))?;
            Ok(C2sMsg::Chat {
                channel: m.channel().0,
                text: m.text().unwrap_or("").to_string(),
                to: m.to().unwrap_or("").to_string(),
                show: m.show().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sPickup => {
            let m = wrapper
                .msg_as_c2s_pickup()
                .ok_or_else(|| anyhow!("missing C2sPickup"))?;
            Ok(C2sMsg::Pickup {
                drop_id: m.drop_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sResourceAction => {
            let m = wrapper
                .msg_as_c2s_resource_action()
                .ok_or_else(|| anyhow!("missing C2sResourceAction"))?;
            Ok(C2sMsg::ResourceAction {
                npc_id: m.npc_id().unwrap_or("").to_string(),
                interaction: ModelEntityInteraction::from_u8(m.interaction().0),
            })
        }
        AnyC2s::C2sEquip => {
            let m = wrapper
                .msg_as_c2s_equip()
                .ok_or_else(|| anyhow!("missing C2sEquip"))?;
            Ok(C2sMsg::Equip {
                bag_slot: m.bag_slot(),
            })
        }
        AnyC2s::C2sUnequip => {
            let m = wrapper
                .msg_as_c2s_unequip()
                .ok_or_else(|| anyhow!("missing C2sUnequip"))?;
            Ok(C2sMsg::Unequip {
                equip_slot: m.equip_slot(),
            })
        }
        AnyC2s::C2sUseItem => {
            let m = wrapper
                .msg_as_c2s_use_item()
                .ok_or_else(|| anyhow!("missing C2sUseItem"))?;
            let container = ModelItemContainer::from_u8(m.container().0);
            let slot = m.slot();
            Ok(match m.quantity() {
                0 | 1 => C2sMsg::UseItem { container, slot },
                quantity => C2sMsg::UseItemMany {
                    container,
                    slot,
                    quantity,
                },
            })
        }
        AnyC2s::C2sDropItem => {
            let m = wrapper
                .msg_as_c2s_drop_item()
                .ok_or_else(|| anyhow!("missing C2sDropItem"))?;
            Ok(C2sMsg::DropItem {
                discard_guard: m.discard_guard(),
                bag_slot: m.bag_slot(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sCraft => {
            let m = wrapper
                .msg_as_c2s_craft()
                .ok_or_else(|| anyhow!("missing C2sCraft"))?;
            let recipe = m
                .recipe()
                .filter(|value| !value.is_empty())
                .or_else(|| m.output_item())
                .unwrap_or("")
                .to_string();
            if m.prompt() {
                return Ok(C2sMsg::CraftPrompt { action: m.action() });
            }
            // 0..=20 are the Combined operations; 21 is the 强化 confirm OK.
            let action = if m.action() <= 21 {
                m.action()
            } else {
                crate::models::CraftOperation::from_source_name(m.operation().unwrap_or(""))
                    .map(|operation| operation as u8)
                    .unwrap_or(u8::MAX)
            };
            Ok(C2sMsg::Craft {
                discard_guard: m.discard_guard(),
                action,
                recipe,
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sOpenShop => {
            let m = wrapper
                .msg_as_c2s_open_shop()
                .ok_or_else(|| anyhow!("missing C2sOpenShop"))?;
            Ok(C2sMsg::OpenShop {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                cash_menu: m.cash_menu(),
            })
        }
        AnyC2s::C2sBuyItem => {
            let m = wrapper
                .msg_as_c2s_buy_item()
                .ok_or_else(|| anyhow!("missing C2sBuyItem"))?;
            Ok(C2sMsg::BuyItem {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sSellItem => {
            let m = wrapper
                .msg_as_c2s_sell_item()
                .ok_or_else(|| anyhow!("missing C2sSellItem"))?;
            Ok(C2sMsg::SellItem {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                bag_slot: m.bag_slot(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sTransferStoreGold => {
            let m = wrapper
                .msg_as_c2s_transfer_store_gold()
                .ok_or_else(|| anyhow!("missing C2sTransferStoreGold"))?;
            Ok(C2sMsg::TransferStoreGold { amount: m.amount() })
        }
        AnyC2s::C2sDiscardGold => {
            let m = wrapper
                .msg_as_c2s_discard_gold()
                .ok_or_else(|| anyhow!("missing C2sDiscardGold"))?;
            Ok(C2sMsg::DiscardGold { amount: m.amount() })
        }
        AnyC2s::C2sItemService => {
            let m = wrapper
                .msg_as_c2s_item_service()
                .ok_or_else(|| anyhow!("missing C2sItemService"))?;
            Ok(C2sMsg::ItemService {
                service: ModelItemService::from_u8(m.service().0),
                container: ModelItemContainer::from_u8(m.container().0),
                slot: m.slot(),
                all_items: m.all_items(),
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sItemCommand => {
            let m = wrapper
                .msg_as_c2s_item_command()
                .ok_or_else(|| anyhow!("missing C2sItemCommand"))?;
            Ok(C2sMsg::ItemCommand {
                discard_guard: m.discard_guard(),
                command: ModelItemCommand::from_u8(m.command().0),
                container: ModelItemContainer::from_u8(m.container().0),
                slot: m.slot(),
                value: m.value().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sVendingCommand => {
            let m = wrapper
                .msg_as_c2s_vending_command()
                .ok_or_else(|| anyhow!("missing C2sVendingCommand"))?;
            Ok(C2sMsg::VendingCommand {
                command: ModelVendingCommand::from_u8(m.command().0),
                target_id: m.target_id().unwrap_or("").to_string(),
                slot: m.slot(),
                unit_price: m.unit_price(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sBuyVendingItem => {
            let m = wrapper
                .msg_as_c2s_buy_vending_item()
                .ok_or_else(|| anyhow!("missing C2sBuyVendingItem"))?;
            Ok(C2sMsg::BuyVendingItem {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                slot: m.slot(),
                quantity: m.quantity(),
                expected_unit_price: m.expected_unit_price(),
            })
        }
        AnyC2s::C2sTradeCommand => {
            let m = wrapper
                .msg_as_c2s_trade_command()
                .ok_or_else(|| anyhow!("missing C2sTradeCommand"))?;
            Ok(C2sMsg::TradeCommand {
                command: ModelTradeCommand::from_u8(m.command().0),
                target_id: m.target_id().unwrap_or("").to_string(),
                partner_name: m.partner_name().unwrap_or("").to_string(),
                bag_slot: m.bag_slot(),
                offer_slot: m.offer_slot(),
                gold: m.gold(),
            })
        }
        AnyC2s::C2sMoveItem => {
            let m = wrapper
                .msg_as_c2s_move_item()
                .ok_or_else(|| anyhow!("missing C2sMoveItem"))?;
            Ok(C2sMsg::MoveItem {
                from_container: ModelItemContainer::from_u8(m.from_container().0),
                from_slot: m.from_slot(),
                to_container: ModelItemContainer::from_u8(m.to_container().0),
                to_slot: m.to_slot(),
            })
        }
        AnyC2s::C2sSortBag => {
            wrapper
                .msg_as_c2s_sort_bag()
                .ok_or_else(|| anyhow!("missing C2sSortBag"))?;
            Ok(C2sMsg::SortBag)
        }
        AnyC2s::C2sStoreBatch => {
            let m = wrapper.msg_as_c2s_store_batch().ok_or_else(|| anyhow!("missing C2sStoreBatch"))?;
            let (slots, guards) = (m.slots(), m.guards());
            if slots.is_empty() || slots.len() > ModelInventory::STORE_BATCH_LIMIT || slots.len() != guards.len() {
                return Err(anyhow!("invalid storage selection"));
            }
            Ok(C2sMsg::StoreBatch {
                deposit: m.deposit(),
                picks: slots.iter().zip(guards.iter()).collect(),
            })
        }
        AnyC2s::C2sSplitItem => {
            let m = wrapper
                .msg_as_c2s_split_item()
                .ok_or_else(|| anyhow!("missing C2sSplitItem"))?;
            Ok(C2sMsg::SplitItem {
                from_slot: m.from_slot(),
                quantity: m.quantity(),
                to_slot: m.to_slot(),
            })
        }
        AnyC2s::C2sTalkToNpc => {
            let m = wrapper
                .msg_as_c2s_talk_to_npc()
                .ok_or_else(|| anyhow!("missing C2sTalkToNpc"))?;
            Ok(C2sMsg::TalkToNpc {
                npc_id: m.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sQuestAction => {
            let m = wrapper
                .msg_as_c2s_quest_action()
                .ok_or_else(|| anyhow!("missing C2sQuestAction"))?;
            Ok(C2sMsg::QuestAction {
                npc_id: m.npc_id().unwrap_or("").to_string(),
                quest_name: m.quest_name().unwrap_or("").to_string(),
                action: m.action().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDialogueResponse => {
            let m = wrapper
                .msg_as_c2s_dialogue_response()
                .ok_or_else(|| anyhow!("missing C2sDialogueResponse"))?;
            Ok(C2sMsg::DialogueResponse {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                node_id: m.node_id().unwrap_or("").to_string(),
                kind: ModelDialogueResponseKind::from_u8(m.kind().0),
                choice_id: m.choice_id().unwrap_or("").to_string(),
                input_value: m.input_value().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sScreenFadeComplete => {
            let m = wrapper
                .msg_as_c2s_screen_fade_complete()
                .ok_or_else(|| anyhow!("missing C2sScreenFadeComplete"))?;
            Ok(C2sMsg::ScreenFadeComplete {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                fade_id: m.fade_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTaskCommand => {
            let m = wrapper
                .msg_as_c2s_task_command()
                .ok_or_else(|| anyhow!("missing C2sTaskCommand"))?;
            Ok(C2sMsg::TaskCommand {
                task_id: m.task_id().unwrap_or("").to_string(),
                kind: ModelTaskCommandKind::from_u8(m.kind().0),
                expected_revision: m.expected_revision(),
            })
        }
        AnyC2s::C2sQuestionCommand => {
            let m = wrapper
                .msg_as_c2s_question_command()
                .ok_or_else(|| anyhow!("missing C2sQuestionCommand"))?;
            Ok(C2sMsg::QuestionCommand {
                kind: ModelQuestionCommandKind::from_u8(m.kind().0),
                source_index: m.source_index(),
                answer: m.answer(),
                invitation_id: m.invitation_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sAllocStat => {
            let m = wrapper
                .msg_as_c2s_alloc_stat()
                .ok_or_else(|| anyhow!("missing C2sAllocStat"))?;
            Ok(C2sMsg::AllocStat {
                stat: m.stat().unwrap_or("").to_string(),
                points: m.points(),
            })
        }
        AnyC2s::C2sUsePortal => {
            let m = wrapper
                .msg_as_c2s_use_portal()
                .ok_or_else(|| anyhow!("missing C2sUsePortal"))?;
            Ok(C2sMsg::UsePortal {
                portal_id: m.portal_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamInvite => {
            let m = wrapper
                .msg_as_c2s_team_invite()
                .ok_or_else(|| anyhow!("missing C2sTeamInvite"))?;
            Ok(C2sMsg::TeamInvite {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamAccept => {
            let m = wrapper
                .msg_as_c2s_team_accept()
                .ok_or_else(|| anyhow!("missing C2sTeamAccept"))?;
            Ok(C2sMsg::TeamAccept {
                leader: m.leader().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamLeave => Ok(C2sMsg::TeamLeave),
        AnyC2s::C2sTeamKick => {
            let m = wrapper
                .msg_as_c2s_team_kick()
                .ok_or_else(|| anyhow!("missing C2sTeamKick"))?;
            Ok(C2sMsg::TeamKick {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSetPortrait => {
            let m = wrapper
                .msg_as_c2s_set_portrait()
                .ok_or_else(|| anyhow!("missing C2sSetPortrait"))?;
            Ok(C2sMsg::SetPortrait {
                portrait: m.portrait(),
            })
        }
        AnyC2s::C2sTeamControl => {
            let m = wrapper
                .msg_as_c2s_team_control()
                .ok_or_else(|| anyhow!("missing C2sTeamControl"))?;
            Ok(C2sMsg::TeamControl {
                kind: ModelTeamControlKind::from_u8(m.kind().0),
                target: m.target().unwrap_or("").to_string(),
                mode: m.mode(),
            })
        }
        AnyC2s::C2sFriendAdd => {
            let m = wrapper
                .msg_as_c2s_friend_add()
                .ok_or_else(|| anyhow!("missing C2sFriendAdd"))?;
            Ok(C2sMsg::FriendAdd {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendRemove => {
            let m = wrapper
                .msg_as_c2s_friend_remove()
                .ok_or_else(|| anyhow!("missing C2sFriendRemove"))?;
            Ok(C2sMsg::FriendRemove {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendInspect => {
            let m = wrapper
                .msg_as_c2s_friend_inspect()
                .ok_or_else(|| anyhow!("missing C2sFriendInspect"))?;
            Ok(C2sMsg::FriendInspect {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendDecision => {
            let m = wrapper
                .msg_as_c2s_friend_decision()
                .ok_or_else(|| anyhow!("missing C2sFriendDecision"))?;
            Ok(C2sMsg::FriendDecision {
                requester: m.requester().unwrap_or("").to_string(),
                accept: m.accept(),
            })
        }
        AnyC2s::C2sFriendRelationSet => {
            let m = wrapper
                .msg_as_c2s_friend_relation_set()
                .ok_or_else(|| anyhow!("missing C2sFriendRelationSet"))?;
            Ok(C2sMsg::FriendRelationSet {
                name: m.name().unwrap_or("").to_string(),
                kind: match m.kind() {
                    GenFriendRelationKind::Blocked => crate::models::FriendRelationKind::Blocked,
                    _ => crate::models::FriendRelationKind::Enemy,
                },
                present: m.present(),
            })
        }
        AnyC2s::C2sDuel => {
            let m = wrapper
                .msg_as_c2s_duel()
                .ok_or_else(|| anyhow!("missing C2sDuel"))?;
            Ok(C2sMsg::Duel {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSetPkMode => {
            let m = wrapper
                .msg_as_c2s_set_pk_mode()
                .ok_or_else(|| anyhow!("missing C2sSetPkMode"))?;
            Ok(C2sMsg::SetPkMode { mode: m.mode() })
        }
        AnyC2s::C2sRevive => {
            let m = wrapper
                .msg_as_c2s_revive()
                .ok_or_else(|| anyhow!("missing C2sRevive"))?;
            Ok(C2sMsg::Revive { method: m.method() })
        }
        AnyC2s::C2sGuildInspect => {
            let m = wrapper
                .msg_as_c2s_guild_inspect()
                .ok_or_else(|| anyhow!("missing C2sGuildInspect"))?;
            Ok(C2sMsg::GuildInspect {
                client_request_id: m.client_request_id(),
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildCreate => {
            let m = wrapper
                .msg_as_c2s_guild_create()
                .ok_or_else(|| anyhow!("missing C2sGuildCreate"))?;
            Ok(C2sMsg::GuildCreate {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildApply => {
            let m = wrapper
                .msg_as_c2s_guild_apply()
                .ok_or_else(|| anyhow!("missing C2sGuildApply"))?;
            Ok(C2sMsg::GuildApply {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                officer: m.officer().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildApplicationDecision => {
            let m = wrapper
                .msg_as_c2s_guild_application_decision()
                .ok_or_else(|| anyhow!("missing C2sGuildApplicationDecision"))?;
            Ok(C2sMsg::GuildApplicationDecision {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                applicant: m.applicant().unwrap_or("").to_string(),
                decision: model_guild_decision(m.decision())?,
            })
        }
        AnyC2s::C2sGuildInvite => {
            let m = wrapper
                .msg_as_c2s_guild_invite()
                .ok_or_else(|| anyhow!("missing C2sGuildInvite"))?;
            Ok(C2sMsg::GuildInvite {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildInvitationDecision => {
            let m = wrapper
                .msg_as_c2s_guild_invitation_decision()
                .ok_or_else(|| anyhow!("missing C2sGuildInvitationDecision"))?;
            Ok(C2sMsg::GuildInvitationDecision {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                decision: model_guild_decision(m.decision())?,
            })
        }
        AnyC2s::C2sGuildPublishNotice => {
            let m = wrapper
                .msg_as_c2s_guild_publish_notice()
                .ok_or_else(|| anyhow!("missing C2sGuildPublishNotice"))?;
            Ok(C2sMsg::GuildPublishNotice {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                text: m.text().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDeleteNotice => {
            let m = wrapper
                .msg_as_c2s_guild_delete_notice()
                .ok_or_else(|| anyhow!("missing C2sGuildDeleteNotice"))?;
            Ok(C2sMsg::GuildDeleteNotice {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                notice_id: m.notice_id(),
            })
        }
        AnyC2s::C2sGuildAssignRank => {
            let m = wrapper
                .msg_as_c2s_guild_assign_rank()
                .ok_or_else(|| anyhow!("missing C2sGuildAssignRank"))?;
            Ok(C2sMsg::GuildAssignRank {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                rank: m.rank().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildAssignTitle => {
            let m = wrapper
                .msg_as_c2s_guild_assign_title()
                .ok_or_else(|| anyhow!("missing C2sGuildAssignTitle"))?;
            Ok(C2sMsg::GuildAssignTitle {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                title: m.title().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildLeave => {
            let m = wrapper
                .msg_as_c2s_guild_leave()
                .ok_or_else(|| anyhow!("missing C2sGuildLeave"))?;
            Ok(C2sMsg::GuildLeave {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildKick => {
            let m = wrapper
                .msg_as_c2s_guild_kick()
                .ok_or_else(|| anyhow!("missing C2sGuildKick"))?;
            Ok(C2sMsg::GuildKick {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildTransferMaster => {
            let m = wrapper
                .msg_as_c2s_guild_transfer_master()
                .ok_or_else(|| anyhow!("missing C2sGuildTransferMaster"))?;
            Ok(C2sMsg::GuildTransferMaster {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDissolve => {
            let m = wrapper
                .msg_as_c2s_guild_dissolve()
                .ok_or_else(|| anyhow!("missing C2sGuildDissolve"))?;
            Ok(C2sMsg::GuildDissolve {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDonate => {
            let m = wrapper
                .msg_as_c2s_guild_donate()
                .ok_or_else(|| anyhow!("missing C2sGuildDonate"))?;
            Ok(C2sMsg::GuildDonate {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                gold: m.gold(),
            })
        }
        AnyC2s::C2sMarry => {
            let m = wrapper
                .msg_as_c2s_marry()
                .ok_or_else(|| anyhow!("missing C2sMarry"))?;
            Ok(C2sMsg::Marry {
                partner: m.partner().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sMarryAccept => {
            let m = wrapper
                .msg_as_c2s_marry_accept()
                .ok_or_else(|| anyhow!("missing C2sMarryAccept"))?;
            Ok(C2sMsg::MarryAccept {
                partner: m.partner().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDivorce => Ok(C2sMsg::Divorce),
        AnyC2s::C2sAscend => {
            let m = wrapper
                .msg_as_c2s_ascend()
                .ok_or_else(|| anyhow!("missing C2sAscend"))?;
            Ok(C2sMsg::Ascend { path: m.path() })
        }
        AnyC2s::C2sTopTenRequest => {
            let m = wrapper
                .msg_as_c2s_top_ten_request()
                .ok_or_else(|| anyhow!("missing C2sTopTenRequest"))?;
            Ok(C2sMsg::TopTenRequest {
                category: m.category(),
            })
        }
        AnyC2s::C2sCreateChar => {
            let m = wrapper
                .msg_as_c2s_create_char()
                .ok_or_else(|| anyhow!("missing C2sCreateChar"))?;
            Ok(C2sMsg::CreateChar {
                name: m.name().unwrap_or("").to_string(),
                gender: m.gender(),
                portrait: m.portrait(),
                profession: m.profession(),
            })
        }
        AnyC2s::C2sDeleteChar => {
            let m = wrapper
                .msg_as_c2s_delete_char()
                .ok_or_else(|| anyhow!("missing C2sDeleteChar"))?;
            Ok(C2sMsg::DeleteChar {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sQuit => Ok(C2sMsg::Quit),
        other => bail!("unsupported C2S union variant: {other:?}"),
    }
}

/// Encode a `C2sMsg` as a size-prefixed `C2sWrapper` blob (used by the test client).
pub fn encode_c2s(msg: &C2sMsg) -> Vec<u8> {
    // We use the same build-and-finish-inside pattern as build_s2c_into to avoid
    // the double-mutable-borrow (build_c2s returns WIPOffset but fbb is still &mut
    // so calling finish_size_prefixed after is a second mut borrow conflict).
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

fn build_stored_assistant_config<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    config: &crate::models::StoredAssistantConfig,
) -> WIPOffset<assistant_gen::AssistantConfig<'a>> {
    use crate::models::StoredAssistantActivityKind;

    let mut activity_offsets = Vec::with_capacity(config.activities.len());
    for activity in &config.activities {
        let include_template_ids: Vec<_> = activity
            .filter
            .include_template_ids
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let include_template_ids = fbb.create_vector(&include_template_ids);
        let exclude_template_ids: Vec<_> = activity
            .filter
            .exclude_template_ids
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let exclude_template_ids = fbb.create_vector(&exclude_template_ids);
        let include_exact_names: Vec<_> = activity
            .filter
            .include_exact_names
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let include_exact_names = fbb.create_vector(&include_exact_names);
        let exclude_exact_names: Vec<_> = activity
            .filter
            .exclude_exact_names
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let exclude_exact_names = fbb.create_vector(&exclude_exact_names);
        let excluded_monster_grades: Vec<_> = activity
            .filter
            .excluded_monster_grades
            .iter()
            .map(|value| assistant_gen::MonsterGrade(*value as u8))
            .collect();
        let excluded_monster_grades = fbb.create_vector(&excluded_monster_grades);
        let mut preference_offsets = Vec::with_capacity(activity.filter.preferences.len());
        for preference in &activity.filter.preferences {
            let template_id = fbb.create_string(&preference.template_id);
            let exact_name = fbb.create_string(&preference.exact_name);
            preference_offsets.push(assistant_gen::AssistantTargetPreference::create(
                fbb,
                &assistant_gen::AssistantTargetPreferenceArgs {
                    template_id: Some(template_id),
                    exact_name: Some(exact_name),
                    monster_grade: assistant_gen::MonsterGrade(preference.monster_grade as u8),
                    boss_kind: assistant_gen::BossKind(preference.boss_kind as u8),
                    priority: preference.priority,
                },
            ));
        }
        let preferences = fbb.create_vector(&preference_offsets);
        let boss_policy = match activity.filter.boss_policy {
            crate::models::StoredAssistantBossPolicy::Any => {
                assistant_gen::AssistantBossPolicy::Any
            }
            crate::models::StoredAssistantBossPolicy::ExcludeBosses => {
                assistant_gen::AssistantBossPolicy::ExcludeBosses
            }
            crate::models::StoredAssistantBossPolicy::OnlyBosses => {
                assistant_gen::AssistantBossPolicy::OnlyBosses
            }
        };
        let filter = assistant_gen::AssistantTargetFilter::create(
            fbb,
            &assistant_gen::AssistantTargetFilterArgs {
                name_filter_enabled: activity.filter.name_filter_enabled,
                include_template_ids: Some(include_template_ids),
                exclude_template_ids: Some(exclude_template_ids),
                include_exact_names: Some(include_exact_names),
                exclude_exact_names: Some(exclude_exact_names),
                excluded_monster_grades: Some(excluded_monster_grades),
                boss_policy,
                preferences: Some(preferences),
            },
        );
        activity_offsets.push(assistant_gen::AssistantActivityConfig::create(
            fbb,
            &assistant_gen::AssistantActivityConfigArgs {
                kind: match activity.kind {
                    StoredAssistantActivityKind::Pickup => {
                        assistant_gen::AssistantActivityKind::Pickup
                    }
                    StoredAssistantActivityKind::Skin => assistant_gen::AssistantActivityKind::Skin,
                    StoredAssistantActivityKind::Gather => {
                        assistant_gen::AssistantActivityKind::Gather
                    }
                    StoredAssistantActivityKind::Mine => assistant_gen::AssistantActivityKind::Mine,
                    StoredAssistantActivityKind::Combat => {
                        assistant_gen::AssistantActivityKind::Combat
                    }
                },
                enabled: activity.enabled,
                filter: Some(filter),
            },
        ));
    }
    let activities = fbb.create_vector(&activity_offsets);

    let mut build_slots = |slots: &[crate::models::StoredAssistantSkillSlot]| {
        let mut offsets = Vec::with_capacity(slots.len());
        for slot in slots {
            let required_buff = fbb.create_string(&slot.condition.require_buff_absent);
            let condition = assistant_gen::AssistantSkillCondition::create(
                fbb,
                &assistant_gen::AssistantSkillConditionArgs {
                    min_nearby_targets: slot.condition.min_nearby_targets,
                    target_life_below_percent: slot.condition.target_life_below_percent,
                    actor_life_above_percent: slot.condition.actor_life_above_percent,
                    actor_mana_above_percent: slot.condition.actor_mana_above_percent,
                    actor_thew_above_percent: slot.condition.actor_thew_above_percent,
                    boss_only: slot.condition.boss_only,
                    require_buff_absent: Some(required_buff),
                },
            );
            let skill_id = fbb.create_string(&slot.skill_id);
            offsets.push(assistant_gen::AssistantSkillSlot::create(
                fbb,
                &assistant_gen::AssistantSkillSlotArgs {
                    disabled: slot.disabled,
                    quick_slot: slot.quick_slot.unwrap_or(255),
                    skill_id: Some(skill_id),
                    min_interval_ms: slot.min_interval_ms,
                    condition: Some(condition),
                },
            ));
        }
        fbb.create_vector(&offsets)
    };
    let attack_skills = build_slots(&config.attack_skills);
    let support_skills = build_slots(&config.support_skills);
    let medicine = crate::assistant_medicine::codec::encode(fbb, &config.medicine);
    let meditation = crate::assistant_meditation::codec::encode(fbb, &config.meditation);
    let escape = crate::assistant_escape::codec::encode(fbb, &config.escape);
    let chat = crate::assistant_chat::codec::encode(fbb, &config.chat);
    let efficiency = assistant_gen::AssistantEfficiencyConfig::create(
        fbb,
        &assistant_gen::AssistantEfficiencyConfigArgs {
            enabled: config.efficiency.enabled,
            interval_seconds: config.efficiency.interval_seconds,
        },
    );
    assistant_gen::AssistantConfig::create(
        fbb,
        &assistant_gen::AssistantConfigArgs {
            activities: Some(activities),
            attack_skills: Some(attack_skills),
            support_skills: Some(support_skills),
            medicine: Some(medicine),
            meditation: Some(meditation),
            escape: Some(escape),
            auto_mount: config.auto_mount,
            chat: Some(chat),
            auto_team: config.auto_team,
            auto_repair: config.auto_repair,
            auto_identify: config.auto_identify,
            auto_open_package: config.auto_open_package,
            efficiency: Some(efficiency),
            show_life: config.show_life,
            auto_capture: config.auto_capture,
        },
    )
}

fn assistant_phase_to_gen(
    phase: crate::models::AssistantRuntimePhase,
) -> assistant_gen::AssistantPhase {
    use crate::models::AssistantRuntimePhase as Model;
    match phase {
        Model::Idle => assistant_gen::AssistantPhase::Idle,
        Model::Searching => assistant_gen::AssistantPhase::Searching,
        Model::Pursuing => assistant_gen::AssistantPhase::Pursuing,
        Model::Dismounting => assistant_gen::AssistantPhase::Dismounting,
        Model::SelectingSkill => assistant_gen::AssistantPhase::SelectingSkill,
        Model::AwaitingAction => assistant_gen::AssistantPhase::AwaitingAction,
        Model::PreparingCast => assistant_gen::AssistantPhase::PreparingCast,
        Model::Recovering => assistant_gen::AssistantPhase::Recovering,
        Model::Suspended => assistant_gen::AssistantPhase::Suspended,
        Model::Stopping => assistant_gen::AssistantPhase::Stopping,
        Model::Meditating => assistant_gen::AssistantPhase::Meditating,
        Model::Escaping => assistant_gen::AssistantPhase::Escaping,
        Model::Exchanging => assistant_gen::AssistantPhase::Exchanging,
    }
}

pub(crate) fn assistant_stop_reason_to_gen(
    reason: crate::models::AssistantRuntimeStopReason,
) -> assistant_gen::AssistantStopReason {
    use crate::models::AssistantRuntimeStopReason as Model;
    match reason {
        Model::None => assistant_gen::AssistantStopReason::None,
        Model::UserRequested => assistant_gen::AssistantStopReason::UserRequested,
        Model::ManualOverride => assistant_gen::AssistantStopReason::ManualOverride,
        Model::Dead => assistant_gen::AssistantStopReason::Dead,
        Model::MapChanged => assistant_gen::AssistantStopReason::MapChanged,
        Model::ExclusiveActivity => assistant_gen::AssistantStopReason::ExclusiveActivity,
        Model::NoControllerPresent => assistant_gen::AssistantStopReason::NoControllerPresent,
        Model::NoUsableSkill => assistant_gen::AssistantStopReason::NoUsableSkill,
        Model::ProtocolDesync => assistant_gen::AssistantStopReason::ProtocolDesync,
        Model::ServerRestart => assistant_gen::AssistantStopReason::ServerRestart,
    }
}

fn assistant_control_result_to_gen(
    kind: crate::models::AssistantControlResultKind,
) -> assistant_gen::AssistantControlResultKind {
    use crate::models::AssistantControlResultKind as Model;
    match kind {
        Model::Accepted => assistant_gen::AssistantControlResultKind::Accepted,
        Model::StaleRevision => assistant_gen::AssistantControlResultKind::StaleRevision,
        Model::AlreadyRunning => assistant_gen::AssistantControlResultKind::AlreadyRunning,
        Model::NotRunning => assistant_gen::AssistantControlResultKind::NotRunning,
        Model::InvalidConfig => assistant_gen::AssistantControlResultKind::InvalidConfig,
        Model::CapabilityDenied => assistant_gen::AssistantControlResultKind::CapabilityDenied,
        Model::StaleRun => assistant_gen::AssistantControlResultKind::StaleRun,
    }
}

fn build_assistant_amounts<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    amounts: &[crate::models::AssistantAmount],
) -> WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<assistant_gen::AssistantAmount<'a>>>,
> {
    let mut offsets = Vec::with_capacity(amounts.len());
    for amount in amounts {
        let stable_id = fbb.create_string(&amount.stable_id);
        offsets.push(assistant_gen::AssistantAmount::create(
            fbb,
            &assistant_gen::AssistantAmountArgs {
                stable_id: Some(stable_id),
                amount: amount.amount,
            },
        ));
    }
    fbb.create_vector(&offsets)
}

fn build_assistant_statistics<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    statistics: &crate::models::AssistantStatistics,
) -> WIPOffset<assistant_gen::AssistantStatisticsSnapshot<'a>> {
    let currencies = build_assistant_amounts(fbb, &statistics.currencies);
    let items_gained = build_assistant_amounts(fbb, &statistics.items_gained);
    let items_consumed = build_assistant_amounts(fbb, &statistics.items_consumed);
    let named_items =
        crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_items);
    let named_kills =
        crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_kills);
    let named_uses = crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_uses);
    let failures: Vec<WIPOffset<assistant_gen::AssistantFailureCount<'a>>> = Vec::new();
    let failures = fbb.create_vector(&failures);
    assistant_gen::AssistantStatisticsSnapshot::create(
        fbb,
        &assistant_gen::AssistantStatisticsSnapshotArgs {
            sequence: statistics.sequence,
            running_ms: statistics.running_ms,
            combat_ms: statistics.combat_ms,
            suspended_ms: statistics.suspended_ms,
            kills: statistics.kills,
            deaths: statistics.deaths,
            experience: statistics.experience,
            currencies: Some(currencies),
            items_gained: Some(items_gained),
            items_consumed: Some(items_consumed),
            failures: Some(failures),
            numen: statistics.numen,
            pickup_attempts: statistics.pickup_attempts,
            gather_attempts: statistics.gather_attempts,
            mining_attempts: statistics.mining_attempts,
            skinning_attempts: statistics.skinning_attempts,
            named_items: Some(named_items),
            named_kills: Some(named_kills),
            named_uses: Some(named_uses),
        },
    )
}

fn build_c2s_into(fbb: &mut FlatBufferBuilder, msg: &C2sMsg, catalogue_hash: u64) {
    let (msg_type, union_val) = match msg {
        C2sMsg::Login {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            let a = fbb.create_string(account);
            let p = fbb.create_string(password);
            let inner = C2sLogin::create(
                fbb,
                &C2sLoginArgs {
                    inventory_deltas: false,
                    account: Some(a),
                    password: Some(p),
                    version: *version,
                    client_kind: assistant_gen::ClientKind(*client_kind as u8),
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sLogin, inner.as_union_value())
        }
        C2sMsg::Register {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            let a = fbb.create_string(account);
            let p = fbb.create_string(password);
            let inner = C2sRegister::create(
                fbb,
                &C2sRegisterArgs {
                    inventory_deltas: false,
                    account: Some(a),
                    password: Some(p),
                    version: *version,
                    client_kind: assistant_gen::ClientKind(*client_kind as u8),
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sRegister, inner.as_union_value())
        }
        C2sMsg::SelectChar { name } => {
            let n = fbb.create_string(name);
            let inner = C2sSelectChar::create(fbb, &C2sSelectCharArgs { name: Some(n) });
            (AnyC2s::C2sSelectChar, inner.as_union_value())
        }
        C2sMsg::MapRequest { request_id, map } => {
            let map = fbb.create_string(map);
            let inner = assistant_gen::C2sMapRequest::create(
                fbb,
                &assistant_gen::C2sMapRequestArgs {
                    request_id: *request_id,
                    map: Some(map),
                },
            );
            (AnyC2s::C2sMapRequest, inner.as_union_value())
        }
        C2sMsg::PathRequest {
            request_id,
            map,
            start_x,
            start_y,
            end_x,
            end_y,
            mounted,
            strict_source,
        } => {
            let map = fbb.create_string(map);
            let start = assistant_gen::MapCoord::new(i32::from(*start_x), i32::from(*start_y));
            let end = assistant_gen::MapCoord::new(i32::from(*end_x), i32::from(*end_y));
            let inner = assistant_gen::C2sPathRequest::create(
                fbb,
                &assistant_gen::C2sPathRequestArgs {
                    request_id: *request_id,
                    map: Some(map),
                    start: Some(&start),
                    end: Some(&end),
                    mounted: *mounted,
                    strict_source: *strict_source,
                },
            );
            (AnyC2s::C2sPathRequest, inner.as_union_value())
        }
        C2sMsg::Move { dest_x, dest_y } => {
            let inner = C2sMove::create(
                fbb,
                &C2sMoveArgs {
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                },
            );
            (AnyC2s::C2sMove, inner.as_union_value())
        }
        C2sMsg::MoveCommand { command } => {
            let map_id = fbb.create_string(&command.map_id);
            let from = build_move_point(fbb, command.from);
            let to = build_move_point(fbb, command.to);
            let inner = C2sMoveCommand::create(
                fbb,
                &C2sMoveCommandArgs {
                    client_move_seq: command.client_move_seq,
                    client_time_ms: command.client_time_ms,
                    map_id: Some(map_id),
                    kind: move_command_kind_to_gen(command.kind),
                    input: move_input_kind_to_gen(command.input),
                    from: Some(from),
                    to: Some(to),
                    speed: command.speed,
                    direction: command.direction,
                    mounted: command.mounted,
                },
            );
            (AnyC2s::C2sMoveCommand, inner.as_union_value())
        }
        C2sMsg::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            let inner = C2sRun::create(
                fbb,
                &C2sRunArgs {
                    x: *x,
                    y: *y,
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                    speed: *speed,
                },
            );
            (AnyC2s::C2sRun, inner.as_union_value())
        }
        C2sMsg::Stand {
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            let contact_name = fbb.create_string(contact_name);
            let inner = C2sStand::create(
                fbb,
                &C2sStandArgs {
                    x: *x,
                    y: *y,
                    direction: *direction,
                    appearance_action: *appearance_action,
                    contact_name: Some(contact_name),
                },
            );
            (AnyC2s::C2sStand, inner.as_union_value())
        }
        C2sMsg::Sit => {
            let inner = C2sSit::create(fbb, &C2sSitArgs {});
            (AnyC2s::C2sSit, inner.as_union_value())
        }
        C2sMsg::SetMount { mounted } => {
            let inner = C2sSetMount::create(fbb, &C2sSetMountArgs { mounted: *mounted });
            (AnyC2s::C2sSetMount, inner.as_union_value())
        }
        C2sMsg::CompanionAttack { .. }
        | C2sMsg::CompanionMove { .. }
        | C2sMsg::CombatObject { .. } => crate::companion_commands::encode(fbb, msg),
        C2sMsg::EquipmentUpgrade { .. } => crate::equipment_upgrade::encode_c2s(fbb, msg),
        C2sMsg::EquipmentRefine { action, lock_mask } => {
            crate::equipment_refine::encode_c2s(fbb, *action, *lock_mask)
        }
        C2sMsg::EquipmentInlay { action, stat } => {
            crate::equipment_inlay::encode_c2s(fbb, *action, *stat)
        }
        C2sMsg::EquipmentRecycle {
            action,
            class_mask,
            auto,
        } => crate::equipment_recycle::encode_c2s(fbb, *action, *class_mask, *auto),
        C2sMsg::Ping { nonce } => crate::latency::encode_c2s(fbb, *nonce),
        C2sMsg::Resume {
            token,
            version,
            client_kind,
            locale,
        } => crate::resume::encode_c2s(fbb, token, *version, *client_kind, *locale, catalogue_hash),
        C2sMsg::RevokeResume { token } => crate::resume::encode_revoke(fbb, token),
        C2sMsg::PlayerLogRequest {
            before_seq,
            limit,
            category,
        } => crate::player_log::codec::encode_c2s(fbb, *before_seq, *limit, *category),
        C2sMsg::WelfareRequest { action, tier, key } => {
            crate::welfare::codec::encode_c2s(fbb, *action, *tier, key)
        }
        C2sMsg::AfkRequest { request } => crate::afk::codec::encode_c2s(fbb, request),
        C2sMsg::MailboxRequest { action, mail_id } => {
            crate::mailbox::codec::encode_c2s(fbb, *action, *mail_id)
        }
        C2sMsg::Feedback { text, details } => crate::feedback::encode_c2s(fbb, text, details),
        C2sMsg::V3Action {
            action,
            param_str,
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter,
        } => crate::v3::codec::encode_c2s(
            fbb,
            *action,
            param_str,
            *param_u64,
            *min_tier,
            *min_affixes,
            *min_gold_affixes,
            *filter,
        ),
        C2sMsg::SetLocale { locale } => {
            let inner = assistant_gen::C2sSetLocale::create(
                fbb,
                &assistant_gen::C2sSetLocaleArgs {
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sSetLocale, inner.as_union_value())
        }
        C2sMsg::Jump {
            x,
            y,
            dest_x,
            dest_y,
        } => crate::jump::encode_c2s(fbb, (*x, *y), (*dest_x, *dest_y)),
        C2sMsg::Attack { target_id } => {
            let tid = fbb.create_string(target_id);
            let inner = C2sAttack::create(
                fbb,
                &C2sAttackArgs {
                    target_id: Some(tid),
                    ..Default::default()
                },
            );
            (AnyC2s::C2sAttack, inner.as_union_value())
        }
        C2sMsg::ForcedAttack { x, y } => {
            let inner = C2sAttack::create(
                fbb,
                &C2sAttackArgs {
                    target_id: None,
                    forced: true,
                    dest_x: *x,
                    dest_y: *y,
                },
            );
            (AnyC2s::C2sAttack, inner.as_union_value())
        }
        C2sMsg::DebugActorBars {
            template_id,
            pet_combat,
            lethal_preview,
            engage_existing_actor,
            expected_actor_id,
            expected_actor_x,
            expected_actor_y,
        } => {
            let template_id = fbb.create_string(template_id);
            let expected_actor_id = fbb.create_string(expected_actor_id);
            let inner = C2sDebugActorBars::create(
                fbb,
                &C2sDebugActorBarsArgs {
                    template_id: Some(template_id),
                    pet_combat: *pet_combat,
                    lethal_preview: *lethal_preview,
                    engage_existing_actor: *engage_existing_actor,
                    expected_actor_id: Some(expected_actor_id),
                    expected_actor_x: *expected_actor_x,
                    expected_actor_y: *expected_actor_y,
                },
            );
            (AnyC2s::C2sDebugActorBars, inner.as_union_value())
        }
        C2sMsg::DebugSkillFixture {
            skill_id,
            level,
            player_dead,
            player_level,
            learned,
        } => {
            let skill_id = fbb.create_string(skill_id);
            let inner = C2sDebugSkillFixture::create(
                fbb,
                &C2sDebugSkillFixtureArgs {
                    skill_id: Some(skill_id),
                    level: *level,
                    player_dead: *player_dead,
                    player_level: *player_level,
                    learned: *learned,
                },
            );
            (AnyC2s::C2sDebugSkillFixture, inner.as_union_value())
        }
        C2sMsg::AssistantSnapshotRequest { client_request_id } => {
            let inner = assistant_gen::C2sAssistantSnapshotRequest::create(
                fbb,
                &assistant_gen::C2sAssistantSnapshotRequestArgs {
                    client_request_id: *client_request_id,
                },
            );
            (
                AnyC2s::C2sAssistantSnapshotRequest,
                inner.as_union_value(),
            )
        }
        C2sMsg::AssistantStatisticsRefresh {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStatisticsRefresh::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsRefreshArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                },
            );
            (
                AnyC2s::C2sAssistantStatisticsRefresh,
                inner.as_union_value(),
            )
        }
        C2sMsg::AssistantStatisticsClear {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
        } => {
            let inner = assistant_gen::C2sAssistantStatisticsClear::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsClearArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_statistics_sequence: *expected_statistics_sequence,
                },
            );
            (AnyC2s::C2sAssistantStatisticsClear, inner.as_union_value())
        }
        C2sMsg::AssistantStatisticsImport {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
            statistics,
        } => {
            let statistics = build_assistant_statistics(fbb, statistics);
            let inner = assistant_gen::C2sAssistantStatisticsImport::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsImportArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_statistics_sequence: *expected_statistics_sequence,
                    statistics: Some(statistics),
                },
            );
            (AnyC2s::C2sAssistantStatisticsImport, inner.as_union_value())
        }
        C2sMsg::AssistantStart {
            client_request_id,
            expected_runtime_revision,
            expected_config_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStart::create(
                fbb,
                &assistant_gen::C2sAssistantStartArgs {
                    client_request_id: *client_request_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_config_revision: *expected_config_revision,
                },
            );
            (AnyC2s::C2sAssistantStart, inner.as_union_value())
        }
        C2sMsg::AssistantStop {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStop::create(
                fbb,
                &assistant_gen::C2sAssistantStopArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                },
            );
            (AnyC2s::C2sAssistantStop, inner.as_union_value())
        }
        C2sMsg::AssistantUpdateConfig {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_config_revision,
            config_version,
            config,
        } => {
            let config = build_stored_assistant_config(fbb, config);
            let inner = assistant_gen::C2sAssistantUpdateConfig::create(
                fbb,
                &assistant_gen::C2sAssistantUpdateConfigArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_config_revision: *expected_config_revision,
                    config_version: *config_version,
                    config: Some(config),
                },
            );
            (AnyC2s::C2sAssistantUpdateConfig, inner.as_union_value())
        }
        C2sMsg::AssistantExchange { kind, running } => {
            let kind = match kind {
                AssistantExchangeKind::ImmortalDew => {
                    assistant_gen::AssistantExchangeKind::ImmortalDew
                }
                AssistantExchangeKind::DemonSoul => assistant_gen::AssistantExchangeKind::DemonSoul,
                AssistantExchangeKind::TrialStone => {
                    assistant_gen::AssistantExchangeKind::TrialStone
                }
            };
            let inner = assistant_gen::C2sAssistantExchange::create(
                fbb,
                &assistant_gen::C2sAssistantExchangeArgs {
                    kind,
                    running: *running,
                },
            );
            (AnyC2s::C2sAssistantExchange, inner.as_union_value())
        }
        C2sMsg::Chat { channel, text, to, show } => {
            let t = fbb.create_string(text);
            let to = fbb.create_string(to);
            let show = (!show.is_empty()).then(|| fbb.create_string(show));
            let inner = C2sChat::create(
                fbb,
                &C2sChatArgs {
                    channel: Channel(*channel),
                    text: Some(t),
                    to: Some(to),
                    show,
                },
            );
            (AnyC2s::C2sChat, inner.as_union_value())
        }
        C2sMsg::TalkToNpc { npc_id } => {
            let nid = fbb.create_string(npc_id);
            let inner = C2sTalkToNpc::create(fbb, &C2sTalkToNpcArgs { npc_id: Some(nid) });
            (AnyC2s::C2sTalkToNpc, inner.as_union_value())
        }
        C2sMsg::ResourceAction {
            npc_id,
            interaction,
        } => {
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sResourceAction::create(
                fbb,
                &C2sResourceActionArgs {
                    npc_id: Some(npc_id),
                    interaction: GenEntityInteraction(*interaction as u8),
                },
            );
            (AnyC2s::C2sResourceAction, inner.as_union_value())
        }
        C2sMsg::QuestAction {
            npc_id,
            quest_name,
            action,
        } => {
            let npc_id = fbb.create_string(npc_id);
            let quest_name = fbb.create_string(quest_name);
            let action = fbb.create_string(action);
            let inner = C2sQuestAction::create(
                fbb,
                &C2sQuestActionArgs {
                    npc_id: Some(npc_id),
                    quest_name: Some(quest_name),
                    action: Some(action),
                },
            );
            (AnyC2s::C2sQuestAction, inner.as_union_value())
        }
        C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let node_id = fbb.create_string(node_id);
            let choice_id = fbb.create_string(choice_id);
            let input_value = fbb.create_string(input_value);
            let inner = C2sDialogueResponse::create(
                fbb,
                &C2sDialogueResponseArgs {
                    interaction_id: Some(interaction_id),
                    node_id: Some(node_id),
                    kind: GenDialogueResponseKind(*kind as u8),
                    choice_id: Some(choice_id),
                    input_value: Some(input_value),
                },
            );
            (AnyC2s::C2sDialogueResponse, inner.as_union_value())
        }
        C2sMsg::ScreenFadeComplete {
            interaction_id,
            fade_id,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let fade_id = fbb.create_string(fade_id);
            let inner = C2sScreenFadeComplete::create(
                fbb,
                &C2sScreenFadeCompleteArgs {
                    interaction_id: Some(interaction_id),
                    fade_id: Some(fade_id),
                },
            );
            (AnyC2s::C2sScreenFadeComplete, inner.as_union_value())
        }
        C2sMsg::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => {
            let task_id = fbb.create_string(task_id);
            let inner = C2sTaskCommand::create(
                fbb,
                &C2sTaskCommandArgs {
                    task_id: Some(task_id),
                    kind: GenTaskCommandKind(*kind as u8),
                    expected_revision: *expected_revision,
                },
            );
            (AnyC2s::C2sTaskCommand, inner.as_union_value())
        }
        C2sMsg::QuestionCommand {
            kind,
            source_index,
            answer,
            invitation_id,
        } => {
            let invitation_id = fbb.create_string(invitation_id);
            let inner = C2sQuestionCommand::create(
                fbb,
                &C2sQuestionCommandArgs {
                    kind: GenQuestionCommandKind(*kind as u8),
                    source_index: *source_index,
                    answer: *answer,
                    invitation_id: Some(invitation_id),
                },
            );
            (AnyC2s::C2sQuestionCommand, inner.as_union_value())
        }
        C2sMsg::Pickup { drop_id } => {
            let did = fbb.create_string(drop_id);
            let inner = C2sPickup::create(fbb, &C2sPickupArgs { drop_id: Some(did) });
            (AnyC2s::C2sPickup, inner.as_union_value())
        }
        C2sMsg::Equip { bag_slot } => {
            let inner = C2sEquip::create(
                fbb,
                &C2sEquipArgs {
                    bag_slot: *bag_slot,
                },
            );
            (AnyC2s::C2sEquip, inner.as_union_value())
        }
        C2sMsg::Unequip { equip_slot } => {
            let inner = C2sUnequip::create(
                fbb,
                &C2sUnequipArgs {
                    equip_slot: *equip_slot,
                },
            );
            (AnyC2s::C2sUnequip, inner.as_union_value())
        }
        C2sMsg::UseItem { container, slot } => {
            let inner = C2sUseItem::create(
                fbb,
                &C2sUseItemArgs {
                    slot: *slot,
                    container: GenItemContainer(*container as u8),
                    quantity: 1,
                },
            );
            (AnyC2s::C2sUseItem, inner.as_union_value())
        }
        C2sMsg::UseItemMany {
            container,
            slot,
            quantity,
        } => {
            let inner = C2sUseItem::create(
                fbb,
                &C2sUseItemArgs {
                    slot: *slot,
                    container: GenItemContainer(*container as u8),
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sUseItem, inner.as_union_value())
        }
        C2sMsg::DropItem {
            bag_slot,
            quantity,
            discard_guard,
        } => {
            let inner = C2sDropItem::create(
                fbb,
                &C2sDropItemArgs {
                    discard_guard: *discard_guard,
                    bag_slot: *bag_slot,
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sDropItem, inner.as_union_value())
        }
        C2sMsg::Craft {
            discard_guard,
            action,
            recipe,
            quantity,
        } => {
            let operation = crate::models::CraftOperation::from_u8(*action)
                .map(crate::models::CraftOperation::source_name)
                .unwrap_or_default();
            let operation = fbb.create_string(operation);
            let recipe_value = fbb.create_string(recipe);
            let legacy_recipe = fbb.create_string(recipe);
            let inner = C2sCraft::create(
                fbb,
                &C2sCraftArgs {
                    discard_guard: *discard_guard,
                    operation: Some(operation),
                    output_item: Some(legacy_recipe),
                    action: *action,
                    recipe: Some(recipe_value),
                    quantity: *quantity,
                    prompt: false,
                },
            );
            (AnyC2s::C2sCraft, inner.as_union_value())
        }
        C2sMsg::CraftPrompt { action } => {
            let inner = C2sCraft::create(
                fbb,
                &C2sCraftArgs {
                    action: *action,
                    quantity: 1,
                    prompt: true,
                    ..Default::default()
                },
            );
            (AnyC2s::C2sCraft, inner.as_union_value())
        }
        C2sMsg::OpenShop {
            shop_id,
            npc_id,
            cash_menu,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sOpenShop::create(
                fbb,
                &C2sOpenShopArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    cash_menu: *cash_menu,
                },
            );
            (AnyC2s::C2sOpenShop, inner.as_union_value())
        }
        C2sMsg::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let item_name = fbb.create_string(item_name);
            let inner = C2sBuyItem::create(
                fbb,
                &C2sBuyItemArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    item_name: Some(item_name),
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sBuyItem, inner.as_union_value())
        }
        C2sMsg::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sSellItem::create(
                fbb,
                &C2sSellItemArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    bag_slot: *bag_slot,
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sSellItem, inner.as_union_value())
        }
        C2sMsg::TransferStoreGold { amount } => {
            let inner =
                C2sTransferStoreGold::create(fbb, &C2sTransferStoreGoldArgs { amount: *amount });
            (AnyC2s::C2sTransferStoreGold, inner.as_union_value())
        }
        C2sMsg::DiscardGold { amount } => {
            let inner = C2sDiscardGold::create(fbb, &C2sDiscardGoldArgs { amount: *amount });
            (AnyC2s::C2sDiscardGold, inner.as_union_value())
        }
        C2sMsg::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id,
            npc_id,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sItemService::create(
                fbb,
                &C2sItemServiceArgs {
                    service: GenItemService(*service as u8),
                    container: GenItemContainer(*container as u8),
                    slot: *slot,
                    all_items: *all_items,
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                },
            );
            (AnyC2s::C2sItemService, inner.as_union_value())
        }
        C2sMsg::ItemCommand {
            discard_guard,
            command,
            container,
            slot,
            value,
        } => {
            let value = fbb.create_string(value);
            let inner = C2sItemCommand::create(
                fbb,
                &C2sItemCommandArgs {
                    discard_guard: *discard_guard,
                    command: GenItemCommand(*command as u8),
                    container: GenItemContainer(*container as u8),
                    slot: *slot,
                    value: Some(value),
                },
            );
            (AnyC2s::C2sItemCommand, inner.as_union_value())
        }
        C2sMsg::VendingCommand {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => {
            let target_id = fbb.create_string(target_id);
            let advertisement = fbb.create_string(advertisement);
            let inner = C2sVendingCommand::create(
                fbb,
                &C2sVendingCommandArgs {
                    command: GenVendingCommand(*command as u8),
                    target_id: Some(target_id),
                    slot: *slot,
                    unit_price: *unit_price,
                    advertisement: Some(advertisement),
                },
            );
            (AnyC2s::C2sVendingCommand, inner.as_union_value())
        }
        C2sMsg::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        } => {
            let seller_id = fbb.create_string(seller_id);
            let inner = C2sBuyVendingItem::create(
                fbb,
                &C2sBuyVendingItemArgs {
                    seller_id: Some(seller_id),
                    slot: *slot,
                    quantity: *quantity,
                    expected_unit_price: *expected_unit_price,
                },
            );
            (AnyC2s::C2sBuyVendingItem, inner.as_union_value())
        }
        C2sMsg::TradeCommand {
            command,
            target_id,
            partner_name,
            bag_slot,
            offer_slot,
            gold,
        } => {
            let target_id = fbb.create_string(target_id);
            let partner_name = fbb.create_string(partner_name);
            let inner = C2sTradeCommand::create(
                fbb,
                &C2sTradeCommandArgs {
                    command: GenTradeCommand(*command as u8),
                    target_id: Some(target_id),
                    partner_name: Some(partner_name),
                    bag_slot: *bag_slot,
                    offer_slot: *offer_slot,
                    gold: *gold,
                },
            );
            (AnyC2s::C2sTradeCommand, inner.as_union_value())
        }
        C2sMsg::MoveItem {
            from_container,
            from_slot,
            to_container,
            to_slot,
        } => {
            let inner = C2sMoveItem::create(
                fbb,
                &C2sMoveItemArgs {
                    from_container: GenItemContainer(*from_container as u8),
                    from_slot: *from_slot,
                    to_container: GenItemContainer(*to_container as u8),
                    to_slot: *to_slot,
                },
            );
            (AnyC2s::C2sMoveItem, inner.as_union_value())
        }
        C2sMsg::SortBag => {
            let inner = C2sSortBag::create(fbb, &C2sSortBagArgs {});
            (AnyC2s::C2sSortBag, inner.as_union_value())
        }
        C2sMsg::StoreBatch { deposit, picks } => {
            let (slots, guards): (Vec<_>, Vec<_>) = picks.iter().copied().unzip();
            let slots = Some(fbb.create_vector(&slots));
            let guards = Some(fbb.create_vector(&guards));
            let inner = C2sStoreBatch::create(fbb, &C2sStoreBatchArgs { deposit: *deposit, slots, guards });
            (AnyC2s::C2sStoreBatch, inner.as_union_value())
        }
        C2sMsg::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => {
            let inner = C2sSplitItem::create(
                fbb,
                &C2sSplitItemArgs {
                    from_slot: *from_slot,
                    quantity: *quantity,
                    to_slot: *to_slot,
                },
            );
            (AnyC2s::C2sSplitItem, inner.as_union_value())
        }
        C2sMsg::AllocStat { stat, points } => {
            let s = fbb.create_string(stat);
            let inner = C2sAllocStat::create(
                fbb,
                &C2sAllocStatArgs {
                    stat: Some(s),
                    points: *points,
                },
            );
            (AnyC2s::C2sAllocStat, inner.as_union_value())
        }
        C2sMsg::UsePortal { portal_id } => {
            let pid = fbb.create_string(portal_id);
            // Preserve the old FlatBuffer slots as zero-valued compatibility
            // fields. Destination authority belongs only to the server.
            let dm = fbb.create_string("");
            let inner = C2sUsePortal::create(
                fbb,
                &C2sUsePortalArgs {
                    portal_id: Some(pid),
                    dest_map: Some(dm),
                    dest_x: 0,
                    dest_y: 0,
                },
            );
            (AnyC2s::C2sUsePortal, inner.as_union_value())
        }
        C2sMsg::TeamInvite { target } => {
            let t = fbb.create_string(target);
            let inner = C2sTeamInvite::create(fbb, &C2sTeamInviteArgs { target: Some(t) });
            (AnyC2s::C2sTeamInvite, inner.as_union_value())
        }
        C2sMsg::TeamAccept { leader } => {
            let l = fbb.create_string(leader);
            let inner = C2sTeamAccept::create(fbb, &C2sTeamAcceptArgs { leader: Some(l) });
            (AnyC2s::C2sTeamAccept, inner.as_union_value())
        }
        C2sMsg::TeamLeave => {
            let inner = C2sTeamLeave::create(fbb, &C2sTeamLeaveArgs {});
            (AnyC2s::C2sTeamLeave, inner.as_union_value())
        }
        C2sMsg::TeamKick { target } => {
            let t = fbb.create_string(target);
            let inner = C2sTeamKick::create(fbb, &C2sTeamKickArgs { target: Some(t) });
            (AnyC2s::C2sTeamKick, inner.as_union_value())
        }
        C2sMsg::SetPortrait { portrait } => {
            let inner = C2sSetPortrait::create(
                fbb,
                &C2sSetPortraitArgs {
                    portrait: *portrait,
                },
            );
            (AnyC2s::C2sSetPortrait, inner.as_union_value())
        }
        C2sMsg::TeamControl { kind, target, mode } => {
            let target = fbb.create_string(target);
            let inner = C2sTeamControl::create(
                fbb,
                &C2sTeamControlArgs {
                    kind: GenTeamControlKind(*kind as u8),
                    target: Some(target),
                    mode: *mode,
                },
            );
            (AnyC2s::C2sTeamControl, inner.as_union_value())
        }
        C2sMsg::FriendAdd { name } => {
            let n = fbb.create_string(name);
            let inner = C2sFriendAdd::create(fbb, &C2sFriendAddArgs { name: Some(n) });
            (AnyC2s::C2sFriendAdd, inner.as_union_value())
        }
        C2sMsg::FriendRemove { name } => {
            let n = fbb.create_string(name);
            let inner = C2sFriendRemove::create(fbb, &C2sFriendRemoveArgs { name: Some(n) });
            (AnyC2s::C2sFriendRemove, inner.as_union_value())
        }
        C2sMsg::FriendInspect { name } => {
            let name = fbb.create_string(name);
            let inner = C2sFriendInspect::create(fbb, &C2sFriendInspectArgs { name: Some(name) });
            (AnyC2s::C2sFriendInspect, inner.as_union_value())
        }
        C2sMsg::FriendDecision { requester, accept } => {
            let requester = fbb.create_string(requester);
            let inner = C2sFriendDecision::create(
                fbb,
                &C2sFriendDecisionArgs {
                    requester: Some(requester),
                    accept: *accept,
                },
            );
            (AnyC2s::C2sFriendDecision, inner.as_union_value())
        }
        C2sMsg::FriendRelationSet {
            name,
            kind,
            present,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sFriendRelationSet::create(
                fbb,
                &C2sFriendRelationSetArgs {
                    name: Some(name),
                    kind: match kind {
                        crate::models::FriendRelationKind::Enemy => GenFriendRelationKind::Enemy,
                        crate::models::FriendRelationKind::Blocked => {
                            GenFriendRelationKind::Blocked
                        }
                    },
                    present: *present,
                },
            );
            (AnyC2s::C2sFriendRelationSet, inner.as_union_value())
        }
        C2sMsg::Duel { target } => {
            let t = fbb.create_string(target);
            let inner = C2sDuel::create(fbb, &C2sDuelArgs { target: Some(t) });
            (AnyC2s::C2sDuel, inner.as_union_value())
        }
        C2sMsg::SetPkMode { mode } => {
            let inner = C2sSetPkMode::create(fbb, &C2sSetPkModeArgs { mode: *mode });
            (AnyC2s::C2sSetPkMode, inner.as_union_value())
        }
        C2sMsg::Revive { method } => {
            let inner = C2sRevive::create(fbb, &C2sReviveArgs { method: *method });
            (AnyC2s::C2sRevive, inner.as_union_value())
        }
        C2sMsg::UseSkill {
            skill_id,
            skill_name,
            target_type,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => {
            let sid = fbb.create_string(skill_id);
            let sn = fbb.create_string(skill_name);
            let tid = fbb.create_string(target_id);
            let inner = C2sUseSkill::create(
                fbb,
                &C2sUseSkillArgs {
                    skill_name: Some(sn),
                    target_type: *target_type,
                    target_id: Some(tid),
                    target_x: *target_x,
                    target_y: *target_y,
                    skill_id: Some(sid),
                    client_action_id: *client_action_id,
                },
            );
            (AnyC2s::C2sUseSkill, inner.as_union_value())
        }
        C2sMsg::SkillCommand {
            kind,
            skill_id,
            slot,
        } => {
            let skill_id = fbb.create_string(skill_id);
            let inner = C2sSkillCommand::create(
                fbb,
                &C2sSkillCommandArgs {
                    kind: GenSkillCommandKind(*kind as u8),
                    skill_id: Some(skill_id),
                    slot: *slot,
                },
            );
            (AnyC2s::C2sSkillCommand, inner.as_union_value())
        }
        C2sMsg::GuildInspect {
            client_request_id,
            target,
        } => {
            let target = fbb.create_string(target);
            let inner = assistant_gen::C2sGuildInspect::create(
                fbb,
                &assistant_gen::C2sGuildInspectArgs {
                    client_request_id: *client_request_id,
                    target: Some(target),
                },
            );
            (AnyC2s::C2sGuildInspect, inner.as_union_value())
        }
        C2sMsg::GuildCreate {
            client_request_id,
            expected_revision,
            name,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sGuildCreate::create(
                fbb,
                &C2sGuildCreateArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    name: Some(name),
                },
            );
            (AnyC2s::C2sGuildCreate, inner.as_union_value())
        }
        C2sMsg::GuildApply {
            client_request_id,
            expected_revision,
            officer,
        } => {
            let officer = fbb.create_string(officer);
            let inner = assistant_gen::C2sGuildApply::create(
                fbb,
                &assistant_gen::C2sGuildApplyArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    officer: Some(officer),
                },
            );
            (AnyC2s::C2sGuildApply, inner.as_union_value())
        }
        C2sMsg::GuildApplicationDecision {
            client_request_id,
            expected_revision,
            applicant,
            decision,
        } => {
            let applicant = fbb.create_string(applicant);
            let inner = assistant_gen::C2sGuildApplicationDecision::create(
                fbb,
                &assistant_gen::C2sGuildApplicationDecisionArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    applicant: Some(applicant),
                    decision: gen_guild_decision(*decision),
                },
            );
            (AnyC2s::C2sGuildApplicationDecision, inner.as_union_value())
        }
        C2sMsg::GuildInvite {
            client_request_id,
            expected_revision,
            target,
        } => {
            let target = fbb.create_string(target);
            let inner = C2sGuildInvite::create(
                fbb,
                &C2sGuildInviteArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                },
            );
            (AnyC2s::C2sGuildInvite, inner.as_union_value())
        }
        C2sMsg::GuildInvitationDecision {
            client_request_id,
            expected_revision,
            guild_name,
            decision,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let inner = assistant_gen::C2sGuildInvitationDecision::create(
                fbb,
                &assistant_gen::C2sGuildInvitationDecisionArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    guild_name: Some(guild_name),
                    decision: gen_guild_decision(*decision),
                },
            );
            (AnyC2s::C2sGuildInvitationDecision, inner.as_union_value())
        }
        C2sMsg::GuildPublishNotice {
            client_request_id,
            expected_revision,
            text,
        } => {
            let text = fbb.create_string(text);
            let inner = assistant_gen::C2sGuildPublishNotice::create(
                fbb,
                &assistant_gen::C2sGuildPublishNoticeArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    text: Some(text),
                },
            );
            (AnyC2s::C2sGuildPublishNotice, inner.as_union_value())
        }
        C2sMsg::GuildDeleteNotice {
            client_request_id,
            expected_revision,
            notice_id,
        } => {
            let inner = assistant_gen::C2sGuildDeleteNotice::create(
                fbb,
                &assistant_gen::C2sGuildDeleteNoticeArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    notice_id: *notice_id,
                },
            );
            (AnyC2s::C2sGuildDeleteNotice, inner.as_union_value())
        }
        C2sMsg::GuildAssignRank {
            client_request_id,
            expected_revision,
            target,
            rank,
        } => {
            let target = fbb.create_string(target);
            let rank = fbb.create_string(rank);
            let inner = assistant_gen::C2sGuildAssignRank::create(
                fbb,
                &assistant_gen::C2sGuildAssignRankArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    rank: Some(rank),
                },
            );
            (AnyC2s::C2sGuildAssignRank, inner.as_union_value())
        }
        C2sMsg::GuildAssignTitle {
            client_request_id,
            expected_revision,
            target,
            title,
        } => {
            let target = fbb.create_string(target);
            let title = fbb.create_string(title);
            let inner = assistant_gen::C2sGuildAssignTitle::create(
                fbb,
                &assistant_gen::C2sGuildAssignTitleArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    title: Some(title),
                },
            );
            (AnyC2s::C2sGuildAssignTitle, inner.as_union_value())
        }
        C2sMsg::GuildLeave {
            client_request_id,
            expected_revision,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = C2sGuildLeave::create(
                fbb,
                &C2sGuildLeaveArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildLeave, inner.as_union_value())
        }
        C2sMsg::GuildKick {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => {
            let target = fbb.create_string(target);
            let reason = fbb.create_string(reason);
            let inner = C2sGuildKick::create(
                fbb,
                &C2sGuildKickArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildKick, inner.as_union_value())
        }
        C2sMsg::GuildTransferMaster {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => {
            let target = fbb.create_string(target);
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::C2sGuildTransferMaster::create(
                fbb,
                &assistant_gen::C2sGuildTransferMasterArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildTransferMaster, inner.as_union_value())
        }
        C2sMsg::GuildDissolve {
            client_request_id,
            expected_revision,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::C2sGuildDissolve::create(
                fbb,
                &assistant_gen::C2sGuildDissolveArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildDissolve, inner.as_union_value())
        }
        C2sMsg::GuildDonate {
            client_request_id,
            expected_revision,
            gold,
        } => {
            let inner = C2sGuildDonate::create(
                fbb,
                &C2sGuildDonateArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    gold: *gold,
                },
            );
            (AnyC2s::C2sGuildDonate, inner.as_union_value())
        }
        C2sMsg::Marry { partner } => {
            let partner = fbb.create_string(partner);
            let inner = C2sMarry::create(
                fbb,
                &C2sMarryArgs {
                    partner: Some(partner),
                },
            );
            (AnyC2s::C2sMarry, inner.as_union_value())
        }
        C2sMsg::MarryAccept { partner } => {
            let partner = fbb.create_string(partner);
            let inner = C2sMarryAccept::create(
                fbb,
                &C2sMarryAcceptArgs {
                    partner: Some(partner),
                },
            );
            (AnyC2s::C2sMarryAccept, inner.as_union_value())
        }
        C2sMsg::Divorce => {
            let inner = C2sDivorce::create(fbb, &C2sDivorceArgs {});
            (AnyC2s::C2sDivorce, inner.as_union_value())
        }
        C2sMsg::Ascend { path } => {
            let inner = C2sAscend::create(fbb, &C2sAscendArgs { path: *path });
            (AnyC2s::C2sAscend, inner.as_union_value())
        }
        C2sMsg::TopTenRequest { category } => {
            let inner = C2sTopTenRequest::create(
                fbb,
                &C2sTopTenRequestArgs {
                    category: *category,
                },
            );
            (AnyC2s::C2sTopTenRequest, inner.as_union_value())
        }
        C2sMsg::Quit => {
            let inner = C2sQuit::create(fbb, &C2sQuitArgs {});
            (AnyC2s::C2sQuit, inner.as_union_value())
        }
        C2sMsg::CreateChar {
            name,
            gender,
            portrait,
            profession,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sCreateChar::create(
                fbb,
                &C2sCreateCharArgs {
                    name: Some(name),
                    gender: *gender,
                    portrait: *portrait,
                    profession: *profession,
                },
            );
            (AnyC2s::C2sCreateChar, inner.as_union_value())
        }
        C2sMsg::DeleteChar { name } => {
            let name = fbb.create_string(name);
            let inner = C2sDeleteChar::create(fbb, &C2sDeleteCharArgs { name: Some(name) });
            (AnyC2s::C2sDeleteChar, inner.as_union_value())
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

fn assistant_phase_from_gen(
    phase: assistant_gen::AssistantPhase,
) -> crate::models::AssistantRuntimePhase {
    use crate::models::AssistantRuntimePhase as Model;
    match phase {
        assistant_gen::AssistantPhase::Searching => Model::Searching,
        assistant_gen::AssistantPhase::Pursuing => Model::Pursuing,
        assistant_gen::AssistantPhase::Dismounting => Model::Dismounting,
        assistant_gen::AssistantPhase::SelectingSkill => Model::SelectingSkill,
        assistant_gen::AssistantPhase::AwaitingAction => Model::AwaitingAction,
        assistant_gen::AssistantPhase::PreparingCast => Model::PreparingCast,
        assistant_gen::AssistantPhase::Recovering => Model::Recovering,
        assistant_gen::AssistantPhase::Suspended => Model::Suspended,
        assistant_gen::AssistantPhase::Stopping => Model::Stopping,
        assistant_gen::AssistantPhase::Meditating => Model::Meditating,
        assistant_gen::AssistantPhase::Escaping => Model::Escaping,
        assistant_gen::AssistantPhase::Exchanging => Model::Exchanging,
        _ => Model::Idle,
    }
}

fn assistant_stop_reason_from_gen(
    reason: assistant_gen::AssistantStopReason,
) -> crate::models::AssistantRuntimeStopReason {
    use crate::models::AssistantRuntimeStopReason as Model;
    match reason {
        assistant_gen::AssistantStopReason::UserRequested => Model::UserRequested,
        assistant_gen::AssistantStopReason::ManualOverride => Model::ManualOverride,
        assistant_gen::AssistantStopReason::Dead => Model::Dead,
        assistant_gen::AssistantStopReason::MapChanged => Model::MapChanged,
        assistant_gen::AssistantStopReason::ExclusiveActivity => Model::ExclusiveActivity,
        assistant_gen::AssistantStopReason::NoControllerPresent => Model::NoControllerPresent,
        assistant_gen::AssistantStopReason::NoUsableSkill => Model::NoUsableSkill,
        assistant_gen::AssistantStopReason::ProtocolDesync => Model::ProtocolDesync,
        assistant_gen::AssistantStopReason::ServerRestart => Model::ServerRestart,
        _ => Model::None,
    }
}

fn assistant_control_result_from_gen(
    kind: assistant_gen::AssistantControlResultKind,
) -> crate::models::AssistantControlResultKind {
    use crate::models::AssistantControlResultKind as Model;
    match kind {
        assistant_gen::AssistantControlResultKind::StaleRevision => Model::StaleRevision,
        assistant_gen::AssistantControlResultKind::AlreadyRunning => Model::AlreadyRunning,
        assistant_gen::AssistantControlResultKind::NotRunning => Model::NotRunning,
        assistant_gen::AssistantControlResultKind::InvalidConfig => Model::InvalidConfig,
        assistant_gen::AssistantControlResultKind::CapabilityDenied => Model::CapabilityDenied,
        assistant_gen::AssistantControlResultKind::StaleRun => Model::StaleRun,
        _ => Model::Accepted,
    }
}

fn assistant_statistics_from_gen(
    statistics: assistant_gen::AssistantStatisticsSnapshot<'_>,
) -> crate::models::AssistantStatistics {
    let amounts = |values: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<assistant_gen::AssistantAmount<'_>>>,
    >| {
        values
            .map(|values| {
                values
                    .iter()
                    .map(|value| crate::models::AssistantAmount {
                        stable_id: value.stable_id().unwrap_or("").to_string(),
                        amount: value.amount(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    crate::models::AssistantStatistics {
        sequence: statistics.sequence(),
        running_ms: statistics.running_ms(),
        combat_ms: statistics.combat_ms(),
        suspended_ms: statistics.suspended_ms(),
        kills: statistics.kills(),
        deaths: statistics.deaths(),
        experience: statistics.experience(),
        currencies: amounts(statistics.currencies()),
        items_gained: amounts(statistics.items_gained()),
        items_consumed: amounts(statistics.items_consumed()),
        numen: statistics.numen(),
        pickup_attempts: statistics.pickup_attempts(),
        gather_attempts: statistics.gather_attempts(),
        mining_attempts: statistics.mining_attempts(),
        skinning_attempts: statistics.skinning_attempts(),
        named_items: crate::assistant_statistics::codec::decode_names(statistics.named_items()),
        named_kills: crate::assistant_statistics::codec::decode_names(statistics.named_kills()),
        named_uses: crate::assistant_statistics::codec::decode_names(statistics.named_uses()),
    }
}

/// Decode an `S2cMsg` from a size-prefixed `S2cWrapper` blob (used by the test client).
pub fn decode_s2c(buf: &[u8]) -> Result<S2cMsg> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(buf)
        .map_err(|e| anyhow!("S2cWrapper decode: {e:?}"))?;

    match wrapper.msg_type() {
        AnyS2c::S2cLoginOk => {
            let m = wrapper
                .msg_as_s2c_login_ok()
                .ok_or_else(|| anyhow!("missing S2cLoginOk"))?;
            let chars = m
                .chars()
                .map(|v| v.iter().map(model_char_brief).collect())
                .unwrap_or_default();
            Ok(S2cMsg::LoginOk { chars })
        }
        AnyS2c::S2cLoginFail => {
            let m = wrapper
                .msg_as_s2c_login_fail()
                .ok_or_else(|| anyhow!("missing S2cLoginFail"))?;
            Ok(S2cMsg::LoginFail {
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cEnterMap => {
            let m = wrapper
                .msg_as_s2c_enter_map()
                .ok_or_else(|| anyhow!("missing S2cEnterMap"))?;
            anyhow::ensure!(
                m.direction().is_none_or(|value| value <= 7),
                "invalid placement direction"
            );
            let npcs = m
                .npcs()
                .map(|v| v.iter().map(model_npc_view).collect())
                .unwrap_or_default();
            let items = m
                .items()
                .map(|v| v.iter().map(model_floor_item).collect())
                .unwrap_or_default();
            let portals = m
                .portals()
                .map(|v| {
                    v.iter()
                        .map(|portal| crate::models::MapPortalView {
                            x: portal.x(),
                            y: portal.y(),
                            to: portal.to().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::EnterMap {
                map_id: m.map_id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                npcs,
                items,
                pk_mode: m.pk_mode(),
                portals,
            })
        }
        AnyS2c::S2cMapPkMode => {
            let m = wrapper
                .msg_as_s2c_map_pk_mode()
                .ok_or_else(|| anyhow!("missing S2cMapPkMode"))?;
            Ok(S2cMsg::MapPkMode {
                map_id: m.map_id().unwrap_or("").to_string(),
                pk_mode: m.pk_mode(),
            })
        }
        AnyS2c::S2cStateUpdate => {
            let m = wrapper
                .msg_as_s2c_state_update()
                .ok_or_else(|| anyhow!("missing StateUpdate"))?;
            let status_effects = m
                .status_effects()
                .map(|effects| {
                    effects
                        .iter()
                        .map(|effect| {
                            let kind = match effect.kind() {
                                1 => crate::models::StatusEffectKind::SelfSkill,
                                2 => crate::models::StatusEffectKind::ReceivedSkill,
                                3 => crate::models::StatusEffectKind::System,
                                value => bail!("invalid status effect kind {value}"),
                            };
                            Ok(ModelActiveStatusEffect {
                                kind,
                                effect_id: effect.effect_id().unwrap_or("").to_string(),
                                level: effect.level(),
                                remaining_seconds: effect.remaining_seconds(),
                                hint: effect
                                    .hint()
                                    .map(|lines| lines.iter().map(str::to_string).collect())
                                    .unwrap_or_default(),
                            })
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?
                .unwrap_or_default();
            Ok(S2cMsg::StateUpdate {
                life: m.life(),
                life_max: m.life_max(),
                mana: m.mana(),
                mana_max: m.mana_max(),
                thew: m.thew(),
                thew_max: m.thew_max(),
                dander: m.dander(),
                level: m.level(),
                exp: m.exp(),
                speed: m.speed(),
                mounted: m.mounted(),
                mount_id: m.mount_id(),
                dead: m.dead(),
                item_locked: m.item_locked(),
                on_sale: m.on_sale(),
                sale_ad: m.sale_ad().unwrap_or("").to_string(),
                asc_class: ascension_class_from_gen(m.asc_class())?,
                asc_path: match m.asc_path() {
                    0 => ModelAscPath::None,
                    1 => ModelAscPath::Immortal,
                    2 => ModelAscPath::Demon,
                    value => bail!("invalid ascension path {value}"),
                },
                profession: match m.profession() {
                    0 => crate::models::Profession::None,
                    1 => crate::models::Profession::Buddhist,
                    2 => crate::models::Profession::Taoist,
                    3 => crate::models::Profession::Scholar,
                    value => bail!("invalid profession {value}"),
                },
                recover_life: m.recover_life(),
                recover_thew: m.recover_thew(),
                recover_mana: m.recover_mana(),
                recover_dander: m.recover_dander(),
                dander_max: m.dander_max(),
                status_effects,
                control: crate::models::ControlTimers {
                    speed_seconds: m.speed_seconds().max(0),
                    fixup_seconds: m.fixup_seconds().max(0),
                    faint_seconds: m.faint_seconds().max(0),
                    hide_seconds: m.hide_seconds().max(0),
                    find_hide_seconds: m.find_hide_seconds().max(0),
                    immunity_seconds: m.immunity_seconds().max(0),
                    speed_change: m.speed_change().signum(),
                },
            })
        }
        AnyS2c::S2cMoveResult => {
            let m = wrapper
                .msg_as_s2c_move_result()
                .ok_or_else(|| anyhow!("missing MoveResult"))?;
            Ok(S2cMsg::MoveResult {
                x: m.x(),
                y: m.y(),
                accepted: m.accepted(),
            })
        }
        AnyS2c::S2cMoveAck => {
            let m = wrapper
                .msg_as_s2c_move_ack()
                .ok_or_else(|| anyhow!("missing S2cMoveAck"))?;
            Ok(S2cMsg::MoveAck {
                ack: ModelMoveAck {
                    acked_client_move_seq: m.acked_client_move_seq(),
                    server_move_seq: m.server_move_seq(),
                    server_time_ms: m.server_time_ms(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    kind: move_ack_kind_from_gen(m.kind()),
                    reason: move_reject_reason_from_gen(m.reason()),
                    position: model_move_point(m.position()),
                    direction: m.direction(),
                    speed: m.speed(),
                },
            })
        }
        AnyS2c::S2cChat => {
            let m = wrapper
                .msg_as_s2c_chat()
                .ok_or_else(|| anyhow!("missing S2cChat"))?;
            if m.item_receipt() {
                return Ok(S2cMsg::ItemReceived {
                    text: m.text().unwrap_or("").to_string(),
                });
            }
            if let Some(kind) = system_kind_from_gen(m.system_kind()) {
                return Ok(S2cMsg::SystemLine {
                    kind,
                    text: m.text().unwrap_or("").to_string(),
                });
            }
            let channel = m.channel().0;
            let from = m.from().unwrap_or("").to_string();
            let to = m.to().unwrap_or("").to_string();
            let text = m.text().unwrap_or("").to_string();
            Ok(match m.shown().and_then(model_item_slot) {
                Some(item) => S2cMsg::ChatShown { channel, from, to, text, item: Box::new(item) },
                None => S2cMsg::Chat { channel, from, to, text },
            })
        }
        AnyS2c::S2cLevelUp => {
            let m = wrapper
                .msg_as_s2c_level_up()
                .ok_or_else(|| anyhow!("missing S2cLevelUp"))?;
            Ok(S2cMsg::LevelUp {
                level: m.level(),
                base_pts: m.base_pts(),
            })
        }
        AnyS2c::S2cNpcDied => {
            let m = wrapper
                .msg_as_s2c_npc_died()
                .ok_or_else(|| anyhow!("missing S2cNpcDied"))?;
            let drops = m
                .drops()
                .map(|v| v.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default();
            Ok(S2cMsg::NpcDied {
                id: m.id().unwrap_or("").to_string(),
                name: m.name().unwrap_or("").to_string(),
                drops,
                life_before_death: m.life_before_death(),
            })
        }
        AnyS2c::S2cKick => {
            let m = wrapper
                .msg_as_s2c_kick()
                .ok_or_else(|| anyhow!("missing S2cKick"))?;
            Ok(S2cMsg::Kick {
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cNpcUpdate => {
            let m = wrapper
                .msg_as_s2c_npc_update()
                .ok_or_else(|| anyhow!("missing S2cNpcUpdate"))?;
            Ok(S2cMsg::NpcUpdate {
                id: m.id().unwrap_or("").to_string(),
                hp: m.hp(),
            })
        }
        AnyS2c::S2cNpcSpawned => {
            let m = wrapper
                .msg_as_s2c_npc_spawned()
                .ok_or_else(|| anyhow!("missing S2cNpcSpawned"))?;
            let npc = m
                .npc()
                .map(model_npc_view)
                .ok_or_else(|| anyhow!("S2cNpcSpawned has no NPC"))?;
            Ok(S2cMsg::NpcSpawned { npc })
        }
        AnyS2c::S2cNpcVisibility => {
            let m = wrapper
                .msg_as_s2c_npc_visibility()
                .ok_or_else(|| anyhow!("missing S2cNpcVisibility"))?;
            let npcs = m
                .npcs()
                .map(|v| v.iter().map(model_npc_view).collect())
                .unwrap_or_default();
            let items = m
                .items()
                .map(|v| v.iter().map(model_floor_item).collect())
                .unwrap_or_default();
            Ok(S2cMsg::NpcVisibility {
                map_id: m.map_id().unwrap_or("").to_string(),
                origin_x: m.origin_x(),
                origin_y: m.origin_y(),
                npcs,
                items,
            })
        }
        AnyS2c::S2cNpcChanged => {
            let m = wrapper
                .msg_as_s2c_npc_changed()
                .ok_or_else(|| anyhow!("missing S2cNpcChanged"))?;
            let npc = m
                .npc()
                .map(model_npc_view)
                .ok_or_else(|| anyhow!("S2cNpcChanged has no NPC"))?;
            Ok(S2cMsg::NpcChanged { npc })
        }
        AnyS2c::S2cNpcDespawned => {
            let m = wrapper
                .msg_as_s2c_npc_despawned()
                .ok_or_else(|| anyhow!("missing S2cNpcDespawned"))?;
            Ok(S2cMsg::NpcDespawned {
                id: m.id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPlayerRun => {
            let m = wrapper
                .msg_as_s2c_player_run()
                .ok_or_else(|| anyhow!("missing S2cPlayerRun"))?;
            Ok(S2cMsg::PlayerRun {
                id: m.id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
                speed: m.speed(),
            })
        }
        AnyS2c::S2cPlayerJump => crate::jump::decode_s2c(wrapper),
        AnyS2c::S2cStageCleared => crate::stage_clear::decode_s2c(wrapper),
        AnyS2c::S2cPlayerStand => {
            let m = wrapper
                .msg_as_s2c_player_stand()
                .ok_or_else(|| anyhow!("missing S2cPlayerStand"))?;
            Ok(S2cMsg::PlayerStand {
                id: m.id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                appearance_action: m.appearance_action(),
                contact_name: m.contact_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cEntityMovement => {
            let m = wrapper
                .msg_as_s2c_entity_movement()
                .ok_or_else(|| anyhow!("missing S2cEntityMovement"))?;
            Ok(S2cMsg::EntityMovement {
                movement: ModelEntityMovement {
                    entity_id: m.entity_id().unwrap_or("").to_string(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    server_move_seq: m.server_move_seq(),
                    server_time_ms: m.server_time_ms(),
                    kind: entity_move_kind_from_gen(m.kind()),
                    from: model_move_point(m.from()),
                    to: model_move_point(m.to()),
                    speed: m.speed(),
                    direction: m.direction(),
                    mounted: m.mounted(),
                },
            })
        }
        AnyS2c::S2cActorMotionPlan => {
            let message = wrapper
                .msg_as_s2c_actor_motion_plan()
                .ok_or_else(|| anyhow!("missing S2cActorMotionPlan"))?;
            let plan = message
                .plan()
                .ok_or_else(|| anyhow!("missing ActorMotionPlan"))?;
            Ok(S2cMsg::ActorMotionPlan {
                plan: crate::models::ActorMotionPlan {
                    movement_id: plan.movement_id(),
                    actor_id: plan.actor_id().unwrap_or("").to_string(),
                    map_id: plan.map_id().unwrap_or("").to_string(),
                    server_started_at_ms: plan.server_started_at_ms(),
                    from: model_move_point(plan.from()),
                    waypoints: plan
                        .waypoints()
                        .map(|points| {
                            points
                                .iter()
                                .map(|point| model_move_point(Some(point)))
                                .collect()
                        })
                        .unwrap_or_default(),
                    speed: plan.speed(),
                    direction: plan.direction(),
                    mounted: plan.mounted(),
                    source: match plan.source() {
                        assistant_gen::MotionPlanSource::Assistant => {
                            crate::models::MotionPlanSource::Assistant
                        }
                        assistant_gen::MotionPlanSource::Scripted => {
                            crate::models::MotionPlanSource::Scripted
                        }
                        _ => crate::models::MotionPlanSource::Manual,
                    },
                    run_id: plan.run_id(),
                    assistant_runtime_revision: plan.assistant_runtime_revision(),
                    requested_destination: plan.requested_destination().map(|point| {
                        ModelMovePoint {
                            x: point.x(),
                            y: point.y(),
                        }
                    }),
                },
            })
        }
        AnyS2c::S2cActorRunReaffirmed => {
            let message = wrapper
                .msg_as_s2c_actor_run_reaffirmed()
                .ok_or_else(|| anyhow!("missing S2cActorRunReaffirmed"))?;
            Ok(S2cMsg::ActorRunReaffirmed {
                reaffirmed: crate::models::ActorRunReaffirmed {
                    movement_id: message.movement_id(),
                    reaffirm_seq: message.reaffirm_seq(),
                    actor_id: message.actor_id().unwrap_or("").to_string(),
                    map_id: message.map_id().unwrap_or("").to_string(),
                    server_time_ms: message.server_time_ms(),
                    position: model_move_point(message.position()),
                    destination: model_move_point(message.destination()),
                    speed: message.speed(),
                    run_id: message.run_id(),
                    assistant_runtime_revision: message.assistant_runtime_revision(),
                },
            })
        }
        AnyS2c::S2cActorMotionStopped => {
            let message = wrapper
                .msg_as_s2c_actor_motion_stopped()
                .ok_or_else(|| anyhow!("missing S2cActorMotionStopped"))?;
            Ok(S2cMsg::ActorMotionStopped {
                movement_id: message.movement_id(),
                actor_id: message.actor_id().unwrap_or("").to_string(),
                map_id: message.map_id().unwrap_or("").to_string(),
                server_time_ms: message.server_time_ms(),
                position: model_move_point(message.position()),
                direction: message.direction(),
                reason: motion_stop_reason_from_gen(message.reason()),
            })
        }
        AnyS2c::S2cPlayerSit => {
            let m = wrapper
                .msg_as_s2c_player_sit()
                .ok_or_else(|| anyhow!("missing S2cPlayerSit"))?;
            Ok(S2cMsg::PlayerSit {
                id: m.id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cActionResult => {
            let m = wrapper
                .msg_as_s2c_action_result()
                .ok_or_else(|| anyhow!("missing S2cActionResult"))?;
            Ok(S2cMsg::ActionResult {
                kind: ModelActionKind::from_u8(m.kind().0),
                result: ModelActionResultKind::from_u8(m.result().0),
                actor_id: m.actor_id().unwrap_or("").to_string(),
                target_id: m.target_id().unwrap_or("").to_string(),
                ability: m.ability().unwrap_or("").to_string(),
                actor_x: m.actor_x(),
                actor_y: m.actor_y(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                direction: m.direction(),
                damage: m.damage(),
                target_life: m.target_life(),
                target_life_max: m.target_life_max(),
                critical: m.critical(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                map_id: m.map_id().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                client_action_id: m.client_action_id(),
            })
        }
        AnyS2c::S2cSkillPresentation => {
            let m = wrapper
                .msg_as_s2c_skill_presentation()
                .ok_or_else(|| anyhow!("missing S2cSkillPresentation"))?;
            Ok(S2cMsg::SkillPresentation {
                kind: ModelSkillPresentationKind::from_u8(m.kind().0),
                cast_id: m.cast_id().unwrap_or("").to_string(),
                geometry_seed: m.geometry_seed().unwrap_or("").to_string(),
                actor_id: m.actor_id().unwrap_or("").to_string(),
                target_id: m.target_id().unwrap_or("").to_string(),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                level: m.level(),
                actor_x: m.actor_x(),
                actor_y: m.actor_y(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                direction: m.direction(),
                geometry_phase: m.geometry_phase(),
                retire_x: m.retire_x(),
                retire_y: m.retire_y(),
                explode: m.explode(),
                map_id: m.map_id().unwrap_or("").to_string(),
                timer_carry: m.timer_carry(),
                duration_ms: m.duration_ms(),
            })
        }
        AnyS2c::S2cScreenFade => {
            let m = wrapper
                .msg_as_s2c_screen_fade()
                .ok_or_else(|| anyhow!("missing S2cScreenFade"))?;
            Ok(S2cMsg::ScreenFade {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                fade_id: m.fade_id().unwrap_or("").to_string(),
                sequence: m.sequence().unwrap_or("").to_string(),
                from_level: m.from_level(),
                target_level: m.target_level(),
                step_ms: m.step_ms(),
                first_step_immediate: m.first_step_immediate(),
                requires_completion: m.requires_completion(),
            })
        }
        AnyS2c::S2cMapPresentation => {
            let m = wrapper
                .msg_as_s2c_map_presentation()
                .ok_or_else(|| anyhow!("missing S2cMapPresentation"))?;
            Ok(S2cMsg::MapPresentation {
                event_id: m.event_id().unwrap_or("").to_string(),
                map_id: m.map_id().unwrap_or("").to_string(),
                kind: ModelMapPresentationKind::from_u8(m.kind().0),
                definition_id: m.definition_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cVisibleTaskLogDeleted => {
            let m = wrapper
                .msg_as_s2c_visible_task_log_deleted()
                .ok_or_else(|| anyhow!("missing S2cVisibleTaskLogDeleted"))?;
            Ok(S2cMsg::VisibleTaskLogDeleted {
                event_id: m.event_id().unwrap_or("").to_string(),
                task_id: m.task_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTaskPanel => {
            let message = wrapper
                .msg_as_s2c_task_panel()
                .ok_or_else(|| anyhow!("missing S2cTaskPanel"))?;
            Ok(S2cMsg::TaskPanel {
                kind: ModelTaskPanelKind::from_u8(message.kind().0),
                value: message.value().unwrap_or("").to_string(),
                npc_id: message.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPlayerRenamed => {
            let m = wrapper
                .msg_as_s2c_player_renamed()
                .ok_or_else(|| anyhow!("missing S2cPlayerRenamed"))?;
            Ok(S2cMsg::PlayerRenamed {
                old_name: m.old_name().unwrap_or("").to_string(),
                new_name: m.new_name().unwrap_or("").to_string(),
                self_renamed: m.self_renamed(),
            })
        }
        AnyS2c::S2cFloorItem => {
            let m = wrapper
                .msg_as_s2c_floor_item()
                .ok_or_else(|| anyhow!("missing S2cFloorItem"))?;
            let item = m
                .item()
                .map(model_floor_item)
                .unwrap_or_else(|| ModelFloorItem {
                    id: String::new(),
                    name: String::new(),
                    x: 0,
                    y: 0,
                    owner: String::new(),
                    item: ModelItemSlot::default(),
                });
            Ok(S2cMsg::FloorItem {
                item,
                appeared: m.appeared(),
            })
        }
        AnyS2c::S2cAttrUpdate => {
            let m = wrapper
                .msg_as_s2c_attr_update()
                .ok_or_else(|| anyhow!("missing S2cAttrUpdate"))?;
            Ok(S2cMsg::AttrUpdate {
                strength: m.strength(),
                celerity: m.celerity(),
                body: m.body(),
                soul: m.soul(),
                base_pts: m.base_pts(),
                phys_atk: m.phys_atk(),
                magic_atk: m.magic_atk(),
                phys_def: m.phys_def(),
                accuracy: m.accuracy(),
                dodge: m.dodge(),
                life_max: m.life_max(),
                mana_max: m.mana_max(),
                thew_max: m.thew_max(),
                magic_def: m.magic_def(),
                fight_pts: m.fight_pts(),
                live_pts: m.live_pts(),
                numen: m.numen(),
                pk: m.pk(),
                fame: m.fame(),
                honor: m.honor(),
                rank: m.rank(),
                flower: m.flower().unwrap_or("").to_string(),
                married: m.married(),
                partner: m.partner().unwrap_or("").to_string(),
                favor: m.favor(),
                master: m.master().unwrap_or("").to_string(),
                prentice: m.prentice().unwrap_or("").to_string(),
                attack_wu_xing: RustWuXing::from_u8(m.attack_wu_xing().0),
                defend_wu_xing: RustWuXing::from_u8(m.defend_wu_xing().0),
                fire_atk: m.fire_atk(),
                lightning_atk: m.lightning_atk(),
                ice_atk: m.ice_atk(),
                poison_atk: m.poison_atk(),
                fire_def: m.fire_def(),
                lightning_def: m.lightning_def(),
                ice_def: m.ice_def(),
                poison_def: m.poison_def(),
            })
        }
        AnyS2c::S2cInventory => {
            let m = wrapper
                .msg_as_s2c_inventory()
                .ok_or_else(|| anyhow!("missing S2cInventory"))?;
            if m.changes().is_some() || m.revision() != 0 {
                return Err(anyhow!("inventory patch requires a connection baseline"));
            }
            let inventory = model_inventory(
                m.inventory().ok_or_else(|| anyhow!("missing inventory baseline"))?,
            );
            Ok(S2cMsg::Inventory {
                inv: inventory,
                gold: m.gold(),
                store_gold: m.store_gold(),
                item_gold: m.item_gold(),
                cloth_appearance: m.cloth_appearance(),
                weapon_appearance: m.weapon_appearance(),
            })
        }
        AnyS2c::S2cEquipmentUpgradePreview | AnyS2c::S2cEquipmentUpgradeResult => {
            crate::equipment_upgrade::decode_s2c(wrapper)
        }
        AnyS2c::S2cEquipmentRefineState => crate::equipment_refine::decode_s2c(wrapper),
        AnyS2c::S2cEquipmentInlayState => crate::equipment_inlay::decode_s2c(wrapper),
        AnyS2c::S2cEquipmentRecycleState => crate::equipment_recycle::decode_s2c(wrapper),
        AnyS2c::S2cMountAppearance => {
            let update = wrapper
                .msg_as_s2c_mount_appearance()
                .ok_or_else(|| anyhow!("missing S2cMountAppearance"))?;
            Ok(S2cMsg::MountAppearance {
                sprite: update.sprite().map(crate::mount_appearance::decode),
            })
        }
        AnyS2c::S2cSkillList => {
            let m = wrapper
                .msg_as_s2c_skill_list()
                .ok_or_else(|| anyhow!("missing S2cSkillList"))?;
            let skills = m
                .skills()
                .map(|values| {
                    values
                        .iter()
                        .map(|skill| ModelSkillEntry {
                            skill_id: skill.skill_id().unwrap_or("").to_string(),
                            name: skill.name().unwrap_or("").to_string(),
                            level: skill.level(),
                            exp: skill.exp(),
                            cooldown_ticks: skill.cooldown_ticks(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let quick_skill_ids = m
                .quick_skill_ids()
                .map(|values| values.iter().map(str::to_string).collect())
                .unwrap_or_default();
            Ok(S2cMsg::SkillList {
                skills,
                quick_skill_ids,
            })
        }
        AnyS2c::S2cDialogueNode => {
            let m = wrapper
                .msg_as_s2c_dialogue_node()
                .ok_or_else(|| anyhow!("missing S2cDialogueNode"))?;
            let choices = m
                .choices()
                .map(|values| {
                    values
                        .iter()
                        .map(|choice| ModelDialogueChoice {
                            id: choice.id().unwrap_or("").to_string(),
                            label: choice.label().unwrap_or("").to_string(),
                            columns: choice
                                .columns()
                                .map(|values| values.iter().map(str::to_string).collect())
                                .unwrap_or_default(),
                            source_ordinal: choice.source_ordinal(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let presentation = m
                .presentation()
                .map(|presentation| ModelDialoguePresentation {
                    portrait_kind: ModelDialoguePortraitKind::from_u8(
                        presentation.portrait_kind().0,
                    ),
                    speaker_text: presentation.speaker_text().unwrap_or("").to_string(),
                    resolved_portrait: presentation.resolved_portrait().unwrap_or("").to_string(),
                    portrait_loaded: presentation.portrait_loaded(),
                    pages: presentation
                        .pages()
                        .map(|pages| {
                            pages
                                .iter()
                                .map(|page| ModelDialoguePage {
                                    source_start: page.source_start(),
                                    source_end: page.source_end(),
                                    plain_text: page.plain_text().unwrap_or("").to_string(),
                                    glyphs: page
                                        .glyphs()
                                        .map(|glyphs| {
                                            glyphs
                                                .iter()
                                                .map(|glyph| ModelDialogueGlyph {
                                                    source_offset: glyph.source_offset(),
                                                    x: glyph.x(),
                                                    line: glyph.line(),
                                                    advance: glyph.advance(),
                                                    font_index: glyph.font_index(),
                                                    color_rgb: glyph.color_rgb(),
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .unwrap_or_default();
            Ok(S2cMsg::DialogueNode {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                node_id: m.node_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                kind: ModelDialogueNodeKind::from_u8(m.kind().0),
                speaker: m.speaker().unwrap_or("").to_string(),
                portrait: m.portrait().unwrap_or("").to_string(),
                text: m.text().unwrap_or("").to_string(),
                choices,
                input_max_bytes: m.input_max_bytes(),
                requires_response: m.requires_response(),
                allow_cancel: m.allow_cancel(),
                password_input: m.password_input(),
                presentation,
            })
        }
        AnyS2c::S2cTaskSnapshot => {
            let m = wrapper
                .msg_as_s2c_task_snapshot()
                .ok_or_else(|| anyhow!("missing S2cTaskSnapshot"))?;
            let records = m
                .records()
                .map(|values| {
                    values
                        .iter()
                        .map(|record| ModelTaskLifecycleRecord {
                            id: record.id().unwrap_or("").to_string(),
                            title: record.title().unwrap_or("").to_string(),
                            status: ModelTaskLifecycleStatus::from_u8(record.status().0),
                            step: record.step(),
                            cycle: record.cycle(),
                            completion_count: record.completion_count(),
                            repeatable: record.repeatable(),
                            failure_reason: record.failure_reason().unwrap_or("").to_string(),
                            revision: record.revision(),
                            task_type: record.task_type().unwrap_or("").to_string(),
                            npc_names: record
                                .npc_names()
                                .map(|names| names.iter().map(|name| name.to_string()).collect())
                                .unwrap_or_default(),
                            requirement_text: record.requirement_text().unwrap_or("").to_string(),
                            description: record.description().unwrap_or("").to_string(),
                            reward_text: record.reward_text().unwrap_or("").to_string(),
                            activity: record.activity(),
                            activity_map: record.activity_map().unwrap_or("").to_string(),
                            hierarchy: record
                                .hierarchy()
                                .map(|levels| levels.iter().map(str::to_string).collect())
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let objectives = m
                .objectives()
                .map(|values| {
                    values
                        .iter()
                        .map(|objective| ModelTaskObjectiveRecord {
                            id: objective.id().unwrap_or("").to_string(),
                            task_id: objective.task_id().unwrap_or("").to_string(),
                            cycle: objective.cycle(),
                            step: objective.step(),
                            kind: ModelTaskObjectiveKind::from_u8(objective.kind().0),
                            target: objective.target().unwrap_or("").to_string(),
                            required: objective.required(),
                            progress: objective.progress(),
                            complete: objective.complete(),
                            revision: objective.revision(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TaskSnapshot {
                transition_seq: m.transition_seq(),
                server_time_epoch_seconds: m.server_time_epoch_seconds(),
                records,
                objectives,
                variables: decode_task_values(m.variables()),
                strings: m
                    .strings()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| {
                                (
                                    entry.key().unwrap_or("").to_string(),
                                    entry.value().unwrap_or("").to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                source_logs: decode_task_values(m.source_logs()),
                source_kill_counts: m
                    .source_kill_counts()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| (entry.key().unwrap_or("").to_string(), entry.value()))
                            .collect()
                    })
                    .unwrap_or_default(),
                timers: m
                    .timers()
                    .map(|values| {
                        values
                            .iter()
                            .map(|timer| ModelTaskPresentationTimer {
                                id: timer.id().unwrap_or("").to_string(),
                                task_id: timer.task_id().unwrap_or("").to_string(),
                                cycle: timer.cycle(),
                                step: timer.step(),
                                duration_seconds: timer.duration_seconds(),
                                source_key: timer.source_key().unwrap_or("").to_string(),
                                started_at_epoch_seconds: timer.started_at_epoch_seconds(),
                                deadline_epoch_seconds: timer.deadline_epoch_seconds(),
                                reliability_deviation: timer.reliability_deviation(),
                                revision: timer.revision(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                first_inventory_counts: m
                    .first_inventory_counts()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| (entry.key().unwrap_or("").to_string(), entry.value()))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        }
        AnyS2c::S2cVendingView => {
            let m = wrapper
                .msg_as_s2c_vending_view()
                .ok_or_else(|| anyhow!("missing S2cVendingView"))?;
            let listings = m
                .listings()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|listing| {
                            Some(ModelVendingListing {
                                slot: listing.slot(),
                                item: listing.item().and_then(model_item_slot)?,
                                unit_price: listing.unit_price(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::VendingView {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                seller_name: m.seller_name().unwrap_or("").to_string(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
                listings,
            })
        }
        AnyS2c::S2cVendingResult => {
            let m = wrapper
                .msg_as_s2c_vending_result()
                .ok_or_else(|| anyhow!("missing S2cVendingResult"))?;
            Ok(S2cMsg::VendingResult {
                command: ModelVendingCommand::from_u8(m.command().0),
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                seller_id: m.seller_id().unwrap_or("").to_string(),
                slot: m.slot(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                unit_price: m.unit_price(),
                total_price: m.total_price(),
                gold: m.gold(),
                on_sale: m.on_sale(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
                buyer_name: m.buyer_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cVendingWords => {
            let m = wrapper
                .msg_as_s2c_vending_words()
                .ok_or_else(|| anyhow!("missing S2cVendingWords"))?;
            let words = m
                .words()
                .map(|values| {
                    values
                        .iter()
                        .map(|row| ModelVendingWord {
                            author: row.author().unwrap_or("").to_string(),
                            word: row.word().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::VendingWords {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                seller_name: m.seller_name().unwrap_or("").to_string(),
                words,
            })
        }
        AnyS2c::S2cTradeInvitation => {
            let m = wrapper
                .msg_as_s2c_trade_invitation()
                .ok_or_else(|| anyhow!("missing S2cTradeInvitation"))?;
            Ok(S2cMsg::TradeInvitation {
                requester_id: m.requester_id().unwrap_or("").to_string(),
                requester_name: m.requester_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTradeState => {
            let m = wrapper
                .msg_as_s2c_trade_state()
                .ok_or_else(|| anyhow!("missing S2cTradeState"))?;
            let self_items = m
                .self_items()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|offer| {
                            Some(ModelTradeOfferItem {
                                slot: offer.slot(),
                                item: offer.item().and_then(model_item_slot)?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let partner_items = m
                .partner_items()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|offer| {
                            Some(ModelTradeOfferItem {
                                slot: offer.slot(),
                                item: offer.item().and_then(model_item_slot)?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TradeState {
                active: m.active(),
                completed: m.completed(),
                session_id: m.session_id().unwrap_or("").to_string(),
                partner_name: m.partner_name().unwrap_or("").to_string(),
                self_items,
                partner_items,
                self_gold: m.self_gold(),
                partner_gold: m.partner_gold(),
                self_locked: m.self_locked(),
                partner_locked: m.partner_locked(),
                self_confirmed: m.self_confirmed(),
                partner_confirmed: m.partner_confirmed(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cCraftResult => {
            let m = wrapper
                .msg_as_s2c_craft_result()
                .ok_or_else(|| anyhow!("missing S2cCraftResult"))?;
            Ok(S2cMsg::CraftResult {
                phase: ModelCraftPhase::from_u8(m.phase().0),
                ok: m.ok(),
                action: m.action(),
                operation: m.operation().unwrap_or("").to_string(),
                recipe: m.recipe().unwrap_or("").to_string(),
                output: m.output_item().unwrap_or("").to_string(),
                quantity: m.quantity(),
                consumed: m
                    .consumed()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                reason: m.reason().unwrap_or("").to_string(),
                delay_seconds: m.delay_seconds(),
                gold: m.gold(),
                numen: m.numen(),
                skill_name: m.skill_name().unwrap_or("").to_string(),
                skill_level: m.skill_level(),
                skill_exp: m.skill_exp(),
                remaining: m.remaining(),
            })
        }
        AnyS2c::S2cGoldUpdate => {
            let m = wrapper
                .msg_as_s2c_gold_update()
                .ok_or_else(|| anyhow!("missing S2cGoldUpdate"))?;
            Ok(S2cMsg::GoldUpdate {
                gold: m.gold(),
                store_gold: m.store_gold(),
            })
        }
        AnyS2c::S2cShopList => {
            let m = wrapper
                .msg_as_s2c_shop_list()
                .ok_or_else(|| anyhow!("missing S2cShopList"))?;
            let items = m
                .items()
                .map(|values| {
                    values
                        .iter()
                        .map(|item| ModelShopItemView {
                            item_id: item.item_id().unwrap_or("").to_string(),
                            item_name: item.item_name().unwrap_or("").to_string(),
                            unit_price: item.unit_price(),
                            currency: ModelShopCurrency::from_u8(item.currency().0),
                            stock: item.stock(),
                            available: item.available(),
                            hud_x: item.hud_x(),
                            hud_y: item.hud_y(),
                            configured_quantity: item.configured_quantity(),
                            item_class: item.item_class(),
                            quality: item.quality(),
                            wu_xing: RustWuXing::from_u8(item.wu_xing().0),
                            bound: item.bound(),
                            appearance_flags: item.appearance_flags(),
                            expires_at_day: item.expires_at_day(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::ShopList {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                kind: ModelShopKind::from_u8(m.kind().0),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                npc_name: m.npc_name().unwrap_or("").to_string(),
                items,
            })
        }
        AnyS2c::S2cShopResult => {
            let m = wrapper
                .msg_as_s2c_shop_result()
                .ok_or_else(|| anyhow!("missing S2cShopResult"))?;
            Ok(S2cMsg::ShopResult {
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                shop_id: m.shop_id().unwrap_or("").to_string(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                currency: ModelShopCurrency::from_u8(m.currency().0),
                unit_price: m.unit_price(),
                total_price: m.total_price(),
                gold: m.gold(),
                store_gold: m.store_gold(),
                item_gold: m.item_gold(),
            })
        }
        AnyS2c::S2cTeamUpdate => {
            let m = wrapper
                .msg_as_s2c_team_update()
                .ok_or_else(|| anyhow!("missing S2cTeamUpdate"))?;
            let leader = m.leader().unwrap_or("").to_string();
            let members = m
                .members()
                .map(|v| {
                    v.iter()
                        .map(|tm| crate::models::TeamMember {
                            name: tm.name().unwrap_or("").to_string(),
                            level: tm.level(),
                            profession: crate::models::Profession::from_u8(tm.profession().0),
                            life: tm.life(),
                            life_max: tm.life_max(),
                            online_client: crate::models::ClientKind::from_u8(tm.online_client().0),
                            gender: if tm.gender().0 == 2 {
                                ModelGender::Female
                            } else {
                                ModelGender::Male
                            },
                        })
                        .collect()
                })
                .unwrap_or_default();
            let inspection = m.inspection().map(model_team_inspection).map(Box::new);
            Ok(S2cMsg::TeamUpdate {
                leader,
                members,
                exp_mode: m.exp_mode(),
                item_mode: m.item_mode(),
                inspection,
            })
        }
        AnyS2c::S2cTeamInvitation => {
            let m = wrapper
                .msg_as_s2c_team_invitation()
                .ok_or_else(|| anyhow!("missing S2cTeamInvitation"))?;
            Ok(S2cMsg::TeamInvitation {
                leader: m.leader().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cTeamApplication => {
            let m = wrapper
                .msg_as_s2c_team_application()
                .ok_or_else(|| anyhow!("missing S2cTeamApplication"))?;
            Ok(S2cMsg::TeamApplication {
                applicant: m.applicant().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cPlayerHit => {
            let m = wrapper
                .msg_as_s2c_player_hit()
                .ok_or_else(|| anyhow!("missing S2cPlayerHit"))?;
            Ok(S2cMsg::PlayerHit {
                target: m.target_name().unwrap_or("").to_string(),
                attacker: m.attacker_name().unwrap_or("").to_string(),
                damage: m.damage(),
                element: RustWuXing::from_u8(m.element().0),
                is_crit: m.is_crit(),
                is_miss: m.is_miss(),
            })
        }
        AnyS2c::S2cQuestResult => {
            let m = wrapper
                .msg_as_s2c_quest_result()
                .ok_or_else(|| anyhow!("missing S2cQuestResult"))?;
            Ok(S2cMsg::QuestResult {
                npc_name: m.npc_name().unwrap_or("").to_string(),
                messages: m
                    .messages()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                items: m
                    .items_given()
                    .map(|values| {
                        values
                            .iter()
                            .map(|item| (item.name().unwrap_or("").to_string(), item.quantity()))
                            .collect()
                    })
                    .unwrap_or_default(),
                exp: m.exp_gained(),
                gold_delta: m.gold_delta(),
                gold: m.gold(),
            })
        }
        AnyS2c::S2cFriendList => {
            let m = wrapper
                .msg_as_s2c_friend_list()
                .ok_or_else(|| anyhow!("missing S2cFriendList"))?;
            let friends = m
                .friends()
                .map(|values| {
                    values
                        .iter()
                        .map(|friend| crate::models::FriendEntry {
                            name: friend.name().unwrap_or("").to_string(),
                            online: friend.online(),
                            map: friend.map().unwrap_or("").to_string(),
                            favor: friend.favor(),
                            other_favor: friend.other_favor(),
                            online_client: crate::models::ClientKind::from_u8(
                                friend.online_client().0,
                            ),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::FriendList { friends })
        }
        AnyS2c::S2cFriendProfile => {
            let m = wrapper
                .msg_as_s2c_friend_profile()
                .ok_or_else(|| anyhow!("missing S2cFriendProfile"))?;
            Ok(S2cMsg::FriendProfile {
                name: m.name().unwrap_or("").to_string(),
                favor: m.favor(),
                level: m.level(),
                fame: m.fame(),
                partner: m.partner().unwrap_or("").to_string(),
                profession: m.profession().unwrap_or("").to_string(),
                guild: m.guild().unwrap_or("").to_string(),
                relation: m.relation().unwrap_or("").to_string(),
                location: m.location().unwrap_or("").to_string(),
                portrait: m.portrait(),
                gender: match m.gender().0 {
                    2 => ModelGender::Female,
                    _ => ModelGender::Male,
                },
                married: m.married(),
            })
        }
        AnyS2c::S2cFriendInvitation => {
            let m = wrapper
                .msg_as_s2c_friend_invitation()
                .ok_or_else(|| anyhow!("missing S2cFriendInvitation"))?;
            Ok(S2cMsg::FriendInvitation {
                requester: m.requester().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cFriendRelations => {
            let m = wrapper
                .msg_as_s2c_friend_relations()
                .ok_or_else(|| anyhow!("missing S2cFriendRelations"))?;
            Ok(S2cMsg::FriendRelations {
                enemies: m
                    .enemies()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                blocked: m
                    .blocked()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        }
        AnyS2c::S2cDuelResult => {
            let m = wrapper
                .msg_as_s2c_duel_result()
                .ok_or_else(|| anyhow!("missing S2cDuelResult"))?;
            Ok(S2cMsg::DuelResult {
                winner: m.winner().unwrap_or("").to_string(),
                loser: m.loser().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPkUpdate => {
            let m = wrapper
                .msg_as_s2c_pk_update()
                .ok_or_else(|| anyhow!("missing S2cPkUpdate"))?;
            Ok(S2cMsg::PkUpdate {
                pk: m.pk(),
                honor: m.honor(),
                fame: m.fame(),
                feud_lock_remaining_ms: m.feud_lock_remaining_ms(),
                is_red: m.is_red(),
            })
        }
        AnyS2c::S2cGuildInfo => {
            let m = wrapper
                .msg_as_s2c_guild_info()
                .ok_or_else(|| anyhow!("missing S2cGuildInfo"))?;
            let members = m
                .members()
                .map(|values| {
                    values
                        .iter()
                        .map(|member| ModelGuildMemberView {
                            name: member.name().unwrap_or("").to_string(),
                            rank: member.rank().unwrap_or("").to_string(),
                            title: member.title().unwrap_or("").to_string(),
                            level: member.level(),
                            online: member.online(),
                            contribution: member.contribution(),
                            online_client: crate::models::ClientKind::from_u8(
                                member.online_client().0,
                            ),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let notices = m
                .notices()
                .map(|values| {
                    values
                        .iter()
                        .map(|notice| ModelGuildNoticeView {
                            id: notice.id(),
                            author: notice.author().unwrap_or("").to_string(),
                            text: notice.text().unwrap_or("").to_string(),
                            created_at_unix_ms: notice.created_at_unix_ms(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::GuildInfo {
                revision: m.revision(),
                scope: model_guild_view_scope(m.scope())?,
                name: m.name().unwrap_or("").to_string(),
                master: m.master().unwrap_or("").to_string(),
                level: m.level(),
                exp: m.exp(),
                fame: m.fame(),
                money: m.money(),
                members,
                notices,
            })
        }
        AnyS2c::S2cGuildUpdate => {
            let m = wrapper
                .msg_as_s2c_guild_update()
                .ok_or_else(|| anyhow!("missing S2cGuildUpdate"))?;
            Ok(S2cMsg::GuildUpdate {
                name: m.name().unwrap_or("").to_string(),
                level: m.level(),
                exp: m.exp(),
                fame: m.fame(),
                money: m.money(),
                member_count: m.member_count() as usize,
            })
        }
        AnyS2c::S2cGuildMemberDelta => {
            let m = wrapper
                .msg_as_s2c_guild_member_delta()
                .ok_or_else(|| anyhow!("missing S2cGuildMemberDelta"))?;
            let member = m.member().map(|member| ModelGuildMemberView {
                name: member.name().unwrap_or("").to_string(),
                rank: member.rank().unwrap_or("").to_string(),
                title: member.title().unwrap_or("").to_string(),
                level: member.level(),
                online: member.online(),
                contribution: member.contribution(),
                online_client: crate::models::ClientKind::from_u8(member.online_client().0),
            });
            Ok(S2cMsg::GuildMemberDelta {
                guild_name: m.guild_name().unwrap_or("").to_string(),
                revision: m.revision(),
                kind: model_guild_member_delta_kind(m.kind())?,
                member,
                member_name: m.member_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cGuildNoticeDelta => {
            let m = wrapper
                .msg_as_s2c_guild_notice_delta()
                .ok_or_else(|| anyhow!("missing S2cGuildNoticeDelta"))?;
            let notice = m.notice().map(|notice| ModelGuildNoticeView {
                id: notice.id(),
                author: notice.author().unwrap_or("").to_string(),
                text: notice.text().unwrap_or("").to_string(),
                created_at_unix_ms: notice.created_at_unix_ms(),
            });
            Ok(S2cMsg::GuildNoticeDelta {
                guild_name: m.guild_name().unwrap_or("").to_string(),
                revision: m.revision(),
                kind: model_guild_notice_delta_kind(m.kind())?,
                notice,
                notice_id: m.notice_id(),
            })
        }
        AnyS2c::S2cGuildInvitation => {
            let m = wrapper
                .msg_as_s2c_guild_invitation()
                .ok_or_else(|| anyhow!("missing S2cGuildInvitation"))?;
            Ok(S2cMsg::GuildInvitation {
                request_id: m.request_id(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                inviter: m.inviter().unwrap_or("").to_string(),
                expires_at_unix_ms: m.expires_at_unix_ms(),
                guild_revision: m.guild_revision(),
            })
        }
        AnyS2c::S2cGuildApplication => {
            let m = wrapper
                .msg_as_s2c_guild_application()
                .ok_or_else(|| anyhow!("missing S2cGuildApplication"))?;
            Ok(S2cMsg::GuildApplication {
                request_id: m.request_id(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                applicant: m.applicant().unwrap_or("").to_string(),
                applicant_level: m.applicant_level(),
                expires_at_unix_ms: m.expires_at_unix_ms(),
            })
        }
        AnyS2c::S2cGuildCommandResult => {
            let m = wrapper
                .msg_as_s2c_guild_command_result()
                .ok_or_else(|| anyhow!("missing S2cGuildCommandResult"))?;
            Ok(S2cMsg::GuildCommandResult {
                client_request_id: m.client_request_id(),
                operation: model_guild_operation(m.operation())?,
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                guild_revision: m.guild_revision(),
            })
        }
        AnyS2c::S2cMarryResult => {
            let m = wrapper
                .msg_as_s2c_marry_result()
                .ok_or_else(|| anyhow!("missing S2cMarryResult"))?;
            Ok(S2cMsg::MarryResult {
                ok: m.ok(),
                partner: m.partner().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAscendResult => {
            let m = wrapper
                .msg_as_s2c_ascend_result()
                .ok_or_else(|| anyhow!("missing S2cAscendResult"))?;
            let new_class = match m.new_class().0 {
                1 => ModelAscClass::First,
                2 => ModelAscClass::Second,
                3 => ModelAscClass::Third,
                4 => ModelAscClass::Fourth,
                5 => ModelAscClass::Fifth,
                _ => ModelAscClass::Mortal,
            };
            Ok(S2cMsg::AscendResult {
                ok: m.ok(),
                new_class,
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTopTen => {
            let message = wrapper
                .msg_as_s2c_top_ten()
                .ok_or_else(|| anyhow!("missing S2cTopTen"))?;
            let rows = message
                .rows()
                .map(|values| {
                    values
                        .iter()
                        .map(|row| ModelTopTenRow {
                            item0: row.item0().unwrap_or("").to_string(),
                            item1: row.item1().unwrap_or("").to_string(),
                            item2: row.item2().unwrap_or("").to_string(),
                            item3: row.item3().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TopTen {
                category: message.category(),
                rows,
            })
        }
        AnyS2c::S2cCreateCharResult => {
            let message = wrapper
                .msg_as_s2c_create_char_result()
                .ok_or_else(|| anyhow!("missing S2cCreateCharResult"))?;
            Ok(S2cMsg::CreateCharResult {
                ok: message.ok(),
                reason: message.reason().unwrap_or("").to_string(),
                character: message.character().map(model_char_brief),
            })
        }
        AnyS2c::S2cDeleteCharResult => {
            let message = wrapper
                .msg_as_s2c_delete_char_result()
                .ok_or_else(|| anyhow!("missing S2cDeleteCharResult"))?;
            Ok(S2cMsg::DeleteCharResult {
                ok: message.ok(),
                reason: message.reason().unwrap_or("").to_string(),
                name: message.name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cDiagnosticLogRequest => {
            let message = wrapper
                .msg_as_s2c_diagnostic_log_request()
                .ok_or_else(|| anyhow!("missing S2cDiagnosticLogRequest"))?;
            Ok(S2cMsg::DiagnosticLogRequest {
                request_id: message.request_id().unwrap_or("").to_string(),
                upload_url: message.upload_url().unwrap_or("").to_string(),
                token: message.token().unwrap_or("").to_string(),
                expires_unix_ms: message.expires_unix_ms(),
                max_bytes: message.max_bytes(),
                include: message.include().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cSelectCharFail => {
            let message = wrapper
                .msg_as_s2c_select_char_fail()
                .ok_or_else(|| anyhow!("missing S2cSelectCharFail"))?;
            Ok(S2cMsg::SelectCharFail {
                reason: message.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAssistantSnapshot => {
            let message = wrapper
                .msg_as_s2c_assistant_snapshot()
                .ok_or_else(|| anyhow!("missing S2cAssistantSnapshot"))?;
            let validated_config = message
                .validated_config()
                .map(stored_assistant_config_from_gen)
                .unwrap_or_default();
            let statistics = message
                .statistics()
                .map(assistant_statistics_from_gen)
                .unwrap_or_default();
            Ok(S2cMsg::AssistantSnapshot {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                phase: assistant_phase_from_gen(message.phase()),
                reason: assistant_stop_reason_from_gen(message.reason()),
                target_entity_id: message.target_entity_id().unwrap_or("").to_string(),
                current_skill_id: message.current_skill_id().unwrap_or("").to_string(),
                started_at_server_ms: message.started_at_server_ms(),
                config_version: message.config_version(),
                validated_config,
                statistics,
                run_checkbox_checked: message.run_checkbox_checked(),
            })
        }
        AnyS2c::S2cAssistantStateChanged => {
            let message = wrapper
                .msg_as_s2c_assistant_state_changed()
                .ok_or_else(|| anyhow!("missing S2cAssistantStateChanged"))?;
            Ok(S2cMsg::AssistantStateChanged {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                phase: assistant_phase_from_gen(message.phase()),
                reason: assistant_stop_reason_from_gen(message.reason()),
                target_entity_id: message.target_entity_id().unwrap_or("").to_string(),
                current_skill_id: message.current_skill_id().unwrap_or("").to_string(),
                changed_at_server_ms: message.changed_at_server_ms(),
                run_checkbox_checked: message.run_checkbox_checked(),
            })
        }
        AnyS2c::S2cAssistantControlResult => {
            let message = wrapper
                .msg_as_s2c_assistant_control_result()
                .ok_or_else(|| anyhow!("missing S2cAssistantControlResult"))?;
            Ok(S2cMsg::AssistantControlResult {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                kind: assistant_control_result_from_gen(message.kind()),
                reason: message.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAssistantConfigChanged => {
            let message = wrapper
                .msg_as_s2c_assistant_config_changed()
                .ok_or_else(|| anyhow!("missing S2cAssistantConfigChanged"))?;
            Ok(S2cMsg::AssistantConfigChanged {
                config_revision: message.config_revision(),
                config_version: message.config_version(),
                validated_config: message
                    .validated_config()
                    .map(stored_assistant_config_from_gen)
                    .unwrap_or_default(),
                changed_at_server_ms: message.changed_at_server_ms(),
            })
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        CharBrief as ModelCharBrief, NpcView as ModelNpcView, Profession as ModelProfession,
    };

    #[test]
    fn map_request_round_trips_without_changing_existing_union_ids() {
        // Arrange
        let expected = C2sMsg::MapRequest {
            request_id: 41,
            map: "杭州城".into(),
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed map request");

        // Assert
        assert!(matches!(
            decoded,
            C2sMsg::MapRequest { request_id: 41, map } if map == "杭州城"
        ));
        assert_eq!(AnyC2s::C2sMapRequest.0, 94);
        assert_eq!(AnyC2s::C2sPathRequest.0, 95);
        assert_eq!(AnyS2c::S2cMapResource.0, 64);
        assert_eq!(AnyS2c::S2cPathResponse.0, 65);
        assert_eq!(AnyS2c::S2cResourceError.0, 86);
    }

    #[test]
    fn strict_mounted_path_request_round_trips_coordinates_and_id() {
        // Arrange
        let expected = C2sMsg::PathRequest {
            request_id: 42,
            map: "杭州城".into(),
            start_x: 12,
            start_y: 34,
            end_x: 56,
            end_y: 78,
            mounted: true,
            strict_source: true,
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed path request");

        // Assert
        assert!(matches!(
            decoded,
            C2sMsg::PathRequest {
                request_id: 42,
                map,
                start_x: 12,
                start_y: 34,
                end_x: 56,
                end_y: 78,
                mounted: true,
                strict_source: true,
            } if map == "杭州城"
        ));
        assert_eq!(AnyC2s::C2sPathRequest.0, AnyC2s::C2sMapRequest.0 + 1);
    }

    #[test]
    fn zero_resource_request_id_is_rejected() {
        // Arrange
        let request = C2sMsg::MapRequest {
            request_id: 0,
            map: "杭州城".into(),
        };

        // Act
        let result = decode_c2s(&encode_c2s(&request));

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn out_of_range_path_coordinate_is_rejected_before_gameplay() {
        // Arrange
        let mut builder = FlatBufferBuilder::new();
        let map = builder.create_string("杭州城");
        let start = assistant_gen::MapCoord::new(-1, 34);
        let end = assistant_gen::MapCoord::new(56, 78);
        let request = assistant_gen::C2sPathRequest::create(
            &mut builder,
            &assistant_gen::C2sPathRequestArgs {
                request_id: 45,
                map: Some(map),
                start: Some(&start),
                end: Some(&end),
                mounted: false,
                strict_source: true,
            },
        );
        let wrapper = C2sWrapper::create(
            &mut builder,
            &C2sWrapperArgs {
                msg_type: AnyC2s::C2sPathRequest,
                msg: Some(request.as_union_value()),
            },
        );
        builder.finish_size_prefixed(wrapper, None);

        // Act
        let result = decode_c2s(builder.finished_data());

        // Assert
        assert!(result.is_err());
    }

    fn source_npc_view() -> ModelNpcView {
        ModelNpcView {
            id: "entity/npc-spawn/华东/杭州城/199".into(),
            template_id: "npc-template/npc-list/东施".into(),
            spawn_id: "npc-spawn/华东/杭州城/199".into(),
            entity_kind: ModelEntityKind::FriendlyNpc,
            chr_file: "/char/城镇/路人/夫人01.chr".into(),
            direction: 1,
            state: ModelEntityState::Stand,
            interaction: ModelEntityInteraction::Talk,
            monster_grade: ModelMonsterGrade::White,
            boss_kind: ModelBossKind::NotBoss,
            anchor_x: 160,
            anchor_y: 180,
            has_anchor: true,
            home_x: 12446,
            home_y: 9516,
            name: "东施".into(),
            x: 12446,
            y: 9516,
            level: 1,
            hp: 100,
            hp_max: 100,
            element: RustWuXing::None,
            profession: 0,
            gender: 0,
            asc_class: ModelAscClass::Mortal,
            menpai: String::new(),
            guild_name: String::new(),
            guild_title: String::new(),
            pk: 0,
            honor: 0,
            mounted: false,
            mount_id: 0,
            speed: 0,
            flying: false,
            owner_name: String::new(),
            on_sale: false,
            sale_ad: String::new(),
            cloth_appearance: 0,
            weapon_appearance: 0,
            cloth_class: 0,
            weapon_class: 0,
            mount_appearance: None,
            hidden: false,
            active_title: String::new(),
            active_title_tier: 0,
        }
    }

    fn occurrences(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .filter(|window| *window == needle)
            .count()
    }

    fn two_monsters_of_one_template() -> Vec<ModelNpcView> {
        let first = ModelNpcView {
            id: "entity/npc-spawn/华东/七星洞二层/001".into(),
            spawn_id: "npc-spawn/华东/七星洞二层/001".into(),
            template_id: "npc-template/npc-list/毒蜘蛛".into(),
            chr_file: "/char/怪物/毒蜘蛛.chr".into(),
            name: "毒蜘蛛".into(),
            ..source_npc_view()
        };
        let second = ModelNpcView {
            id: "entity/npc-spawn/华东/七星洞二层/002".into(),
            spawn_id: "npc-spawn/华东/七星洞二层/002".into(),
            x: first.x + 64,
            ..first.clone()
        };
        vec![first, second]
    }

    #[test]
    fn npc_visibility_writes_each_repeated_string_once() {
        // Arrange
        let npcs = two_monsters_of_one_template();
        let message = S2cMsg::NpcVisibility {
            map_id: "七星洞二层".into(),
            origin_x: 1_000,
            origin_y: 800,
            npcs: npcs.clone(),
            items: Vec::new(),
        };

        // Act
        let frame = encode_s2c(&message);

        // Assert
        assert_eq!(occurrences(&frame, npcs[0].chr_file.as_bytes()), 1);
        assert_eq!(occurrences(&frame, npcs[0].template_id.as_bytes()), 1);
        // Once each inside the template id, the chr path and the name.
        assert_eq!(occurrences(&frame, "毒蜘蛛".as_bytes()), 3);
    }

    #[test]
    fn npc_visibility_with_shared_strings_decodes_every_npc_whole() {
        // Arrange
        let npcs = two_monsters_of_one_template();
        let frame = encode_s2c(&S2cMsg::NpcVisibility {
            map_id: "七星洞二层".into(),
            origin_x: 1_000,
            origin_y: 800,
            npcs: npcs.clone(),
            items: Vec::new(),
        });

        // Act
        let decoded = decode_s2c(&frame).expect("decode visibility");

        // Assert
        let S2cMsg::NpcVisibility { npcs: decoded, .. } = decoded else {
            panic!("not a visibility frame: {decoded:?}");
        };
        assert_eq!(decoded, npcs);
    }

    #[test]
    fn forced_attack_round_trips_as_a_forced_c2s_attack() {
        // Arrange
        let expected = C2sMsg::ForcedAttack { x: 1_056, y: 624 };

        // Act
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode forced attack");

        // Assert
        assert!(matches!(decoded, C2sMsg::ForcedAttack { x: 1_056, y: 624 }));
    }

    #[test]
    fn targeted_attack_still_decodes_as_a_plain_attack() {
        // Arrange
        let expected = C2sMsg::Attack {
            target_id: "entity/npc-spawn/test/enemy".into(),
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode attack");

        // Assert
        assert!(matches!(
            decoded,
            C2sMsg::Attack { ref target_id } if target_id == "entity/npc-spawn/test/enemy"
        ));
    }

    #[test]
    fn resource_action_is_a_typed_protocol_round_trip() {
        for interaction in [ModelEntityInteraction::Dig, ModelEntityInteraction::Gather] {
            let expected = C2sMsg::ResourceAction {
                npc_id: "entity/npc-spawn/华东/杭州城/resource-001".into(),
                interaction,
            };
            let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode typed resource action");
            assert!(matches!(
                decoded,
                C2sMsg::ResourceAction {
                    ref npc_id,
                    interaction: decoded_interaction,
                } if npc_id == "entity/npc-spawn/华东/杭州城/resource-001"
                    && decoded_interaction == interaction
            ));
        }
    }

    #[test]
    fn debug_actor_preview_template_id_is_a_typed_protocol_round_trip() {
        let expected = "npc-template/npc-list/九尾狐妖";
        let decoded = decode_c2s(&encode_c2s(&C2sMsg::DebugActorBars {
            template_id: expected.into(),
            pet_combat: true,
            lethal_preview: true,
            engage_existing_actor: false,
            expected_actor_id: String::new(),
            expected_actor_x: 0,
            expected_actor_y: 0,
        }))
        .expect("decode debug actor preview");
        assert!(matches!(
            decoded,
            C2sMsg::DebugActorBars {
                ref template_id,
                pet_combat: true,
                lethal_preview: true,
                engage_existing_actor: false,
                ..
            }
                if template_id == expected
        ));
    }

    #[test]
    fn debug_existing_actor_engagement_preserves_typed_identity_and_coordinates() {
        // Arrange
        let expected_actor_id = "entity/npc-spawn/debug-combat-showcase/蓝灵兽/000";
        let request = C2sMsg::DebugActorBars {
            template_id: String::new(),
            pet_combat: false,
            lethal_preview: false,
            engage_existing_actor: true,
            expected_actor_id: expected_actor_id.into(),
            expected_actor_x: 9_120,
            expected_actor_y: 9_328,
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&request)).expect("typed debug engage request");

        // Assert
        assert!(matches!(decoded, C2sMsg::DebugActorBars {
            template_id, pet_combat: false, lethal_preview: false,
            engage_existing_actor: true, expected_actor_id: id,
            expected_actor_x: 9_120, expected_actor_y: 9_328,
        } if template_id.is_empty() && id == expected_actor_id));
    }

    #[test]
    fn debug_skill_fixture_is_a_typed_protocol_round_trip() {
        let decoded = decode_c2s(&encode_c2s(&C2sMsg::DebugSkillFixture {
            skill_id: "道家/符术/007".into(),
            level: 3,
            player_dead: true,
            player_level: 19,
            learned: false,
        }))
        .expect("decode debug skill fixture");
        assert!(matches!(
            decoded,
            C2sMsg::DebugSkillFixture {
                ref skill_id,
                level: 3,
                player_dead: true,
                player_level: 19,
                learned: false,
            } if skill_id == "道家/符术/007"
        ));
    }

    #[test]
    fn portrait_and_team_controls_are_typed_protocol_round_trips() {
        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::SetPortrait { portrait: 50 }))
                .expect("decode portrait command"),
            C2sMsg::SetPortrait { portrait: 50 }
        ));

        for (kind, expected_target, mode) in [
            (ModelTeamControlKind::Create, "", 0),
            (ModelTeamControlKind::RejectInvite, "Leader", 0),
            (ModelTeamControlKind::TransferLeader, "Member", 0),
            (ModelTeamControlKind::SetExpMode, "", 1),
            (ModelTeamControlKind::SetItemMode, "", 2),
            (ModelTeamControlKind::InspectAttributes, "Member", 0),
            (ModelTeamControlKind::InspectEquipment, "Member", 0),
            (ModelTeamControlKind::InspectCoordinates, "Member", 0),
            (ModelTeamControlKind::Apply, "Leader", 0),
            (ModelTeamControlKind::AcceptApplication, "Applicant", 0),
            (ModelTeamControlKind::RejectApplication, "Applicant", 0),
        ] {
            let decoded = decode_c2s(&encode_c2s(&C2sMsg::TeamControl {
                kind,
                target: expected_target.into(),
                mode,
            }))
            .expect("decode team control");
            assert!(matches!(
                decoded,
                C2sMsg::TeamControl {
                    kind: decoded_kind,
                    ref target,
                    mode: decoded_mode,
                } if decoded_kind == kind
                    && target == expected_target
                    && decoded_mode == mode
            ));
        }
    }

    #[test]
    fn vending_words_are_typed_protocol_round_trips() {
        // Arrange
        let post = C2sMsg::VendingCommand {
            command: ModelVendingCommand::PostWord,
            target_id: "entity/player/摊主甲".into(),
            slot: 0,
            unit_price: 0,
            advertisement: "还有货吗".into(),
        };
        let snapshot = S2cMsg::VendingWords {
            seller_id: "entity/player/摊主甲".into(),
            seller_name: "摊主甲".into(),
            words: vec![ModelVendingWord {
                author: "留言人乙".into(),
                word: "还有货吗".into(),
            }],
        };

        // Act
        let decoded_post = decode_c2s(&encode_c2s(&post)).expect("decode vending word post");
        let decoded_snapshot =
            decode_s2c(&encode_s2c(&snapshot)).expect("decode vending words snapshot");

        // Assert
        assert!(matches!(
            decoded_post,
            C2sMsg::VendingCommand {
                command: ModelVendingCommand::PostWord,
                ref target_id,
                slot: 0,
                unit_price: 0,
                ref advertisement,
            } if target_id == "entity/player/摊主甲" && advertisement == "还有货吗"
        ));
        assert!(matches!(
            decoded_snapshot,
            S2cMsg::VendingWords {
                ref seller_id,
                ref seller_name,
                ref words,
            } if seller_id == "entity/player/摊主甲"
                && seller_name == "摊主甲"
                && words == &vec![ModelVendingWord {
                    author: "留言人乙".into(),
                    word: "还有货吗".into(),
                }]
        ));
    }

    #[test]
    fn private_team_inspection_is_a_complete_protocol_round_trip() {
        let inspected_item = ModelItemSlot {
            name: "天眼符".into(),
            quantity: 2,
            kind: 13,
            ..ModelItemSlot::default()
        };
        let inspection = ModelTeamInspection {
            kind: ModelTeamInspectionKind::Equipment,
            name: "队员乙".into(),
            map_id: "杭州城".into(),
            x: 12_345,
            y: 23_456,
            gender: ModelGender::Female,
            portrait: 50,
            profession: ModelProfession::Scholar,
            asc_class: 3,
            asc_path: 2,
            level: 88,
            exp: 987_654_321,
            numen: 31,
            fame: 32,
            honor: 33,
            rank: 34,
            flower: "青莲".into(),
            married: true,
            partner: "伴侣".into(),
            favor: 35,
            master: "师尊".into(),
            prentice: "门徒".into(),
            details_visible: true,
            strength: 41,
            celerity: 42,
            body: 43,
            soul: 44,
            base_pts: 45,
            attack_wu_xing: RustWuXing::Fire,
            defend_wu_xing: RustWuXing::Water,
            phys_atk: 51,
            phys_def: 52,
            magic_atk: 53,
            magic_def: 54,
            fire_atk: 55,
            fire_def: 56,
            lightning_atk: 57,
            lightning_def: 58,
            ice_atk: 59,
            ice_def: 60,
            poison_atk: 61,
            poison_def: 62,
            accuracy: 63,
            dodge: 64,
            life: 65,
            life_max: 66,
            thew: 67,
            thew_max: 68,
            mana: 69,
            mana_max: 70,
            equip: vec![Some(inspected_item.clone()), None],
            bag: vec![None, Some(inspected_item.clone())],
            gold: 71,
        };
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamUpdate {
            leader: "队长甲".into(),
            members: Vec::new(),
            exp_mode: 1,
            item_mode: 2,
            inspection: Some(Box::new(inspection)),
        }))
        .expect("decode private team inspection");

        let S2cMsg::TeamUpdate {
            leader,
            exp_mode,
            item_mode,
            inspection: Some(inspection),
            ..
        } = decoded
        else {
            panic!("decoded message is not a private team inspection");
        };
        assert_eq!(leader, "队长甲");
        assert_eq!((exp_mode, item_mode), (1, 2));
        assert_eq!(inspection.kind, ModelTeamInspectionKind::Equipment);
        assert_eq!(inspection.name, "队员乙");
        assert_eq!(inspection.map_id, "杭州城");
        assert_eq!((inspection.x, inspection.y), (12_345, 23_456));
        assert_eq!(inspection.gender, ModelGender::Female);
        assert_eq!(inspection.portrait, 50);
        assert_eq!(inspection.profession, ModelProfession::Scholar);
        assert_eq!(
            (inspection.attack_wu_xing, inspection.defend_wu_xing),
            (RustWuXing::Fire, RustWuXing::Water),
        );
        assert_eq!((inspection.phys_atk, inspection.poison_def), (51, 62));
        assert_eq!(inspection.equip, vec![Some(inspected_item.clone()), None]);
        assert_eq!(inspection.bag, vec![None, Some(inspected_item)]);
        assert_eq!(inspection.gold, 71);
    }

    #[test]
    fn a_retired_offline_trust_request_is_not_a_command() {
        // Arrange
        let mut fbb = FlatBufferBuilder::new();
        let request = assistant_gen::C2sTrustManage::create(&mut fbb, &Default::default());
        let wrapper = C2sWrapper::create(
            &mut fbb,
            &C2sWrapperArgs {
                msg_type: AnyC2s::C2sTrustManage,
                msg: Some(request.as_union_value()),
            },
        );
        fbb.finish_size_prefixed(wrapper, None);

        // Act
        let decoded = decode_c2s(fbb.finished_data());

        // Assert
        assert!(decoded.is_err());
    }

    #[test]
    fn character_sex_survives_the_protocol_sentinel_offset() {
        for gender in [ModelGender::Male, ModelGender::Female] {
            let encoded = encode_s2c(&S2cMsg::LoginOk {
                chars: vec![ModelCharBrief {
                    name: "test".into(),
                    level: 1,
                    profession: ModelProfession::Buddhist,
                    gender,
                    map: "杭州城".into(),
                    portrait: 5,
                }],
            });
            let decoded = decode_s2c(&encoded).expect("decode login");
            match decoded {
                S2cMsg::LoginOk { chars } => {
                    assert_eq!(chars[0].gender, gender);
                    assert_eq!(chars[0].portrait, 5);
                }
                other => panic!("unexpected message: {other:?}"),
            }
        }
    }

    #[test]
    fn create_character_request_preserves_raw_selection_values() {
        for (gender, portrait, profession) in [
            (0, 5, 2),
            (256, 256, 256),
            (u16::MAX, u16::MAX - 1, u16::MAX - 2),
        ] {
            let encoded = encode_c2s(&C2sMsg::CreateChar {
                name: "new-character".into(),
                gender,
                portrait,
                profession,
            });
            let decoded = decode_c2s(&encoded).expect("decode create-character request");

            match decoded {
                C2sMsg::CreateChar {
                    name,
                    gender: decoded_gender,
                    portrait: decoded_portrait,
                    profession: decoded_profession,
                } => {
                    assert_eq!(name, "new-character");
                    assert_eq!(decoded_gender, gender);
                    assert_eq!(decoded_portrait, portrait);
                    assert_eq!(decoded_profession, profession);
                }
                other => panic!("unexpected message: {other:?}"),
            }
        }
    }

    #[test]
    fn character_lobby_results_are_typed_round_trips() {
        let character = ModelCharBrief {
            name: "created-character".into(),
            level: 1,
            profession: ModelProfession::Taoist,
            gender: ModelGender::Female,
            map: "start-map".into(),
            portrait: 4,
        };
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::CreateCharResult {
            ok: true,
            reason: String::new(),
            character: Some(character),
        }))
        .expect("decode successful create-character result");
        match decoded {
            S2cMsg::CreateCharResult {
                ok,
                reason,
                character: Some(character),
            } => {
                assert!(ok);
                assert!(reason.is_empty());
                assert_eq!(character.name, "created-character");
                assert_eq!(character.level, 1);
                assert_eq!(character.profession, ModelProfession::Taoist);
                assert_eq!(character.gender, ModelGender::Female);
                assert_eq!(character.map, "start-map");
                assert_eq!(character.portrait, 4);
            }
            other => panic!("unexpected message: {other:?}"),
        }

        let decoded = decode_s2c(&encode_s2c(&S2cMsg::CreateCharResult {
            ok: false,
            reason: "invalid-profession".into(),
            character: None,
        }))
        .expect("decode rejected create-character result");
        assert!(matches!(
            decoded,
            S2cMsg::CreateCharResult {
                ok: false,
                ref reason,
                character: None,
            } if reason == "invalid-profession"
        ));

        let decoded = decode_s2c(&encode_s2c(&S2cMsg::SelectCharFail {
            reason: "character-not-found".into(),
        }))
        .expect("decode select-character failure");
        assert!(matches!(
            decoded,
            S2cMsg::SelectCharFail { ref reason } if reason == "character-not-found"
        ));
    }

    #[test]
    fn delete_character_request_is_a_typed_round_trip() {
        // Arrange
        let request = C2sMsg::DeleteChar {
            name: "旧角色".into(),
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&request)).expect("decode delete-character request");

        // Assert
        assert!(matches!(decoded, C2sMsg::DeleteChar { ref name } if name == "旧角色"));
    }

    #[test]
    fn delete_character_result_is_a_typed_round_trip() {
        // Arrange
        let result = S2cMsg::DeleteCharResult {
            ok: false,
            reason: "请先退出帮派再删除角色".into(),
            name: "旧角色".into(),
        };

        // Act
        let decoded = decode_s2c(&encode_s2c(&result)).expect("decode delete-character result");

        // Assert
        assert!(matches!(
            decoded,
            S2cMsg::DeleteCharResult { ok: false, ref reason, ref name }
                if reason == "请先退出帮派再删除角色" && name == "旧角色"
        ));
    }

    #[test]
    fn npc_identity_survives_snapshot_protocol_round_trip() {
        let mut expected = source_npc_view();
        expected.flying = true;
        expected.entity_kind = ModelEntityKind::Pet;
        expected.owner_name = "主人".into();
        let encoded = encode_s2c(&S2cMsg::EnterMap {
            map_id: "杭州城".into(),
            x: 8142,
            y: 7777,
            direction: Some(5),
            npcs: vec![expected.clone()],
            items: vec![],
            pk_mode: 4,
            portals: vec![],
        });
        let decoded = decode_s2c(&encoded).expect("decode map snapshot");

        match decoded {
            S2cMsg::EnterMap {
                npcs,
                pk_mode,
                direction,
                ..
            } => {
                assert_eq!(direction, Some(5));
                assert_eq!(pk_mode, 4);
                assert_eq!(npcs[0].id, expected.id);
                assert_eq!(npcs[0].template_id, expected.template_id);
                assert_eq!(npcs[0].spawn_id, expected.spawn_id);
                assert_eq!(npcs[0].entity_kind, expected.entity_kind);
                assert_eq!(npcs[0].chr_file, expected.chr_file);
                assert_eq!(npcs[0].direction, expected.direction);
                assert_eq!(npcs[0].state, expected.state);
                assert_eq!(npcs[0].interaction, expected.interaction);
                assert_eq!(npcs[0].monster_grade, expected.monster_grade);
                assert_eq!(npcs[0].boss_kind, expected.boss_kind);
                assert_eq!((npcs[0].anchor_x, npcs[0].anchor_y), (160, 180));
                assert!(npcs[0].has_anchor);
                assert_eq!((npcs[0].home_x, npcs[0].home_y), (12446, 9516));
                assert_eq!(npcs[0].name, expected.name);
                assert!(npcs[0].flying);
                assert_eq!(npcs[0].owner_name, "主人");
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn live_map_pk_mode_is_a_typed_round_trip() {
        let expected = S2cMsg::MapPkMode {
            map_id: "小比武场".into(),
            pk_mode: 3,
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode map PK mode");
        assert!(matches!(
            decoded,
            S2cMsg::MapPkMode {
                ref map_id,
                pk_mode: 3,
            } if map_id == "小比武场"
        ));
    }

    #[test]
    fn authoritative_dialogue_node_and_stable_choice_response_are_typed_round_trips() {
        let choice = ModelDialogueChoice {
            id: "62f447c16d3eeef7e95c0d2e".into(),
            label: "好,我这就去帮你找镜子.".into(),
            columns: Vec::new(),
            source_ordinal: 1,
        };
        let presentation = ModelDialoguePresentation {
            portrait_kind: ModelDialoguePortraitKind::Protagonist,
            speaker_text: "远客：".into(),
            resolved_portrait: "head/主角/女主角/037.img".into(),
            portrait_loaded: true,
            pages: vec![ModelDialoguePage {
                source_start: 0,
                source_end: 2,
                plain_text: "好".into(),
                glyphs: vec![ModelDialogueGlyph {
                    source_offset: 0,
                    x: 0,
                    line: 0,
                    advance: 12,
                    font_index: 1234,
                    color_rgb: 0xff8000,
                }],
            }],
        };
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::DialogueNode {
            interaction_id: "interaction-opaque".into(),
            node_id: "0e84ed22b3f6a43b654f18f3".into(),
            npc_id: "entity/npc-spawn/华东/杭州城/199".into(),
            kind: ModelDialogueNodeKind::Choice,
            speaker: "主角".into(),
            portrait: "主角".into(),
            text: String::new(),
            choices: vec![choice.clone()],
            input_max_bytes: 0,
            requires_response: true,
            allow_cancel: false,
            password_input: false,
            presentation: presentation.clone(),
        }))
        .expect("decode authoritative dialogue node");
        assert!(matches!(
            decoded,
            S2cMsg::DialogueNode {
                ref interaction_id,
                ref node_id,
                kind: ModelDialogueNodeKind::Choice,
                ref choices,
                presentation: ref actual_presentation,
                ..
            } if interaction_id == "interaction-opaque"
                && node_id == "0e84ed22b3f6a43b654f18f3"
                && choices == &vec![choice]
                && actual_presentation == &presentation
        ));

        let response = C2sMsg::DialogueResponse {
            interaction_id: "interaction-opaque".into(),
            node_id: "0e84ed22b3f6a43b654f18f3".into(),
            kind: ModelDialogueResponseKind::Choose,
            choice_id: "62f447c16d3eeef7e95c0d2e".into(),
            input_value: String::new(),
        };
        let decoded = decode_c2s(&encode_c2s(&response)).expect("decode dialogue response");
        assert!(matches!(
            decoded,
            C2sMsg::DialogueResponse {
                ref interaction_id,
                ref node_id,
                kind: ModelDialogueResponseKind::Choose,
                ref choice_id,
                ref input_value,
            } if interaction_id == "interaction-opaque"
                && node_id == "0e84ed22b3f6a43b654f18f3"
                && choice_id == "62f447c16d3eeef7e95c0d2e"
                && input_value.is_empty()
        ));
    }

    #[test]
    fn source_text_input_node_and_submission_are_typed_round_trips() {
        let node = S2cMsg::DialogueNode {
            interaction_id: "source-item-capability".into(),
            node_id: "source-input:script-id:3".into(),
            npc_id: String::new(),
            kind: ModelDialogueNodeKind::Input,
            speaker: "主角".into(),
            portrait: "主角".into(),
            text: "请输入您想恢复的角色名称".into(),
            choices: Vec::new(),
            input_max_bytes: 16,
            requires_response: true,
            allow_cancel: true,
            password_input: true,
            presentation: ModelDialoguePresentation::default(),
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&node)).expect("decode source input node"),
            S2cMsg::DialogueNode {
                kind: ModelDialogueNodeKind::Input,
                ref text,
                input_max_bytes: 16,
                password_input: true,
                ..
            } if text == "请输入您想恢复的角色名称"
        ));

        let response = C2sMsg::DialogueResponse {
            interaction_id: "source-item-capability".into(),
            node_id: "source-input:script-id:3".into(),
            kind: ModelDialogueResponseKind::SubmitInput,
            choice_id: String::new(),
            input_value: "被删角色".into(),
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&response)).expect("decode source input submission"),
            C2sMsg::DialogueResponse {
                kind: ModelDialogueResponseKind::SubmitInput,
                ref input_value,
                ..
            } if input_value == "被删角色"
        ));
    }

    #[test]
    fn source_choice_table_columns_lifecycle_and_cancel_are_typed_round_trips() {
        let row = ModelDialogueChoice {
            id: "source-choice-table-row:script:14:1:1".into(),
            label: "查询".into(),
            columns: vec!["查询".into(), "10-18级任务".into(), " ".into()],
            source_ordinal: 1,
        };
        let node = S2cMsg::DialogueNode {
            interaction_id: "source-table-capability".into(),
            node_id: "source-choice-table:script:14:1".into(),
            npc_id: "npc/知百事".into(),
            kind: ModelDialogueNodeKind::ChoiceTable,
            speaker: String::new(),
            portrait: String::new(),
            text: "选择要查询的任务".into(),
            choices: vec![row.clone()],
            input_max_bytes: 0,
            requires_response: false,
            allow_cancel: true,
            password_input: false,
            presentation: ModelDialoguePresentation::default(),
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&node)).expect("decode source choice table"),
            S2cMsg::DialogueNode {
                kind: ModelDialogueNodeKind::ChoiceTable,
                ref choices,
                requires_response: false,
                allow_cancel: true,
                ..
            } if choices == &vec![row]
        ));

        let response = C2sMsg::DialogueResponse {
            interaction_id: "source-table-capability".into(),
            node_id: "source-choice-table:script:14:1".into(),
            kind: ModelDialogueResponseKind::Cancel,
            choice_id: String::new(),
            input_value: String::new(),
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&response)).expect("decode source table cancel"),
            C2sMsg::DialogueResponse {
                kind: ModelDialogueResponseKind::Cancel,
                ref choice_id,
                ref input_value,
                ..
            } if choice_id.is_empty() && input_value.is_empty()
        ));
    }

    #[test]
    fn deprecated_quiz_command_still_decodes_for_a_polite_refusal() {
        // The quiz was removed (2026-11-19) but C2sQuestionCommand stays in the
        // append-only schema; the server must still decode it to refuse it.
        let command = C2sMsg::QuestionCommand {
            kind: ModelQuestionCommandKind::Answer,
            source_index: 32_412,
            answer: 5,
            invitation_id: String::new(),
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&command)).expect("decode question command"),
            C2sMsg::QuestionCommand {
                kind: ModelQuestionCommandKind::Answer,
                source_index: 32_412,
                answer: 5,
                invitation_id,
            }
                if invitation_id.is_empty()
        ));

    }

    #[test]
    fn durable_task_snapshot_and_revisioned_command_are_typed_round_trips() {
        let snapshot = S2cMsg::TaskSnapshot {
            transition_seq: 9,
            server_time_epoch_seconds: 1_000,
            records: vec![ModelTaskLifecycleRecord {
                id: "【启缘篇】东施借镜".into(),
                title: "东施借镜".into(),
                status: ModelTaskLifecycleStatus::Active,
                step: 1,
                cycle: 1,
                completion_count: 0,
                repeatable: false,
                failure_reason: String::new(),
                revision: 9,
                task_type: "新手任务".into(),
                npc_names: vec!["严老汉".into()],
                requirement_text: "消灭花蝴蝶".into(),
                description: "帮助严老汉".into(),
                reward_text: "经验：根据等级奖励".into(),
                activity: true,
                activity_map: "仙霞岭".into(),
                hierarchy: vec!["【启缘篇】".into(), "第一章".into()],
            }],
            objectives: vec![ModelTaskObjectiveRecord {
                id: "mirror-kill".into(),
                task_id: "【启缘篇】东施借镜".into(),
                cycle: 1,
                step: 1,
                kind: ModelTaskObjectiveKind::Kill,
                target: "土豹".into(),
                required: 2,
                progress: 1,
                complete: false,
                revision: 9,
            }],
            variables: vec![("东施借镜".into(), 1)],
            strings: vec![("T东施借镜".into(), "2026-7-25 10:00:00".into())],
            source_logs: vec![("后接任务".into(), 1), ("先名字任务".into(), 3)],
            source_kill_counts: vec![("土豹".into(), 1)],
            timers: vec![ModelTaskPresentationTimer {
                id: "source-timer:【启缘篇】东施借镜:1".into(),
                task_id: "【启缘篇】东施借镜".into(),
                cycle: 1,
                step: 1,
                duration_seconds: 900,
                source_key: "t".into(),
                started_at_epoch_seconds: 100,
                deadline_epoch_seconds: 1_000,
                reliability_deviation: true,
                revision: 9,
            }],
            first_inventory_counts: vec![("药草".into(), 2)],
        };
        let decoded = decode_s2c(&encode_s2c(&snapshot)).unwrap();
        assert!(matches!(
            decoded,
            S2cMsg::TaskSnapshot {
                transition_seq: 9,
                server_time_epoch_seconds: 1_000,
                ref records,
                ref objectives,
                ref variables,
                ref strings,
                ref source_logs,
                ref source_kill_counts,
                ref timers,
                ref first_inventory_counts,
            } if records.len() == 1
                && records[0].id == "【启缘篇】东施借镜"
                && records[0].status == ModelTaskLifecycleStatus::Active
                && records[0].revision == 9
                && objectives.len() == 1
                && objectives[0].kind == ModelTaskObjectiveKind::Kill
                && objectives[0].progress == 1
                && variables == &vec![("东施借镜".into(), 1)]
                && strings == &vec![(
                    "T东施借镜".into(),
                    "2026-7-25 10:00:00".into(),
                )]
                && source_logs == &vec![
                    ("后接任务".into(), 1),
                    ("先名字任务".into(), 3),
                ]
                && source_kill_counts == &vec![("土豹".into(), 1)]
                && timers.len() == 1
                && timers[0].deadline_epoch_seconds == 1_000
                && timers[0].reliability_deviation
                && first_inventory_counts == &vec![("药草".into(), 2)]
        ));

        let command = C2sMsg::TaskCommand {
            task_id: "【启缘篇】东施借镜".into(),
            kind: ModelTaskCommandKind::Abandon,
            expected_revision: 9,
        };
        let decoded = decode_c2s(&encode_c2s(&command)).unwrap();
        assert!(matches!(
            decoded,
            C2sMsg::TaskCommand {
                ref task_id,
                kind: ModelTaskCommandKind::Abandon,
                expected_revision: 9,
            } if task_id == "【启缘篇】东施借镜"
        ));

        let reset = C2sMsg::TaskCommand {
            task_id: "【八仙】八仙元神".into(),
            kind: ModelTaskCommandKind::Reset,
            expected_revision: u64::MAX,
        };
        let decoded = decode_c2s(&encode_c2s(&reset)).unwrap();
        assert!(matches!(
            decoded,
            C2sMsg::TaskCommand {
                ref task_id,
                kind: ModelTaskCommandKind::Reset,
                expected_revision: u64::MAX,
            } if task_id == "【八仙】八仙元神"
        ));

        let hint = C2sMsg::TaskCommand {
            task_id: String::new(),
            kind: ModelTaskCommandKind::Hint,
            expected_revision: 0,
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&hint)).unwrap(),
            C2sMsg::TaskCommand {
                ref task_id,
                kind: ModelTaskCommandKind::Hint,
                expected_revision: 0,
            } if task_id.is_empty()
        ));
    }

    #[test]
    fn nearby_player_appearance_survives_protocol_round_trip() {
        let mut expected = source_npc_view();
        expected.id = "entity/player/同伴".into();
        expected.entity_kind = ModelEntityKind::Player;
        expected.name = "同伴".into();
        expected.profession = 2;
        expected.gender = 1;
        expected.asc_class = ModelAscClass::Third;
        expected.menpai = "临安盟".into();
        expected.pk = 7;
        expected.honor = 99;
        expected.mounted = true;
        expected.mount_id = 4;
        expected.speed = 6;

        let decoded = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned {
            npc: expected.clone(),
        }))
        .expect("decode nearby player");
        match decoded {
            S2cMsg::NpcSpawned { npc } => {
                assert_eq!(npc.id, expected.id);
                assert_eq!(npc.entity_kind, ModelEntityKind::Player);
                assert_eq!(npc.profession, 2);
                assert_eq!(npc.gender, 1);
                assert_eq!(npc.asc_class, ModelAscClass::Third);
                assert_eq!(npc.menpai, "临安盟");
                assert_eq!((npc.pk, npc.honor), (7, 99));
                assert!(npc.mounted);
                assert_eq!((npc.mount_id, npc.speed), (4, 6));
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn nearby_player_equipment_effect_classes_survive_protocol_round_trip() {
        // Arrange
        let mut expected = source_npc_view();
        expected.entity_kind = ModelEntityKind::Player;
        expected.cloth_appearance = 3;
        expected.weapon_appearance = 9;
        expected.cloth_class = 2;
        expected.weapon_class = 4;

        // Act
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned {
            npc: expected.clone(),
        }))
        .expect("decode nearby player");

        // Assert
        match decoded {
            S2cMsg::NpcSpawned { npc } => {
                assert_eq!((npc.cloth_class, npc.weapon_class), (2, 4));
                assert_eq!(npc, expected);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn npc_visibility_and_delta_messages_are_typed_round_trips() {
        let npc = source_npc_view();
        let floor = ModelFloorItem {
            id: "abcdefghij".into(),
            name: "暗龙冠".into(),
            x: 12_040,
            y: 9_020,
            owner: "归属者".into(),
            item: ModelItemSlot {
                name: "暗龙冠".into(),
                quantity: 1,
                item_class: 2,
                quality: 1,
                appearance_flags: 0x0011_1001,
                ..ModelItemSlot::default()
            },
        };

        let visibility = decode_s2c(&encode_s2c(&S2cMsg::NpcVisibility {
            map_id: "杭州城".into(),
            origin_x: 12_000,
            origin_y: 9_000,
            npcs: vec![npc.clone()],
            items: vec![floor.clone()],
        }))
        .expect("decode visibility");
        assert!(matches!(
            visibility,
            S2cMsg::NpcVisibility {
                ref map_id,
                origin_x: 12_000,
                origin_y: 9_000,
                ref npcs,
                ref items,
            } if map_id == "杭州城"
                && npcs[0].id == npc.id
                && items[0].item == floor.item
        ));

        let spawned = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned { npc: npc.clone() }))
            .expect("decode spawned NPC");
        assert!(matches!(
            spawned,
            S2cMsg::NpcSpawned { npc: ref decoded } if decoded.id == npc.id
        ));

        let mut changed_npc = npc.clone();
        changed_npc.direction = 6;
        changed_npc.state = ModelEntityState::Run;
        changed_npc.x += 32;
        let changed = decode_s2c(&encode_s2c(&S2cMsg::NpcChanged {
            npc: changed_npc.clone(),
        }))
        .expect("decode changed NPC");
        assert!(matches!(
            changed,
            S2cMsg::NpcChanged { npc: ref decoded }
                if decoded.id == npc.id
                    && decoded.x == changed_npc.x
                    && decoded.direction == 6
                    && decoded.state == ModelEntityState::Run
        ));

        let despawned = decode_s2c(&encode_s2c(&S2cMsg::NpcDespawned { id: npc.id.clone() }))
            .expect("decode despawned NPC");
        assert!(matches!(
            despawned,
            S2cMsg::NpcDespawned { id: ref decoded } if decoded == &npc.id
        ));
    }

    #[test]
    fn movement_result_preserves_authoritative_correction() {
        let expected = S2cMsg::MoveResult {
            x: 6_432,
            y: 8_176,
            accepted: false,
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode move result");
        match decoded {
            S2cMsg::MoveResult { x, y, accepted } => {
                assert_eq!((x, y, accepted), (6_432, 8_176, false));
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn nearby_player_run_stand_and_sit_are_typed_round_trips() {
        let id = "entity/player/同伴".to_string();
        let run = decode_s2c(&encode_s2c(&S2cMsg::PlayerRun {
            id: id.clone(),
            x: 6_400,
            y: 8_400,
            dest_x: 6_592,
            dest_y: 8_464,
            speed: 5,
        }))
        .expect("decode nearby player run");
        assert!(matches!(
            run,
            S2cMsg::PlayerRun {
                ref id,
                x: 6_400,
                y: 8_400,
                dest_x: 6_592,
                dest_y: 8_464,
                speed: 5,
            } if id == "entity/player/同伴"
        ));

        let stand = decode_s2c(&encode_s2c(&S2cMsg::PlayerStand {
            id,
            x: 6_560,
            y: 8_432,
            direction: 7,
            appearance_action: 2,
            contact_name: "摆摊标题".into(),
        }))
        .expect("decode nearby player stand");
        assert!(matches!(
            stand,
            S2cMsg::PlayerStand {
                ref id,
                x: 6_560,
                y: 8_432,
                direction: 7,
                appearance_action: 2,
                ref contact_name,
            } if id == "entity/player/同伴" && contact_name == "摆摊标题"
        ));

        let sit = decode_s2c(&encode_s2c(&S2cMsg::PlayerSit {
            id: "entity/player/同伴".into(),
        }))
        .expect("decode nearby player sit");
        assert!(matches!(
            sit,
            S2cMsg::PlayerSit { ref id } if id == "entity/player/同伴"
        ));
    }

    #[test]
    fn authoritative_action_result_is_a_typed_round_trip() {
        let expected = S2cMsg::ActionResult {
            kind: ModelActionKind::Skill,
            result: ModelActionResultKind::Killed,
            actor_id: "entity/player/少侠".into(),
            target_id: "entity/npc-spawn/杭州城/001".into(),
            ability: "三昧真火".into(),
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_496,
            target_y: 8_432,
            direction: 7,
            damage: 88,
            target_life: 0,
            target_life_max: 80,
            critical: true,
            item_name: String::new(),
            quantity: 0,
            map_id: "杭州城".into(),
            reason: String::new(),
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode action result");
        assert!(matches!(
            decoded,
            S2cMsg::ActionResult {
                kind: ModelActionKind::Skill,
                result: ModelActionResultKind::Killed,
                ref actor_id,
                ref target_id,
                ref ability,
                actor_x: 6_400,
                actor_y: 8_400,
                target_x: 6_496,
                target_y: 8_432,
                direction: 7,
                damage: 88,
                target_life: 0,
                target_life_max: 80,
                critical: true,
                ref map_id,
                ..
            } if actor_id == "entity/player/少侠"
                && target_id == "entity/npc-spawn/杭州城/001"
                && ability == "三昧真火"
                && map_id == "杭州城"
        ));
    }

    #[test]
    fn authoritative_skill_presentation_preserves_u64_tokens_as_decimal_strings() {
        let expected = S2cMsg::SkillPresentation {
            kind: ModelSkillPresentationKind::Retired,
            cast_id: u64::MAX.to_string(),
            geometry_seed: 9_007_199_254_740_993_u64.to_string(),
            actor_id: "entity/player/少侠".into(),
            target_id: "entity/npc-spawn/杭州城/001".into(),
            skill_id: "儒家/火系/014".into(),
            level: 7,
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_496,
            target_y: 8_432,
            direction: 7,
            geometry_phase: 2,
            retire_x: 6_464,
            retire_y: 8_416,
            explode: true,
            map_id: "杭州城".into(),
            timer_carry: 2,
            duration_ms: 0,
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode skill presentation");
        assert!(matches!(
            decoded,
            S2cMsg::SkillPresentation {
                kind: ModelSkillPresentationKind::Retired,
                ref cast_id,
                ref geometry_seed,
                ref actor_id,
                ref target_id,
                ref skill_id,
                level: 7,
                actor_x: 6_400,
                actor_y: 8_400,
                target_x: 6_496,
                target_y: 8_432,
                direction: 7,
                geometry_phase: 2,
                retire_x: 6_464,
                retire_y: 8_416,
                explode: true,
                timer_carry: 2,
                duration_ms: 0,
                ref map_id,
            } if cast_id == &u64::MAX.to_string()
                && geometry_seed == "9007199254740993"
                && actor_id == "entity/player/少侠"
                && target_id == "entity/npc-spawn/杭州城/001"
                && skill_id == "儒家/火系/014"
                && map_id == "杭州城"
        ));
    }

    #[test]
    fn task_actor_effect_uses_a_distinct_typed_protocol_round_trip() {
        let expected = S2cMsg::SkillPresentation {
            kind: ModelSkillPresentationKind::ActorEffect,
            cast_id: "task-effect:character:upgrade:1".into(),
            geometry_seed: "0".into(),
            actor_id: "entity/player/少侠".into(),
            target_id: String::new(),
            skill_id: "效果/升级/001".into(),
            level: 0,
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_400,
            target_y: 8_400,
            direction: 6,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            map_id: "杭州城".into(),
            timer_carry: 0,
            duration_ms: 0,
        };
        let decoded =
            decode_s2c(&encode_s2c(&expected)).expect("decode task actor effect presentation");
        assert!(matches!(
            decoded,
            S2cMsg::SkillPresentation {
                kind: ModelSkillPresentationKind::ActorEffect,
                ref cast_id,
                ref geometry_seed,
                ref actor_id,
                ref target_id,
                ref skill_id,
                level: 0,
                actor_x: 6_400,
                actor_y: 8_400,
                target_x: 6_400,
                target_y: 8_400,
                direction: 6,
                geometry_phase: 0,
                retire_x: 0,
                retire_y: 0,
                explode: false,
                timer_carry: 0,
                duration_ms: 0,
                ref map_id,
            } if cast_id == "task-effect:character:upgrade:1"
                && geometry_seed == "0"
                && actor_id == "entity/player/少侠"
                && target_id.is_empty()
                && skill_id == "效果/升级/001"
                && map_id == "杭州城"
        ));
    }

    #[test]
    fn task_map_presentations_use_a_distinct_typed_protocol_round_trip() {
        for (kind, expected_event_id, expected_definition_id) in [
            (
                ModelMapPresentationKind::SelfAttachedEffect,
                "map-effect/1",
                "效果/结婚/005",
            ),
            (
                ModelMapPresentationKind::WeatherLayer,
                "weather/2",
                "效果/天气/010",
            ),
        ] {
            let expected = S2cMsg::MapPresentation {
                event_id: expected_event_id.into(),
                map_id: "杭州城".into(),
                kind,
                definition_id: expected_definition_id.into(),
            };
            let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task map presentation");
            assert!(matches!(
                decoded,
                S2cMsg::MapPresentation {
                    ref event_id,
                    ref map_id,
                    kind: decoded_kind,
                    ref definition_id,
                } if event_id == expected_event_id
                    && map_id == "杭州城"
                    && decoded_kind == kind
                    && definition_id == expected_definition_id
            ));
        }
    }

    #[test]
    fn visible_task_log_deletion_uses_a_private_typed_protocol_round_trip() {
        let expected = S2cMsg::VisibleTaskLogDeleted {
            event_id: "task-log-delete/18446744073709551615".into(),
            task_id: "夺取蜂王浆".into(),
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode visible task-log deletion");
        assert!(matches!(
            decoded,
            S2cMsg::VisibleTaskLogDeleted {
                ref event_id,
                ref task_id,
            } if event_id == "task-log-delete/18446744073709551615"
                && task_id == "夺取蜂王浆"
        ));
    }

    #[test]
    fn task_panel_command_uses_a_private_typed_protocol_round_trip() {
        for kind in [
            crate::models::TaskPanelKind::Shop,
            crate::models::TaskPanelKind::Store,
            crate::models::TaskPanelKind::TopTen,
            crate::models::TaskPanelKind::Equipment,
            crate::models::TaskPanelKind::Help,
            crate::models::TaskPanelKind::Revive,
            crate::models::TaskPanelKind::RevivePet,
            crate::models::TaskPanelKind::TamePet,
        ] {
            let expected = S2cMsg::TaskPanel {
                kind,
                value: if kind == crate::models::TaskPanelKind::Shop {
                    "normal/杭州城/杂货".into()
                } else {
                    String::new()
                },
                npc_id: "entity/npc/shopkeeper".into(),
            };
            let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task panel");
            assert!(matches!(
                decoded,
                S2cMsg::TaskPanel {
                    kind: decoded_kind,
                    value,
                    npc_id,
                } if decoded_kind == kind
                    && value == (if kind == crate::models::TaskPanelKind::Shop {
                        "normal/杭州城/杂货"
                    } else {
                        ""
                    }) && npc_id == "entity/npc/shopkeeper"
            ));
        }
    }

    #[test]
    fn player_identity_rename_uses_a_private_typed_protocol_round_trip() {
        for self_renamed in [false, true] {
            let expected = S2cMsg::PlayerRenamed {
                old_name: "旧名".into(),
                new_name: "新名".into(),
                self_renamed,
            };
            let decoded =
                decode_s2c(&encode_s2c(&expected)).expect("decode player identity rename");
            assert!(matches!(
                decoded,
                S2cMsg::PlayerRenamed {
                    ref old_name,
                    ref new_name,
                    self_renamed: decoded_self,
                } if old_name == "旧名"
                    && new_name == "新名"
                    && decoded_self == self_renamed
            ));
        }
    }

    #[test]
    fn quest_action_uses_a_typed_protocol_round_trip() {
        let expected = C2sMsg::QuestAction {
            npc_id: "runtime/npc/42".into(),
            quest_name: "校场除患".into(),
            action: "accept".into(),
        };
        let encoded = encode_c2s(&expected);
        let wrapper =
            flatbuffers::size_prefixed_root::<C2sWrapper>(&encoded).expect("typed quest wrapper");
        assert_eq!(wrapper.msg_type(), AnyC2s::C2sQuestAction);
        assert!(matches!(
            decode_c2s(&encoded).expect("decode typed quest action"),
            C2sMsg::QuestAction {
                ref npc_id,
                ref quest_name,
                ref action,
            } if npc_id == "runtime/npc/42"
                && quest_name == "校场除患"
                && action == "accept"
        ));
    }

    #[test]
    fn tier_three_client_commands_never_collapse_to_quit() {
        let commands = vec![
            C2sMsg::GuildInspect {
                client_request_id: 1,
                target: "甲".into(),
            },
            C2sMsg::GuildCreate {
                client_request_id: 2,
                expected_revision: 3,
                name: "青云".into(),
            },
            C2sMsg::GuildApply {
                client_request_id: 4,
                expected_revision: 5,
                officer: "掌门".into(),
            },
            C2sMsg::GuildApplicationDecision {
                client_request_id: 6,
                expected_revision: 7,
                applicant: "新人".into(),
                decision: crate::models::GuildDecision::Accept,
            },
            C2sMsg::GuildInvite {
                client_request_id: 8,
                expected_revision: 9,
                target: "甲".into(),
            },
            C2sMsg::GuildInvitationDecision {
                client_request_id: 10,
                expected_revision: 11,
                guild_name: "青云".into(),
                decision: crate::models::GuildDecision::Reject,
            },
            C2sMsg::GuildPublishNotice {
                client_request_id: 12,
                expected_revision: 13,
                text: "今晚集合".into(),
            },
            C2sMsg::GuildDeleteNotice {
                client_request_id: 14,
                expected_revision: 15,
                notice_id: 16,
            },
            C2sMsg::GuildAssignRank {
                client_request_id: 17,
                expected_revision: 18,
                target: "乙".into(),
                rank: "长老".into(),
            },
            C2sMsg::GuildAssignTitle {
                client_request_id: 19,
                expected_revision: 20,
                target: "乙".into(),
                title: "护法".into(),
            },
            C2sMsg::GuildLeave {
                client_request_id: 21,
                expected_revision: 22,
                reason: "云游".into(),
            },
            C2sMsg::GuildKick {
                client_request_id: 23,
                expected_revision: 24,
                target: "乙".into(),
                reason: "违规".into(),
            },
            C2sMsg::GuildTransferMaster {
                client_request_id: 25,
                expected_revision: 26,
                target: "乙".into(),
                reason: "传位".into(),
            },
            C2sMsg::GuildDissolve {
                client_request_id: 27,
                expected_revision: 28,
                reason: "解散".into(),
            },
            C2sMsg::GuildDonate {
                client_request_id: 29,
                expected_revision: 30,
                gold: 123,
            },
            C2sMsg::Marry {
                partner: "丙".into(),
            },
            C2sMsg::MarryAccept {
                partner: "丙".into(),
            },
            C2sMsg::Divorce,
            C2sMsg::Ascend { path: 2 },
        ];

        for expected in commands {
            let encoded = encode_c2s(&expected);
            let decoded = decode_c2s(&encoded).expect("decode typed tier-three command");
            assert_eq!(format!("{decoded:?}"), format!("{expected:?}"));
            assert!(!matches!(decoded, C2sMsg::Quit));
        }
    }

    #[test]
    fn guild_server_events_are_typed_round_trips() {
        use crate::models::{
            GuildMemberDeltaKind, GuildMemberView, GuildNoticeDeltaKind, GuildNoticeView,
            GuildOperation, GuildViewScope,
        };

        // Compiled map assets persist AnyS2c discriminators. Existing values
        // are a storage ABI; new guild events must stay append-only.
        assert_eq!(AnyS2c::S2cCreateCharResult.0, 59);
        assert_eq!(AnyS2c::S2cMapResource.0, 64);
        assert_eq!(AnyS2c::S2cPathResponse.0, 65);
        assert!(AnyS2c::S2cGuildMemberDelta.0 > AnyS2c::S2cAssistantConfigChanged.0);

        let messages = vec![
            S2cMsg::GuildInfo {
                revision: 10,
                scope: GuildViewScope::Own,
                name: "青云".into(),
                master: "掌门".into(),
                level: 3,
                exp: 4,
                fame: 5,
                money: 6,
                members: vec![GuildMemberView {
                    name: "掌门".into(),
                    rank: "帮主".into(),
                    title: "开山祖师".into(),
                    level: 90,
                    online: true,
                    contribution: 7,
                    online_client: crate::models::ClientKind::Web,
                }],
                notices: vec![GuildNoticeView {
                    id: 8,
                    author: "掌门".into(),
                    text: "今晚集合".into(),
                    created_at_unix_ms: 9,
                }],
            },
            S2cMsg::GuildMemberDelta {
                guild_name: "青云".into(),
                revision: 11,
                kind: GuildMemberDeltaKind::Upsert,
                member: Some(GuildMemberView {
                    name: "新人".into(),
                    rank: "帮众".into(),
                    title: String::new(),
                    level: 3,
                    online: true,
                    contribution: 0,
                    online_client: crate::models::ClientKind::Desktop,
                }),
                member_name: "新人".into(),
            },
            S2cMsg::GuildNoticeDelta {
                guild_name: "青云".into(),
                revision: 12,
                kind: GuildNoticeDeltaKind::Remove,
                notice: None,
                notice_id: 8,
            },
            S2cMsg::GuildInvitation {
                request_id: 13,
                guild_name: "青云".into(),
                inviter: "掌门".into(),
                expires_at_unix_ms: 14,
                guild_revision: 12,
            },
            S2cMsg::GuildApplication {
                request_id: 15,
                guild_name: "青云".into(),
                applicant: "新人".into(),
                applicant_level: 3,
                expires_at_unix_ms: 16,
            },
            S2cMsg::GuildCommandResult {
                client_request_id: 17,
                operation: GuildOperation::Donate,
                ok: true,
                reason: String::new(),
                guild_revision: 18,
            },
        ];

        for expected in messages {
            let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode typed guild event");
            assert_eq!(format!("{decoded:?}"), format!("{expected:?}"));
        }
    }

    #[test]
    fn task_screen_fade_transition_and_completion_are_typed_round_trips() {
        let expected = S2cMsg::ScreenFade {
            interaction_id: "interaction/fade/1".into(),
            fade_id: "fade/1".into(),
            sequence: u64::MAX.to_string(),
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task screen fade");
        assert!(matches!(
            decoded,
            S2cMsg::ScreenFade {
                ref interaction_id,
                ref fade_id,
                ref sequence,
                from_level: 32,
                target_level: 0,
                step_ms: 40,
                first_step_immediate: true,
                requires_completion: true,
            } if interaction_id == "interaction/fade/1"
                && fade_id == "fade/1"
                && sequence == &u64::MAX.to_string()
        ));

        let completion = C2sMsg::ScreenFadeComplete {
            interaction_id: "interaction/fade/1".into(),
            fade_id: "fade/1".into(),
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&completion)).expect("decode task screen fade completion"),
            C2sMsg::ScreenFadeComplete {
                ref interaction_id,
                ref fade_id,
            } if interaction_id == "interaction/fade/1" && fade_id == "fade/1"
        ));
    }

    #[test]
    fn source_movement_lifecycle_uses_typed_protocol_round_trips() {
        let run = decode_c2s(&encode_c2s(&C2sMsg::Run {
            x: 6_400,
            y: 8_400,
            dest_x: 6_592,
            dest_y: 8_464,
            speed: 5,
        }))
        .expect("decode typed run");
        assert!(matches!(
            run,
            C2sMsg::Run {
                x: 6_400,
                y: 8_400,
                dest_x: 6_592,
                dest_y: 8_464,
                speed: 5,
            }
        ));

        let checkpoint = decode_c2s(&encode_c2s(&C2sMsg::Move {
            dest_x: 6_464,
            dest_y: 8_432,
        }))
        .expect("decode typed position checkpoint");
        assert!(matches!(
            checkpoint,
            C2sMsg::Move {
                dest_x: 6_464,
                dest_y: 8_432,
            }
        ));

        let stand = decode_c2s(&encode_c2s(&C2sMsg::Stand {
            x: 6_464,
            y: 8_432,
            direction: 3,
            appearance_action: 0,
            contact_name: String::new(),
        }))
        .expect("decode typed stand");
        assert!(matches!(
            stand,
            C2sMsg::Stand {
                x: 6_464,
                y: 8_432,
                direction: 3,
                appearance_action: 0,
                ref contact_name,
            } if contact_name.is_empty()
        ));

        let sit = decode_c2s(&encode_c2s(&C2sMsg::Sit)).expect("decode typed sit");
        assert!(matches!(sit, C2sMsg::Sit));
    }

    #[test]
    fn store_batch_preserves_high_slots_and_rejects_oversized_vectors() {
        let picks = vec![(0, 42), (1999, u64::MAX)];
        let msg = C2sMsg::StoreBatch { deposit: false, picks: picks.clone() };
        let C2sMsg::StoreBatch { deposit, picks: decoded } = decode_c2s(&encode_c2s(&msg)).unwrap() else { panic!() };
        assert!(!deposit);
        assert_eq!(decoded, picks);
        for picks in [vec![], vec![(1, 1); 41]] {
            assert!(decode_c2s(&encode_c2s(&C2sMsg::StoreBatch { deposit: true, picks })).is_err());
        }
    }

    #[test]
    fn inventory_mutations_are_typed_round_trips() {
        let messages = [
            C2sMsg::Equip { bag_slot: 7 },
            C2sMsg::Unequip { equip_slot: 7 },
            C2sMsg::UseItem {
                container: ModelItemContainer::Quick,
                slot: 4,
            },
            C2sMsg::UseItemMany {
                container: ModelItemContainer::Bag,
                slot: 6,
                quantity: 25,
            },
            C2sMsg::MoveItem {
                from_container: ModelItemContainer::Bag,
                from_slot: 7,
                to_container: ModelItemContainer::Quick,
                to_slot: 4,
            },
            C2sMsg::SortBag,
            C2sMsg::SplitItem {
                from_slot: 7,
                quantity: 3,
                to_slot: 8,
            },
            C2sMsg::DropItem {
                discard_guard: 987,
                bag_slot: 8,
                quantity: 3,
            },
        ];
        for expected in messages {
            let decoded = decode_c2s(&encode_c2s(&expected)).expect("inventory C2S round trip");
            match (expected, decoded) {
                (C2sMsg::Equip { bag_slot: a }, C2sMsg::Equip { bag_slot: b }) => {
                    assert_eq!(a, b)
                }
                (C2sMsg::Unequip { equip_slot: a }, C2sMsg::Unequip { equip_slot: b }) => {
                    assert_eq!(a, b)
                }
                (
                    C2sMsg::UseItem {
                        container: a,
                        slot: b,
                    },
                    C2sMsg::UseItem {
                        container: c,
                        slot: d,
                    },
                ) => assert_eq!((a, b), (c, d)),
                (
                    C2sMsg::UseItemMany {
                        container: a,
                        slot: b,
                        quantity: c,
                    },
                    C2sMsg::UseItemMany {
                        container: d,
                        slot: e,
                        quantity: f,
                    },
                ) => assert_eq!((a, b, c), (d, e, f)),
                (
                    C2sMsg::MoveItem {
                        from_container: a,
                        from_slot: b,
                        to_container: c,
                        to_slot: d,
                    },
                    C2sMsg::MoveItem {
                        from_container: e,
                        from_slot: f,
                        to_container: g,
                        to_slot: h,
                    },
                ) => assert_eq!((a, b, c, d), (e, f, g, h)),
                (C2sMsg::SortBag, C2sMsg::SortBag) => {}
                (
                    C2sMsg::SplitItem {
                        from_slot: a,
                        quantity: b,
                        to_slot: c,
                    },
                    C2sMsg::SplitItem {
                        from_slot: d,
                        quantity: e,
                        to_slot: f,
                    },
                ) => assert_eq!((a, b, c), (d, e, f)),
                (
                    C2sMsg::DropItem {
                        bag_slot: a,
                        quantity: b,
                        discard_guard: e,
                    },
                    C2sMsg::DropItem {
                        bag_slot: c,
                        quantity: d,
                        discard_guard: f,
                    },
                ) => assert_eq!((a, b, e), (c, d, f)),
                pair => panic!("unexpected inventory round trip: {pair:?}"),
            }
        }
    }

    #[test]
    fn shop_and_currency_messages_are_typed_round_trips() {
        let requests = [
            C2sMsg::OpenShop {
                shop_id: "normal/杭州城/药铺".into(),
                npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
                cash_menu: false,
            },
            C2sMsg::OpenShop {
                shop_id: String::new(),
                npc_id: String::new(),
                cash_menu: true,
            },
            C2sMsg::BuyItem {
                shop_id: "normal/杭州城/药铺".into(),
                npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
                item_name: "跌打散".into(),
                quantity: 3,
            },
            C2sMsg::SellItem {
                shop_id: "normal/杭州城/药铺".into(),
                npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
                bag_slot: 7,
                quantity: 2,
            },
            C2sMsg::TransferStoreGold { amount: -125 },
            C2sMsg::DiscardGold { amount: 25 },
            C2sMsg::ItemService {
                service: ModelItemService::Identify,
                container: ModelItemContainer::Bag,
                slot: 7,
                all_items: false,
                shop_id: "normal/杭州城/药铺".into(),
                npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            },
            C2sMsg::ItemService {
                service: ModelItemService::Repair,
                container: ModelItemContainer::Unspecified,
                slot: 0,
                all_items: true,
                shop_id: "normal/杭州城/药铺".into(),
                npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            },
            C2sMsg::ItemCommand {
                discard_guard: 0,
                command: ModelItemCommand::Bind,
                container: ModelItemContainer::Bag,
                slot: 3,
                value: String::new(),
            },
            C2sMsg::ItemCommand {
                discard_guard: 0,
                command: ModelItemCommand::RenamePet,
                container: ModelItemContainer::Bag,
                slot: 4,
                value: "小灵".into(),
            },
            C2sMsg::ItemCommand {
                discard_guard: 0,
                command: ModelItemCommand::ReleasePet,
                container: ModelItemContainer::Cursor,
                slot: 0,
                value: String::new(),
            },
            C2sMsg::ItemCommand {
                discard_guard: 0,
                command: ModelItemCommand::Lock,
                container: ModelItemContainer::Unspecified,
                slot: 0,
                value: "secret".into(),
            },
            C2sMsg::ItemCommand {
                discard_guard: u64::MAX,
                command: ModelItemCommand::Destroy,
                container: ModelItemContainer::Bag,
                slot: 6,
                value: String::new(),
            },
            C2sMsg::Craft {
                discard_guard: u64::MAX,
                action: 20,
                recipe: String::new(),
                quantity: 1,
            },
            C2sMsg::CraftPrompt { action: 14 },
            C2sMsg::CraftPrompt { action: 15 },
        ];
        for expected in requests {
            let expected_json = serde_json::to_value(&expected).expect("serialize shop request");
            let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed shop request");
            assert_eq!(
                serde_json::to_value(decoded).expect("serialize decoded shop request"),
                expected_json,
            );
        }

        let list = S2cMsg::ShopList {
            shop_id: "normal/杭州城/药铺".into(),
            kind: ModelShopKind::Normal,
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            npc_name: "药铺郎中".into(),
            items: vec![ModelShopItemView {
                item_id: "item/db6f2c6210435fdd".into(),
                item_name: "跌打散".into(),
                unit_price: 10,
                currency: ModelShopCurrency::Gold,
                stock: -1,
                available: true,
                hud_x: 7,
                hud_y: 40,
                configured_quantity: 1,
                ..Default::default()
            }, ModelShopItemView {
                item_id: "item/3fcbea77a46ca601".into(),
                item_name: "灵风".into(),
                unit_price: 10_000,
                currency: ModelShopCurrency::ItemGold,
                stock: -1,
                available: true,
                hud_x: 7,
                hud_y: 80,
                configured_quantity: 1,
                item_class: 3,
                quality: 4,
                wu_xing: RustWuXing::Fire,
                bound: true,
                appearance_flags: 3_146_241,
                expires_at_day: 20_030,
            }],
        };
        let decoded = decode_s2c(&encode_s2c(&list)).expect("typed shop list");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded shop list"),
            serde_json::to_value(list).expect("serialize shop list"),
        );

        let result = S2cMsg::ShopResult {
            ok: true,
            reason: String::new(),
            shop_id: "normal/杭州城/药铺".into(),
            item_name: "跌打散".into(),
            quantity: 3,
            currency: ModelShopCurrency::Gold,
            unit_price: 10,
            total_price: 30,
            gold: 970,
            store_gold: 50,
            item_gold: 2_000,
        };
        let decoded = decode_s2c(&encode_s2c(&result)).expect("typed shop result");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded shop result"),
            serde_json::to_value(result).expect("serialize shop result"),
        );
    }

    #[test]
    fn attr_updates_preserve_complete_character_panel_snapshot() {
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::AttrUpdate {
            strength: 11,
            celerity: 12,
            body: 13,
            soul: 14,
            base_pts: 2,
            phys_atk: 101,
            magic_atk: 102,
            phys_def: 103,
            accuracy: 104,
            dodge: 105,
            life_max: 106,
            mana_max: 107,
            thew_max: 108,
            magic_def: 109,
            fight_pts: 110,
            live_pts: 111,
            numen: 112,
            pk: 2,
            fame: 113,
            honor: 19,
            rank: 7,
            flower: "青莲".into(),
            married: true,
            partner: "故友".into(),
            favor: 30_000,
            master: "师尊".into(),
            prentice: "门徒".into(),
            attack_wu_xing: RustWuXing::Fire,
            defend_wu_xing: RustWuXing::Water,
            fire_atk: 114,
            lightning_atk: 115,
            ice_atk: 116,
            poison_atk: 117,
            fire_def: 118,
            lightning_def: 119,
            ice_def: 120,
            poison_def: 121,
        }))
        .expect("typed attribute update");
        assert!(matches!(
            decoded,
            S2cMsg::AttrUpdate {
                phys_def: 103,
                magic_def: 109,
                fight_pts: 110,
                live_pts: 111,
                numen: 112,
                pk: 2,
                fame: 113,
                honor: 19,
                rank: 7,
                ref flower,
                married: true,
                ref partner,
                favor: 30_000,
                ref master,
                ref prentice,
                attack_wu_xing: RustWuXing::Fire,
                defend_wu_xing: RustWuXing::Water,
                fire_atk: 114,
                lightning_atk: 115,
                ice_atk: 116,
                poison_atk: 117,
                fire_def: 118,
                lightning_def: 119,
                ice_def: 120,
                poison_def: 121,
                ..
            } if flower == "青莲"
                && partner == "故友"
                && master == "师尊"
                && prentice == "门徒"
        ));
    }

    #[test]
    fn crafting_and_life_skill_messages_are_typed_round_trips() {
        let cast = C2sMsg::UseSkill {
            skill_id: "儒家/火系/014".into(),
            skill_name: "三昧真火".into(),
            target_type: 1,
            target_id: "entity/npc/source-id".into(),
            target_x: 6_432,
            target_y: 8_224,
            client_action_id: 42,
        };
        let decoded = decode_c2s(&encode_c2s(&cast)).expect("typed skill cast request");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded skill cast"),
            serde_json::to_value(cast).expect("serialize skill cast"),
        );

        let upgrade = C2sMsg::SkillCommand {
            kind: ModelSkillCommandKind::Upgrade,
            skill_id: "生活/制药".into(),
            slot: 0,
        };
        let decoded = decode_c2s(&encode_c2s(&upgrade)).expect("typed skill upgrade request");
        assert!(matches!(
            decoded,
            C2sMsg::SkillCommand {
                kind: ModelSkillCommandKind::Upgrade,
                ref skill_id,
                slot: 0,
            } if skill_id == "生活/制药"
        ));
        let assignment = C2sMsg::SkillCommand {
            kind: ModelSkillCommandKind::AssignQuick,
            skill_id: "儒家/火系/014".into(),
            slot: 9,
        };
        assert_eq!(
            serde_json::to_value(
                decode_c2s(&encode_c2s(&assignment)).expect("typed F10 assignment")
            )
            .expect("serialize decoded F10 assignment"),
            serde_json::to_value(assignment).expect("serialize F10 assignment"),
        );

        let assistant_learning = C2sMsg::SkillCommand {
            kind: ModelSkillCommandKind::AssistantLearning,
            skill_id: String::new(),
            slot: 3,
        };
        let decoded =
            decode_c2s(&encode_c2s(&assistant_learning)).expect("typed assistant learning request");
        assert!(matches!(
            decoded,
            C2sMsg::SkillCommand {
                kind: ModelSkillCommandKind::AssistantLearning,
                ref skill_id,
                slot: 3,
            } if skill_id.is_empty()
        ));

        let request = C2sMsg::Craft {
            discard_guard: 0,
            action: 0,
            recipe: "新手木冠".into(),
            quantity: 1,
        };
        let decoded = decode_c2s(&encode_c2s(&request)).expect("typed craft request");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded craft request"),
            serde_json::to_value(request).expect("serialize craft request"),
        );

        let result = S2cMsg::CraftResult {
            phase: ModelCraftPhase::Completed,
            ok: true,
            action: 7,
            operation: "制药".into(),
            recipe: "止血散".into(),
            output: "止血散".into(),
            quantity: 1,
            consumed: vec!["止血草×2".into()],
            reason: String::new(),
            delay_seconds: 0,
            gold: 99,
            numen: 12,
            skill_name: "制药".into(),
            skill_level: 3,
            skill_exp: 17,
            remaining: 0,
        };
        let decoded = decode_s2c(&encode_s2c(&result)).expect("typed craft result");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded craft result"),
            serde_json::to_value(result).expect("serialize craft result"),
        );

        let skills = S2cMsg::SkillList {
            skills: vec![ModelSkillEntry {
                skill_id: "生活/制药".into(),
                name: "制药".into(),
                level: 3,
                exp: 17,
                cooldown_ticks: 0,
            }],
            quick_skill_ids: vec![
                "生活/制药".into(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
        };
        let decoded = decode_s2c(&encode_s2c(&skills)).expect("typed life skill list");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded skill list"),
            serde_json::to_value(skills).expect("serialize skill list"),
        );
    }

    #[test]
    fn inventory_snapshot_preserves_holes_geometry_and_instance_fields() {
        let mut inv = ModelInventory::default();
        inv.bag[7] = Some(ModelItemSlot {
            name: "小还丹".into(),
            quantity: 9,
            kind: 11,
            bound: true,
            expires_at_day: 20_001,
            item_class: 3,
            quality: 4,
            cash_shop: true,
            wu_xing: RustWuXing::Earth,
            appearance_flags: 0x12_345,
            gem_count: 2,
            pet_name: "小灵".into(),
            pet_level: 3,
            pet_exp: 99,
            pet_life: 40,
            pet_faith: 150,
            ..ModelItemSlot::default()
        });
        inv.craft[31] = Some(ModelItemSlot {
            name: "止血草".into(),
            quantity: 2,
            ..ModelItemSlot::default()
        });
        inv.store[1999] = Some(ModelItemSlot {
            name: "仓库凭证".into(),
            quantity: 1,
            ..ModelItemSlot::default()
        });
        inv.trade[23] = Some(ModelItemSlot {
            name: "交易凭证".into(),
            quantity: 1,
            ..ModelItemSlot::default()
        });
        inv.cursor = Some(ModelItemSlot {
            name: "止血散".into(),
            quantity: 1,
            ..ModelItemSlot::default()
        });
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::Inventory {
            inv,
            gold: 12,
            store_gold: 34,
            item_gold: 56,
            cloth_appearance: 2,
            weapon_appearance: 7,
        }))
        .expect("typed inventory snapshot");
        let S2cMsg::Inventory {
            inv,
            gold,
            store_gold,
            item_gold,
            cloth_appearance,
            weapon_appearance,
        } = decoded
        else {
            panic!("unexpected inventory snapshot")
        };
        assert_eq!((cloth_appearance, weapon_appearance), (2, 7));
        assert_eq!(
            (
                inv.equip.len(),
                inv.bag.len(),
                inv.quick.len(),
                inv.craft.len(),
                inv.sale.len(),
                inv.store.len(),
                inv.trade.len(),
            ),
            (10, ModelInventory::BAG_SLOTS, 5, 32, 64, ModelInventory::STORE_SLOTS, 24)
        );
        assert!(inv.bag[6].is_none());
        assert_eq!(
            inv.craft[31]
                .as_ref()
                .map(|item| (item.name.as_str(), item.quantity)),
            Some(("止血草", 2)),
        );
        assert_eq!(
            inv.store[1999]
                .as_ref()
                .map(|item| (item.name.as_str(), item.quantity)),
            Some(("仓库凭证", 1)),
        );
        assert_eq!(
            inv.trade[23]
                .as_ref()
                .map(|item| (item.name.as_str(), item.quantity)),
            Some(("交易凭证", 1)),
        );
        assert_eq!(
            inv.cursor
                .as_ref()
                .map(|item| (item.name.as_str(), item.quantity)),
            Some(("止血散", 1)),
        );
        let item = inv.bag[7].as_ref().unwrap();
        assert_eq!(
            (
                item.name.as_str(),
                item.quantity,
                item.kind,
                item.bound,
                item.expires_at_day,
                item.item_class,
                item.quality,
                item.cash_shop,
            ),
            ("小还丹", 9, 11, true, 20_001, 3, 4, true),
        );
        assert_eq!((gold, store_gold, item_gold), (12, 34, 56));
        let item = inv.bag[7].as_ref().expect("inventory item");
        assert_eq!(item.wu_xing, RustWuXing::Earth);
        assert_eq!(item.appearance_flags, 0x12_345);
        assert_eq!((item.gem_count, item.pet_level), (2, 3));
        assert_eq!((item.pet_name.as_str(), item.pet_exp), ("小灵", 99));
        assert_eq!((item.pet_life, item.pet_faith), (40, 150));
    }

    #[test]
    fn direct_trade_commands_and_snapshots_use_typed_round_trips() {
        let command = C2sMsg::TradeCommand {
            command: ModelTradeCommand::AddItem,
            target_id: "entity/player/partner".into(),
            partner_name: "partner".into(),
            bag_slot: 17,
            offer_slot: 23,
            gold: 88_888,
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&command)).expect("decode direct-trade command"),
            C2sMsg::TradeCommand {
                command: ModelTradeCommand::AddItem,
                ref target_id,
                ref partner_name,
                bag_slot: 17,
                offer_slot: 23,
                gold: 88_888,
            } if target_id == "entity/player/partner" && partner_name == "partner"
        ));

        let snapshot = S2cMsg::TradeState {
            active: true,
            completed: false,
            session_id: "trade/test".into(),
            partner_name: "partner".into(),
            self_items: vec![ModelTradeOfferItem {
                slot: 3,
                item: ModelItemSlot {
                    name: "小还丹".into(),
                    quantity: 5,
                    ..ModelItemSlot::default()
                },
            }],
            partner_items: Vec::new(),
            self_gold: 88,
            partner_gold: 99,
            self_locked: true,
            partner_locked: false,
            self_confirmed: false,
            partner_confirmed: false,
            reason: String::new(),
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&snapshot)).expect("decode direct-trade snapshot"),
            S2cMsg::TradeState {
                active: true,
                completed: false,
                ref session_id,
                ref partner_name,
                ref self_items,
                self_gold: 88,
                partner_gold: 99,
                self_locked: true,
                partner_locked: false,
                ..
            } if session_id == "trade/test"
                && partner_name == "partner"
                && self_items.len() == 1
                && self_items[0].slot == 3
                && self_items[0].item.name == "小还丹"
                && self_items[0].item.quantity == 5
        ));

        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::TradeInvitation {
                requester_id: "entity/player/requester".into(),
                requester_name: "requester".into(),
            }))
            .expect("decode direct-trade invitation"),
            S2cMsg::TradeInvitation {
                ref requester_id,
                ref requester_name,
            } if requester_id == "entity/player/requester" && requester_name == "requester"
        ));
    }

    #[test]
    fn team_invitation_capability_round_trips_open_and_close() {
        for (leader, active) in [("队长甲", true), ("队长甲", false)] {
            let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamInvitation {
                leader: leader.into(),
                active,
            }))
            .expect("decode typed team invitation");
            assert!(matches!(
                decoded,
                S2cMsg::TeamInvitation {
                    leader: decoded_leader,
                    active: decoded_active,
                } if decoded_leader == leader && decoded_active == active
            ));
        }
    }

    #[test]
    fn team_application_capability_round_trips_open_and_close() {
        // Arrange / Act / Assert
        for active in [true, false] {
            let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamApplication {
                applicant: "申请人甲".into(),
                active,
            }))
            .expect("decode typed team application");
            assert!(matches!(
                decoded,
                S2cMsg::TeamApplication {
                    applicant,
                    active: decoded_active,
                } if applicant == "申请人甲" && decoded_active == active
            ));
        }
    }

    #[test]
    fn friend_invitation_and_decision_round_trip() {
        for active in [true, false] {
            let decoded = decode_s2c(&encode_s2c(&S2cMsg::FriendInvitation {
                requester: "好友甲".into(),
                active,
            }))
            .expect("decode typed friend invitation");
            assert!(matches!(
                decoded,
                S2cMsg::FriendInvitation { requester, active: decoded_active }
                    if requester == "好友甲" && decoded_active == active
            ));
        }
        let decoded = decode_c2s(&encode_c2s(&C2sMsg::FriendDecision {
            requester: "好友甲".into(),
            accept: true,
        }))
        .expect("decode typed friend decision");
        assert!(matches!(
            decoded,
            C2sMsg::FriendDecision { requester, accept: true } if requester == "好友甲"
        ));

        let decoded = decode_c2s(&encode_c2s(&C2sMsg::FriendRelationSet {
            name: "仇敌乙".into(),
            kind: crate::models::FriendRelationKind::Enemy,
            present: true,
        }))
        .expect("decode typed enemy mutation");
        assert!(matches!(
            decoded,
            C2sMsg::FriendRelationSet {
                name,
                kind: crate::models::FriendRelationKind::Enemy,
                present: true,
            } if name == "仇敌乙"
        ));

        let decoded = decode_s2c(&encode_s2c(&S2cMsg::FriendRelations {
            enemies: vec!["仇敌乙".into()],
            blocked: vec!["屏蔽丙".into()],
        }))
        .expect("decode typed relationship projection");
        assert!(matches!(
            decoded,
            S2cMsg::FriendRelations { enemies, blocked }
                if enemies == ["仇敌乙"] && blocked == ["屏蔽丙"]
        ));
    }

    #[test]
    fn active_mount_state_uses_typed_protocol_round_trips() {
        let request = decode_c2s(&encode_c2s(&C2sMsg::SetMount { mounted: true }))
            .expect("decode typed mount request");
        assert!(matches!(request, C2sMsg::SetMount { mounted: true }));

        let update = decode_s2c(&encode_s2c(&S2cMsg::StateUpdate {
            life: 55,
            life_max: 55,
            mana: 30,
            mana_max: 30,
            thew: 40,
            thew_max: 40,
            dander: 0,
            dander_max: 80,
            level: 1,
            exp: 0,
            speed: 5,
            mounted: true,
            mount_id: 1,
            dead: false,
            item_locked: true,
            on_sale: true,
            sale_ad: "物美价廉".into(),
            asc_class: ModelAscClass::Third,
            asc_path: ModelAscPath::Demon,
            profession: crate::models::Profession::Scholar,
            recover_life: 500_000,
            recover_thew: 400_000,
            recover_mana: 300_000,
            recover_dander: 200_000,
            status_effects: vec![ModelActiveStatusEffect {
                kind: crate::models::StatusEffectKind::SelfSkill,
                effect_id: "释家/密宗/001".into(),
                level: 3,
                remaining_seconds: 42,
                hint: vec!["金刚护体".into(), "等级 3/10".into()],
            }],
            control: crate::models::ControlTimers {
                speed_seconds: 7,
                fixup_seconds: 3,
                faint_seconds: 2,
                hide_seconds: 12,
                find_hide_seconds: 9,
                immunity_seconds: 5,
                speed_change: -1,
            },
        }))
        .expect("decode typed mounted state update");
        assert!(matches!(
            update,
            S2cMsg::StateUpdate {
                mounted: true,
                mount_id: 1,
                speed: 5,
                item_locked: true,
                on_sale: true,
                asc_class: ModelAscClass::Third,
                asc_path: ModelAscPath::Demon,
                profession: crate::models::Profession::Scholar,
                recover_life: 500_000,
                recover_thew: 400_000,
                recover_mana: 300_000,
                recover_dander: 200_000,
                dander_max: 80,
                control: crate::models::ControlTimers {
                    speed_seconds: 7,
                    fixup_seconds: 3,
                    faint_seconds: 2,
                    hide_seconds: 12,
                    find_hide_seconds: 9,
                    immunity_seconds: 5,
                    speed_change: -1,
                },
                ref status_effects,
                ref sale_ad,
                ..
            } if sale_ad == "物美价廉"
                && status_effects == &[ModelActiveStatusEffect {
                    kind: crate::models::StatusEffectKind::SelfSkill,
                    effect_id: "释家/密宗/001".into(),
                    level: 3,
                    remaining_seconds: 42,
                    hint: vec!["金刚护体".into(), "等级 3/10".into()],
                }]
        ));

        let revive = decode_c2s(&encode_c2s(&C2sMsg::Revive { method: 4 }))
            .expect("decode typed revival request");
        assert!(matches!(revive, C2sMsg::Revive { method: 4 }));

        let dead = decode_s2c(&encode_s2c(&S2cMsg::StateUpdate {
            life: 0,
            life_max: 55,
            mana: 30,
            mana_max: 30,
            thew: 40,
            thew_max: 40,
            dander: 17,
            dander_max: 80,
            level: 1,
            exp: 0,
            speed: 4,
            mounted: false,
            mount_id: 0,
            dead: true,
            item_locked: false,
            on_sale: false,
            sale_ad: String::new(),
            asc_class: ModelAscClass::Mortal,
            asc_path: ModelAscPath::None,
            profession: crate::models::Profession::Buddhist,
            recover_life: 0,
            recover_thew: 0,
            recover_mana: 0,
            recover_dander: 0,
            status_effects: Vec::new(),
            control: Default::default(),
        }))
        .expect("decode typed death state");
        assert!(matches!(dead, S2cMsg::StateUpdate { dead: true, .. }));

        let pk_mode = decode_c2s(&encode_c2s(&C2sMsg::SetPkMode { mode: 2 }))
            .expect("decode typed PK-mode request");
        assert!(matches!(pk_mode, C2sMsg::SetPkMode { mode: 2 }));
    }

    #[test]
    fn portal_decode_discards_legacy_destination_and_fare_is_typed() {
        let mut fbb = FlatBufferBuilder::with_capacity(128);
        let portal_id = fbb.create_string("portal/region/source-backed");
        let forged_map = fbb.create_string("伪造地图");
        let portal = C2sUsePortal::create(
            &mut fbb,
            &C2sUsePortalArgs {
                portal_id: Some(portal_id),
                dest_map: Some(forged_map),
                dest_x: u16::MAX,
                dest_y: u16::MAX,
            },
        );
        let wrapper = C2sWrapper::create(
            &mut fbb,
            &C2sWrapperArgs {
                msg_type: AnyC2s::C2sUsePortal,
                msg: Some(portal.as_union_value()),
            },
        );
        fbb.finish_size_prefixed(wrapper, None);
        assert!(matches!(
            decode_c2s(fbb.finished_data()).expect("decode forged legacy portal frame"),
            C2sMsg::UsePortal { ref portal_id }
                if portal_id == "portal/region/source-backed"
        ));

        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::GoldUpdate {
                gold: 67,
                store_gold: 9,
            }))
            .expect("decode typed portal fare"),
            S2cMsg::GoldUpdate {
                gold: 67,
                store_gold: 9,
            }
        ));
    }

    #[test]
    fn pk_honor_and_fame_update_is_a_typed_round_trip() {
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::PkUpdate {
                pk: 2,
                honor: 30,
                fame: 7,
                feud_lock_remaining_ms: 86_400_000,
                is_red: true,
            }))
            .expect("decode typed PK update"),
            S2cMsg::PkUpdate {
                pk: 2,
                honor: 30,
                fame: 7,
                feud_lock_remaining_ms: 86_400_000,
                is_red: true,
            }
        ));
    }

    #[test]
    fn top_ten_request_and_rows_are_typed_round_trips() {
        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::TopTenRequest { category: 4 }))
                .expect("decode top-ten request"),
            C2sMsg::TopTenRequest { category: 4 }
        ));
        let rows = vec![crate::models::TopTenRow {
            item0: "侠客甲".into(),
            item1: "男".into(),
            item2: "释家".into(),
            item3: "88".into(),
        }];
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::TopTen {
                category: 0,
                rows: rows.clone(),
            }))
            .expect("decode top-ten rows"),
            S2cMsg::TopTen { category: 0, rows: decoded_rows }
                if decoded_rows == rows
        ));
    }

    #[test]
    fn movement_v2_messages_are_typed_round_trips() {
        let command = ModelMoveCommand {
            client_move_seq: 7,
            client_time_ms: 123_456,
            map_id: "杭州城".into(),
            kind: ModelMoveCommandKind::Checkpoint,
            input: ModelMoveInputKind::ClickToMove,
            from: ModelMovePoint { x: 100, y: 200 },
            to: ModelMovePoint { x: 300, y: 400 },
            speed: 27,
            direction: 9,
            mounted: true,
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::MoveCommand {
                command: command.clone(),
            }))
            .expect("decode movement v2 command"),
            C2sMsg::MoveCommand { command: decoded }
                if decoded == ModelMoveCommand { direction: 9, ..command.clone() }
        ));

        let ack = ModelMoveAck {
            acked_client_move_seq: 7,
            server_move_seq: 99,
            server_time_ms: 123_999,
            map_id: "杭州城".into(),
            kind: ModelMoveAckKind::Correction,
            reason: ModelMoveRejectReason::SpeedLimit,
            position: ModelMovePoint { x: 301, y: 401 },
            direction: 3,
            speed: 25,
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::MoveAck { ack: ack.clone() }))
                .expect("decode movement v2 ack"),
            S2cMsg::MoveAck { ack: decoded } if decoded == ack
        ));

        let movement = ModelEntityMovement {
            entity_id: "player.2".into(),
            map_id: "杭州城".into(),
            server_move_seq: 100,
            server_time_ms: 124_000,
            kind: ModelEntityMoveKind::Stop,
            from: ModelMovePoint { x: 10, y: 20 },
            to: ModelMovePoint { x: 30, y: 40 },
            speed: 26,
            direction: 4,
            mounted: false,
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::EntityMovement {
                movement: movement.clone(),
            }))
            .expect("decode movement v2 entity replication"),
            S2cMsg::EntityMovement { movement: decoded } if decoded == movement
        ));

        let plan = crate::models::ActorMotionPlan {
            movement_id: 101,
            actor_id: "player.2".into(),
            map_id: "杭州城".into(),
            server_started_at_ms: 124_100,
            from: ModelMovePoint { x: 30, y: 40 },
            waypoints: vec![
                ModelMovePoint { x: 50, y: 60 },
                ModelMovePoint { x: 70, y: 80 },
            ],
            speed: 26,
            direction: 5,
            mounted: false,
            source: crate::models::MotionPlanSource::Assistant,
            run_id: 12,
            assistant_runtime_revision: 4,
            requested_destination: Some(ModelMovePoint { x: 99, y: 123 }),
        };
        assert_ne!(plan.requested_destination, plan.waypoints.last().copied());
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::ActorMotionPlan { plan: plan.clone() }))
                .expect("decode assistant motion plan"),
            S2cMsg::ActorMotionPlan { plan: decoded } if decoded == plan
        ));
        let older_plan = crate::models::ActorMotionPlan {
            requested_destination: None,
            ..plan
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::ActorMotionPlan {
                plan: older_plan.clone(),
            }))
            .expect("decode plan without appended destination"),
            S2cMsg::ActorMotionPlan { plan: decoded } if decoded == older_plan
        ));

        let reaffirmed = crate::models::ActorRunReaffirmed {
            movement_id: 101,
            reaffirm_seq: 2,
            actor_id: "player.2".into(),
            map_id: "杭州城".into(),
            server_time_ms: 124_250,
            position: ModelMovePoint { x: 40, y: 50 },
            destination: ModelMovePoint { x: 99, y: 123 },
            speed: 26,
            run_id: 12,
            assistant_runtime_revision: 4,
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&S2cMsg::ActorRunReaffirmed {
                reaffirmed: reaffirmed.clone(),
            }))
            .expect("decode assistant Run reaffirmation"),
            S2cMsg::ActorRunReaffirmed { reaffirmed: decoded } if decoded == reaffirmed
        ));

        let stopped = S2cMsg::ActorMotionStopped {
            movement_id: 101,
            actor_id: "player.2".into(),
            map_id: "杭州城".into(),
            server_time_ms: 124_500,
            position: ModelMovePoint { x: 70, y: 80 },
            direction: 5,
            reason: crate::models::MotionStopReason::Arrived,
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&stopped)).expect("decode assistant motion stop"),
            S2cMsg::ActorMotionStopped {
                movement_id: 101,
                ref actor_id,
                ref map_id,
                server_time_ms: 124_500,
                position: ModelMovePoint { x: 70, y: 80 },
                direction: 5,
                reason: crate::models::MotionStopReason::Arrived,
            } if actor_id == "player.2" && map_id == "杭州城"
        ));
    }

    #[test]
    fn assistant_exchange_phase_round_trips_as_an_active_state() {
        use crate::models::{AssistantRuntimePhase, AssistantRuntimeStopReason};

        // Arrange: phase 12 is append-only so earlier wire values stay stable.
        let active_exchange = S2cMsg::AssistantStateChanged {
            run_id: 41,
            runtime_revision: 4,
            config_revision: 1,
            phase: AssistantRuntimePhase::Exchanging,
            reason: AssistantRuntimeStopReason::None,
            target_entity_id: String::new(),
            current_skill_id: String::new(),
            changed_at_server_ms: 1_000_000,
            run_checkbox_checked: false,
        };

        // Act
        let decoded = decode_s2c(&encode_s2c(&active_exchange)).expect("typed exchange state");

        // Assert
        assert!(matches!(
            decoded,
            S2cMsg::AssistantStateChanged {
                run_id: 41,
                runtime_revision: 4,
                phase: AssistantRuntimePhase::Exchanging,
                reason: AssistantRuntimeStopReason::None,
                run_checkbox_checked: false,
                ..
            }
        ));
    }

    #[test]
    fn assistant_control_and_snapshot_messages_are_typed_round_trips() {
        use crate::models::{
            AssistantAmount, AssistantControlResultKind, AssistantExchangeKind,
            AssistantRuntimePhase, AssistantRuntimeStopReason, AssistantStatistics,
            StoredAssistantActivityConfig, StoredAssistantActivityKind, StoredAssistantBossPolicy,
            StoredAssistantConfig, StoredAssistantTargetFilter, StoredAssistantTargetPreference,
            ASSISTANT_CONFIG_SCHEMA_VERSION,
        };

        let config = StoredAssistantConfig {
            medicine: Default::default(),
            meditation: Default::default(),
            escape: Default::default(),
            auto_mount: false,
            chat: Default::default(),
            auto_team: false,
            auto_repair: false,
            auto_identify: false,
            auto_open_package: false,
            efficiency: Default::default(),
            // Non-default value proves the display flag survives the round trip.
            show_life: false,
            auto_capture: true,
            activities: vec![StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Combat,
                enabled: true,
                filter: StoredAssistantTargetFilter {
                    include_exact_names: vec!["武夷山强盗".into()],
                    excluded_monster_grades: vec![crate::models::MonsterGrade::Gold],
                    boss_policy: StoredAssistantBossPolicy::ExcludeBosses,
                    preferences: vec![StoredAssistantTargetPreference {
                        exact_name: "武夷山强盗".into(),
                        priority: 1,
                        ..Default::default()
                    }],
                    ..StoredAssistantTargetFilter::default()
                },
            }],
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
        };

        let update = C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 2,
            expected_config_revision: 3,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: config.clone(),
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&update)).expect("typed assistant config C2S"),
            C2sMsg::AssistantUpdateConfig {
                client_request_id: 1,
                run_id: 0,
                expected_runtime_revision: 2,
                expected_config_revision: 3,
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                config: decoded,
            } if decoded == config
        ));
        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::AssistantStart {
                client_request_id: 2,
                expected_runtime_revision: 2,
                expected_config_revision: 4,
            }))
            .expect("typed assistant start C2S"),
            C2sMsg::AssistantStart {
                client_request_id: 2,
                expected_runtime_revision: 2,
                expected_config_revision: 4,
            }
        ));
        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::AssistantStop {
                client_request_id: 3,
                run_id: 9,
                expected_runtime_revision: 5,
            }))
            .expect("typed assistant stop C2S"),
            C2sMsg::AssistantStop {
                client_request_id: 3,
                run_id: 9,
                expected_runtime_revision: 5,
            }
        ));

        assert!(matches!(
            decode_c2s(&encode_c2s(&C2sMsg::AssistantSnapshotRequest {
                client_request_id: 42,
            }))
            .expect("typed assistant snapshot request C2S"),
            C2sMsg::AssistantSnapshotRequest {
                client_request_id: 42,
            }
        ));

        let exchange = C2sMsg::AssistantExchange {
            kind: AssistantExchangeKind::DemonSoul,
            running: true,
        };
        assert!(matches!(
            decode_c2s(&encode_c2s(&exchange)).expect("typed assistant exchange C2S"),
            C2sMsg::AssistantExchange {
                kind: AssistantExchangeKind::DemonSoul,
                running: true,
            }
        ));

        // This is the exact size-prefixed frame emitted by the release WASM
        // client in the real-Chrome exchange regression.  Keeping the browser
        // bytes here catches client/server generated-union drift, which a
        // same-crate round trip cannot detect.
        let browser_frame = [
            40, 0, 0, 0, 12, 0, 0, 0, 8, 0, 12, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 92, 12, 0, 0,
            0, 8, 0, 8, 0, 6, 0, 7, 0, 8, 0, 0, 0, 0, 0, 1, 1,
        ];
        assert!(matches!(
            decode_c2s(&browser_frame).expect("release WASM assistant exchange C2S"),
            C2sMsg::AssistantExchange {
                kind: AssistantExchangeKind::DemonSoul,
                running: true,
            }
        ));

        let snapshot = S2cMsg::AssistantSnapshot {
            run_id: 9,
            runtime_revision: 5,
            config_revision: 4,
            phase: AssistantRuntimePhase::AwaitingAction,
            reason: AssistantRuntimeStopReason::None,
            target_entity_id: "npc.42".into(),
            current_skill_id: "skill.fire".into(),
            started_at_server_ms: 1_000,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config: config.clone(),
            statistics: AssistantStatistics {
                sequence: 7,
                running_ms: 8_000,
                combat_ms: 6_000,
                kills: 2,
                experience: 300,
                currencies: vec![AssistantAmount {
                    stable_id: "gold".into(),
                    amount: 12,
                }],
                ..AssistantStatistics::default()
            },
            run_checkbox_checked: true,
        };
        assert!(matches!(
            decode_s2c(&encode_s2c(&snapshot)).expect("typed assistant snapshot"),
            S2cMsg::AssistantSnapshot {
                run_id: 9,
                runtime_revision: 5,
                config_revision: 4,
                phase: AssistantRuntimePhase::AwaitingAction,
                target_entity_id,
                current_skill_id,
                validated_config,
                statistics,
                run_checkbox_checked: true,
                ..
            } if target_entity_id == "npc.42"
                && current_skill_id == "skill.fire"
                && validated_config == config
                && statistics.kills == 2
                && statistics.currencies == vec![AssistantAmount {
                    stable_id: "gold".into(),
                    amount: 12,
                }]
        ));

        let events = [
            S2cMsg::AssistantStateChanged {
                run_id: 9,
                runtime_revision: 6,
                config_revision: 4,
                phase: AssistantRuntimePhase::Idle,
                reason: AssistantRuntimeStopReason::ManualOverride,
                target_entity_id: String::new(),
                current_skill_id: String::new(),
                changed_at_server_ms: 2_000,
                run_checkbox_checked: false,
            },
            S2cMsg::AssistantControlResult {
                client_request_id: 3,
                run_id: 9,
                runtime_revision: 6,
                config_revision: 4,
                kind: AssistantControlResultKind::Accepted,
                reason: String::new(),
            },
            S2cMsg::AssistantConfigChanged {
                config_revision: 4,
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                validated_config: config.clone(),
                changed_at_server_ms: 3_000,
            },
        ];
        assert!(matches!(
            decode_s2c(&encode_s2c(&events[0])).expect("typed assistant state S2C"),
            S2cMsg::AssistantStateChanged {
                runtime_revision: 6,
                reason: AssistantRuntimeStopReason::ManualOverride,
                ..
            }
        ));
        assert!(matches!(
            decode_s2c(&encode_s2c(&events[1])).expect("typed assistant result S2C"),
            S2cMsg::AssistantControlResult {
                client_request_id: 3,
                kind: AssistantControlResultKind::Accepted,
                ..
            }
        ));
        assert!(matches!(
            decode_s2c(&encode_s2c(&events[2])).expect("typed assistant config S2C"),
            S2cMsg::AssistantConfigChanged {
                config_revision: 4,
                validated_config,
                ..
            } if validated_config == config
        ));
    }

    #[test]
    fn diagnostic_log_request_roundtrips_over_flatbuffers() {
        let msg = S2cMsg::DiagnosticLogRequest {
            request_id: "diag-1700000000000-abcdef".into(),
            upload_url: "https://diag.example.com/v1/diag-log".into(),
            token: "0123456789abcdef".repeat(4),
            expires_unix_ms: 1_700_000_600_000,
            max_bytes: 512 * 1024,
            include: "game,launcher".into(),
        };
        let bytes = encode_s2c(&msg);
        assert!(matches!(
            decode_s2c(&bytes).expect("decode diag log request"),
            S2cMsg::DiagnosticLogRequest {
                request_id,
                upload_url,
                token,
                expires_unix_ms: 1_700_000_600_000,
                max_bytes: 524_288,
                include,
            } if request_id == "diag-1700000000000-abcdef"
                && upload_url == "https://diag.example.com/v1/diag-log"
                && token == "0123456789abcdef".repeat(4)
                && include == "game,launcher"
        ));
    }
}
