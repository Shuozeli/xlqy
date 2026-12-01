//! Facade API v2: the touch client's hero. Movement, casting and their
//! rules come from the shared `xlqy_movement` crate (the desktop's own
//! walker and cast gate); this module routes page input and server frames.
//!
//! - [`input`]: `stick` / `stick_release` / `tap_world` / `tap_entity`.
//! - [`cast`]: `press_skill` (stop/dismount then cast in one press) and
//!   quick-bar binding; [`attack`]: the single 攻击 button.
//! - [`motion`]: the walker on the page clock, handoff with the 前往
//!   navigator, packets and server replies; [`feedback`]: typed notices.

mod attack;
mod cast;
mod feedback;
mod input;
mod model;
mod motion;
mod observe;
mod world;

pub use model::{
    HeroNotice, HeroState, MotionOwner, NoticeKind, PressOutcome, PressResult, CAST_SWING_HOLD_MS,
    HERO_NOTICE_LIMIT, HERO_PATH_REQUEST_BASE,
};

pub(crate) use cast::quick_bar_refusal;
use xlqy_core::{Entity, EntityInteraction};

/// Source F1..F10.
pub const QUICK_SLOTS: usize = 10;

/// The source `DoWithObject` action a tap on `entity` starts.
pub(crate) fn tap_action(entity: &Entity) -> Option<&'static str> {
    if xlqy_movement::is_hostile(entity) {
        return Some("attack");
    }
    if entity.state == 8 {
        return None;
    }
    match entity.interaction {
        EntityInteraction::Talk => Some("talk"),
        EntityInteraction::Item if matches!(entity.kind.as_str(), "item" | "floor_item") => {
            Some("pickup")
        }
        EntityInteraction::Unspecified => match entity.kind.as_str() {
            "npc" => Some("talk"),
            "item" | "floor_item" => Some("pickup"),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests;
