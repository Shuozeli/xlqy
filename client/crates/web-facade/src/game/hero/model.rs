//! State of the touch-input hero (facade API v2) beside the text navigator.

use std::collections::VecDeque;

use xlqy_movement::cast::{CastClock, CastIntent, CastRefusal};
use xlqy_movement::stick::StickAim;
use xlqy_movement::Vec2;

/// Typed notices kept for the HUD toast (newest last).
pub const HERO_NOTICE_LIMIT: usize = 20;
/// Request ids of the hero's own server path requests (no local grid);
/// the navigator counts up from 1, so the two never collide.
pub const HERO_PATH_REQUEST_BASE: u64 = 1 << 40;
/// After a cast leaves, the server keeps the actor in its magic state for
/// three source frames (240 ms from the release, which happens on arrival)
/// and rejects a Run sent into that window (移动被打断). A held stick or a
/// tap therefore starts its Run this long after the UseSkill: 240 ms plus
/// one 80 ms source frame of margin, independent of the round trip.
pub const CAST_SWING_HOLD_MS: u64 = 320;

/// Which local engine owns the hero's movement packets right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionOwner {
    /// The text client's 前往 navigator (web companion lists).
    #[default]
    Navigator,
    /// The shared walker behind stick, taps and skill presses.
    Hero,
}

/// What a notice is about, for the HUD's styling and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub enum NoticeKind {
    /// A refused or failed skill cast.
    Cast = 0,
    /// A refused basic attack.
    Attack = 1,
    /// A route that failed or a step the server rejected.
    Path = 2,
    /// The character's state forbids the action (挂机, death, 定身).
    State = 3,
    /// A refused pickup, talk or item action.
    Item = 4,
    Other = 5,
}

/// One typed refusal or failure line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeroNotice {
    /// Increases by one per notice (toast de-duplication).
    pub seq: u32,
    pub kind: NoticeKind,
    /// Machine-readable reason (`cooldown`, `skill-not-in-quick-bar`, …).
    pub reason: String,
    pub text: String,
}

/// The result of a press, for the HUD (and tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub enum PressOutcome {
    /// The cast (or attack) left now.
    Sent = 0,
    /// The hero stops (and dismounts) first; the cast follows by itself.
    Queued = 1,
    /// Not now (jumping or already casting); nothing happens.
    Ignored = 2,
    /// Refused locally; a typed notice says why.
    Refused = 3,
}

/// A press outcome with its local refusal, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressResult {
    pub outcome: PressOutcome,
    pub refusal: Option<CastRefusal>,
}

impl PressResult {
    pub fn sent() -> Self {
        Self {
            outcome: PressOutcome::Sent,
            refusal: None,
        }
    }

    pub fn queued() -> Self {
        Self {
            outcome: PressOutcome::Queued,
            refusal: None,
        }
    }

    pub fn ignored() -> Self {
        Self {
            outcome: PressOutcome::Ignored,
            refusal: None,
        }
    }

    pub fn refused(refusal: Option<CastRefusal>) -> Self {
        Self {
            outcome: PressOutcome::Refused,
            refusal,
        }
    }
}

/// The hero's movement and cast state (one per session).
#[derive(Clone, Debug, Default)]
pub struct HeroState {
    pub(crate) walker: xlqy_movement::Walker,
    pub(crate) owner: MotionOwner,
    /// Bumped on every placement baseline (first world, EnterMap).
    pub(crate) placement_revision: u64,
    pub(crate) clock: CastClock,
    pub(crate) intent: Option<CastIntent>,
    pub(crate) stick: Option<StickAim>,
    /// The tapped enemy (`m_Spc.m_Npc`); cleared by a ground tap.
    pub(crate) locked_target: Option<String>,
    pub(crate) notices: VecDeque<HeroNotice>,
    pub(crate) notice_seq: u32,
    pub(crate) next_action_id: u64,
    pub(crate) next_path_request: u64,
    /// The hero's outstanding server path request.
    pub(crate) path_request: Option<u64>,
    pub(crate) last_tick_ms: Option<u64>,
    /// The display position the projection last showed.
    pub(crate) shown: Vec2,
    /// No Run leaves before this page time (the last cast's swing).
    pub(crate) swing_until_ms: u64,
    /// A ground tap made during the swing, walked once it ends.
    pub(crate) deferred_tap: Option<Vec2>,
    /// Page time of the last 定身/眩晕 movement notice.
    pub(crate) locked_notice_ms: Option<u64>,
    /// 攻击 keeps fighting this target (the touch HUD's auto attack).
    pub(crate) auto_attack: Option<AutoAttack>,
}

/// The touch HUD's auto attack: one 攻击 press fights the target to the end,
/// casting the attack order's skills in turn as each is ready and swinging
/// while none is. The stick, a ground tap, a tap on another entity, the
/// target's death or the hero's ends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AutoAttack {
    pub(crate) target: String,
    /// Index into the attack order of the next skill to try.
    pub(crate) next: usize,
    /// Page time of the last step.
    pub(crate) last_ms: u64,
    /// A basic attack is running since the last cast (the server repeats it).
    pub(crate) swinging: bool,
}

impl HeroState {
    pub fn walker(&self) -> &xlqy_movement::Walker {
        &self.walker
    }

    pub fn owner(&self) -> MotionOwner {
        self.owner
    }

    pub fn clock(&self) -> &CastClock {
        &self.clock
    }

    pub fn intent(&self) -> Option<&CastIntent> {
        self.intent.as_ref()
    }

    pub fn locked_target(&self) -> Option<&str> {
        self.locked_target.as_deref()
    }

    pub fn notices(&self) -> impl Iterator<Item = &HeroNotice> {
        self.notices.iter()
    }

    pub(crate) fn notice(&mut self, kind: NoticeKind, reason: &str, text: String) {
        if text.is_empty() {
            return;
        }
        self.notice_seq = self.notice_seq.wrapping_add(1);
        self.notices.push_back(HeroNotice {
            seq: self.notice_seq,
            kind,
            reason: reason.to_owned(),
            text,
        });
        while self.notices.len() > HERO_NOTICE_LIMIT {
            self.notices.pop_front();
        }
    }

    pub(crate) fn refusal(&mut self, refusal: CastRefusal) {
        self.notice(NoticeKind::Cast, refusal.kind(), refusal.text());
    }

    pub(crate) fn next_action_id(&mut self) -> u64 {
        self.next_action_id = self.next_action_id.wrapping_add(1);
        self.next_action_id
    }

    pub(crate) fn next_path_request(&mut self) -> u64 {
        self.next_path_request = self.next_path_request.wrapping_add(1);
        HERO_PATH_REQUEST_BASE + self.next_path_request
    }
}
