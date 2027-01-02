use super::c2s_basic::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_core::world::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveCommandKind {
    Start,
    Checkpoint,
    Stop,
    Cancel,
    TeleportRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveInputKind {
    Unknown,
    ClickToMove,
    Keyboard,
    AutoPath,
    Scripted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveAckKind {
    Ack,
    Stale,
    Correction,
    Resync,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRejectReason {
    None,
    StaleSequence,
    InvalidMap,
    Blocked,
    SpeedLimit,
    TooFarFromConfirmed,
    SessionNotReady,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityMoveKind {
    Start,
    Checkpoint,
    Stop,
    Teleport,
    Despawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovePoint {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveCommand {
    pub client_move_seq: u32,
    pub client_time_ms: u64,
    pub map_id: String,
    pub kind: MoveCommandKind,
    pub input: MoveInputKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAck {
    pub acked_client_move_seq: u32,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub map_id: String,
    pub kind: MoveAckKind,
    pub reason: MoveRejectReason,
    pub position: MovePoint,
    pub direction: u8,
    pub speed: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityMovement {
    pub entity_id: String,
    pub map_id: String,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub kind: EntityMoveKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

pub(super) fn motion_plan_source(source: p::MotionPlanSource) -> xlqy_core::MotionPlanSource {
    match source {
        p::MotionPlanSource::Assistant => xlqy_core::MotionPlanSource::Assistant,
        p::MotionPlanSource::Scripted => xlqy_core::MotionPlanSource::Scripted,
        _ => xlqy_core::MotionPlanSource::Manual,
    }
}

pub(super) fn motion_stop_reason(reason: p::MotionStopReason) -> xlqy_core::MotionStopReason {
    match reason {
        p::MotionStopReason::Arrived => xlqy_core::MotionStopReason::Arrived,
        p::MotionStopReason::ManualOverride => xlqy_core::MotionStopReason::ManualOverride,
        p::MotionStopReason::Replanned => xlqy_core::MotionStopReason::Replanned,
        p::MotionStopReason::Blocked => xlqy_core::MotionStopReason::Blocked,
        p::MotionStopReason::ActorStateChanged => xlqy_core::MotionStopReason::ActorStateChanged,
        p::MotionStopReason::MapChanged => xlqy_core::MotionStopReason::MapChanged,
        _ => xlqy_core::MotionStopReason::ActorStateChanged,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOutcome {
    pub kind: u8,
    pub result: u8,
    pub actor_id: String,
    pub target_id: String,
    pub ability: String,
    pub item_name: String,
    pub quantity: u32,
    pub skill_id: String,
    pub client_action_id: u64,
    pub target_x: u16,
    pub target_y: u16,
    pub direction: u8,
    pub target_life: i32,
    pub target_life_max: i32,
    pub critical: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenFade {
    pub interaction_id: String,
    pub fade_id: String,
    pub sequence: String,
    pub from_level: u8,
    pub target_level: u8,
    pub step_ms: u16,
    pub first_step_immediate: bool,
    pub requires_completion: bool,
}

pub(super) fn fbs_move_command_kind(kind: MoveCommandKind) -> p::MoveCommandKind {
    match kind {
        MoveCommandKind::Start => p::MoveCommandKind::Start,
        MoveCommandKind::Checkpoint => p::MoveCommandKind::Checkpoint,
        MoveCommandKind::Stop => p::MoveCommandKind::Stop,
        MoveCommandKind::Cancel => p::MoveCommandKind::Cancel,
        MoveCommandKind::TeleportRequest => p::MoveCommandKind::TeleportRequest,
    }
}

pub(super) fn fbs_move_input_kind(kind: MoveInputKind) -> p::MoveInputKind {
    match kind {
        MoveInputKind::Unknown => p::MoveInputKind::Unknown,
        MoveInputKind::ClickToMove => p::MoveInputKind::ClickToMove,
        MoveInputKind::Keyboard => p::MoveInputKind::Keyboard,
        MoveInputKind::AutoPath => p::MoveInputKind::AutoPath,
        MoveInputKind::Scripted => p::MoveInputKind::Scripted,
    }
}

pub(super) fn move_ack_kind(kind: p::MoveAckKind) -> MoveAckKind {
    match kind {
        p::MoveAckKind::Ack => MoveAckKind::Ack,
        p::MoveAckKind::Stale => MoveAckKind::Stale,
        p::MoveAckKind::Correction => MoveAckKind::Correction,
        p::MoveAckKind::Resync => MoveAckKind::Resync,
        p::MoveAckKind::Rejected => MoveAckKind::Rejected,
        _ => MoveAckKind::Rejected,
    }
}

pub(super) fn move_reject_reason(reason: p::MoveRejectReason) -> MoveRejectReason {
    match reason {
        p::MoveRejectReason::None => MoveRejectReason::None,
        p::MoveRejectReason::StaleSequence => MoveRejectReason::StaleSequence,
        p::MoveRejectReason::InvalidMap => MoveRejectReason::InvalidMap,
        p::MoveRejectReason::Blocked => MoveRejectReason::Blocked,
        p::MoveRejectReason::SpeedLimit => MoveRejectReason::SpeedLimit,
        p::MoveRejectReason::TooFarFromConfirmed => MoveRejectReason::TooFarFromConfirmed,
        p::MoveRejectReason::SessionNotReady => MoveRejectReason::SessionNotReady,
        _ => MoveRejectReason::SessionNotReady,
    }
}

pub(super) fn entity_move_kind(kind: p::EntityMoveKind) -> EntityMoveKind {
    match kind {
        p::EntityMoveKind::Start => EntityMoveKind::Start,
        p::EntityMoveKind::Checkpoint => EntityMoveKind::Checkpoint,
        p::EntityMoveKind::Stop => EntityMoveKind::Stop,
        p::EntityMoveKind::Teleport => EntityMoveKind::Teleport,
        p::EntityMoveKind::Despawn => EntityMoveKind::Despawn,
        _ => EntityMoveKind::Checkpoint,
    }
}

pub(super) fn move_point(point: Option<p::MovePoint<'_>>) -> MovePoint {
    point
        .map(|point| MovePoint {
            x: point.x(),
            y: point.y(),
        })
        .unwrap_or(MovePoint { x: 0, y: 0 })
}

/// C2s Movement Protocol v2 command. This is the owning-player prediction input
/// stream; legacy `Run`/`Stand` should disappear from the Bevy path.
pub fn encode_move_command(command: &MoveCommand) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map_id = b.create_string(&command.map_id);
    let from = p::MovePoint::create(
        &mut b,
        &p::MovePointArgs {
            x: command.from.x,
            y: command.from.y,
        },
    );
    let to = p::MovePoint::create(
        &mut b,
        &p::MovePointArgs {
            x: command.to.x,
            y: command.to.y,
        },
    );
    let m = p::C2sMoveCommand::create(
        &mut b,
        &p::C2sMoveCommandArgs {
            client_move_seq: command.client_move_seq,
            client_time_ms: command.client_time_ms,
            map_id: Some(map_id),
            kind: fbs_move_command_kind(command.kind),
            input: fbs_move_input_kind(command.input),
            from: Some(from),
            to: Some(to),
            speed: command.speed,
            direction: command.direction % 8,
            mounted: command.mounted,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveCommand, m.as_union_value())
}

/// What an inbound s2c frame carried — enough for the client's handshake + render.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TaskSnapshotProjection {
    pub quests: Vec<Quest>,
    pub variables: std::collections::BTreeMap<String, i32>,
    pub completion_counts: std::collections::BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyCharacter {
    pub name: String,
    pub level: u8,
    /// Original creation-screen value: 0=武士, 1=法师, 2=道士.
    pub profession: u16,
    /// Original creation-screen value: 0=男, 1=女.
    pub gender: u16,
    pub map: String,
    pub portrait: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceErrorKind {
    InvalidRequest,
    Unauthorized,
    MapUnavailable,
    NoPath,
    ResponseTooLarge,
    RateLimited,
}

pub(super) fn resource_error_kind(value: p::ResourceErrorKind) -> Option<ResourceErrorKind> {
    match value {
        p::ResourceErrorKind::InvalidRequest => Some(ResourceErrorKind::InvalidRequest),
        p::ResourceErrorKind::Unauthorized => Some(ResourceErrorKind::Unauthorized),
        p::ResourceErrorKind::MapUnavailable => Some(ResourceErrorKind::MapUnavailable),
        p::ResourceErrorKind::NoPath => Some(ResourceErrorKind::NoPath),
        p::ResourceErrorKind::ResponseTooLarge => Some(ResourceErrorKind::ResponseTooLarge),
        p::ResourceErrorKind::RateLimited => Some(ResourceErrorKind::RateLimited),
        _ => None,
    }
}
