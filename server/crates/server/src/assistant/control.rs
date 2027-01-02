use super::*;

impl Runtime {
    /// Source `Assistant::m_RandomX/Y` survive a Run callback and are distinct
    /// from the current path endpoint until `KmNpc::OnRun` reaches a waypoint.
    pub(crate) fn remembered_roam_destination(&self) -> (u16, u16) {
        self.last_random_destination
    }

    #[cfg(test)]
    pub(crate) fn remember_roam_destination_for_test(&mut self, destination: (u16, u16)) {
        self.last_random_destination = destination;
    }

    /// `Button5Click` changes the existing running Assistant into emSwapItem.
    /// It is neither Run()'s stop branch nor a new normal decision loop. The
    /// source keeps all four cached NPC names and m_AttackCount; only Web
    /// action/navigation correlation and preparation are invalidated here.
    pub(crate) fn enter_exchange(&mut self, run_id: u64, now_ms: u64) {
        if self.phase == Phase::Idle {
            self.run_id = run_id.max(1);
            self.started_at_server_ms = now_ms;
        }
        self.revision = self.revision.saturating_add(1);
        self.phase = Phase::Exchanging;
        self.stop_reason = None;
        self.protection_state = protection::State::Normal;
        self.pending_navigation_id = None;
        self.pending_roam_navigation_id = None;
        self.pending_action_id = None;
        self.pending_preparation = None;
        self.resource_counterattack_action_id = None;
        self.combat_run_snapshot = None;
        self.current_skill_id.clear();
    }

    /// Source RunCheckClick invokes Run() while an idle-origin exchange is
    /// active. It changes emSwapItem to emNormal in place; m_Timer, run ID,
    /// elapsed time, and accumulated statistics remain the same run.
    pub(crate) fn switch_exchange_to_normal(&mut self, config: Config) {
        debug_assert_eq!(self.phase, Phase::Exchanging);
        debug_assert!(!self.run_checkbox_checked);
        self.revision = self.revision.saturating_add(1);
        self.phase = Phase::Searching;
        self.run_checkbox_checked = true;
        self.config = Some(config);
        self.stop_reason = None;
        self.pending_navigation_id = None;
        self.pending_roam_navigation_id = None;
        self.pending_action_id = None;
        self.pending_preparation = None;
        self.current_skill_id.clear();
    }

    /// `OnSwapItem` exhaustion and `Button6Click` end exchange silently;
    /// only Run()'s checkbox stop produces the original user-stop notice.
    pub(crate) fn finish_exchange(&mut self) -> bool {
        if self.phase != Phase::Exchanging {
            return false;
        }
        self.revision = self.revision.saturating_add(1);
        self.phase = Phase::Idle;
        self.stop_reason = None;
        true
    }

    pub(crate) fn exchange_callback(&mut self, now_ms: u64, player: &PlayerObservation) {
        if self.phase != Phase::Exchanging {
            return;
        }
        if let Some(counter) = self.take_main_loop_callback(now_ms) {
            if !player.dead {
                self.slot_timers.advance_callback();
            }
            self.record_statistics_callback(player, counter);
        }
    }

    #[cfg(test)]
    pub fn start(
        &mut self,
        run_id: u64,
        expected_revision: u64,
        config: Config,
    ) -> Result<Vec<Intent>, StartError> {
        self.start_at(run_id, expected_revision, config, 0)
    }

    pub fn start_at(
        &mut self,
        run_id: u64,
        expected_revision: u64,
        config: Config,
        now_ms: u64,
    ) -> Result<Vec<Intent>, StartError> {
        config.validate().map_err(StartError::InvalidConfig)?;
        if self.phase != Phase::Idle {
            return Err(StartError::AlreadyRunning);
        }
        if expected_revision != self.revision {
            return Err(StartError::StaleRevision);
        }
        self.run_id = run_id.max(1);
        self.revision = self.revision.saturating_add(1);
        self.phase = Phase::Searching;
        self.run_checkbox_checked = true;
        self.config = Some(config);
        self.pending_navigation_id = None;
        self.pending_roam_navigation_id = None;
        self.pending_action_id = None;
        self.started_at_server_ms = now_ms;
        self.current_skill_id.clear();
        self.stop_reason = None;
        self.callbacks_without_attack = 0;
        self.pending_preparation = None;
        self.resource_counterattack_action_id = None;
        self.combat_run_snapshot = None;
        self.medicine_wait_ticks = 0;
        self.medicine_blocks_decision = false;
        self.protection_state = protection::State::Normal;
        Ok(vec![self.state_intent(None)])
    }

    /// Mirrors the source assistant's explicit reset of basic and categorized
    /// statistics, including the separately tracked use-item attempts.
    /// Starting, stopping, and editing configuration must preserve history.
    pub fn clear_statistics(&mut self) {
        self.statistics = Statistics::default();
        self.item_use_attempts.clear();
        self.refresh_statistics();
    }

    /// Count the callbacks of a run without an attack skill. The default
    /// skills are loaded only after a few, so that a player who is moving
    /// skills around his bar can finish.
    pub(super) fn missing_attack_decision(&self, missing: bool) -> (u8, bool) {
        const PATIENCE: u8 = 5;
        let next = if missing {
            self.callbacks_without_attack.saturating_add(1)
        } else {
            0
        };
        (next, next >= PATIENCE)
    }

    pub(crate) fn record_attack_availability(&mut self, missing: bool) -> bool {
        let (next, load_defaults) = self.missing_attack_decision(missing);
        self.callbacks_without_attack = next;
        load_defaults
    }

    pub fn update_config(&mut self, config: Config) -> Result<Vec<Intent>, ConfigError> {
        config.validate()?;
        if self.config.as_ref() != Some(&config) {
            self.combat_notice.interrupt();
        }
        self.config = Some(config);
        // Source Button4Click applies and saves settings without restarting the
        // assistant or resetting its cached target, source exclusions, and
        // in-flight movement. That holds while Run is unchecked, too: editing
        // the form is not ResetNpcName(). Keep the revision stable so the
        // session retains its current navigation; the next decision reads the
        // new configuration.
        Ok(Vec::new())
    }

    pub fn stop(&mut self, reason: StopReason) -> Vec<Intent> {
        // Source Run() changes the checked state and stands/dismounts, but
        // neither clears its four cached NPC names nor m_AttackCount. Preserve
        // their Web leases and Npc->Delete exclusions for that explicit toggle;
        // the Web-only manual override retains its existing reset policy.
        let preserve_source_cache = reason == StopReason::UserRequested;
        self.protection_state = protection::State::Normal;
        self.medicine_wait_ticks = 0;
        self.medicine_blocks_decision = false;
        self.pending_preparation = None;
        self.resource_counterattack_action_id = None;
        self.combat_run_snapshot = None;
        self.capture_hold_target = None;
        if !preserve_source_cache {
            self.resource_resume_target = None;
            self.pickup_resume_combat_target = None;
            self.source_attempt_count = 0;
            self.combat_progress = None;
            self.ignored_combat_targets.clear();
            self.lost_targets.clear();
            self.unreachable_targets.clear();
            self.fights.clear();
            self.ignored_resource_targets.clear();
        }
        if self.phase == Phase::Idle && !self.run_checkbox_checked {
            return Vec::new();
        }
        // Button6/OnSwapItem may have stopped an exchange without changing
        // RunCheck. An explicit unchecked Run() still updates that checkbox.
        if self.phase == Phase::Idle {
            self.revision = self.revision.saturating_add(1);
            self.run_checkbox_checked = false;
            self.stop_reason = Some(reason);
            return vec![self.state_intent(Some(reason))];
        }
        let mut intents = Vec::new();
        if let Some(navigation_id) = self.pending_navigation_id.take() {
            intents.push(Intent::CancelNavigation {
                run_id: self.run_id,
                revision: self.revision,
                navigation_id,
            });
        }
        self.pending_roam_navigation_id = None;
        self.revision = self.revision.saturating_add(1);
        self.phase = Phase::Idle;
        self.run_checkbox_checked = false;
        self.stop_reason = Some(reason);
        if !preserve_source_cache {
            self.target = None;
        }
        self.pending_action_id = None;
        self.current_skill_id.clear();
        intents.push(self.state_intent(Some(reason)));
        intents
    }

    pub fn manual_override(&mut self) -> Vec<Intent> {
        self.stop(StopReason::ManualOverride)
    }

}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    InvalidConfig(ConfigError),
    AlreadyRunning,
    StaleRevision,
}

impl TryFrom<&StoredAssistantConfig> for Config {
    type Error = ConfigError;

    fn try_from(config: &StoredAssistantConfig) -> Result<Self, Self::Error> {
        filters::validate(config)?;
        if !chat::valid_config(&config.chat) {
            return Err(ConfigError::InvalidChat);
        }
        if config
            .attack_skills
            .iter()
            .chain(&config.support_skills)
            .any(|slot| !slot.skill_id.is_empty())
        {
            return Err(ConfigError::LegacySkillBinding);
        }
        let mut activities: Vec<ActivityConfig> = config
            .activities
            .iter()
            .map(|activity| ActivityConfig {
                kind: match activity.kind {
                    StoredAssistantActivityKind::Pickup => ActivityKind::Pickup,
                    StoredAssistantActivityKind::Skin => ActivityKind::Skin,
                    StoredAssistantActivityKind::Gather => ActivityKind::Gather,
                    StoredAssistantActivityKind::Mine => ActivityKind::Mine,
                    StoredAssistantActivityKind::Combat => ActivityKind::Combat,
                },
                enabled: activity.enabled,
                filter: TargetFilter {
                    name_filter_enabled: activity.filter.name_filter_enabled,
                    include_template_ids: activity.filter.include_template_ids.clone(),
                    exclude_template_ids: activity.filter.exclude_template_ids.clone(),
                    include_exact_names: activity.filter.include_exact_names.clone(),
                    exclude_exact_names: activity.filter.exclude_exact_names.clone(),
                    excluded_monster_grades: activity
                        .filter
                        .excluded_monster_grades
                        .iter()
                        .map(|value| *value as u8)
                        .collect(),
                    boss_policy: match activity.filter.boss_policy {
                        StoredAssistantBossPolicy::Any => BossPolicy::Any,
                        StoredAssistantBossPolicy::ExcludeBosses => BossPolicy::ExcludeBosses,
                        StoredAssistantBossPolicy::OnlyBosses => BossPolicy::OnlyBosses,
                    },
                    preferences: activity
                        .filter
                        .preferences
                        .iter()
                        .map(|preference| TargetPreference {
                            template_id: preference.template_id.clone(),
                            exact_name: preference.exact_name.clone(),
                            monster_grade: preference.monster_grade as u8,
                            boss_kind: preference.boss_kind as u8,
                            priority: preference.priority,
                        })
                        .collect(),
                },
            })
            .collect();
        if config.auto_open_treasure {
            activities.push(ActivityConfig {
                kind: ActivityKind::OpenTreasure,
                enabled: true,
                filter: TargetFilter::default(),
            });
        }
        let config = Self {
            activities,
            attack_skills: stored_skill_slots(&config.attack_skills),
            support_skills: stored_skill_slots(&config.support_skills),
        };
        config.validate()?;
        Ok(config)
    }
}

pub(super) fn stored_skill_slots(slots: &[xlqy3_shared::models::StoredAssistantSkillSlot]) -> Vec<SkillSlot> {
    slots
        .iter()
        .map(|slot| SkillSlot {
            disabled: slot.disabled,
            quick_slot: slot.quick_slot,
            min_interval_ms: u64::from(slot.min_interval_ms),
            min_nearby_targets: slot.condition.min_nearby_targets,
            target_life_below_percent: slot.condition.target_life_below_percent,
            actor_life_above_percent: slot.condition.actor_life_above_percent,
            actor_mana_above_percent: slot.condition.actor_mana_above_percent,
            actor_thew_above_percent: slot.condition.actor_thew_above_percent,
            boss_only: slot.condition.boss_only,
            require_buff_absent: slot.condition.require_buff_absent.clone(),
        })
        .collect()
}

pub fn handle_control_command(
    msg: &C2sMsg,
    profile: &mut AssistantProfile,
    runtime: &mut Runtime,
    next_run_id: &mut u64,
    now_ms: u64,
) -> Option<Vec<S2cMsg>> {
    match msg {
        C2sMsg::AssistantStart {
            client_request_id,
            expected_runtime_revision,
            expected_config_revision,
        } => {
            if profile.schema_version != ASSISTANT_CONFIG_SCHEMA_VERSION {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::InvalidConfig,
                    "unsupported-config-version",
                )]);
            }
            if *expected_config_revision != profile.config_revision
                || *expected_runtime_revision != runtime.revision
            {
                return Some(vec![
                    control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::StaleRevision,
                        "stale-revision",
                    ),
                    snapshot(runtime, profile),
                ]);
            }
            let switching_exchange =
                runtime.phase == Phase::Exchanging && !runtime.run_checkbox_checked;
            if runtime.run_checkbox_checked || (runtime.phase != Phase::Idle && !switching_exchange)
            {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::AlreadyRunning,
                    "already-running",
                )]);
            }
            let config = match Config::try_from(&profile.config) {
                Ok(config) => config,
                Err(error) => {
                    return Some(vec![control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::InvalidConfig,
                        filters::rejection_reason(error),
                    )]);
                }
            };
            if switching_exchange {
                runtime.switch_exchange_to_normal(config);
            } else {
                *next_run_id = next_run_id.saturating_add(1).max(1);
                let run_id = *next_run_id;
                runtime
                    .start_at(run_id, *expected_runtime_revision, config, now_ms)
                    .expect("prevalidated assistant start");
            }
            Some(vec![
                control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::Accepted,
                    "",
                ),
                state_changed(runtime, profile, AssistantRuntimeStopReason::None, now_ms),
            ])
        }
        C2sMsg::AssistantStop {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => {
            if runtime.phase == Phase::Idle && !runtime.run_checkbox_checked {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::NotRunning,
                    "not-running",
                )]);
            }
            if *run_id != runtime.run_id {
                return Some(vec![
                    control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::StaleRun,
                        "stale-run",
                    ),
                    snapshot(runtime, profile),
                ]);
            }
            if *expected_runtime_revision != runtime.revision {
                return Some(vec![
                    control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::StaleRevision,
                        "stale-runtime-revision",
                    ),
                    snapshot(runtime, profile),
                ]);
            }
            runtime.stop(StopReason::UserRequested);
            Some(vec![
                control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::Accepted,
                    "",
                ),
                state_changed(
                    runtime,
                    profile,
                    AssistantRuntimeStopReason::UserRequested,
                    now_ms,
                ),
            ])
        }
        C2sMsg::AssistantUpdateConfig {
            client_request_id,
            run_id: _,
            expected_runtime_revision: _,
            expected_config_revision,
            config_version,
            config,
        } => {
            if *config_version != ASSISTANT_CONFIG_SCHEMA_VERSION {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::InvalidConfig,
                    "unsupported-config-version",
                )]);
            }
            // Config optimistic concurrency checks only `config_revision`, never
            // `runtime.revision` or `run_id`, so saving settings while the
            // assistant ticks or stops never causes spurious stale-revision errors.
            // On a real concurrent config conflict, also attach a fresh snapshot
            // so the client immediately learns the latest server state.
            if *expected_config_revision != profile.config_revision {
                return Some(vec![
                    control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::StaleRevision,
                        "stale-revision",
                    ),
                    snapshot(runtime, profile),
                ]);
            }
            let runtime_config = match Config::try_from(config) {
                Ok(config) => config,
                Err(error) => {
                    return Some(vec![control_result(
                        *client_request_id,
                        runtime,
                        profile,
                        AssistantControlResultKind::InvalidConfig,
                        filters::rejection_reason(error),
                    )]);
                }
            };
            runtime
                .update_config(runtime_config)
                .expect("prevalidated assistant config");
            profile.schema_version = *config_version;
            profile.config_revision = profile.config_revision.saturating_add(1);
            profile.config = config.clone();
            let mut messages = vec![
                control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::Accepted,
                    "",
                ),
                S2cMsg::AssistantConfigChanged {
                    config_revision: profile.config_revision,
                    config_version: profile.schema_version,
                    validated_config: profile.config.clone(),
                    changed_at_server_ms: now_ms,
                },
            ];
            if runtime.phase != Phase::Idle {
                messages.push(state_changed(
                    runtime,
                    profile,
                    AssistantRuntimeStopReason::None,
                    now_ms,
                ));
            }
            Some(messages)
        }
        _ => None,
    }
}

pub fn manual_override(
    runtime: &mut Runtime,
    profile: &AssistantProfile,
    now_ms: u64,
) -> Option<S2cMsg> {
    if runtime.phase == Phase::Idle {
        return None;
    }
    runtime.manual_override();
    Some(state_changed(
        runtime,
        profile,
        AssistantRuntimeStopReason::ManualOverride,
        now_ms,
    ))
}

/// The source client has no generic "manual command stops Assistant" rule.
/// Ordinary gameplay actions leave `TAutoForm::m_Running` set, including
/// locally rejected actions. Only the explicit Assistant control, logout,
/// and exchange-completion paths stop it; those have separate handlers.
/// Some Web-only packets have no one-to-one source counterpart, so returning
/// false for them is a no-unproven-stop policy, not a claim of source parity.
/// The now-inert session callsite can be removed separately once its other
/// packet-order work is complete.
pub fn is_manual_override_command(_msg: &C2sMsg) -> bool {
    false
}


pub fn snapshot(runtime: &Runtime, profile: &AssistantProfile) -> S2cMsg {
    S2cMsg::AssistantSnapshot {
        run_id: runtime.run_id,
        runtime_revision: runtime.revision,
        config_revision: profile.config_revision,
        phase: runtime.presented_phase(),
        reason: runtime.presented_stop_reason(),
        target_entity_id: runtime
            .target
            .as_ref()
            .map(|target| target.entity_id.clone())
            .unwrap_or_default(),
        current_skill_id: runtime.current_skill_id.clone(),
        started_at_server_ms: runtime.started_at_server_ms,
        config_version: profile.schema_version,
        validated_config: profile.config.clone(),
        statistics: runtime.presented_statistics().clone(),
        run_checkbox_checked: runtime.run_checkbox_checked,
    }
}

pub(super) fn control_result(
    client_request_id: u64,
    runtime: &Runtime,
    profile: &AssistantProfile,
    kind: AssistantControlResultKind,
    reason: &str,
) -> S2cMsg {
    S2cMsg::AssistantControlResult {
        client_request_id,
        run_id: runtime.run_id,
        runtime_revision: runtime.revision,
        config_revision: profile.config_revision,
        kind,
        reason: reason.to_string(),
    }
}

pub fn state_changed(
    runtime: &Runtime,
    profile: &AssistantProfile,
    reason: AssistantRuntimeStopReason,
    now_ms: u64,
) -> S2cMsg {
    S2cMsg::AssistantStateChanged {
        run_id: runtime.run_id,
        runtime_revision: runtime.revision,
        config_revision: profile.config_revision,
        phase: runtime.presented_phase(),
        reason,
        target_entity_id: runtime
            .target
            .as_ref()
            .map(|target| target.entity_id.clone())
            .unwrap_or_default(),
        current_skill_id: runtime.current_skill_id.clone(),
        changed_at_server_ms: now_ms,
        run_checkbox_checked: runtime.run_checkbox_checked,
    }
}

pub(super) fn phase_to_model(phase: Phase) -> AssistantRuntimePhase {
    match phase {
        Phase::Idle => AssistantRuntimePhase::Idle,
        Phase::Searching => AssistantRuntimePhase::Searching,
        Phase::Pursuing => AssistantRuntimePhase::Pursuing,
        Phase::SelectingSkill => AssistantRuntimePhase::SelectingSkill,
        Phase::AwaitingAction => AssistantRuntimePhase::AwaitingAction,
        Phase::Recovering => AssistantRuntimePhase::Recovering,
        Phase::Suspended => AssistantRuntimePhase::Suspended,
        Phase::Exchanging => AssistantRuntimePhase::Exchanging,
    }
}

pub(super) fn statistics_to_model(statistics: &Statistics) -> AssistantStatistics {
    let amounts = |values: &BTreeMap<String, i64>| {
        values
            .iter()
            .map(|(stable_id, amount)| AssistantAmount {
                stable_id: stable_id.clone(),
                amount: *amount,
            })
            .collect()
    };
    AssistantStatistics {
        running_ms: statistics.running_ms,
        combat_ms: statistics.combat_ms,
        suspended_ms: statistics.suspended_ms,
        deaths: statistics.deaths,
        numen: statistics.numen,
        pickup_attempts: statistics.pickup_attempts,
        gather_attempts: statistics.gather_attempts,
        mining_attempts: statistics.mining_attempts,
        skinning_attempts: statistics.skinning_attempts,
        named_items: statistics.named_items.clone(),
        named_kills: statistics.named_kills.clone(),
        named_uses: statistics.named_uses.clone(),
        kills: statistics.kills,
        experience: statistics.experience,
        currencies: amounts(&statistics.currencies),
        items_gained: amounts(&statistics.items_gained),
        items_consumed: amounts(&statistics.items_consumed),
        ..AssistantStatistics::default()
    }
}

