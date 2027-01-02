use super::*;

impl Runtime {
    pub(super) fn drive_combat_with_run_snapshot(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        let intents = self.drive_combat(player, target, targets, skills);
        self.combat_run_snapshot = intents.iter().find_map(|intent| match intent {
            Intent::NavigateToEntity {
                navigation_id,
                activity: ActivityKind::Combat,
                ..
            } => Some(CombatRunSnapshot {
                navigation_id: *navigation_id,
                map_id: player.map_id.clone(),
                player_position: (player.x, player.y),
                player_state: (
                    player.cast_prepared,
                    player.mounted,
                    player.casting_or_gathering,
                ),
                target_entity_id: target.entity_id.clone(),
                target_position: (target.x, target.y),
                rejected: false,
            }),
            _ => None,
        });
        intents
    }

    pub(super) fn drive_resource(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
        activity: ActivityKind,
    ) -> Vec<Intent> {
        if self.pending_action_id.is_some() || self.pending_navigation_id.is_some() {
            return Vec::new();
        }
        if !source_resource_in_range(player.x, player.y, target.x, target.y) {
            // The authoritative source boundary is an ellipse, while the path
            // planner accepts an axis-aligned arrival box. 71x35 keeps every
            // possible corner strictly inside dx^2 + 4dy^2 < 101^2.
            return vec![self.navigate(activity, &target.entity_id, 71, 35)];
        }
        self.next_action_id = self.next_action_id.saturating_add(1).max(1);
        self.pending_action_id = Some(self.next_action_id);
        self.phase = Phase::AwaitingAction;
        self.record_resource_attempt();
        self.record_efficiency_action();
        self.record_activity_attempt(activity);
        vec![Intent::ResourceAction {
            run_id: self.run_id,
            revision: self.revision,
            action_id: self.next_action_id,
            activity,
            target_entity_id: target.entity_id.clone(),
        }]
    }

    /// OnGetItem/OnDigItem/OnPeelItem stand immediately when their cached NPC
    /// has left the client's list. This check precedes their counterattack.
    pub(super) fn cancel_lost_active_resource(
        &mut self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
    ) -> Option<Vec<Intent>> {
        if !player.casting_or_gathering || self.resource_counterattack_action_id.is_some() {
            return None;
        }
        let action_id = self.pending_action_id?;
        let lease = self.target.as_ref()?;
        if !matches!(
            lease.activity,
            ActivityKind::OpenTreasure
                | ActivityKind::Gather
                | ActivityKind::Mine
                | ActivityKind::Skin
        ) {
            return None;
        }
        let target_present = player
            .pending_resource_target_presence
            .as_ref()
            .filter(|(id, _)| id == &lease.entity_id)
            .map_or_else(
                || {
                    targets
                        .iter()
                        .any(|target| target.entity_id == lease.entity_id)
                },
                |(_, present)| *present,
            );
        if target_present {
            return None;
        }
        self.release_target();
        Some(vec![Intent::CancelResourceAction {
            run_id: self.run_id,
            revision: self.revision,
            action_id,
        }])
    }

    pub(super) fn navigate(
        &mut self,
        activity: ActivityKind,
        target_entity_id: &str,
        desired_range_x: u16,
        desired_range_y: u16,
    ) -> Intent {
        self.combat_run_snapshot = None;
        self.next_navigation_id = self.next_navigation_id.saturating_add(1).max(1);
        self.pending_navigation_id = Some(self.next_navigation_id);
        self.pending_roam_navigation_id = None;
        self.phase = Phase::Pursuing;
        Intent::NavigateToEntity {
            run_id: self.run_id,
            revision: self.revision,
            navigation_id: self.next_navigation_id,
            activity,
            target_entity_id: target_entity_id.to_string(),
            desired_range_x,
            desired_range_y,
            desired_distance: None,
        }
    }

    pub(super) fn navigate_roam(&mut self) -> Intent {
        self.combat_run_snapshot = None;
        self.next_navigation_id = self.next_navigation_id.saturating_add(1).max(1);
        self.pending_navigation_id = Some(self.next_navigation_id);
        self.pending_roam_navigation_id = Some(self.next_navigation_id);
        self.phase = Phase::Pursuing;
        Intent::NavigateToRoam {
            run_id: self.run_id,
            revision: self.revision,
            navigation_id: self.next_navigation_id,
            allow_auto_mount: true,
        }
    }

    pub(super) fn continue_or_start_roam(&mut self) -> Option<Intent> {
        if let Some(navigation_id) = self.pending_navigation_id {
            if self.pending_roam_navigation_id != Some(navigation_id) {
                return None;
            }
            // Assistant.cpp RandomMove calls DoRun(m_RandomX/Y) on every
            // admitted callback while NPC_RUN. Reuse its correlated ID so
            // the session may retain the live path until the next waypoint.
            self.phase = Phase::Pursuing;
            return Some(Intent::NavigateToRoam {
                run_id: self.run_id,
                revision: self.revision,
                navigation_id,
                allow_auto_mount: true,
            });
        }
        Some(self.navigate_roam())
    }

    /// Whether it has chosen this one, now or before something more urgent.
    pub(super) fn is_after(&self, entity_id: &str) -> bool {
        [&self.target, &self.resource_resume_target, &self.pickup_resume_combat_target]
            .into_iter()
            .flatten()
            .any(|lease| lease.entity_id == entity_id)
    }

    pub(super) fn select_target<'a>(
        &self,
        player: &PlayerObservation,
        targets: &'a [TargetObservation],
        nearest_enemy_distance: Option<u64>,
        counterattack_pending: bool,
    ) -> Option<(ActivityKind, &'a TargetObservation)> {
        self.select_target_except(
            player,
            targets,
            nearest_enemy_distance,
            counterattack_pending,
            None,
        )
    }

    pub(super) fn select_target_except<'a>(
        &self,
        player: &PlayerObservation,
        targets: &'a [TargetObservation],
        nearest_enemy_distance: Option<u64>,
        counterattack_pending: bool,
        excluded_activity: Option<ActivityKind>,
    ) -> Option<(ActivityKind, &'a TargetObservation)> {
        let config = self.config.as_ref()?;
        let mut best = None;
        for (activity_order, activity) in config
            .activities
            .iter()
            .enumerate()
            .filter(|(_, activity)| activity.enabled && Some(activity.kind) != excluded_activity)
        {
            for (target_order, target) in targets.iter().enumerate().filter(|(_, target)| {
                target.supports(activity.kind)
                    && (activity.kind != ActivityKind::Combat
                        || (!self.ignored_combat_targets.contains(&target.entity_id)
                            && !self.leaves_alone(&target.entity_id)
                            && !self.has_no_way_to(&target.entity_id)
                            && !self.gets_nowhere_with(&target.entity_id)
                            && (target.source_attack_eligible
                                || self.target.as_ref().is_some_and(|lease| {
                                    lease.activity == ActivityKind::Combat
                                        && lease.entity_id == target.entity_id
                                }))))
                    && (source_resource_attempt_limit(activity.kind).is_none()
                        || !self.ignored_resource_targets.contains(&target.entity_id))
                    && activity.filter.matches(target)
                    && self.pickup_candidate_allowed(player, activity.kind, target)
                    && self.resource_candidate_allowed(
                        player,
                        activity.kind,
                        target,
                        nearest_enemy_distance,
                        counterattack_pending,
                    )
            }) {
                let key = (
                    activity_rank(activity.kind),
                    if activity.kind == ActivityKind::Pickup {
                        0
                    } else {
                        activity.filter.preference_priority(target)
                    },
                    if activity.kind == ActivityKind::Pickup {
                        0
                    } else {
                        elliptical_distance_sq(player, target)
                    },
                    activity_order,
                    target_order,
                );
                if best.as_ref().is_none_or(
                    |(best_key, _, _): &(_, ActivityKind, &TargetObservation)| key < *best_key,
                ) {
                    best = Some((key, activity.kind, target));
                }
            }
        }
        best.map(|(_, activity, target)| (activity, target))
    }

    pub(super) fn release_target(&mut self) {
        let resume = self
            .pickup_resume_combat_target
            .take()
            .or_else(|| self.resource_resume_target.take());
        self.pending_preparation = None;
        self.resource_counterattack_action_id = None;
        self.combat_run_snapshot = None;
        self.target = resume;
        // Source clears only m_AttNpc/m_GetNpc/m_DigNpc/m_PeelNpc here. Keep
        // the shared count for a cached resource restored from the combat
        // branch; the next newly acquired name will reset it explicitly.
        self.pending_navigation_id = None;
        self.pending_roam_navigation_id = None;
        self.pending_action_id = None;
        self.current_skill_id.clear();
        self.phase = match self.target.as_ref().map(|lease| lease.activity) {
            Some(ActivityKind::Combat) => Phase::SelectingSkill,
            Some(_) => Phase::Pursuing,
            None => Phase::Searching,
        };
    }

    pub(super) fn park_target_for_preemption(&mut self) {
        if let Some(current) = self.target.take() {
            if matches!(
                current.activity,
                ActivityKind::OpenTreasure
                    | ActivityKind::Skin
                    | ActivityKind::Gather
                    | ActivityKind::Mine
            ) {
                self.resource_resume_target = Some(current);
            } else if current.activity == ActivityKind::Combat {
                self.pickup_resume_combat_target = Some(current);
            }
        }
        self.pending_preparation = None;
        self.resource_counterattack_action_id = None;
        self.combat_run_snapshot = None;
        self.pending_navigation_id = None;
        self.pending_roam_navigation_id = None;
        self.pending_action_id = None;
        self.current_skill_id.clear();
        self.phase = Phase::Searching;
    }

    pub(super) fn record_combat_attempt(&mut self) {
        self.source_attempt_count = self.source_attempt_count.saturating_add(1);
    }

    pub(super) fn record_resource_attempt(&mut self) {
        self.source_attempt_count = self.source_attempt_count.saturating_add(1);
    }

    pub(super) fn exhaust_combat_target(&mut self, target_entity_id: &str) {
        self.ignored_combat_targets
            .insert(target_entity_id.to_string());
        self.release_target();
    }

    pub(super) fn exhaust_resource_target(&mut self, target_entity_id: &str) {
        self.ignored_resource_targets
            .insert(target_entity_id.to_string());
        self.release_target();
    }

    pub(super) fn suspend(&mut self, reason: StopReason) -> Vec<Intent> {
        self.phase = Phase::Suspended;
        self.stop_reason = Some(reason);
        vec![self.state_intent(Some(reason))]
    }

    pub(crate) fn presented_stop_reason(&self) -> AssistantRuntimeStopReason {
        match self.stop_reason {
            Some(StopReason::UserRequested) => AssistantRuntimeStopReason::UserRequested,
            Some(StopReason::ManualOverride) => AssistantRuntimeStopReason::ManualOverride,
            Some(StopReason::Dead) => AssistantRuntimeStopReason::Dead,
            Some(StopReason::ExclusiveActivity) => AssistantRuntimeStopReason::ExclusiveActivity,
            None => AssistantRuntimeStopReason::None,
        }
    }

    pub(super) fn state_intent(&self, reason: Option<StopReason>) -> Intent {
        Intent::StateChanged {
            run_id: self.run_id,
            revision: self.revision,
            phase: self.phase,
            reason,
        }
    }
}


impl TargetFilter {
    pub(super) fn matches(&self, target: &TargetObservation) -> bool {
        if self
            .exclude_template_ids
            .iter()
            .any(|id| id == &target.template_id)
            || self
                .exclude_exact_names
                .iter()
                .any(|name| name == &target.display_name)
        {
            return false;
        }
        if !self.include_template_ids.is_empty()
            && !self
                .include_template_ids
                .iter()
                .any(|id| id == &target.template_id)
        {
            return false;
        }
        if !filters::allows(
            self.name_filter_enabled,
            &self.include_exact_names,
            &target.display_name,
        ) {
            return false;
        }
        if self.excluded_monster_grades.contains(&target.monster_grade) {
            return false;
        }
        match self.boss_policy {
            BossPolicy::Any => {}
            BossPolicy::ExcludeBosses if target.boss_kind == 2 => return false,
            BossPolicy::OnlyBosses if target.boss_kind != 2 => return false,
            BossPolicy::ExcludeBosses | BossPolicy::OnlyBosses => {}
        }
        true
    }

    fn preference_priority(&self, target: &TargetObservation) -> u16 {
        self.preferences
            .iter()
            .filter(|preference| preference.matches(target))
            .map(|preference| preference.priority)
            .min()
            .unwrap_or(u16::MAX)
    }
}

impl TargetPreference {
    pub(super) fn matches(&self, target: &TargetObservation) -> bool {
        (self.template_id.is_empty() || self.template_id == target.template_id)
            && (self.exact_name.is_empty() || self.exact_name == target.display_name)
            && (self.monster_grade == 0 || self.monster_grade == target.monster_grade)
            && (self.boss_kind == 0 || self.boss_kind == target.boss_kind)
    }
}


pub(super) fn within_rect(
    player_x: u16,
    player_y: u16,
    target_x: u16,
    target_y: u16,
    range_x: u16,
    range_y: u16,
) -> bool {
    player_x.abs_diff(target_x) <= range_x && player_y.abs_diff(target_y) <= range_y
}

pub(super) fn source_resource_in_range(player_x: u16, player_y: u16, target_x: u16, target_y: u16) -> bool {
    let dx = i64::from(target_x) - i64::from(player_x);
    let dy = i64::from(target_y) - i64::from(player_y);
    dx * dx + 4 * dy * dy < 101 * 101
}

pub(super) const fn source_resource_attempt_limit(activity: ActivityKind) -> Option<u8> {
    match activity {
        ActivityKind::OpenTreasure => Some(3),
        ActivityKind::Gather => Some(5),
        ActivityKind::Mine => Some(6),
        ActivityKind::Skin => Some(1),
        ActivityKind::Pickup | ActivityKind::Combat => None,
    }
}

pub(super) fn elliptical_distance_sq(player: &PlayerObservation, target: &TargetObservation) -> u64 {
    let dx = u64::from(player.x.abs_diff(target.x));
    let dy = u64::from(player.y.abs_diff(target.y));
    dx.saturating_mul(dx)
        .saturating_add(4_u64.saturating_mul(dy.saturating_mul(dy)))
}

pub(super) fn source_escape_allows_attack(
    escape: &xlqy3_shared::assistant_escape::Config,
    raw_class: u8,
) -> bool {
    match raw_class {
        1 => !escape.green,
        2 => !escape.blue,
        3 => !escape.purple,
        4 => !escape.gold,
        // Source class 5 shares the gold display grade, but the checkbox
        // rejects exactly class 4. The master switch is not consulted here.
        _ => true,
    }
}

pub(super) const fn activity_rank(activity: ActivityKind) -> u8 {
    match activity {
        ActivityKind::Pickup => 0,
        ActivityKind::OpenTreasure => 1,
        ActivityKind::Skin => 2,
        ActivityKind::Gather => 3,
        ActivityKind::Mine => 4,
        ActivityKind::Combat => 5,
    }
}

pub(super) fn percent(current: i32, maximum: i32) -> u8 {
    if maximum <= 0 {
        return 0;
    }
    ((i64::from(current.clamp(0, maximum)) * 100) / i64::from(maximum)) as u8
}

