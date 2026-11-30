//! AutoPeel/AutoGet/AutoDig defer to a strictly nearer eligible enemy.
use super::{elliptical_distance_sq, ActivityKind, PlayerObservation, Runtime, TargetObservation};

fn resource(kind: ActivityKind) -> bool {
    matches!(
        kind,
        ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
    )
}

impl Runtime {
    /// Source OnGetItem/OnDigItem/OnPeelItem cancel an in-progress resource
    /// pose with DoStand before trying AutoUseSkill on the exact attacker.
    pub(super) fn active_resource_counterattack(
        &mut self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[super::SkillObservation],
    ) -> Option<Vec<super::Intent>> {
        if !player.casting_or_gathering || self.resource_counterattack_action_id.is_some() {
            return None;
        }
        let resource_action_id = self.pending_action_id?;
        let resource_activity = self.target.as_ref()?.activity;
        if !resource(resource_activity) {
            return None;
        }
        let attacker = self.resource_counterattack_target(player, targets)?;
        let mut intents = vec![super::Intent::CancelResourceAction {
            run_id: self.run_id,
            revision: self.revision,
            action_id: resource_action_id,
        }];
        self.pending_action_id = None;
        self.phase = super::Phase::Pursuing;
        if let Some(skill) = self.select_skill(false, player, Some(attacker), targets, skills) {
            intents.push(self.begin_resource_counterattack_skill(skill, &attacker.entity_id));
        }
        Some(intents)
    }

    /// Source `GetAttackNpc(0, 100)` returns the first map-list NPC whose
    /// object pointer is the player. It is intentionally independent of the
    /// auto-combat toggle and target filters.
    pub(super) fn resource_counterattack_target<'a>(
        &self,
        player: &PlayerObservation,
        targets: &'a [TargetObservation],
    ) -> Option<&'a TargetObservation> {
        targets.iter().find(|target| {
            target.targets_player
                && target.supports(ActivityKind::Combat)
                && elliptical_distance_sq(player, target).isqrt() <= 100
        })
    }

    /// Whether AutoPeel, AutoGet, or AutoDig would have retained/found a
    /// source target before reaching their unconditional counterattack check.
    pub(super) fn has_resource_candidate(
        &self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
    ) -> bool {
        let Some(config) = self.config.as_ref() else {
            return false;
        };
        config
            .activities
            .iter()
            .filter(|activity| activity.enabled && resource(activity.kind))
            .any(|activity| {
                targets.iter().any(|target| {
                    target.supports(activity.kind)
                        && activity.filter.matches(target)
                        && self.pickup_candidate_allowed(player, activity.kind, target)
                        && self.target.as_ref().is_none_or(|lease| {
                            lease.activity != activity.kind || lease.entity_id == target.entity_id
                        })
                })
            })
    }

    // Resolve once per admitted callback, not once per candidate resource.
    pub(super) fn nearest_enemy_distance(
        &self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
    ) -> Option<u64> {
        let config = self.config.as_ref()?;
        targets
            .iter()
            .filter(|enemy| {
                enemy.supports(ActivityKind::Combat)
                    && enemy.source_attack_eligible
                    && config.activities.iter().any(|activity| {
                        activity.enabled
                            && activity.kind == ActivityKind::Combat
                            && activity.filter.matches(enemy)
                    })
            })
            .map(|enemy| elliptical_distance_sq(player, enemy).isqrt())
            .min()
    }

    pub(super) fn resource_yields_to_enemy(
        &self,
        player: &PlayerObservation,
        kind: ActivityKind,
        target: &TargetObservation,
        nearest_enemy_distance: Option<u64>,
    ) -> bool {
        if !resource(kind) {
            return false;
        }
        // KmObj::GetDistance truncates sqrt(dx² + 4dy²). Comparing squares
        // would incorrectly defer when both source distances are equal.
        let distance = elliptical_distance_sq(player, target).isqrt();
        nearest_enemy_distance.is_some_and(|enemy_distance| enemy_distance < distance)
    }

    pub(super) fn resource_candidate_allowed(
        &self,
        player: &PlayerObservation,
        kind: ActivityKind,
        target: &TargetObservation,
        nearest_enemy_distance: Option<u64>,
        counterattack_pending: bool,
    ) -> bool {
        if !resource(kind) {
            return true;
        }
        // AutoGet/AutoDig/AutoPeel check their cached NPC before searching.
        // A nearer newly visible resource must not hide that cached target's
        // nearer-enemy deferral. Other activity kinds can still be considered.
        !counterattack_pending
            && self
                .target
                .as_ref()
                .is_none_or(|lease| lease.activity != kind || lease.entity_id == target.entity_id)
            && !self.resource_yields_to_enemy(player, kind, target, nearest_enemy_distance)
    }
}
