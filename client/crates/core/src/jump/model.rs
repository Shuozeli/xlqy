//! Source jump constants and typed inputs.

/// `DoJump`: `if (Dt > 500) return`.
pub const JUMP_MAX_DISTANCE: i32 = 500;
/// `GpSpc->m_JumpTimer = 75` source ticks (`间隔 3秒`).
pub const JUMP_COOLDOWN_TICKS: i32 = 75;
/// Source ticks per second (`KmMenu::Update` divides `m_JumpTimer` by 25).
pub const SOURCE_TICKS_PER_SECOND: f64 = 25.0;
/// `m_DirFrm` of every player 跳跃 clip (10 frames per direction).
pub const JUMP_FRAMES: u8 = 10;
/// `[时间]` has no 跳跃 row, so `m_Interval = 0`: a frame every 2 ticks.
pub const JUMP_FRAME_INTERVAL: u8 = 0;
/// `OnJump` `static char Dy[] = {0, 1, 2, 3, 4, 3, 2, 1, 0}`, times 16.
pub const JUMP_ARC: [i32; 9] = [0, 1, 2, 3, 4, 3, 2, 1, 0];
pub const JUMP_ARC_UNIT: i32 = 16;
/// `OnJump` sends `NM_SPC_POS` after moving more than 64 x or 32 y.
pub const JUMP_CHECKPOINT_X: i32 = 64;
pub const JUMP_CHECKPOINT_Y: i32 = 32;
/// Source action name (`KmImgOrder.cpp` index 5).
pub const JUMP_ACTION: &str = "跳跃";

/// Source `GetDistance`: `sqrt(dx² + 4·dy²)`.
#[must_use]
pub fn source_distance(dx: i32, dy: i32) -> i32 {
    let total = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy) * 4;
    (total as f64).sqrt() as i32
}

/// The owner's state as `DoJump` sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpPose {
    /// NPC_STAND or NPC_RUN: a jump may start.
    StandOrRun,
    /// Any other state (attack, magic, sit, jump, death, ...).
    Busy,
}

/// Everything `KmNpc::DoJump` reads before sending `NM_SPC_JUMP`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpRequest {
    pub from: (i32, i32),
    pub dest: (i32, i32),
    pub pose: JumpPose,
    /// `m_JumpTimer > 0`.
    pub cooling_down: bool,
    /// `m_Mount > 255`.
    pub mounted: bool,
    /// `EFFECT_FIXUP`.
    pub rooted: bool,
    /// `EFFECT_FAINT`.
    pub stunned: bool,
    /// `m_Thew`.
    pub thew: i64,
}

/// Why `DoJump` returned without jumping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpRefusal {
    Cooldown,
    Mounted,
    Rooted,
    Stunned,
    Busy,
    Blocked,
    NoDistance,
    TooFar,
    Stamina,
}

impl JumpRefusal {
    /// Only the stamina refusal raises `SendSysMsg("体力不足")`.
    #[must_use]
    pub fn system_text(self) -> Option<&'static str> {
        (self == Self::Stamina).then_some(crate::tr!("体力不足"))
    }
}

/// `NM_SPC_JUMP` rebroadcast for another player (`S2cPlayerJump`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerJump {
    pub entity_id: String,
    pub from: (u16, u16),
    pub to: (u16, u16),
}
