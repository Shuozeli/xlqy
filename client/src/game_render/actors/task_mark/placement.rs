//! Where and which source task-mark frame to draw for one NPC.

use bevy::math::Vec2;
use xlqy_core::npc_task_marks::{NpcTaskMarkKind, MARK_ABOVE_FRAME_TOP, MARK_FRAMES};
use xlqy_core::EntityInteraction;

use crate::ui;

/// Wire `EntityState::Dead` (source `NPC_DIE`, KmNpc.h:24).
const DEAD_STATE: i64 = 8;

/// One mark frame: its extracted image and the world point its image centre
/// is placed on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkPlacement {
    pub url: String,
    pub world: Vec2,
}

/// `NpcCanTask` / `VIPFlag` only mark `m_Action == ACT_TALK` NPCs that are
/// not `NPC_DIE` (TaskLog.cpp:547, 587), and `KmObj::DrawImage` paints the
/// mark only on the `m_Type < TYPE_MPC` branch (KmObj.cpp:91-106).
pub(crate) fn applies(entity: &ui::Entity) -> bool {
    entity.kind == "npc"
        && entity.interaction == EntityInteraction::Talk
        && entity.state != DEAD_STATE
}

/// `Y = Y - Image->GetCenterY() + pFrame->OffsetY - 25 - m_Z` with `pFrame`
/// the body's first frame of the current direction (KmObj.cpp:100-102): the
/// mark centre sits 25 px above the body's first-frame top. `m_EffectFrame`
/// advances once per body frame tick (`m_Interval`) and wraps at the mark's
/// 10 frames (KmObj.cpp:441-457).
pub(crate) fn placement(
    kind: NpcTaskMarkKind,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    world_position: Vec2,
    seconds: f64,
) -> MarkPlacement {
    let top = super::super::overlay_frame_top(world_position, descriptor, direction, action);
    let frame_ms = descriptor.map_or(160, |descriptor| {
        super::super::pose_clock::clip_timing(descriptor, action.unwrap_or("站立")).1
    });
    let ticks = (seconds.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let frame = ticks % MARK_FRAMES;
    MarkPlacement {
        url: format!("assets/ui/tasks/{}_f{frame:03}.png", kind.asset_id()),
        world: Vec2::new(world_position.x, top - MARK_ABOVE_FRAME_TOP),
    }
}
