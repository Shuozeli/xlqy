use super::super::{
    Intent, Phase, PlayerObservation, Runtime, SkillObservation, TargetObservation,
};

impl Runtime {
    /// Observe the source callback ticket without consuming it. Prelude work
    /// such as automatic repair/identify shares this exact callback with the
    /// later running-state decision.
    pub(crate) fn pending_main_loop_counter(&self, now_ms: u64) -> Option<u64> {
        self.main_loop_ticket
            .and_then(|(at, counter)| (at == now_ms).then_some(counter))
    }

    pub(crate) fn chat_callback(
        &mut self,
        config: &xlqy3_shared::assistant_chat::Config,
    ) -> Option<(u8, String)> {
        self.chat_state.advance(config)
    }

    /// A callback belongs to one observed timestamp and may be consumed once.
    /// Counter is the source m_Timer callback count, not a Unix-second number.
    pub(crate) fn take_main_loop_callback(&mut self, now_ms: u64) -> Option<u64> {
        self.main_loop_ticket
            .take()
            .and_then(|(at, counter)| (at == now_ms).then_some(counter))
    }

    /// Production entry point: movement/completions are handled every 100ms by
    /// the session, but all new normal-state decisions use AutoEatItem's exact
    /// admitted callback. Run/Stop/config changes never reset this clock.
    pub(crate) fn main_loop_tick(
        &mut self,
        now_ms: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        let Some(counter) = self.take_main_loop_callback(now_ms) else {
            return Vec::new();
        };
        let intents = self.decide(now_ms, counter, player, targets, skills);
        self.observe_combat(now_ms, player, targets, skills, &intents);
        intents
    }

    fn decide(
        &mut self,
        now_ms: u64,
        counter: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        // Source MainLoop calls AddSkillTime(1) after its death and stopped
        // gates. A late callback adds exactly one second, not elapsed time.
        if self.phase != Phase::Idle && !player.dead {
            self.slot_timers.advance_callback();
        }
        self.record_statistics_callback(player, counter);
        if self.phase == Phase::Idle
            || player.dead
            || player.exclusive_activity
            || self.medicine_blocks_decision
        {
            return self.tick_admitted(now_ms, player, targets, skills, Some(counter));
        }
        if self.phase == Phase::Suspended {
            self.phase = Phase::Searching;
            self.stop_reason = None;
        }
        if let Some(intents) = self.cancel_lost_active_resource(player, targets) {
            return intents;
        }
        if let Some(intents) = self.active_resource_counterattack(player, targets, skills) {
            return intents;
        }
        if let Some(intents) = self.protection_tick(player, counter) {
            return intents;
        }
        self.tick_admitted(now_ms, player, targets, skills, Some(counter))
    }
}
