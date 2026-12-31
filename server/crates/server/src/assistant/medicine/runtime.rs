use super::{select, Config, Decision, Observation};
use crate::assistant::{Phase, Runtime};
use xlqy3_shared::models::Inventory;

impl Runtime {
    /// Read-only debug observation; never establishes or advances MainLoop.
    pub(crate) fn debug_main_loop_phase(&self) -> (Option<u64>, u64) {
        self.main_loop_clock.phase()
    }

    /// Session integration must call this before the running early return. The
    /// clock and medicine policy deliberately do not depend on run phase.
    pub(crate) fn medicine_tick(
        &mut self,
        now_ms: u64,
        config: &Config,
        actor: &Observation,
        inventory: &Inventory,
    ) -> Option<Decision> {
        let timer = self.main_loop_clock.advance(now_ms)?;
        // AutoEatItem and the running state machine share this callback.
        // Keep it until consumed; another non-due observation must not erase it.
        self.main_loop_ticket = Some((now_ms, timer));
        Some(select(config, timer, actor, inventory))
    }

    pub(crate) fn begin_charm_use(&mut self) {
        self.protection_state = crate::assistant::protection::State::Normal;
        self.next_protection_id = self.next_protection_id.saturating_add(1);
        self.medicine_wait_ticks = 6;
        self.medicine_blocks_decision = self.phase != Phase::Idle;
        // Source GetDownMount/DoStand abandons the prior world action, then
        // AutoUseItem replaces m_State with emUseItem, returning to emNormal.
        self.pending_navigation_id = None;
        self.pending_action_id = None;
        self.pending_preparation = None;
        // AutoUseItem("符") does not clear Assistant.cpp's m_AttNpc or cached
        // resource names. Resume those leases after emUseItem finishes.
        if self.phase != Phase::Idle {
            self.phase = Phase::Searching;
        }
    }

    /// 随机传送卷轴 carries away at once: like a charm, without the wait.
    pub(crate) fn begin_scroll_use(&mut self) {
        self.begin_charm_use();
        self.medicine_wait_ticks = 0;
        self.medicine_blocks_decision = false;
    }

    /// OnUseItem runs after AutoEatItem in the same admitted callback. The
    /// callback that decrements 1 to 0 still cannot execute OnNormal, nor may
    /// intervening 100ms session ticks bypass that gate. Run/Stop reset m_State
    /// (Assistant.cpp:75) but never reset MainLoop's modulo clock.
    pub(crate) fn finish_medicine_callback(&mut self, dead: bool) {
        if dead || self.phase == Phase::Idle {
            return;
        }
        self.medicine_blocks_decision = self.medicine_wait_ticks > 0;
        self.medicine_wait_ticks = self.medicine_wait_ticks.saturating_sub(1);
    }

    #[cfg(test)]
    pub(crate) fn charm_wait_for_test(&self) -> (u8, bool) {
        (self.medicine_wait_ticks, self.medicine_blocks_decision)
    }
}
