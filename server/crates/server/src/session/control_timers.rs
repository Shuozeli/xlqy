//! Owner-visible 变速/定身/眩晕 countdowns.
//!
//! The Windows server sends `NM_SPC_STATEEFFECT` (`SendSpcStateEffect`,
//! GameMain.cpp:6083) from `SetSpcStateEffect` whenever a monster or player
//! skill lands, and from `AddSpcLife` on revival/death. Its `Effect[i]` are
//! the whole seconds left in `m_StateEffect[i]`; `KmGame::RecvSpcStateEffect`
//! multiplies them by 25 frames and the client counts them down itself.
//!
//! That client copy is what actually enforces the states: `KmNpc::DoRun`
//! returns while `EFFECT_FIXUP` or `EFFECT_FAINT` is positive, `OnRun` calls
//! `DoStand` when either becomes active mid-run, `DoAttack`/`DoMagic`/
//! `UseSkill`/`DoSit` return while `EFFECT_FAINT` is positive, and
//! `DoAttack`/`DoMagic`/`UseSkill` also while `EFFECT_IMMUNITY` is. `RecvSpcRun`
//! on the server does not look at either timer, so this server keeps
//! accepting the owner's Run/Pos packets exactly as before.
//!
//! In this remake every `S2cStateUpdate` carries these countdowns, and
//! the per-second effect tick already sends one whenever a timer changes,
//! so apply, refresh, countdown, expiry and death all reach the client.

use xlqy3_shared::models::{ControlTimers, PlayerState};

use crate::effects::{
    TIMER_FAINT, TIMER_FIND_HIDE, TIMER_FIXUP, TIMER_HIDE, TIMER_IMMUNITY, TIMER_SPEED_TIME,
};

/// The `Effect[1..=6]` slots the client reads, clamped like
/// `RecvSpcStateEffect` (`if (p->Effect[i] < 0) p->Effect[i] = 0`).
pub(crate) fn project(player: &PlayerState) -> ControlTimers {
    let timers = &player.effects.timers;
    let hide_seconds = if crate::source_flags::active(player, crate::source_flags::HIDE) {
        timers[TIMER_HIDE].max(1)
    } else {
        timers[TIMER_HIDE].max(0)
    };
    ControlTimers {
        speed_seconds: timers[TIMER_SPEED_TIME].max(0),
        fixup_seconds: timers[TIMER_FIXUP].max(0),
        faint_seconds: timers[TIMER_FAINT].max(0),
        hide_seconds,
        find_hide_seconds: timers[TIMER_FIND_HIDE].max(0),
        immunity_seconds: timers[TIMER_IMMUNITY].max(0),
        speed_change: match timers[TIMER_SPEED_TIME] {
            ..=0 => 0,
            _ if crate::effects::slowed(player) => -1,
            _ => 1,
        },
    }
}

/// `KmNpc::BeAttack` (KmNpc.cpp:1691) clears the target's own
/// `EFFECT_FAINT` as soon as a physical attack reaches it. The source does
/// this in the victim's client, which is the only side that enforces faint;
/// here the server owns the gate, so the same release happens here and the
/// next `StateUpdate` tells the client. Returns whether anything changed.
pub(crate) fn release_faint_on_physical_hit(player: &mut PlayerState) -> bool {
    let changed = player.effects.timers[TIMER_FAINT] > 0;
    player.effects.timers[TIMER_FAINT] = 0;
    changed
}

#[cfg(test)]
mod tests;
