//! Owner `m_StateEffect` countdowns carried by `S2cStateUpdate`
//! (`NM_SPC_STATEEFFECT` `Effect[1..=6]`).
use super::p;

/// `KmGame::RecvSpcStateEffect` clamps negative slots to zero.
pub(super) fn control_timers(state: &p::S2cStateUpdate<'_>) -> xlqy_core::ControlTimers {
    xlqy_core::ControlTimers {
        speed_seconds: state.speed_seconds().max(0),
        fixup_seconds: state.fixup_seconds().max(0),
        faint_seconds: state.faint_seconds().max(0),
        hide_seconds: state.hide_seconds().max(0),
        find_hide_seconds: state.find_hide_seconds().max(0),
        immunity_seconds: state.immunity_seconds().max(0),
        speed_change: state.speed_change().signum(),
    }
}
