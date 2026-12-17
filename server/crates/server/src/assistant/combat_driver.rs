//! AutoAttack enters GetDownMount before AutoUseSkill and only within distance 400.
use super::{
    within_rect, ActivityKind, Intent, Phase, PlayerObservation, Runtime, SkillObservation,
    StopReason, TargetLease, TargetObservation,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatPreparation {
    pub run_id: u64,
    pub revision: u64,
    pub preparation_id: u64,
    pub map_id: String,
    pub target_entity_id: String,
}

// KmObj::GetDistance returns floor(sqrt(dx² + 4dy²)). Avoid both floating-point
// rounding and the rectangular corner which is outside the source attack range.
pub(super) fn source_distance_in_range(x: u16, y: u16, tx: u16, ty: u16, distance: u16) -> bool {
    let dx = u64::from(x.abs_diff(tx));
    let dy = u64::from(y.abs_diff(ty));
    dx * dx + 4 * dy * dy < (u64::from(distance) + 1).pow(2)
}

fn in_attack_range(player: &PlayerObservation, target: &TargetObservation) -> bool {
    source_distance_in_range(player.x, player.y, target.x, target.y, 400)
}

impl Runtime {
    /// Where a click on a monster swings instead of running (KmNpc.cpp:
    /// 255-262, 1074-1086): inside the strict box, or where `FindPath` just
    /// refused to bring the hero any nearer.
    fn within_swing(&self, player: &PlayerObservation, target: &TargetObservation) -> bool {
        let strict = player.x.abs_diff(target.x) < crate::world::SOURCE_BASIC_ATTACK_APPROACH_X
            && player.y.abs_diff(target.y) < crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y;
        strict
            || self
                .stuck_beside
                .as_ref()
                .is_some_and(|(entity_id, from, to)| {
                    *entity_id == target.entity_id
                        && *from == (player.x, player.y)
                        && *to == (target.x, target.y)
                })
    }

    /// AutoSkill returns false when GetDownMount fails. OnNormal then enters
    /// AutoAttack in this same callback; only the already-selected self skill
    /// may use this continuation, never a resource counterattack or attack key.
    pub(crate) fn support_preparation_failed(
        &mut self,
        action_id: u64,
        target_entity_id: &str,
        now_ms: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Option<Vec<Intent>> {
        if self.pending_action_id != Some(action_id)
            || self.resource_counterattack_action_id == Some(action_id)
            || target_entity_id != player.entity_id
            || self.phase == Phase::Idle
        {
            return None;
        }
        self.action_resolved(action_id, false, false, now_ms);
        if player.dead {
            return Some(self.suspend(StopReason::Dead));
        }
        if player.exclusive_activity {
            return Some(self.suspend(StopReason::ExclusiveActivity));
        }
        if player.casting_or_gathering {
            return Some(Vec::new());
        }

        let cached_combat = self
            .target
            .as_ref()
            .filter(|lease| lease.activity == ActivityKind::Combat);
        let target = if let Some(lease) = cached_combat {
            let Some(target) = targets
                .iter()
                .find(|target| target.entity_id == lease.entity_id)
            else {
                // A missing cached name makes source AutoAttack return false
                // without acquiring another enemy in this callback.
                self.release_target();
                return Some(self.continue_or_start_roam().into_iter().collect());
            };
            target
        } else {
            let nearest_enemy_distance = self.nearest_enemy_distance(player, targets);
            let Some((ActivityKind::Combat, target)) =
                self.select_target(player, targets, nearest_enemy_distance, false)
            else {
                return Some(self.continue_or_start_roam().into_iter().collect());
            };
            self.target = Some(TargetLease {
                entity_id: target.entity_id.clone(),
                activity: ActivityKind::Combat,
                acquired_at_ms: now_ms,
                last_observed_at_ms: now_ms,
            });
            self.begin_combat_attempts(target);
            target
        };
        if target.source_dead {
            self.record_observed_kill(&target.display_name);
            self.release_target();
            return Some(Vec::new());
        }
        let mut followups = Vec::new();
        if player.has_living_companions {
            followups.push(self.direct_companions(player, target, skills));
        }
        followups.extend(self.drive_combat_with_run_snapshot(player, target, targets, skills));
        Some(followups)
    }

    pub(super) fn drive_combat(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        // Assistant.cpp checks this before range/preparation/skill handling.
        // Its Npc::Delete is a client-local cache deletion, so the server keeps
        // the world entity and suppresses it only for this assistant run.
        // The remake counts only attacks without progress (`combat_progress`).
        if self.combat_attempts_exhausted(target) {
            // Source clears both companion object pointers unconditionally.
            // A dead companion is absent from the living observation but can
            // still retain its previous owned target in the authoritative map.
            let release = self.release_companions(player, target);
            self.exhaust_combat_target(&target.entity_id);
            return vec![release];
        }
        if self.pending_action_id.is_some() || self.pending_preparation.is_some() {
            return Vec::new();
        }
        if !in_attack_range(player, target) {
            return vec![self.approach_combat(target)];
        }
        if !player.mounted
            && player.basic_attack_target == target.entity_id
            && self.only_ordinary_attack(player, skills)
        {
            // The swing repeats by itself; preparing would interrupt it.
            self.phase = Phase::SelectingSkill;
            self.record_combat_attempt();
            self.record_efficiency_action();
            return Vec::new();
        }
        // A source attack reconsiders preparation each MainLoop after entering
        // range, including a pursuit started after a rejected mount command.
        if !player.cast_prepared || player.mounted {
            let mut intents = Vec::new();
            if let Some(navigation_id) = self.pending_navigation_id.take() {
                intents.push(Intent::CancelNavigation {
                    run_id: self.run_id,
                    revision: self.revision,
                    navigation_id,
                });
            }
            self.next_preparation_id = self.next_preparation_id.saturating_add(1).max(1);
            let token = CombatPreparation {
                run_id: self.run_id,
                revision: self.revision,
                preparation_id: self.next_preparation_id,
                map_id: player.map_id.clone(),
                target_entity_id: target.entity_id.clone(),
            };
            self.pending_preparation = Some(token.clone());
            self.phase = Phase::SelectingSkill;
            intents.push(Intent::PrepareCombat { token });
            intents
        } else {
            self.select_attack(player, target, targets, skills)
        }
    }

    pub fn accepts_combat_preparation(&self, token: &CombatPreparation) -> bool {
        self.phase != Phase::Idle
            && self.run_id == token.run_id
            && self.revision == token.revision
            && self.pending_preparation.as_ref() == Some(token)
            && self.target.as_ref().is_some_and(|target| {
                target.activity == ActivityKind::Combat
                    && target.entity_id == token.target_entity_id
            })
    }

    /// Continue only the correlated attack in the already admitted decision.
    /// Do not call tick again, reset its clock, or re-run support/resource selection.
    pub fn combat_prepared(
        &mut self,
        token: &CombatPreparation,
        prepared: bool,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        if !self.accepts_combat_preparation(token) {
            return Vec::new();
        }
        self.pending_preparation = None;
        if player.map_id != token.map_id {
            self.release_target();
            return Vec::new();
        }
        if player.dead {
            return self.suspend(StopReason::Dead);
        }
        if player.exclusive_activity {
            return self.suspend(StopReason::ExclusiveActivity);
        }
        if player.casting_or_gathering {
            self.phase = Phase::SelectingSkill;
            return Vec::new();
        }
        let Some(target) = targets
            .iter()
            .find(|target| target.entity_id == token.target_entity_id)
        else {
            self.release_target();
            return Vec::new();
        };
        if !target.supports(ActivityKind::Combat) {
            if target.source_dead {
                self.record_observed_kill(&target.display_name);
            }
            self.release_target();
            return Vec::new();
        }
        if !prepared || !player.cast_prepared || player.mounted {
            *self
                .statistics
                .failures
                .entry("combat-preparation-rejected")
                .or_default() += 1;
            // Original failed GetDownMount pursues rather than spending a slot.
            return vec![self.navigate(ActivityKind::Combat, &target.entity_id, 0, 0)];
        }
        if !in_attack_range(player, target) {
            return vec![self.approach_combat(target)];
        }
        self.select_attack(player, target, targets, skills)
    }

    fn approach_combat(&mut self, target: &TargetObservation) -> Intent {
        let mut intent =
            self.navigate_or_retarget(ActivityKind::Combat, &target.entity_id, 400, 200);
        let Intent::NavigateToEntity {
            desired_distance, ..
        } = &mut intent
        else {
            unreachable!("navigate constructs an entity navigation intent")
        };
        *desired_distance = Some(400);
        intent
    }

    fn select_attack(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        let skill = match super::capture::plan(player, target, skills) {
            super::capture::Plan::Cast(skill) => Some(skill),
            // Keep pursuing the capturable target; never kill it meanwhile.
            super::capture::Plan::Wait => {
                return vec![self.navigate_or_retarget(
                    ActivityKind::Combat,
                    &target.entity_id,
                    0,
                    0,
                )];
            }
            super::capture::Plan::Fight => {
                self.select_skill(false, player, Some(target), targets, skills)
            }
        };
        let Some(skill) = skill else {
            if self.within_swing(player, target) && self.only_ordinary_attack(player, skills) {
                return self.begin_basic_attack(target);
            }
            // Assistant.cpp AutoAttack: a rejected/unready/empty quick key
            // does not stop this run. AutoUseSkill already consumed any due
            // slot; DoRun while NPC_RUN only replaces m_Dest and keeps the
            // current navigation identity until OnRun consumes a waypoint.
            return vec![self.navigate_or_retarget(ActivityKind::Combat, &target.entity_id, 0, 0)];
        };
        if !within_rect(
            player.x,
            player.y,
            target.x,
            target.y,
            skill.target_range_x,
            skill.target_range_y,
        ) {
            return vec![self.navigate_or_retarget(
                ActivityKind::Combat,
                &target.entity_id,
                skill.target_range_x,
                skill.target_range_y,
            )];
        }
        let mut intents = Vec::new();
        if let Some(navigation_id) = self.pending_navigation_id.take() {
            intents.push(Intent::CancelNavigation {
                run_id: self.run_id,
                revision: self.revision,
                navigation_id,
            });
        }
        intents.push(self.begin_skill(skill, &target.entity_id));
        // Source m_AttackCount increments when AutoUseSkill successfully
        // issued the command, before the eventual accept/completion result.
        self.record_combat_attempt();
        self.record_efficiency_action();
        intents
    }

    /// Whether the player wants to attack (an attack row is on), but no such
    /// row holds a skill he can pay for now. A skill which only waits for its
    /// cooldown, its interval or its condition does not count.
    fn only_ordinary_attack(
        &self,
        player: &PlayerObservation,
        skills: &[SkillObservation],
    ) -> bool {
        let Some(config) = self.config.as_ref() else {
            return false;
        };
        let mut rows = config
            .attack_skills
            .iter()
            .filter(|row| !row.disabled)
            .peekable();
        rows.peek().is_some()
            && !rows.any(|row| {
                row.quick_slot
                    .and_then(|key| player.quick_skill_ids.get(usize::from(key)))
                    .filter(|skill_id| !skill_id.is_empty())
                    .and_then(|skill_id| skills.iter().find(|skill| skill.skill_id == *skill_id))
                    .is_some_and(|skill| skill.active_castable && skill.resources_available)
            })
    }

    /// The original assistant had no ordinary attack: without a usable skill
    /// it ran up to the monster and stood there (owner decision 2026-12-17).
    fn begin_basic_attack(&mut self, target: &TargetObservation) -> Vec<Intent> {
        let mut intents = Vec::new();
        if let Some(navigation_id) = self.pending_navigation_id.take() {
            intents.push(Intent::CancelNavigation {
                run_id: self.run_id,
                revision: self.revision,
                navigation_id,
            });
        }
        self.phase = Phase::SelectingSkill;
        self.current_skill_id.clear();
        intents.push(Intent::BasicAttack {
            run_id: self.run_id,
            revision: self.revision,
            target_entity_id: target.entity_id.clone(),
        });
        self.record_combat_attempt();
        self.record_efficiency_action();
        intents
    }

    fn navigate_or_retarget(
        &mut self,
        activity: ActivityKind,
        target_entity_id: &str,
        desired_range_x: u16,
        desired_range_y: u16,
    ) -> Intent {
        let Some(navigation_id) = self.pending_navigation_id else {
            return self.navigate(activity, target_entity_id, desired_range_x, desired_range_y);
        };
        self.phase = Phase::Pursuing;
        Intent::NavigateToEntity {
            run_id: self.run_id,
            revision: self.revision,
            navigation_id,
            activity,
            target_entity_id: target_entity_id.to_string(),
            desired_range_x,
            desired_range_y,
            desired_distance: None,
        }
    }
}
