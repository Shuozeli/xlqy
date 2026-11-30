//! Assistant.cpp m_SkillTime[10], independent of actual skill cooldowns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TimerIndex(usize);

impl TimerIndex {
    pub(super) fn for_slot(support: bool, index: usize) -> Self {
        // Original AutoUseSkill uses [1..=6], AutoSkill [6..=9]. The shared
        // sixth counter is intentional source compatibility, not a typo here.
        assert!(index < if support { 4 } else { 6 });
        Self(index + if support { 6 } else { 1 })
    }
}

#[derive(Clone, Debug)]
pub(super) struct SlotTimers {
    seconds: [u64; 10],
}

impl Default for SlotTimers {
    fn default() -> Self {
        Self {
            seconds: [10_000; 10],
        }
    }
}

impl SlotTimers {
    /// Original AddSkillTime(1): one credit for one admitted, living, running
    /// MainLoop callback. The caller owns that gate; elapsed wall time never
    /// catches up missed callbacks.
    pub(super) fn advance_callback(&mut self) {
        for value in &mut self.seconds {
            *value = value.saturating_add(1);
        }
    }

    pub(super) fn ready(&self, index: TimerIndex, interval_ms: u64) -> bool {
        self.seconds[index.0] >= interval_ms.div_ceil(1_000)
    }

    pub(super) fn consume(&mut self, index: TimerIndex) {
        self.seconds[index.0] = 0;
    }
}

#[cfg(test)]
mod tests;
