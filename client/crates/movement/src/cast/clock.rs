//! Live skill cooldowns and the cast in flight.
//!
//! The server counts `cooldown_ticks` down in whole seconds and pushes a
//! `SkillList` whenever a value changes (`KmSpc::UseSkill`'s `m_Timer`). The
//! clock turns each newly observed value into a local deadline, so a
//! cooldown ring runs smoothly between pushes and a press is refused
//! locally while the skill cools. A sent cast stays in flight until its
//! outcome (or a short timeout) so a second press cannot race the first
//! one's `SkillList`.

use xlqy_core::SkillEntry;

/// A cast without an answer after this long no longer blocks presses.
pub const IN_FLIGHT_TIMEOUT_MS: u64 = 1_500;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cooldown {
    skill_id: String,
    /// The server value the deadline was derived from (seconds).
    observed: i64,
    ready_at_ms: u64,
}

/// A cast sent and not answered yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InFlight {
    pub skill_id: String,
    pub client_action_id: u64,
    pub sent_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CastClock {
    cooldowns: Vec<Cooldown>,
    in_flight: Option<InFlight>,
}

impl CastClock {
    /// Observe the server's skill list at `now_ms`. Only a changed value
    /// moves a deadline: an unchanged push keeps the local countdown.
    pub fn observe_skills(&mut self, skills: &[SkillEntry], now_ms: u64) {
        self.cooldowns.retain(|cooldown| {
            skills
                .iter()
                .any(|skill| skill.skill_id == cooldown.skill_id)
        });
        for skill in skills {
            let observed = skill.cooldown.max(0);
            let deadline = now_ms.saturating_add(observed as u64 * 1_000);
            match self
                .cooldowns
                .iter_mut()
                .find(|cooldown| cooldown.skill_id == skill.skill_id)
            {
                Some(cooldown) if cooldown.observed == observed => {}
                Some(cooldown) => {
                    cooldown.observed = observed;
                    cooldown.ready_at_ms = deadline;
                }
                None => self.cooldowns.push(Cooldown {
                    skill_id: skill.skill_id.clone(),
                    observed,
                    ready_at_ms: deadline,
                }),
            }
            if observed > 0
                && self
                    .in_flight
                    .as_ref()
                    .is_some_and(|flight| flight.skill_id == skill.skill_id)
            {
                // The server accepted the cast: its cooldown is the answer.
                self.in_flight = None;
            }
        }
    }

    /// Milliseconds until `skill_id` is ready again (0 = ready).
    pub fn remaining_ms(&self, skill_id: &str, now_ms: u64) -> u64 {
        self.cooldowns
            .iter()
            .find(|cooldown| cooldown.skill_id == skill_id)
            .map_or(0, |cooldown| cooldown.ready_at_ms.saturating_sub(now_ms))
    }

    /// The full interval of the current cooldown as last observed (seconds).
    pub fn observed_seconds(&self, skill_id: &str) -> i64 {
        self.cooldowns
            .iter()
            .find(|cooldown| cooldown.skill_id == skill_id)
            .map_or(0, |cooldown| cooldown.observed)
    }

    /// A cast left at `now_ms`.
    pub fn begin(&mut self, skill_id: &str, client_action_id: u64, now_ms: u64) {
        self.in_flight = Some(InFlight {
            skill_id: skill_id.to_owned(),
            client_action_id,
            sent_ms: now_ms,
        });
    }

    /// The server answered the cast with this client action id (accepted,
    /// released or refused).
    pub fn settle(&mut self, client_action_id: u64) {
        if self
            .in_flight
            .as_ref()
            .is_some_and(|flight| flight.client_action_id == client_action_id)
        {
            self.in_flight = None;
        }
    }

    /// The unanswered cast, unless it timed out by `now_ms`.
    pub fn in_flight(&self, now_ms: u64) -> Option<&InFlight> {
        self.in_flight
            .as_ref()
            .filter(|flight| now_ms.saturating_sub(flight.sent_ms) < IN_FLIGHT_TIMEOUT_MS)
    }

    /// Forget everything (logout, map change, death).
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
