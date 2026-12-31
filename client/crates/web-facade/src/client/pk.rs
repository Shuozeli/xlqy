//! PK menu and the PK-mode exit countdown of the web client, with the same
//! source rules as the desktop HUD (`xlqy_core::pk_mode`).

use xlqy_app::SessionEvent;
use xlqy_core::pk_mode::{self, LogoutCountdown, LogoutKind, LogoutStep, SwitchCheck};

use super::WebClient;

impl WebClient {
    /// `KmGame::SetPkMode` client checks, then `C2sSetPkMode`.
    pub(super) fn set_pk_mode(&mut self, mode: u8) {
        let Some((current, effective_level, feud_lock_remaining_ms)) = self.world().map(|world| {
            let eligible = pk_mode::meets_feud_level(world.char.level, world.char.asc_class);
            (
                world.char.pk_mode,
                if eligible { pk_mode::FEUD_MIN_LEVEL } else { 0 },
                world.char.feud_lock_remaining_ms,
            )
        }) else {
            return;
        };
        if feud_lock_remaining_ms > 0 && mode != pk_mode::FEUD {
            let rem = pk_mode::format_lock_remaining(feud_lock_remaining_ms);
            self.game.notice(xlqy_core::tr!(
                "仇杀模式锁定中（剩余在线时间{}），锁定期间无法切换PK模式",
                rem
            ));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        match pk_mode::check_switch(
            current,
            mode,
            effective_level,
            self.now_ms,
            &mut self.game.pk_switch_timer_ms,
        ) {
            SwitchCheck::Unchanged => return,
            SwitchCheck::Refused(text) => self.game.notice(text),
            SwitchCheck::Send => {
                self.send_command(&xlqy_app::ClientCommand::SetPkMode { mode });
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// 退出: leave at once unless a PK mode is on outside a town map
    /// (`KmGame::BeginLogout`). Returns whether the exit was delayed.
    pub(super) fn begin_logout(&mut self) -> bool {
        let Some((pk, map_pk)) = self
            .world()
            .filter(|_| self.socket_open && self.session.in_game_world())
            .map(|world| (world.char.pk_mode, world.map_pk_mode))
        else {
            return false;
        };
        if !pk_mode::logout_needs_countdown(pk, map_pk) {
            return false;
        }
        if self.game.logout_countdown.is_none() {
            let mut countdown = LogoutCountdown::start(LogoutKind::Quit, self.now_ms);
            if let LogoutStep::Line(text) = countdown.poll(self.now_ms, pk, map_pk) {
                self.game.notice(text);
            }
            self.game.logout_countdown = Some(countdown);
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    /// `KmGame::CancelLogout`.
    pub(super) fn cancel_logout(&mut self) {
        if self.game.logout_countdown.take().is_some() {
            self.game.notice(pk_mode::logout_cancelled_text());
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// One page-clock pass of the countdown.
    pub(super) fn tick_logout(&mut self, now_ms: u64) {
        let Some(mut countdown) = self.game.logout_countdown.take() else {
            return;
        };
        let (pk, map_pk) = self
            .world()
            .map_or((0, 0), |world| (world.char.pk_mode, world.map_pk_mode));
        match countdown.poll(now_ms, pk, map_pk) {
            LogoutStep::Wait => self.game.logout_countdown = Some(countdown),
            LogoutStep::Line(text) => {
                self.game.notice(text);
                self.game.logout_countdown = Some(countdown);
                self.revision = self.revision.wrapping_add(1);
            }
            LogoutStep::Leave(_) => self.apply(SessionEvent::BackToLogin),
        }
    }
}
