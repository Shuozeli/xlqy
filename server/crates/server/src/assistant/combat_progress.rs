//! When the assistant gives up a monster it keeps attacking.
//!
//! The original counted every issued attack (`Assistant.cpp` `m_AttackCount`)
//! and deleted the monster from the client after 50, so that one which cannot
//! be reached or hurt is not attacked forever. A gold or boss monster needs
//! hundreds of attacks, so that rule also abandoned every long fight halfway
//! (player report, 2026-12-16). Here the 50 attacks count from the last
//! progress instead.
//!
//! Progress is a new lowest life of the monster while the damage done to it by
//! this player, his pets or his team grew. The server's contribution ledger
//! (`NpcInstance::contributions`) supplies that damage, so a stranger killing
//! a monster which this character cannot reach is not progress, and neither is
//! life that healed and was beaten down again.
use super::{ActivityKind, Intent, PlayerObservation, Runtime, TargetObservation};

/// Original `m_AttackCount` limit.
pub(super) const ATTACKS_WITHOUT_PROGRESS: u8 = 50;

/// A monster that loses its target heals a third of its life every ten
/// seconds. One that healed in the middle of a fight may be measured from its
/// healed life this many times before it must fall below its lowest life
/// again; otherwise a monster that heals faster than it is hurt would be
/// fought forever.
const MEASURE_AGAIN_AFTER_HEALING: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CombatProgress {
    /// Life and team damage at the last progress.
    life: i32,
    team_damage: i64,
    /// Lowest life of the whole fight; `life` is higher only after healing.
    lowest_life: i32,
    measured_again: u8,
}

impl CombatProgress {
    fn new(target: &TargetObservation) -> Self {
        Self {
            life: target.life,
            team_damage: target.team_damage,
            lowest_life: target.life,
            measured_again: 0,
        }
    }
}

pub(super) enum CombatDecision {
    Continue,
    RestartMeasurement(CombatProgress),
    GiveUp,
}

impl Runtime {
    /// A newly acquired monster starts a fresh count (source `m_AttNpc`).
    pub(super) fn begin_combat_attempts(&mut self, target: &TargetObservation) {
        self.source_attempt_count = 0;
        self.combat_progress = Some(CombatProgress::new(target));
    }

    /// Compare the leased monster with the last progress, once per admitted
    /// callback and before any limit is checked. Returns whether the fight
    /// went forward. Allocates nothing: this runs for every running assistant.
    pub(super) fn observe_combat_progress(&mut self, targets: &[TargetObservation]) -> bool {
        let Some(target) = self
            .target
            .as_ref()
            .filter(|lease| lease.activity == ActivityKind::Combat)
            .and_then(|lease| {
                targets
                    .iter()
                    .find(|target| target.entity_id == lease.entity_id)
            })
        else {
            return false;
        };
        let progress = self
            .combat_progress
            .get_or_insert_with(|| CombatProgress::new(target));
        // The ledger restarts at zero when the monster heals completely, so
        // any change of the sum means that the team hit it again.
        if target.life >= progress.life || target.team_damage == progress.team_damage {
            return false;
        }
        progress.life = target.life;
        progress.team_damage = target.team_damage;
        if target.life < progress.lowest_life {
            progress.lowest_life = target.life;
            progress.measured_again = 0;
        }
        self.source_attempt_count = 0;
        self.forget_unreachable_target(&target.entity_id);
        true
    }

    /// Gives the monster up after 50 attacks without progress, for as long as
    /// it stays in sight, or for a while when there is no way to it or its
    /// life does not fall.
    pub(super) fn give_up_monster(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
    ) -> Option<Intent> {
        let for_a_while =
            self.has_no_way_to(&target.entity_id) || self.gets_nowhere_with(&target.entity_id);
        if !for_a_while && !self.apply_combat_limit(target) {
            return None;
        }
        // Source clears both companion object pointers unconditionally.
        // A dead companion is absent from the living observation but can
        // still retain its previous owned target in the authoritative map.
        let release = self.release_companions(player, target);
        if for_a_while {
            self.release_target();
        } else {
            self.tell_fruitless(self.decision_at_ms);
            self.exhaust_combat_target(&target.entity_id);
        }
        Some(release)
    }

    pub(super) fn combat_decision(&self, target: &TargetObservation) -> CombatDecision {
        if self.source_attempt_count < ATTACKS_WITHOUT_PROGRESS {
            return CombatDecision::Continue;
        }
        if let Some(progress) = self.combat_progress {
            if target.life > progress.life
                && target.team_damage != progress.team_damage
                && progress.measured_again < MEASURE_AGAIN_AFTER_HEALING
            {
                return CombatDecision::RestartMeasurement(CombatProgress {
                    life: target.life,
                    team_damage: target.team_damage,
                    measured_again: progress.measured_again + 1,
                    ..progress
                });
            }
        }
        CombatDecision::GiveUp
    }

    /// Both combat paths apply the same decision. Only a healed target can
    /// restart measurement without lowering its previous minimum life.
    pub(super) fn apply_combat_limit(&mut self, target: &TargetObservation) -> bool {
        match self.combat_decision(target) {
            CombatDecision::Continue => false,
            CombatDecision::GiveUp => true,
            CombatDecision::RestartMeasurement(next) => {
                self.combat_progress = Some(next);
                self.source_attempt_count = 0;
                false
            }
        }
    }
}
