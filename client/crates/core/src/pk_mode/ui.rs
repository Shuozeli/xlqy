//! Desktop HUD reducer half of PK modes (`UiModel::pk`, `UiEvent::Pk`).

use super::{
    check_switch, feud_confirm_text, format_lock_remaining, is_ascended, logout_cancelled_text,
    logout_needs_countdown, meets_feud_level, LogoutCountdown, LogoutKind, LogoutStep, SwitchCheck,
    FEUD, FEUD_MIN_LEVEL,
};

/// HUD PK events of the desktop UI model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkUiEvent {
    /// PK menu row 0..2 (`PkMenu.cpp:52-55` → `KmGame::SetPkMode`).
    Select(u8),
    /// One frame of the source `m_LogoutTimer` (`BeginLogout` once a second).
    LogoutTick,
    /// Source `CancelLogout`: a ground click stops a pending exit countdown.
    CancelLogout,
    /// Source `KmGame::ShowExit`, the in-game Esc (see `show_exit`).
    ShowExit { standing: bool },
}

/// PK state of the desktop UI model. The shell mirrors `mode`, `char_level`
/// and `map_pk_mode` from the authoritative world every frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PkUiState {
    /// Optimistic source PK mode, reconciled by the authoritative PK update.
    pub mode: u8,
    pub char_level: i64,
    /// The character has ascended at least once.
    pub ascended: bool,
    /// Character's ascension class (3.0.8 requires Third lv80+ or Fourth for 仇杀).
    pub asc_class: crate::world::AscensionClass,
    /// Remaining online milliseconds of the 3.0.8 24h 仇杀 lock (`0` when unlocked).
    pub feud_lock_remaining_ms: u64,
    /// Authoritative 3.0.8 red-name flag (`honor_v2 >= 1`).
    pub is_red: bool,
    /// Source `KsMap::m_PkMode` of the current map.
    pub map_pk_mode: u8,
    /// Source `KmGame::m_PkTimer` (last passed check, `UiModel::clock_ms`).
    pub switch_timer_ms: Option<u64>,
    /// Source `m_LogoutTimer`: an exit delayed by a PK mode outside town.
    pub logout_countdown: Option<LogoutCountdown>,
}

impl PkUiState {
    pub fn sync(&mut self, world: &crate::world::WorldSnapshot) {
        self.mode = world.char.pk_mode;
        self.char_level = world.char.level;
        self.ascended = is_ascended(world.char.asc_class);
        self.asc_class = world.char.asc_class;
        self.feud_lock_remaining_ms = world.char.feud_lock_remaining_ms;
        self.is_red = world.char.is_red;
        self.map_pk_mode = world.map_pk_mode;
    }
}

fn logout_action(kind: LogoutKind) -> crate::ServerAction {
    match kind {
        LogoutKind::Quit => crate::ServerAction::Quit,
        LogoutKind::ReturnToLogin => crate::ServerAction::ReturnToLogin,
    }
}

/// Source `KmGame::CancelLogout`.
fn cancel_logout(model: &mut crate::UiModel) {
    if model.pk.logout_countdown.take().is_some() {
        model.chat_notice = Some(logout_cancelled_text().into());
    }
}

/// Source `UseQuickSkill` / `UseQuickItem` also cancel a pending exit.
pub(crate) fn cancel_on(model: &mut crate::UiModel, event: &crate::UiEvent) {
    if matches!(
        event,
        crate::UiEvent::QuickSkill(0..=9) | crate::UiEvent::QuickItem(_)
    ) {
        cancel_logout(model);
    }
}

/// Source `KmGame::BeginLogout` for 退出: leave at once unless a PK
/// mode is on outside a town map, which starts the six-second countdown.
pub(crate) fn begin_logout(
    model: &mut crate::UiModel,
    kind: LogoutKind,
    out: &mut Vec<crate::ServerAction>,
) {
    let state = model.pk;
    if !logout_needs_countdown(state.mode, state.map_pk_mode) {
        model.pk.logout_countdown = None;
        out.push(logout_action(kind));
        return;
    }
    let mut countdown = LogoutCountdown::start(kind, model.clock_ms);
    if let LogoutStep::Line(text) = countdown.poll(model.clock_ms, state.mode, state.map_pk_mode) {
        model.chat_notice = Some(text);
    }
    model.pk.logout_countdown = Some(countdown);
}

/// Reducer arm of `UiEvent::Pk`.
pub(crate) fn reduce(
    model: &mut crate::UiModel,
    event: PkUiEvent,
    out: &mut Vec<crate::ServerAction>,
) {
    match event {
        PkUiEvent::Select(mode) => {
            model.hud_popup = None;
            let state = &mut model.pk;
            if state.feud_lock_remaining_ms > 0 && mode != FEUD {
                let rem = format_lock_remaining(state.feud_lock_remaining_ms);
                model.chat_notice = Some(crate::tr!(
                    "仇杀模式锁定中（剩余在线时间{}），锁定期间无法切换PK模式",
                    rem
                ));
                return;
            }
            let effective_level = if meets_feud_level(state.char_level, state.asc_class) {
                FEUD_MIN_LEVEL
            } else {
                0
            };
            match check_switch(
                state.mode,
                mode,
                effective_level,
                model.clock_ms,
                &mut state.switch_timer_ms,
            ) {
                SwitchCheck::Unchanged => {}
                SwitchCheck::Refused(text) => model.chat_notice = Some(text.into()),
                SwitchCheck::Send if mode == FEUD => {
                    model.modal = Some(crate::Modal::Confirm {
                        owner: crate::ModalOwner::Shared,
                        msg: feud_confirm_text().into(),
                        on_ok: crate::ServerAction::SetPkMode(FEUD),
                    })
                }
                SwitchCheck::Send => out.push(crate::ServerAction::SetPkMode(mode)),
            }
        }
        PkUiEvent::LogoutTick => {
            let state = model.pk;
            let Some(mut countdown) = state.logout_countdown else {
                return;
            };
            match countdown.poll(model.clock_ms, state.mode, state.map_pk_mode) {
                LogoutStep::Wait => {}
                LogoutStep::Line(text) => model.chat_notice = Some(text),
                LogoutStep::Leave(kind) => {
                    model.pk.logout_countdown = None;
                    out.push(logout_action(kind));
                    return;
                }
            }
            model.pk.logout_countdown = Some(countdown);
        }
        PkUiEvent::CancelLogout => cancel_logout(model),
        PkUiEvent::ShowExit { standing } => crate::show_exit::show_exit(model, standing, out),
    }
}
