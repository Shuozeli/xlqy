use super::*;

impl Runtime {
    /// Legacy unit-fixture driver. Production consumes the shared MainLoop
    /// ticket through main_loop_tick; this clock is not compiled into the game.
    #[cfg(test)]
    pub fn tick(
        &mut self,
        now_ms: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
    ) -> Vec<Intent> {
        if self.phase == Phase::Idle {
            return Vec::new();
        }
        // Navigation and correlated completion events are processed by the
        // session before this reducer. Gate decisions, not the session timer.
        // A charm wait must not consume the decision-clock second immediately
        // before its final MainLoop callback, adding an extra second of delay.
        if self.medicine_blocks_decision && !player.dead && !player.exclusive_activity {
            return Vec::new();
        }
        if !self.decision_clock.admit(now_ms) {
            return Vec::new();
        }
        if !player.dead {
            self.slot_timers.advance_callback();
        }
        self.tick_admitted(now_ms, player, targets, skills, None)
    }

    pub(super) fn tick_admitted(
        &mut self,
        now_ms: u64,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        skills: &[SkillObservation],
        source_callback: Option<u64>,
    ) -> Vec<Intent> {
        if matches!(self.phase, Phase::Idle | Phase::Exchanging) {
            return Vec::new();
        }
        if self.medicine_blocks_decision && !player.dead && !player.exclusive_activity {
            return Vec::new();
        }
        if player.dead {
            if !self.observed_player_dead {
                self.statistics.deaths = self.statistics.deaths.saturating_add(1);
                self.observed_player_dead = true;
            }
            return self.suspend(StopReason::Dead);
        }
        self.observed_player_dead = false;
        if player.exclusive_activity {
            return self.suspend(StopReason::ExclusiveActivity);
        }
        if self.phase == Phase::Suspended {
            self.phase = Phase::Searching;
            self.stop_reason = None;
        }
        if self.phase == Phase::Recovering {
            // Original OnNormal waits while NPC_MAGIC, not for an additional
            // fixed second after the action's completion notification.
            self.phase = Phase::SelectingSkill;
        }
        // OnNormal never issues movement or another action during a cast.
        // This also protects self casts, which deliberately have no target lease.
        if self.pending_action_id.is_some()
            || self.pending_preparation.is_some()
            || player.casting_or_gathering
        {
            return Vec::new();
        }
        if self.combat_run_snapshot.as_ref().is_some_and(|snapshot| {
            (snapshot.rejected && self.phase != Phase::SelectingSkill)
                || targets
                    .iter()
                    .find(|target| target.entity_id == snapshot.target_entity_id)
                    .is_none_or(|target| !snapshot.same_observation(player, target))
        }) {
            self.combat_run_snapshot = None;
        }

        let fight_went_forward = self.observe_combat_progress(targets);
        // The contribution ledger includes pets and summons. Only actual
        // progress restarts the diagnostic wait, retaining the shared throttle.
        if fight_went_forward {
            self.combat_notice.interrupt();
        }
        self.watch_fight(player, targets, now_ms);
        if let Some(selection) = self.efficiency_tick(player, fight_went_forward) {
            return vec![Intent::UseEfficiencyCharm {
                run_id: self.run_id,
                revision: self.revision,
                selection,
            }];
        }

        let package = player.package_to_open.clone();
        if let Some(selection) = package.filter(|_| self.may_open_packages(now_ms)) {
            return vec![Intent::OpenPackage {
                run_id: self.run_id,
                revision: self.revision,
                selection,
            }];
        }

        // Source Npc->Delete removes an exhausted enemy only from this
        // client's NPC list. Once a later AutoAttack callback cannot find
        // that name, a subsequent MapNpc may introduce it again. Keep the
        // Web exclusion while the entity is continuously observed, but drop
        // it after an admitted callback actually observes its absence. A
        // despawn/spawn pair between callbacks needs a separate event hook.
        self.ignored_combat_targets.retain(|id| {
            targets
                .iter()
                .any(|target| target.entity_id.as_str() == id.as_str())
        });
        // AutoGet/AutoDig/AutoPeel use the same source-local Npc->Delete
        // lifecycle as AutoAttack. A continuously visible exhausted node
        // stays excluded, but a callback that observes its absence permits
        // a later MapNpc introduction under the same source name.
        self.ignored_resource_targets.retain(|id| {
            targets
                .iter()
                .any(|target| target.entity_id.as_str() == id.as_str())
        });

        self.prepare_pickup_callback(player, source_callback);
        let current = self.target.as_ref().and_then(|lease| {
            targets
                .iter()
                .find(|target| target.entity_id == lease.entity_id)
        });
        // Each source activity looks up its cached NPC name before searching
        // for a new one. A vanished name or invalid resource state clears
        // that activity's cache and returns false without reacquiring the
        // same kind this callback. Later OnNormal branches remain eligible.
        // Combat's retained NPC_DIE is different: AutoAttack records its kill.
        let cached_activity = self.target.as_ref().map(|lease| lease.activity);
        let lost_cached_combat = current.is_none() && cached_activity == Some(ActivityKind::Combat);
        self.forget_lost_targets(now_ms);
        self.forget_unreachable_targets(now_ms);
        if let Some(lease) = self.target.as_ref().filter(|_| lost_cached_combat) {
            let entity_id = lease.entity_id.clone();
            self.remember_lost_target(&entity_id, now_ms);
        }
        let lost_cached_resource = cached_activity
            .filter(|kind| {
                matches!(
                    kind,
                    ActivityKind::OpenTreasure
                        | ActivityKind::Skin
                        | ActivityKind::Gather
                        | ActivityKind::Mine
                )
            })
            .filter(|kind| current.is_none_or(|target| !target.supports(*kind)));
        if let Some(target) = current {
            if let Some(lease) = self.target.as_mut() {
                lease.last_observed_at_ms = now_ms;
            }
            let activity = self.target.as_ref().unwrap().activity;
            // A retained NPC_DIE must wait until AutoAttack. AutoPickItem and
            // AutoSkill precede that branch and preserve m_AttNpc when they act.
            if !target.supports(activity)
                && !(activity == ActivityKind::Combat && target.source_dead)
            {
                self.release_target();
            }
        } else if self.target.is_some() {
            self.release_target();
        }

        let mut prelude = Vec::new();
        let nearest_enemy_distance = self.nearest_enemy_distance(player, targets);
        let counterattack = self.resource_counterattack_target(player, targets);
        let has_resource_candidate = self.has_resource_candidate(player, targets);
        let counterattack_pending = counterattack.is_some() && has_resource_candidate;
        let selected = self
            .select_target_except(
                player,
                targets,
                nearest_enemy_distance,
                counterattack_pending,
                lost_cached_resource,
            )
            .filter(|(kind, _)| !(lost_cached_combat && *kind == ActivityKind::Combat));
        // AutoPickItem rescans its ordered list every normal callback; it has
        // no cached item target like AutoGet/AutoDig/AutoAttack do.
        let pickup_reselected = self.target.as_ref().is_some_and(|lease| {
            lease.activity == ActivityKind::Pickup
                && selected.is_none_or(|(kind, target)| {
                    kind != ActivityKind::Pickup || target.entity_id != lease.entity_id
                })
        });
        let pickup_preempts = selected.is_some_and(|(kind, _)| kind == ActivityKind::Pickup)
            && self
                .target
                .as_ref()
                .is_some_and(|lease| lease.activity != ActivityKind::Pickup);
        // Resource work precedes AutoSkill/AutoAttack in the source, even when
        // the assistant was previously pursuing an enemy.
        let resource_deferred = self.target.as_ref().is_some_and(|lease| {
            matches!(
                lease.activity,
                ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
            ) && (counterattack_pending
                || current.is_some_and(|target| {
                    self.resource_yields_to_enemy(
                        player,
                        lease.activity,
                        target,
                        nearest_enemy_distance,
                    )
                }))
        });
        // AutoGet/AutoDig/AutoPeel return false for a nearer ordinary enemy
        // without clearing their cached names. Keep that resource lease until
        // AutoSkill has had its chance, then park it only if AutoAttack runs.
        let ordinary_resource_defers_to_combat = resource_deferred
            && !counterattack_pending
            && selected.is_some_and(|(kind, _)| kind == ActivityKind::Combat);
        let preserve_resource_target = resource_deferred
            && (counterattack_pending || ordinary_resource_defers_to_combat)
            && selected.is_none_or(|(kind, _)| kind != ActivityKind::Pickup);
        if (self
            .target
            .as_ref()
            .is_some_and(|lease| lease.activity == ActivityKind::Combat)
            && selected.is_some_and(|(kind, _)| kind != ActivityKind::Combat))
            || resource_deferred
            || pickup_reselected
            || pickup_preempts
        {
            if let Some(navigation_id) = self.pending_navigation_id.take() {
                prelude.push(Intent::CancelNavigation {
                    run_id: self.run_id,
                    revision: self.revision,
                    navigation_id,
                });
            }
            if preserve_resource_target {
                self.pending_navigation_id = None;
                self.pending_preparation = None;
                self.phase = Phase::Pursuing;
            } else if (pickup_preempts || pickup_reselected)
                && selected.is_some_and(|(kind, _)| kind == ActivityKind::Pickup)
            {
                // AutoPickItem runs before AutoGet/AutoDig/AutoPeel but does
                // not clear their cached source names or m_AttackCount. Park
                // a resource lease while the floor item is handled, including
                // when a different floor item replaces the current pickup.
                self.park_target_for_preemption();
            } else if pickup_reselected {
                // The item disappeared or is no longer eligible. Restore the
                // resource cached before pickup instead of choosing a new one.
                self.release_target();
            } else {
                self.resource_resume_target = None;
                self.release_target();
            }
        }
        let pickup_selected = selected.is_some_and(|(kind, _)| kind == ActivityKind::Pickup);
        if counterattack_pending && !pickup_selected {
            let attacker = counterattack.expect("counterattack target");
            // Source AutoGet/AutoDig/AutoPeel call DoStand unconditionally,
            // even when the player already stands and AutoUseSkill has no
            // usable slot. It resets delay/open-item state and reasserts the
            // standing obstacle before OnNormal continues in this callback.
            if let Some(navigation_id) = self.pending_navigation_id.take() {
                prelude.push(Intent::CancelNavigation {
                    run_id: self.run_id,
                    revision: self.revision,
                    navigation_id,
                });
            }
            prelude.push(Intent::StandForResourceCounterattack {
                run_id: self.run_id,
                revision: self.revision,
            });
            if let Some(skill) = self.select_skill(false, player, Some(attacker), targets, skills) {
                let queued_resource_skill = skill.clone();
                self.combat_run_snapshot = None;

                // AutoGet/AutoDig/AutoPeel all return false. AutoSkill runs
                // before AutoAttack; its command replaces the first queued
                // Magic in KmNpc::DoCommand's single command slot.
                if let Some(support) =
                    self.select_skill(true, player, Some(attacker), targets, skills)
                {
                    prelude
                        .push(self.begin_resource_counterattack_skill(support, &player.entity_id));
                    return prelude;
                }

                let combat_enabled = self.config.as_ref().is_some_and(|config| {
                    config
                        .activities
                        .iter()
                        .any(|activity| activity.enabled && activity.kind == ActivityKind::Combat)
                });
                let cached_combat = self
                    .target
                    .as_ref()
                    .filter(|lease| lease.activity == ActivityKind::Combat)
                    .and_then(|lease| {
                        targets
                            .iter()
                            .find(|target| target.entity_id == lease.entity_id)
                    });
                let auto_attack_target = combat_enabled
                    .then_some(cached_combat.or_else(|| {
                        selected.and_then(|(kind, target)| {
                            (kind == ActivityKind::Combat).then_some(target)
                        })
                    }))
                    .flatten();
                if let Some(target) = auto_attack_target {
                    let retained = self.target.as_ref().is_some_and(|lease| {
                        lease.activity == ActivityKind::Combat
                            && lease.entity_id == target.entity_id
                    });
                    if !retained {
                        if self.target.as_ref().is_some_and(|lease| {
                            matches!(
                                lease.activity,
                                ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
                            )
                        }) {
                            self.resource_resume_target = self.target.take();
                        }
                        self.target = Some(TargetLease {
                            entity_id: target.entity_id.clone(),
                            activity: ActivityKind::Combat,
                            acquired_at_ms: now_ms,
                            last_observed_at_ms: now_ms,
                        });
                        // Source AutoAttack resets the shared m_AttackCount
                        // only when it acquires a new m_AttNpc name.
                        self.begin_combat_attempts(target);
                    }
                    if player.has_living_companions {
                        prelude.push(self.direct_companions(player, target, skills));
                    }
                    if self.apply_combat_limit(target) {
                        prelude.push(self.release_companions(player, target));
                        self.exhaust_combat_target(&target.entity_id);
                    } else {
                        // A second ready attack slot replaces the queued
                        // resource-counterattack Magic; otherwise AutoAttack
                        // must perform a fresh live DoRun before ProcessCommand
                        // releases that first Magic. Only the real navigation
                        // result may spend another m_AttackCount.
                        if !player.mounted
                            && combat_driver::source_distance_in_range(
                                player.x, player.y, target.x, target.y, 400,
                            )
                        {
                            if let Some(second_skill) = self
                                .select_skill(false, player, Some(target), targets, skills)
                                .cloned()
                            {
                                prelude.push(self.begin_skill(&second_skill, &target.entity_id));
                                self.record_combat_attempt();
                                self.record_efficiency_action();
                                return prelude;
                            }
                        }
                        prelude.push(self.navigate(ActivityKind::Combat, &target.entity_id, 0, 0));
                    }
                }
                prelude.push(self.begin_resource_counterattack_skill(
                    &queued_resource_skill,
                    &attacker.entity_id,
                ));
                return prelude;
            }
            // AutoGet/AutoDig/AutoPeel return false after AutoUseSkill even
            // when no attack command was admitted. OnNormal must therefore
            // continue with AutoSkill in this same callback while retaining
            // the source resource name for a later callback.
            if let Some(skill) = self.select_skill(true, player, Some(attacker), targets, skills) {
                prelude.push(self.begin_resource_counterattack_skill(skill, &player.entity_id));
                return prelude;
            }
            // The three source resource functions keep m_GetNpc/m_DigNpc/
            // m_PeelNpc when AutoUseSkill returns false. OnNormal then reaches
            // its separate AutoAttack state. Preserve the resource lease while
            // driving that combat target so the exact cached resource resumes
            // after the enemy disappears.
            if let Some((ActivityKind::Combat, target)) = selected {
                if self.target.as_ref().is_some_and(|lease| {
                    matches!(
                        lease.activity,
                        ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
                    )
                }) {
                    self.resource_resume_target = self.target.take();
                }
                self.target = Some(TargetLease {
                    entity_id: target.entity_id.clone(),
                    activity: ActivityKind::Combat,
                    acquired_at_ms: now_ms,
                    last_observed_at_ms: now_ms,
                });
                self.begin_combat_attempts(target);
                self.phase = Phase::SelectingSkill;
                if player.has_living_companions {
                    prelude.push(self.direct_companions(player, target, skills));
                }
                prelude
                    .extend(self.drive_combat_with_run_snapshot(player, target, targets, skills));
                return prelude;
            }
            // With no configured combat activity there is no later AutoAttack
            // branch. The source reaches RandomMove instead of retrying the
            // resource or ending this callback early.
            if selected.is_none() {
                if let Some(roam) = self.continue_or_start_roam() {
                    prelude.push(roam);
                }
                return prelude;
            }
        }
        let next_activity = self
            .target
            .as_ref()
            .filter(|_| !ordinary_resource_defers_to_combat)
            .map(|lease| lease.activity)
            .or_else(|| selected.map(|(kind, _)| kind));
        if next_activity.is_none_or(|kind| kind == ActivityKind::Combat) {
            let combat_target = self
                .target
                .as_ref()
                .filter(|_| !ordinary_resource_defers_to_combat)
                .and_then(|lease| {
                    targets
                        .iter()
                        .find(|target| target.entity_id == lease.entity_id)
                })
                .or_else(|| selected.map(|(_, target)| target));
            if let Some(skill) = self.select_skill(true, player, combat_target, targets, skills) {
                if let Some(navigation_id) = self.pending_navigation_id.take() {
                    prelude.push(Intent::CancelNavigation {
                        run_id: self.run_id,
                        revision: self.revision,
                        navigation_id,
                    });
                }
                prelude.push(self.begin_skill(skill, &player.entity_id));
                return prelude;
            }
        }
        // Source AutoAttack checks its switch before looking up m_AttNpc.
        // Applying settings retains that cached name, but a later callback
        // with Combat disabled falls through to RandomMove instead of driving
        // the old target. The route changes here, never during Apply itself.
        let cached_combat_disabled = self.target.as_ref().is_some_and(|lease| {
            lease.activity == ActivityKind::Combat
                && !self.config.as_ref().is_some_and(|config| {
                    config
                        .activities
                        .iter()
                        .any(|activity| activity.enabled && activity.kind == ActivityKind::Combat)
                })
        });
        if cached_combat_disabled && selected.is_none() {
            if self.pending_navigation_id != self.pending_roam_navigation_id {
                if let Some(navigation_id) = self.pending_navigation_id.take() {
                    prelude.push(Intent::CancelNavigation {
                        run_id: self.run_id,
                        revision: self.revision,
                        navigation_id,
                    });
                }
            }
            if let Some(roam) = self.continue_or_start_roam() {
                prelude.push(roam);
            }
            return prelude;
        }
        if let Some(dead) = self
            .target
            .as_ref()
            .filter(|lease| lease.activity == ActivityKind::Combat)
            .and_then(|lease| {
                targets
                    .iter()
                    .find(|target| target.entity_id == lease.entity_id)
            })
            .filter(|target| target.source_dead)
        {
            // Source AutoAttack records NPC_DIE only after earlier OnNormal
            // actions have had their chance; it then consumes this callback.
            let name = dead.display_name.clone();
            self.record_observed_kill(&name);
            self.release_target();
            return prelude;
        }
        if ordinary_resource_defers_to_combat {
            self.park_target_for_preemption();
        }
        if self.target.is_none() {
            let Some((activity, target)) = selected else {
                self.phase = Phase::Searching;
                if let Some(roam) = self.continue_or_start_roam() {
                    prelude.push(roam);
                }
                return prelude;
            };
            if let Some(navigation_id) = self.pending_navigation_id.take() {
                prelude.push(Intent::CancelNavigation {
                    run_id: self.run_id,
                    revision: self.revision,
                    navigation_id,
                });
            }
            self.target = Some(TargetLease {
                entity_id: target.entity_id.clone(),
                activity,
                acquired_at_ms: now_ms,
                last_observed_at_ms: now_ms,
            });
            if activity == ActivityKind::Combat {
                self.begin_combat_attempts(target);
            } else if activity != ActivityKind::Pickup {
                self.source_attempt_count = 0;
            }
            self.phase = if activity == ActivityKind::Combat {
                Phase::SelectingSkill
            } else {
                Phase::Pursuing
            };
        }

        let lease = self.target.clone().expect("selected target lease");
        let Some(target) = targets
            .iter()
            .find(|target| target.entity_id == lease.entity_id)
        else {
            self.release_target();
            return Vec::new();
        };

        if source_resource_attempt_limit(lease.activity)
            .is_some_and(|limit| self.source_attempt_count >= limit)
        {
            self.exhaust_resource_target(&target.entity_id);
            return prelude;
        }

        let mut driven = match lease.activity {
            ActivityKind::Combat => {
                let mut combat = Vec::new();
                // Original AutoAttack assigns both owned objects before its
                // distance, dismount and skill-availability checks.
                if player.has_living_companions {
                    combat.push(self.direct_companions(player, target, skills));
                }
                combat.extend(self.drive_combat_with_run_snapshot(player, target, targets, skills));
                combat
            }
            ActivityKind::Pickup => self.drive_pickup(player, target),
            ActivityKind::OpenTreasure
            | ActivityKind::Gather
            | ActivityKind::Mine
            | ActivityKind::Skin => self.drive_resource(player, target, lease.activity),
        };
        prelude.append(&mut driven);
        prelude
    }

    pub fn navigation_reached(&mut self, navigation_id: u64) {
        if self.pending_navigation_id == Some(navigation_id) {
            self.pending_navigation_id = None;
            self.pending_roam_navigation_id = None;
            self.combat_run_snapshot = None;
            self.phase = match self.target.as_ref().map(|target| target.activity) {
                Some(ActivityKind::Combat) => Phase::SelectingSkill,
                Some(
                    ActivityKind::Pickup
                    | ActivityKind::OpenTreasure
                    | ActivityKind::Gather
                    | ActivityKind::Mine
                    | ActivityKind::Skin,
                ) => Phase::Pursuing,
                None => Phase::Searching,
            };
        }
    }

    pub(crate) fn navigation_stopped(&mut self, navigation_id: u64) {
        if self.pending_navigation_id == Some(navigation_id) {
            self.pending_navigation_id = None;
            self.pending_roam_navigation_id = None;
            self.combat_run_snapshot = None;
            if !matches!(self.phase, Phase::Idle | Phase::Suspended) {
                self.phase = Phase::Searching;
            }
        }
    }

    /// Whether a running assistant has this monster as its combat target.
    pub(crate) fn fights(&self, entity_id: &str) -> bool {
        self.phase != Phase::Idle
            && self.target.as_ref().is_some_and(|target| {
                target.activity == ActivityKind::Combat && target.entity_id == entity_id
            })
    }

    /// The hero stands beside his monster and no free cell is nearer.
    pub(crate) fn stuck_beside(
        &mut self,
        navigation_id: u64,
        target_entity_id: &str,
        player: (u16, u16),
        target: (u16, u16),
    ) {
        if self.pending_navigation_id == Some(navigation_id) {
            self.stuck_beside = Some((target_entity_id.to_string(), player, target));
        }
    }

    pub fn navigation_rejected(&mut self, navigation_id: u64) {
        if self.pending_navigation_id == Some(navigation_id) {
            self.pending_navigation_id = None;
            self.pending_roam_navigation_id = None;
            if self
                .combat_run_snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.navigation_id != navigation_id)
            {
                self.combat_run_snapshot = None;
            } else if let Some(snapshot) = self.combat_run_snapshot.as_mut() {
                snapshot.rejected = true;
            }
            *self
                .statistics
                .failures
                .entry("navigation-unreachable")
                .or_default() += 1;
            if self
                .target
                .as_ref()
                .is_some_and(|target| target.activity == ActivityKind::Combat)
            {
                // Assistant.cpp keeps m_AttNpc and increments m_AttackCount
                // when DoRun cannot enter NPC_RUN. Releasing here would
                // reacquire the same monster with count zero forever.
                self.record_combat_attempt();
                self.phase = Phase::SelectingSkill;
            } else if self.target.as_ref().is_some_and(|target| {
                matches!(
                    target.activity,
                    ActivityKind::OpenTreasure
                        | ActivityKind::Skin
                        | ActivityKind::Gather
                        | ActivityKind::Mine
                )
            }) {
                // AutoGet/AutoDig/AutoPeel keep their cached name when DoRun
                // fails and increment m_AttackCount. Releasing here would
                // reacquire the same unreachable node forever with count 0.
                self.record_resource_attempt();
                self.phase = Phase::Pursuing;
            } else {
                self.release_target();
            }
        }
    }

    pub fn action_resolved(
        &mut self,
        action_id: u64,
        accepted: bool,
        completed: bool,
        _now_ms: u64,
    ) {
        if self.pending_action_id != Some(action_id) {
            return;
        }
        self.combat_run_snapshot = None;
        let resource_counterattack = self.resource_counterattack_action_id == Some(action_id);
        if !accepted {
            *self
                .statistics
                .failures
                .entry("action-rejected")
                .or_default() += 1;
            self.pending_action_id = None;
            self.resource_counterattack_action_id = None;
            self.current_skill_id.clear();
            self.phase = match self.target.as_ref().map(|target| target.activity) {
                Some(ActivityKind::Combat) => Phase::SelectingSkill,
                Some(_) => Phase::Pursuing,
                None => Phase::Searching,
            };
            return;
        }
        if completed {
            self.pending_action_id = None;
            if resource_counterattack {
                self.resource_counterattack_action_id = None;
                self.current_skill_id.clear();
                self.phase = if self.target.as_ref().is_some_and(|target| {
                    matches!(
                        target.activity,
                        ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
                    )
                }) {
                    Phase::Pursuing
                } else {
                    Phase::Searching
                };
                return;
            }
            match self.target.as_ref().map(|target| target.activity) {
                Some(ActivityKind::Combat) => self.phase = Phase::Recovering,
                Some(ActivityKind::Gather | ActivityKind::Mine | ActivityKind::Skin) => {
                    // The source retains m_GetNpc/m_DigNpc/m_PeelNpc and its
                    // shared m_AttackCount after a completed command. The next
                    // callback either repeats it or exhausts the source limit.
                    self.phase = Phase::Pursuing;
                }
                _ => self.release_target(),
            }
        }
    }

}
