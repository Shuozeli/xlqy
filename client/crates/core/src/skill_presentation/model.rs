//! Typed skill presentation events, declarations and active visual stages.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillPresentationKind {
    Unspecified,
    Released,
    Retired,
    ActorEffect,
    Preparing,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillPresentation {
    pub kind: SkillPresentationKind,
    pub cast_id: String,
    pub geometry_seed: String,
    pub actor_id: String,
    pub target_id: String,
    pub skill_id: String,
    pub level: u8,
    pub actor_x: u16,
    pub actor_y: u16,
    pub target_x: u16,
    pub target_y: u16,
    pub direction: u8,
    pub geometry_phase: u16,
    pub retire_x: u16,
    pub retire_y: u16,
    pub explode: bool,
    pub map_id: String,
    pub timer_carry: u8,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillVisualStage {
    Cast,
    Fly,
    Explode,
}

impl fmt::Display for SkillVisualStage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Cast => "cast",
            Self::Fly => "fly",
            Self::Explode => "explode",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillVisualPlayback {
    Once,
    LoopUntilRetired,
    LoopWhileStatusActive,
    /// Source `KmEffect::OnTime` with an explicit `Life`: loop the image
    /// until the attached life (`duration_ms`) runs out.
    LoopUntilExpired,
}

impl fmt::Display for SkillVisualPlayback {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Once => "once",
            Self::LoopUntilRetired => "loop-until-retired",
            Self::LoopWhileStatusActive => "loop-while-status-active",
            Self::LoopUntilExpired => "loop-until-expired",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillStageDeclaration {
    pub frame_count: usize,
    pub frame_ms: u64,
}

impl SkillStageDeclaration {
    pub fn duration_ms(self) -> u64 {
        self.frame_ms.max(1).saturating_mul(self.frame_count as u64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillVisualDeclaration {
    pub skill_id: String,
    pub offensive: bool,
    /// Only flying source movement objects loop until authoritative Retired.
    /// Area/locked skills may still be offensive and receive Retired for
    /// their explosion coordinates, but their declared fly clip is one-shot.
    pub projectile: bool,
    /// Source per-level `速度`, in world units per 40 ms activation.
    pub projectile_speed: u16,
    /// Source per-level `距离`; zero means the 75-activation default.
    pub max_distance: u32,
    /// Source `移动` (`KmMagicList` MOVE_* code).
    pub move_code: i32,
    /// Source `m_Pos = 位置 * 16` (KmMagic.cpp:44, 57).
    pub ground_offset: i32,
    /// Source `方向` (`m_DirNum`): 1, 8 or 16 image directions.
    pub source_directions: u8,
    /// Source `MAGIC_OWNER`: the fly image follows its owning actor.
    pub owner_attached: bool,
    /// `KmEffect::Activate` `跟随` (default 1): an actor effect re-anchors
    /// on its owner every activation instead of staying where it started.
    pub follow_owner: bool,
    /// `KmEffect::Activate` `Init.附加`: a second effect added to the owner
    /// when this one is sent (the 效果/出生 lower layers).
    pub attached_effect_id: Option<String>,
    /// The authoritative outcome creates durable status membership. Only
    /// these skills may suppress the release-time fly and recreate it from
    /// status reconciliation; one-shot owner RECOVER clips must not wait for
    /// a status that will never exist.
    pub status_bound: bool,
    /// Source per-level `持续时间`, in seconds.
    pub duration_seconds: u32,
    /// Source SEND time without a 发出 image: one `NextFrame` cycle,
    /// `(时间.发出 + 2) * 40` ms, before a flying object enters MAGIC_MOVE.
    pub send_frame_ms: u64,
    pub cast: Option<SkillStageDeclaration>,
    pub fly: Option<SkillStageDeclaration>,
    pub explode: Option<SkillStageDeclaration>,
    /// Every explode frame as one direction, used after `KmMagic::MagicBlow`
    /// resets `m_DirNum = 1` (KmMagic.cpp:876-877).
    pub explode_all_frames: Option<SkillStageDeclaration>,
}

impl SkillVisualDeclaration {
    /// `KmMagic::OnFixedAttack` loops only the MAGIC_MOVE/fly image while
    /// `m_LastTime > 2`. Cast-only and explode-only buffs remain one-shots.
    pub fn loops_while_status_active(&self) -> bool {
        self.status_bound
            && !self.offensive
            && self.owner_attached
            && self.duration_seconds > 2
            && self.fly.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillVisualPoint {
    pub x: u16,
    pub y: u16,
}

/// Where one active stage is painted. `(x, y)` is the source `m_X, m_Y`
/// ground point used for draw ordering; the image is drawn `lift` (`m_Z`)
/// pixels above it (`KmObj::DrawImage` uses `Y - m_Z`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillVisualPlacement {
    pub x: i32,
    pub y: i32,
    pub lift: i32,
}

/// How a stage's source position evolves after it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillVisualMotion {
    /// Painted at the instance origin, `lift` above the ground.
    Fixed { lift: i32 },
    /// Re-anchored every frame on a live actor plus `offset_y` (`m_Pos`);
    /// the instance origin is the fallback when the actor is not visible.
    Actor { actor_id: String, offset_y: i32 },
    /// `KmMagic::CheckObst`: `Org + ((start + k) * speed - 1) * ray / 1024`
    /// after `k` 40 ms activations, with the Y step halved for `m_Circle`.
    Flight {
        ray_x: i32,
        ray_y: i32,
        half_y: bool,
        speed: u16,
        start: u16,
        steps: u16,
    },
    /// `KmMagic::CheckVictimDirection` (`MAGIC_TRACE`, `move_code` 10 & 11):
    /// re-aims the ray from `origin` toward the live victim's coordinates on
    /// every tick and rotates the 16-direction sprite accordingly
    /// (`KmMagic.cpp:615-616, 837-860`).
    TraceFlight {
        target_id: String,
        fallback_ray_x: i32,
        fallback_ray_y: i32,
        speed: u16,
        start: u16,
        steps: u16,
    },
    /// `VerticalFallDown`/`SlopFallDown`: `m_Z = 350 - n * speed`, and a
    /// sloped fall shifts X by the same remaining height. The origin is the
    /// landing ground point.
    Fall {
        slope: bool,
        speed: u16,
        start: u16,
        steps: u16,
    },
}

/// Source `KmEffect` `m_Pos`: `0` draws directly before the owner body
/// (`KmObj.cpp:89`), `1` draws directly after (`KmObj.cpp:158`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorEffectLayer {
    pub owner_id: String,
    pub behind: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillVisualInstance {
    pub cast_id: String,
    pub owner_id: String,
    pub map_id: String,
    pub skill_id: String,
    pub geometry_phase: u16,
    pub stage: SkillVisualStage,
    pub playback: SkillVisualPlayback,
    pub origin: SkillVisualPoint,
    pub motion: SkillVisualMotion,
    /// Present only for `KmEffect` (`ActorEffect`) instances so the renderer
    /// places `m_Pos == 0` directly behind the owner and `m_Pos == 1` in front.
    pub actor_effect_layer: Option<ActorEffectLayer>,
    pub direction: u8,
    pub direction_dx: i32,
    pub direction_dy: i32,
    /// After `MagicBlow` every frame plays as one direction (`m_Dir = 0`).
    pub single_direction: bool,
    pub started_at_ms: u64,
    pub duration_ms: u64,
}

impl SkillVisualInstance {
    pub fn is_finished_at(&self, now_ms: u64) -> bool {
        matches!(
            self.playback,
            SkillVisualPlayback::Once | SkillVisualPlayback::LoopUntilExpired
        ) && now_ms.saturating_sub(self.started_at_ms) >= self.duration_ms
    }
}
