//! AutoAttack sets both companion targets before approaching or trying skills.
use super::{ActivityKind, Intent, Phase, PlayerObservation, Runtime, TargetObservation};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionTarget {
    pub run_id: u64,
    pub revision: u64,
    pub map_id: String,
    pub target_entity_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionRelease {
    pub run_id: u64,
    pub revision: u64,
    pub map_id: String,
    pub target_entity_id: String,
}

impl Runtime {
    pub(super) fn coordinate_companions(
        &self,
        player: &PlayerObservation,
        target: &TargetObservation,
    ) -> Intent {
        Intent::CoordinateCompanions {
            token: CompanionTarget {
                run_id: self.run_id,
                revision: self.revision,
                map_id: player.map_id.clone(),
                target_entity_id: target.entity_id.clone(),
            },
        }
    }

    pub fn accepts_companion_target(&self, token: &CompanionTarget) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Suspended)
            && self.run_id == token.run_id
            && self.revision == token.revision
            && self.target.as_ref().is_some_and(|lease| {
                lease.activity == ActivityKind::Combat && lease.entity_id == token.target_entity_id
            })
    }

    pub(super) fn release_companions(
        &self,
        player: &PlayerObservation,
        target: &TargetObservation,
    ) -> Intent {
        Intent::ReleaseCompanions {
            token: CompanionRelease {
                run_id: self.run_id,
                revision: self.revision,
                map_id: player.map_id.clone(),
                target_entity_id: target.entity_id.clone(),
            },
        }
    }

    pub fn accepts_companion_release(&self, token: &CompanionRelease) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Suspended)
            && self.run_id == token.run_id
            && self.revision == token.revision
            && (self
                .ignored_combat_targets
                .contains(&token.target_entity_id)
                || self.has_no_way_to(&token.target_entity_id)
                || self.gets_nowhere_with(&token.target_entity_id)
                || self.capture_hold_target.as_deref() == Some(&token.target_entity_id))
    }
}
