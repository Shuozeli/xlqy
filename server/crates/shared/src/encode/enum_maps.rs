//! Enum and primitive wire-mapping helpers shared across encode/decode submodules.

use anyhow::{bail, Result};
use flatbuffers::{FlatBufferBuilder, WIPOffset};

pub(super) use crate::models::{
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
pub(super) use crate::proto::wrapper::xlqy3::proto as assistant_gen;
pub(super) use crate::proto::wrapper::xlqy3::proto::SystemKind;
pub(super) use crate::wu_xing::WuXing as RustWuXing;
#[allow(unused_imports)]
pub(super) use crate::proto::wrapper::xlqy3::proto::*;
#[allow(unused_imports)]
pub(super) use crate::proto::wrapper::xlqy3::proto::{
    ActionKind as GenActionKind,
    ActionResult as GenActionResult,
    ActiveStatusEffect as GenActiveStatusEffect,
    ActiveStatusEffectArgs as GenActiveStatusEffectArgs,
    AscensionClass as GenAscensionClass,
    BossKind as GenBossKind,
    CraftPhase as GenCraftPhase,
    DialogueNodeKind as GenDialogueNodeKind,
    DialoguePortraitKind as GenDialoguePortraitKind,
    DialogueResponseKind as GenDialogueResponseKind,
    EntityInteraction as GenEntityInteraction,
    EntityKind as GenEntityKind,
    EntityMoveKind as GenEntityMoveKind,
    EntityState as GenEntityState,
    FriendRelationKind as GenFriendRelationKind,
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
    MoveRejectReason as GenMoveRejectReason,
    NpcView as GenNpcView,
    QuestionCommandKind as GenQuestionCommandKind,
    ShopCurrency as GenShopCurrency,
    ShopKind as GenShopKind,
    SkillCommandKind as GenSkillCommandKind,
    SkillEntry as GenSkillEntry,
    SkillEntryArgs as GenSkillEntryArgs,
    SkillPresentationKind as GenSkillPresentationKind,
    TaskCommandKind as GenTaskCommandKind,
    TaskLifecycleStatus as GenTaskLifecycleStatus,
    TaskObjectiveKind as GenTaskObjectiveKind,
    TaskPanelKind as GenTaskPanelKind,
    TeamControlKind as GenTeamControlKind,
    TeamInspection as GenTeamInspection,
    TeamInspectionKind as GenTeamInspectionKind,
    TradeCommand as GenTradeCommand,
    VendingCommand as GenVendingCommand,
    VendingListing as GenVendingListing,
    VendingListingArgs as GenVendingListingArgs,
    VendingWord as GenVendingWord,
    VendingWordArgs as GenVendingWordArgs,
    WuXing as GenWuXing,
    CharBrief as WrapperCharBrief,
    FloorItemView as WrapperFloorItemView,
    Inventory as WrapperInventory,
    ItemSlot as WrapperItemSlot,
    NpcView as WrapperNpcView,
    TaskVar as WrapperTaskVar,
    TeamInspection as WrapperTeamInspection,
};

pub(super) fn wu_xing_to_gen(e: &RustWuXing) -> GenWuXing {
    GenWuXing(*e as u8)
}

pub(super) fn gender_to_gen(gender: ModelGender) -> Gender {
    Gender(match gender {
        ModelGender::Male => 1,
        ModelGender::Female => 2,
    })
}

pub(super) fn gen_guild_decision(value: ModelGuildDecision) -> assistant_gen::GuildDecision {
    match value {
        ModelGuildDecision::Reject => assistant_gen::GuildDecision::Reject,
        ModelGuildDecision::Accept => assistant_gen::GuildDecision::Accept,
    }
}

pub(super) fn model_guild_decision(value: assistant_gen::GuildDecision) -> Result<ModelGuildDecision> {
    match value {
        assistant_gen::GuildDecision::Reject => Ok(ModelGuildDecision::Reject),
        assistant_gen::GuildDecision::Accept => Ok(ModelGuildDecision::Accept),
        _ => bail!("unknown guild decision {}", value.0),
    }
}

pub(super) fn gen_guild_view_scope(value: ModelGuildViewScope) -> assistant_gen::GuildViewScope {
    match value {
        ModelGuildViewScope::Own => assistant_gen::GuildViewScope::Own,
        ModelGuildViewScope::Other => assistant_gen::GuildViewScope::Other,
    }
}

pub(super) fn model_guild_view_scope(value: assistant_gen::GuildViewScope) -> Result<ModelGuildViewScope> {
    match value {
        assistant_gen::GuildViewScope::Own => Ok(ModelGuildViewScope::Own),
        assistant_gen::GuildViewScope::Other => Ok(ModelGuildViewScope::Other),
        _ => bail!("unknown guild view scope {}", value.0),
    }
}

pub(super) fn gen_guild_operation(value: ModelGuildOperation) -> assistant_gen::GuildOperation {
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

pub(super) fn model_guild_operation(value: assistant_gen::GuildOperation) -> Result<ModelGuildOperation> {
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

pub(super) fn gen_guild_member_delta_kind(
    value: ModelGuildMemberDeltaKind,
) -> assistant_gen::GuildMemberDeltaKind {
    match value {
        ModelGuildMemberDeltaKind::Upsert => assistant_gen::GuildMemberDeltaKind::Upsert,
        ModelGuildMemberDeltaKind::Remove => assistant_gen::GuildMemberDeltaKind::Remove,
    }
}

pub(super) fn model_guild_member_delta_kind(
    value: assistant_gen::GuildMemberDeltaKind,
) -> Result<ModelGuildMemberDeltaKind> {
    match value {
        assistant_gen::GuildMemberDeltaKind::Upsert => Ok(ModelGuildMemberDeltaKind::Upsert),
        assistant_gen::GuildMemberDeltaKind::Remove => Ok(ModelGuildMemberDeltaKind::Remove),
        _ => bail!("unknown guild member delta kind {}", value.0),
    }
}

pub(super) fn gen_guild_notice_delta_kind(
    value: ModelGuildNoticeDeltaKind,
) -> assistant_gen::GuildNoticeDeltaKind {
    match value {
        ModelGuildNoticeDeltaKind::Upsert => assistant_gen::GuildNoticeDeltaKind::Upsert,
        ModelGuildNoticeDeltaKind::Remove => assistant_gen::GuildNoticeDeltaKind::Remove,
    }
}

pub(super) fn model_guild_notice_delta_kind(
    value: assistant_gen::GuildNoticeDeltaKind,
) -> Result<ModelGuildNoticeDeltaKind> {
    match value {
        assistant_gen::GuildNoticeDeltaKind::Upsert => Ok(ModelGuildNoticeDeltaKind::Upsert),
        assistant_gen::GuildNoticeDeltaKind::Remove => Ok(ModelGuildNoticeDeltaKind::Remove),
        _ => bail!("unknown guild notice delta kind {}", value.0),
    }
}

pub(super) fn move_command_kind_to_gen(kind: ModelMoveCommandKind) -> GenMoveCommandKind {
    match kind {
        ModelMoveCommandKind::Start => GenMoveCommandKind::Start,
        ModelMoveCommandKind::Checkpoint => GenMoveCommandKind::Checkpoint,
        ModelMoveCommandKind::Stop => GenMoveCommandKind::Stop,
        ModelMoveCommandKind::Cancel => GenMoveCommandKind::Cancel,
        ModelMoveCommandKind::TeleportRequest => GenMoveCommandKind::TeleportRequest,
    }
}

pub(super) fn move_input_kind_to_gen(kind: ModelMoveInputKind) -> GenMoveInputKind {
    match kind {
        ModelMoveInputKind::Unknown => GenMoveInputKind::Unknown,
        ModelMoveInputKind::ClickToMove => GenMoveInputKind::ClickToMove,
        ModelMoveInputKind::Keyboard => GenMoveInputKind::Keyboard,
        ModelMoveInputKind::AutoPath => GenMoveInputKind::AutoPath,
        ModelMoveInputKind::Scripted => GenMoveInputKind::Scripted,
    }
}

pub(super) fn move_ack_kind_to_gen(kind: ModelMoveAckKind) -> GenMoveAckKind {
    match kind {
        ModelMoveAckKind::Ack => GenMoveAckKind::Ack,
        ModelMoveAckKind::Stale => GenMoveAckKind::Stale,
        ModelMoveAckKind::Correction => GenMoveAckKind::Correction,
        ModelMoveAckKind::Resync => GenMoveAckKind::Resync,
        ModelMoveAckKind::Rejected => GenMoveAckKind::Rejected,
    }
}

pub(super) fn move_reject_reason_to_gen(reason: ModelMoveRejectReason) -> GenMoveRejectReason {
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

pub(super) fn entity_move_kind_to_gen(kind: ModelEntityMoveKind) -> GenEntityMoveKind {
    match kind {
        ModelEntityMoveKind::Start => GenEntityMoveKind::Start,
        ModelEntityMoveKind::Checkpoint => GenEntityMoveKind::Checkpoint,
        ModelEntityMoveKind::Stop => GenEntityMoveKind::Stop,
        ModelEntityMoveKind::Teleport => GenEntityMoveKind::Teleport,
        ModelEntityMoveKind::Despawn => GenEntityMoveKind::Despawn,
    }
}

pub(super) fn motion_plan_source_to_gen(
    source: crate::models::MotionPlanSource,
) -> assistant_gen::MotionPlanSource {
    match source {
        crate::models::MotionPlanSource::Manual => assistant_gen::MotionPlanSource::Manual,
        crate::models::MotionPlanSource::Assistant => assistant_gen::MotionPlanSource::Assistant,
        crate::models::MotionPlanSource::Scripted => assistant_gen::MotionPlanSource::Scripted,
    }
}

pub(super) fn motion_stop_reason_to_gen(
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

pub(super) fn motion_stop_reason_from_gen(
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

pub(super) fn ascension_class_to_gen(value: ModelAscClass) -> GenAscensionClass {
    match value {
        ModelAscClass::Mortal => GenAscensionClass::Mortal,
        ModelAscClass::First => GenAscensionClass::First,
        ModelAscClass::Second => GenAscensionClass::Second,
        ModelAscClass::Third => GenAscensionClass::Third,
        ModelAscClass::Fourth => GenAscensionClass::Fourth,
        ModelAscClass::Fifth => GenAscensionClass::Fifth,
    }
}

pub(super) fn ascension_class_from_gen(value: GenAscensionClass) -> Result<ModelAscClass> {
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

pub(super) fn source_ascension_class_to_gen(value: u8) -> GenAscensionClass {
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

pub(super) fn system_kind_to_gen(kind: SystemLineKind) -> SystemKind {
    match kind {
        SystemLineKind::Announcement => SystemKind::Announcement,
        SystemLineKind::Refusal => SystemKind::Refusal,
        SystemLineKind::Gain => SystemKind::Gain,
        SystemLineKind::Assistant => SystemKind::Assistant,
        SystemLineKind::Social => SystemKind::Social,
        SystemLineKind::Celebration => SystemKind::Celebration,
    }
}

pub(super) fn system_kind_from_gen(kind: SystemKind) -> Option<SystemLineKind> {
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

pub(super) fn move_ack_kind_from_gen(kind: GenMoveAckKind) -> ModelMoveAckKind {
    match kind {
        GenMoveAckKind::Ack => ModelMoveAckKind::Ack,
        GenMoveAckKind::Stale => ModelMoveAckKind::Stale,
        GenMoveAckKind::Correction => ModelMoveAckKind::Correction,
        GenMoveAckKind::Resync => ModelMoveAckKind::Resync,
        GenMoveAckKind::Rejected => ModelMoveAckKind::Rejected,
        _ => ModelMoveAckKind::Rejected,
    }
}

pub(super) fn move_reject_reason_from_gen(reason: GenMoveRejectReason) -> ModelMoveRejectReason {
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

pub(super) fn move_command_kind_from_gen(kind: GenMoveCommandKind) -> ModelMoveCommandKind {
    match kind {
        GenMoveCommandKind::Start => ModelMoveCommandKind::Start,
        GenMoveCommandKind::Checkpoint => ModelMoveCommandKind::Checkpoint,
        GenMoveCommandKind::Stop => ModelMoveCommandKind::Stop,
        GenMoveCommandKind::Cancel => ModelMoveCommandKind::Cancel,
        GenMoveCommandKind::TeleportRequest => ModelMoveCommandKind::TeleportRequest,
        _ => ModelMoveCommandKind::Checkpoint,
    }
}

pub(super) fn move_input_kind_from_gen(kind: GenMoveInputKind) -> ModelMoveInputKind {
    match kind {
        GenMoveInputKind::Unknown => ModelMoveInputKind::Unknown,
        GenMoveInputKind::ClickToMove => ModelMoveInputKind::ClickToMove,
        GenMoveInputKind::Keyboard => ModelMoveInputKind::Keyboard,
        GenMoveInputKind::AutoPath => ModelMoveInputKind::AutoPath,
        GenMoveInputKind::Scripted => ModelMoveInputKind::Scripted,
        _ => ModelMoveInputKind::Unknown,
    }
}

pub(super) fn entity_move_kind_from_gen(kind: GenEntityMoveKind) -> ModelEntityMoveKind {
    match kind {
        GenEntityMoveKind::Start => ModelEntityMoveKind::Start,
        GenEntityMoveKind::Checkpoint => ModelEntityMoveKind::Checkpoint,
        GenEntityMoveKind::Stop => ModelEntityMoveKind::Stop,
        GenEntityMoveKind::Teleport => ModelEntityMoveKind::Teleport,
        GenEntityMoveKind::Despawn => ModelEntityMoveKind::Despawn,
        _ => ModelEntityMoveKind::Checkpoint,
    }
}

pub(super) fn model_move_point(point: Option<MovePoint<'_>>) -> ModelMovePoint {
    point
        .map(|point| ModelMovePoint {
            x: point.x(),
            y: point.y(),
        })
        .unwrap_or_default()
}

pub(super) fn build_move_point<'fbb>(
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
