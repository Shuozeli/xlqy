use crate::ui::WorldSnapshot;

/// Speed the local player's next `NM_SPC_RUN` must claim.
///
/// Source `RecvSpcRun` refuses any Run whose speed differs from the server's
/// `m_Speed`, and the server pushes that value with its `速度` command. Here
/// the complete StateUpdate projection (and the login snapshot) carry the
/// server's effective speed into `char.speed`; the client never derives its
/// own value from mounts or buffs. The source base speed is only the fallback
/// before the first authoritative world exists.
pub(crate) fn local_run_speed(world: Option<&WorldSnapshot>) -> u8 {
    world
        .map(|world| xlqy_core::clamp_source_speed(world.char.speed))
        .unwrap_or(xlqy_core::SOURCE_BASE_SPEED)
}

/// The speed the local hero runs at now: the same value for the walker's
/// source ticks and the `KmGame::MoveMap` camera (`m_Spc.m_Speed`).
pub(crate) fn current_run_speed() -> u8 {
    #[cfg(test)]
    if let Some(speed) = TEST_SPEED.with(std::cell::Cell::get) {
        return speed;
    }
    local_run_speed(crate::runtime::inbox::FBS_WORLD.lock().unwrap().as_ref())
}

#[cfg(test)]
thread_local! {
    /// Per-test-thread speed so movement harnesses never share the global world.
    pub(crate) static TEST_SPEED: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests;
