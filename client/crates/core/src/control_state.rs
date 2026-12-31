//! Owner 变速/定身/眩晕 state (`m_StateEffect[EFFECT_SPEEDTIME/FIXUP/FAINT]`).
//!
//! `KmGame::RecvSpcStateEffect` stores each server second as 25 client frames
//! and `KmNpc::SkillEffect` decrements them once per frame, so between server
//! updates the client counts down on its own. While a timer is positive:
//!
//! * `KmNpc::DoRun` returns before `FindPath` for 定身 or 眩晕 (every player
//!   run: ground click, held mouse, task/minimap links, the assistant), and
//!   `KmNpc::OnRun` calls `DoStand` if either becomes active mid-run;
//! * `DoAttack`, `DoMagic`, `KmSpc::UseSkill` and `DoSit` return for 眩晕
//!   only, so a rooted player may still attack and cast in place;
//! * `KmMenu::Update` (Menu.cpp:326-333) replaces the 人物状态 label text with
//!   `眩晕 N秒`, else `定身 N秒` when more than 15 frames remain, else
//!   `变速 N秒`, where `N = frames / 25`. This client says which: `减速` or
//!   `加速` (owner decision 2026-12-28).
//!
//! All refusals are silent: the source shows no system message.

/// Whole source seconds left, as carried by `S2cStateUpdate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlTimers {
    pub speed_seconds: i32,
    pub fixup_seconds: i32,
    pub faint_seconds: i32,
    pub hide_seconds: i32,
    pub find_hide_seconds: i32,
    pub immunity_seconds: i32,
    /// What `speed_seconds` counts: below zero 减速, above zero 加速; zero from
    /// a server that does not say.
    pub speed_change: i8,
}

/// `m_StateEffect` frames per server second (`p->Effect[i] * 25`).
pub const SOURCE_FRAMES_PER_SECOND: f64 = 25.0;
/// `KmMenu::Update` shows 定身 only while `m_StateEffect[EFFECT_FIXUP] > 15`;
/// the 12-frame lock after mounting (`GameMain.cpp:3765`) stays unlabelled.
pub const FIXUP_LABEL_MIN_FRAMES: f64 = 15.0;

/// Local countdown rebased on every changed server projection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlClock {
    timers: ControlTimers,
    observed_at: f64,
    now: f64,
    /// Render-clock time of the last accepted jump (`m_JumpTimer = 75`).
    jump_started_at: Option<f64>,
    /// NPC_JUMP: `DoAttack`/`DoMagic` need Stand/Run and `Equip.cpp:590`
    /// refuses item use while the owner is in the air.
    in_flight: bool,
}

impl ControlClock {
    /// Record the current server projection and render-clock time. A changed
    /// projection restarts the countdown at `now`; a repeated one does not.
    pub fn observe(&mut self, timers: ControlTimers, now: f64) {
        if timers != self.timers {
            self.timers = timers;
            self.observed_at = now;
        }
        self.now = now.max(self.observed_at);
    }

    /// Source frames still left in a slot at the last observed time.
    fn frames(&self, seconds: i32) -> f64 {
        let elapsed = ((self.now - self.observed_at) * SOURCE_FRAMES_PER_SECOND).floor();
        (f64::from(seconds.max(0)) * SOURCE_FRAMES_PER_SECOND - elapsed).max(0.0)
    }

    pub fn rooted(&self) -> bool {
        self.frames(self.timers.fixup_seconds) > 0.0
    }

    pub fn stunned(&self) -> bool {
        self.frames(self.timers.faint_seconds) > 0.0
    }

    /// `m_StateEffect[EFFECT_IMMUNITY] > 0` (`KmNpc.cpp` `DoAttack` & `DoMagic`):
    /// blocks initiating basic attacks and magic skills while still allowing
    /// movement, jump, and sit.
    pub fn immune(&self) -> bool {
        self.frames(self.timers.immunity_seconds) > 0.0
    }

    /// `KmNpc::DoRun` / `OnRun`: no player run may start or continue.
    pub fn movement_locked(&self) -> bool {
        self.rooted() || self.stunned()
    }

    /// `DoSit`: 眩晕 only (`KmNpc::DoSit` does not check `EFFECT_IMMUNITY`).
    pub fn actions_locked(&self) -> bool {
        self.stunned()
    }

    /// `DoAttack` / `DoMagic` / `UseSkill`: 眩晕 or 免疫 (`EFFECT_FAINT` / `EFFECT_IMMUNITY`).
    pub fn combat_actions_locked(&self) -> bool {
        self.stunned() || self.immune()
    }

    /// `m_StateEffect[EFFECT_HIDE] > 0` (`GameMain.cpp:1299`): own avatar
    /// renders at half opacity (`m_Alpha = 16`).
    pub fn hidden(&self) -> bool {
        self.frames(self.timers.hide_seconds) > 0.0
    }

    /// `m_StateEffect[EFFECT_FIND_HIDE] > 0` (`KmNpc.cpp:568`): reveals hidden
    /// remote actors back to `m_Alpha = 0`.
    pub fn finding_hidden(&self) -> bool {
        self.frames(self.timers.find_hide_seconds) > 0.0
    }

    /// Source `m_Spc.m_Alpha` (`0` opaque, `16` half-transparent while stealthed).
    pub fn local_stealth_alpha(&self) -> u8 {
        if self.hidden() { 16 } else { 0 }
    }

    /// `DoJump` set `GpSpc->m_JumpTimer = 75` at render time `now`.
    pub fn start_jump_cooldown(&mut self, now: f64) {
        self.jump_started_at = Some(now);
        self.now = self.now.max(now);
    }

    pub fn set_in_flight(&mut self, in_flight: bool) {
        self.in_flight = in_flight;
    }

    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// `m_JumpTimer`: source ticks until the next jump is allowed.
    pub fn jump_cooldown_ticks(&self) -> i32 {
        self.jump_started_at.map_or(0, |started| {
            let elapsed = ((self.now - started).max(0.0)
                * crate::jump::SOURCE_TICKS_PER_SECOND)
                .floor() as i32;
            (crate::jump::JUMP_COOLDOWN_TICKS - elapsed).max(0)
        })
    }

    /// The text `KmMenu::Update` writes over the 人物状态 label, if any.
    pub fn status_text(&self) -> Option<String> {
        let label = |name: &str, frames: f64| crate::tr!("{name} {}秒", (frames / 25.0) as i64);
        let faint = self.frames(self.timers.faint_seconds);
        let fixup = self.frames(self.timers.fixup_seconds);
        let speed = self.frames(self.timers.speed_seconds);
        if faint > 0.0 {
            Some(label(crate::tr!("眩晕"), faint))
        } else if fixup > FIXUP_LABEL_MIN_FRAMES {
            Some(label(crate::tr!("定身"), fixup))
        } else if speed > 0.0 {
            let name = match self.timers.speed_change {
                ..0 => crate::tr!("减速"),
                0 => crate::tr!("变速"),
                1.. => crate::tr!("加速"),
            };
            Some(label(name, speed))
        } else if self.jump_cooldown_ticks() > 0 {
            Some(label(crate::tr!("间隔"), f64::from(self.jump_cooldown_ticks())))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;

/// Source `KmNpc::m_Alpha` (`0` = opaque, `16` = half-transparent teammate,
/// `1` = near-invisible enemy) from `GameMain.cpp:1333-1345` and
/// `KmNpc.cpp:559-579`.
pub fn entity_stealth_alpha(
    entity: &crate::world::Entity,
    viewer_find_hide: bool,
    is_teammate: bool,
) -> u8 {
    if !entity.hidden || viewer_find_hide {
        0
    } else if is_teammate {
        16
    } else {
        1
    }
}

/// True when `entity` has positive `m_Alpha` for this viewer (`m_Alpha > 0`),
/// which hides its nameplate/HP (`KmObj.cpp:176,260`), blocks selection
/// (`KmObj.cpp:403`), and hides the target HUD (`Menu.cpp:441`).
pub fn entity_is_stealthed_from_viewer(
    world: &crate::world::WorldSnapshot,
    entity: &crate::world::Entity,
    viewer_find_hide: bool,
) -> bool {
    let is_teammate = world
        .team
        .members
        .iter()
        .any(|member| member.name == entity.name);
    entity_stealth_alpha(entity, viewer_find_hide, is_teammate) > 0
}
