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
//!   `变速 N秒`, where `N = frames / 25`.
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

    /// `KmNpc::DoRun` / `OnRun`: no player run may start or continue.
    pub fn movement_locked(&self) -> bool {
        self.rooted() || self.stunned()
    }

    /// `DoAttack` / `DoMagic` / `UseSkill` / `DoSit`: 眩晕 only.
    pub fn actions_locked(&self) -> bool {
        self.stunned()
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
            Some(label(crate::tr!("变速"), speed))
        } else if self.jump_cooldown_ticks() > 0 {
            Some(label(crate::tr!("间隔"), f64::from(self.jump_cooldown_ticks())))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(timers: ControlTimers, observed_at: f64, now: f64) -> ControlClock {
        let mut clock = ControlClock::default();
        clock.observe(timers, observed_at);
        clock.observe(timers, now);
        clock
    }

    fn rooted_for(seconds: i32) -> ControlTimers {
        ControlTimers {
            fixup_seconds: seconds,
            ..ControlTimers::default()
        }
    }

    #[test]
    fn root_locks_movement_but_not_attacks() {
        // Arrange
        let timers = rooted_for(3);

        // Act
        let clock = clock(timers, 10.0, 10.5);

        // Assert
        assert!(clock.movement_locked());
        assert!(!clock.actions_locked());
    }

    #[test]
    fn stun_locks_movement_and_attacks() {
        // Arrange
        let timers = ControlTimers {
            faint_seconds: 2,
            ..ControlTimers::default()
        };

        // Act
        let clock = clock(timers, 0.0, 1.0);

        // Assert
        assert!(clock.movement_locked());
        assert!(clock.actions_locked());
    }

    #[test]
    fn root_releases_when_the_local_countdown_reaches_zero() {
        // Arrange
        let timers = rooted_for(3);

        // Act
        let clock = clock(timers, 10.0, 13.0);

        // Assert
        assert!(!clock.movement_locked());
        assert_eq!(clock.status_text(), None);
    }

    #[test]
    fn zero_projection_releases_immediately() {
        // Arrange
        let mut clock = clock(rooted_for(3), 0.0, 0.5);

        // Act
        clock.observe(ControlTimers::default(), 0.6);

        // Assert
        assert!(!clock.movement_locked());
    }

    #[test]
    fn repeated_projection_does_not_restart_the_countdown() {
        // Arrange
        let mut clock = ControlClock::default();
        clock.observe(rooted_for(2), 0.0);

        // Act
        clock.observe(rooted_for(2), 2.0);

        // Assert
        assert!(!clock.rooted());
    }

    #[test]
    fn status_text_counts_frames_div_25_with_faint_first() {
        // Arrange
        let timers = ControlTimers {
            speed_seconds: 9,
            fixup_seconds: 5,
            faint_seconds: 3,
            ..ControlTimers::default()
        };

        // Act
        let fresh = clock(timers, 0.0, 0.0).status_text();
        let later = clock(timers, 0.0, 0.5).status_text();

        // Assert: 75 frames → 3; 63 frames → 2.
        assert_eq!(fresh.as_deref(), Some("眩晕 3秒"));
        assert_eq!(later.as_deref(), Some("眩晕 2秒"));
    }

    #[test]
    fn root_label_hides_in_its_last_fifteen_frames_and_speed_follows() {
        // Arrange
        let timers = ControlTimers {
            speed_seconds: 4,
            fixup_seconds: 1,
            faint_seconds: 0,
            ..ControlTimers::default()
        };

        // Act: 25 - 10 = 15 frames of root left.
        let clock = clock(timers, 0.0, 0.4);

        // Assert
        assert!(clock.rooted());
        assert_eq!(clock.status_text().as_deref(), Some("变速 3秒"));
    }

    #[test]
    fn root_label_shows_zero_seconds_like_the_source() {
        // Arrange: 50 - 30 = 20 frames left → "定身 0秒".
        let timers = rooted_for(2);

        // Act
        let text = clock(timers, 0.0, 1.2).status_text();

        // Assert
        assert_eq!(text.as_deref(), Some("定身 0秒"));
    }

    #[test]
    fn jump_cooldown_counts_down_from_seventy_five_ticks() {
        // Arrange
        let mut clock = ControlClock::default();
        clock.start_jump_cooldown(10.0);

        // Act
        clock.observe(ControlTimers::default(), 10.5);

        // Assert: 75 - 12 ticks = 63 → `间隔 2秒`.
        assert_eq!(clock.jump_cooldown_ticks(), 63);
        assert_eq!(clock.status_text().as_deref(), Some("间隔 2秒"));
    }

    #[test]
    fn jump_cooldown_ends_after_three_seconds() {
        // Arrange
        let mut clock = ControlClock::default();
        clock.start_jump_cooldown(10.0);

        // Act
        clock.observe(ControlTimers::default(), 13.0);

        // Assert
        assert_eq!(clock.jump_cooldown_ticks(), 0);
        assert_eq!(clock.status_text(), None);
    }

    #[test]
    fn faint_text_outranks_the_jump_interval() {
        // Arrange
        let mut clock = ControlClock::default();
        clock.start_jump_cooldown(0.0);
        let timers = ControlTimers {
            faint_seconds: 2,
            ..ControlTimers::default()
        };

        // Act
        clock.observe(timers, 0.1);

        // Assert
        assert_eq!(clock.status_text().as_deref(), Some("眩晕 2秒"));
    }

    #[test]
    fn stealth_alpha_matches_source_teammate_enemy_and_find_hide_rules() {
        let mut clock = ControlClock::default();
        clock.observe(
            ControlTimers {
                hide_seconds: 10,
                find_hide_seconds: 0,
                ..ControlTimers::default()
            },
            1.0,
        );
        assert!(clock.hidden());
        assert!(!clock.finding_hidden());
        assert_eq!(clock.local_stealth_alpha(), 16);

        let hidden_player = crate::world::Entity {
            id: "entity/player/刺客".into(),
            name: "刺客".into(),
            kind: "player".into(),
            hidden: true,
            ..Default::default()
        };
        let visible_player = crate::world::Entity {
            hidden: false,
            ..hidden_player.clone()
        };
        assert_eq!(entity_stealth_alpha(&visible_player, false, false), 0);
        // Non-teammate without EFFECT_FIND_HIDE: near-invisible (m_Alpha = 1).
        assert_eq!(entity_stealth_alpha(&hidden_player, false, false), 1);
        // Teammate without EFFECT_FIND_HIDE: half-transparent (m_Alpha = 16).
        assert_eq!(entity_stealth_alpha(&hidden_player, false, true), 16);
        // Viewer with EFFECT_FIND_HIDE: revealed (m_Alpha = 0).
        assert_eq!(entity_stealth_alpha(&hidden_player, true, false), 0);
        assert_eq!(entity_stealth_alpha(&hidden_player, true, true), 0);
    }
}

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
