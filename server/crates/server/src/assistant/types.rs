use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivityKind {
    Pickup,
    OpenTreasure,
    Skin,
    Gather,
    Mine,
    Combat,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TargetFilter {
    pub name_filter_enabled: Option<bool>,
    pub include_template_ids: Vec<String>,
    pub exclude_template_ids: Vec<String>,
    pub include_exact_names: Vec<String>,
    pub exclude_exact_names: Vec<String>,
    pub excluded_monster_grades: Vec<u8>,
    pub boss_policy: BossPolicy,
    pub preferences: Vec<TargetPreference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BossPolicy {
    #[default]
    Any,
    ExcludeBosses,
    OnlyBosses,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TargetPreference {
    pub template_id: String,
    pub exact_name: String,
    pub monster_grade: u8,
    pub boss_kind: u8,
    pub priority: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityConfig {
    pub kind: ActivityKind,
    pub enabled: bool,
    pub filter: TargetFilter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSlot {
    pub disabled: bool,
    pub quick_slot: Option<u8>,
    pub min_interval_ms: u64,
    pub min_nearby_targets: u16,
    pub target_life_below_percent: u8,
    pub actor_life_above_percent: u8,
    pub actor_mana_above_percent: u8,
    pub actor_thew_above_percent: u8,
    pub boss_only: bool,
    pub require_buff_absent: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub activities: Vec<ActivityConfig>,
    pub attack_skills: Vec<SkillSlot>,
    pub support_skills: Vec<SkillSlot>,
}

impl Config {
    pub fn validate(&self) -> Result<(), ConfigError> {
        // Original Run has no enabled-activity prerequisite. OnNormal falls
        // through to RandomMove when every activity and support slot is off.
        let mut seen = HashMap::new();
        for activity in &self.activities {
            if seen.insert(activity.kind, ()).is_some() {
                return Err(ConfigError::DuplicateActivity(activity.kind));
            }
            if activity.filter.preferences.iter().any(|preference| {
                preference.template_id.is_empty()
                    && preference.exact_name.is_empty()
                    && preference.monster_grade == 0
                    && preference.boss_kind == 0
            }) {
                return Err(ConfigError::EmptyTargetPreference(activity.kind));
            }
        }
        // Original Assistant.cpp: AutoUseSkill has six slots, AutoSkill four.
        if self.attack_skills.len() > 6 || self.support_skills.len() > 4 {
            return Err(ConfigError::TooManySkillSlots);
        }
        if self
            .attack_skills
            .iter()
            .chain(&self.support_skills)
            .any(|slot| {
                slot.quick_slot.is_some_and(|index| index >= 10)
                    || (!slot.disabled && slot.quick_slot.is_none())
            })
        {
            return Err(ConfigError::InvalidQuickSlot);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    DuplicateActivity(ActivityKind),
    EmptyTargetPreference(ActivityKind),
    InvalidQuickSlot,
    LegacySkillBinding,
    TooManySkillSlots,
    InvalidChat,
    InvalidNameFilter,
    LegacyTargetFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCapability {
    PickupItem,
    TreasureChest,
    Enemy,
    GatherNode,
    MineNode,
    SkinnableCorpse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetObservation {
    pub entity_id: String,
    pub template_id: String,
    pub display_name: String,
    pub capability: TargetCapability,
    pub level: i32,
    pub monster_grade: u8,
    pub boss_kind: u8,
    /// Exact source `KmNpc::m_Object == GpSpc` relationship. This is not the
    /// same as an enemy merely being nearby or owned by the player.
    pub targets_player: bool,
    /// Source `IsNpcCanBeAttack` is checked while acquiring an AutoAttack
    /// target; a retained target and resource counterattack use other paths.
    pub source_attack_eligible: bool,
    /// Passes the other acquisition checks, but an escape color vetoed it.
    pub(crate) blocked_by_escape: bool,
    pub x: u16,
    pub y: u16,
    /// Source NPC_DIE is authoritative even when a stale HP value is positive.
    pub source_dead: bool,
    pub life: i32,
    pub life_max: i32,
    /// Damage which this player, his pets and summons, and his team have
    /// dealt to the monster (`NpcInstance::contributions`).
    pub team_damage: i64,
}

impl TargetObservation {
    pub(super) fn supports(&self, activity: ActivityKind) -> bool {
        match (activity, self.capability) {
            (ActivityKind::Pickup, TargetCapability::PickupItem) => true,
            (ActivityKind::OpenTreasure, TargetCapability::TreasureChest) => !self.source_dead,
            (ActivityKind::Combat, TargetCapability::Enemy) => !self.source_dead && self.life > 0,
            (ActivityKind::Gather, TargetCapability::GatherNode)
            | (ActivityKind::Mine, TargetCapability::MineNode) => {
                !self.source_dead && self.life > 0
            }
            (ActivityKind::Skin, TargetCapability::SkinnableCorpse) => self.source_dead,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerObservation {
    pub experience: i64,
    pub numen: i64,
    /// Source m_CarryItem.GetCount: occupied bag entries, not stack quantities.
    pub occupied_bag_slots: usize,
    pub(crate) package_to_open: Option<auto_open::Selection>,
    pub(crate) efficiency: xlqy3_shared::models::StoredAssistantEfficiencyConfig,
    pub(crate) random_charm: Option<item_use::Selection>,
    pub(crate) protection: protection::Observation,
    /// Remake-only 自动捕捉 inputs (see `capture`).
    pub(crate) capture: capture::Observation,
    pub quick_skill_ids: [String; 10],
    /// The monster which an ordinary attack in progress swings at. The swing
    /// repeats by itself until another command or the end of the target.
    pub(crate) basic_attack_target: String,
    pub has_living_companions: bool,
    /// The pet in its place among the equipment has no life left.
    pub pet_is_dead: bool,
    pub entity_id: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub dead: bool,
    pub mounted: bool,
    pub cast_prepared: bool,
    pub casting_or_gathering: bool,
    /// The source progress callback checks FindName on the client NPC list,
    /// independently of whether that NPC is still eligible for new work.
    pub(crate) pending_resource_target_presence: Option<(String, bool)>,
    pub exclusive_activity: bool,
    pub life: i32,
    pub life_max: i32,
    pub mana: i32,
    pub mana_max: i32,
    pub thew: i32,
    pub thew_max: i32,
    pub active_buffs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillObservation {
    pub skill_id: String,
    pub active_castable: bool,
    pub offensive: bool,
    /// The skill only works on an enemy: 捕捉 (source function 19) or an
    /// offensive single-entity skill. An auxiliary row never self-casts it.
    pub requires_enemy_target: bool,
    pub ready: bool,
    pub(crate) shortage: Option<crate::skills::CastShortage>,
    pub target_range_x: u16,
    pub target_range_y: u16,
    pub aoe_range_x: u16,
    pub aoe_range_y: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Searching,
    Pursuing,
    SelectingSkill,
    AwaitingAction,
    Recovering,
    Suspended,
    Exchanging,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    UserRequested,
    ManualOverride,
    Dead,
    ExclusiveActivity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetLease {
    pub entity_id: String,
    pub activity: ActivityKind,
    pub acquired_at_ms: u64,
    pub last_observed_at_ms: u64,
}

#[derive(Debug, Clone)]
pub(super) struct CombatRunSnapshot {
    pub(super) navigation_id: u64,
    pub(super) map_id: String,
    pub(super) player_position: (u16, u16),
    pub(super) player_state: (bool, bool, bool),
    pub(super) target_entity_id: String,
    pub(super) target_position: (u16, u16),
    pub(super) rejected: bool,
}

impl CombatRunSnapshot {
    pub(super) fn same_observation(&self, player: &PlayerObservation, target: &TargetObservation) -> bool {
        self.map_id == player.map_id
            && self.player_position == (player.x, player.y)
            && self.player_state
                == (
                    player.cast_prepared,
                    player.mounted,
                    player.casting_or_gathering,
                )
            && self.target_entity_id == target.entity_id
            && self.target_position == (target.x, target.y)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Protection {
        token: protection::Token,
    },
    StateChanged {
        run_id: u64,
        revision: u64,
        phase: Phase,
        reason: Option<StopReason>,
    },
    NavigateToEntity {
        run_id: u64,
        revision: u64,
        navigation_id: u64,
        activity: ActivityKind,
        target_entity_id: String,
        desired_range_x: u16,
        desired_range_y: u16,
        desired_distance: Option<u16>,
    },
    NavigateToRoam {
        run_id: u64,
        revision: u64,
        navigation_id: u64,
        allow_auto_mount: bool,
    },
    PrepareCombat {
        token: CombatPreparation,
    },
    CoordinateCompanions {
        token: CompanionTarget,
    },
    ReleaseCompanions {
        token: CompanionRelease,
    },
    OpenPackage {
        run_id: u64,
        revision: u64,
        selection: auto_open::Selection,
    },
    UseEfficiencyCharm {
        run_id: u64,
        revision: u64,
        selection: item_use::Selection,
    },
    UseSkill {
        run_id: u64,
        revision: u64,
        action_id: u64,
        target_entity_id: String,
        skill_id: String,
    },
    /// No skill can be cast: attack like a click on the monster.
    BasicAttack {
        run_id: u64,
        revision: u64,
        target_entity_id: String,
    },
    StandForResourceCounterattack {
        run_id: u64,
        revision: u64,
    },
    ResourceAction {
        run_id: u64,
        revision: u64,
        action_id: u64,
        activity: ActivityKind,
        target_entity_id: String,
    },
    PickupItem {
        run_id: u64,
        revision: u64,
        action_id: u64,
        drop_id: String,
    },
    CancelNavigation {
        run_id: u64,
        revision: u64,
        navigation_id: u64,
    },
    CancelResourceAction {
        run_id: u64,
        revision: u64,
        action_id: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationExecution {
    pub movement_id: u64,
    /// Monotonic packet sequence within one movement plan. Near teammates may
    /// receive both the map and source team relay for the same DoRun call.
    pub reaffirm_seq: u64,
    pub navigation_id: u64,
    pub run_id: u64,
    pub runtime_revision: u64,
    pub map_id: String,
    pub target_entity_id: String,
    /// Destination used to build the current retained source path. This is
    /// KmNpc::m_Path.m_EndX/Y, distinct from the latest m_Dest request.
    pub route_destination: (u16, u16),
    /// Latest DoRun destination received while already in Run. OnRun consumes
    /// it only after reaching a non-terminal waypoint.
    pub pending_destination: Option<(u16, u16)>,
    pub fixed_destination: Option<(u16, u16)>,
    pub desired_range_x: u16,
    pub desired_range_y: u16,
    pub desired_distance: Option<u16>,
    pub waypoints: Vec<(u16, u16)>,
    pub waypoint_index: usize,
    /// Source server position changes only after an accepted RecvSpcPos, while
    /// the Web route also keeps the actor's between-packet presentation frame.
    pub last_accepted_checkpoint: (u16, u16),
    pub last_advanced_at_ms: u64,
    pub speed: u16,
    /// One source waypoint replan awaiting projection to the owning client.
    /// It is consumed by the session after the authoritative frame batch.
    pub presentation_replan: Option<NavigationReplan>,
    /// The route to `pending_destination` from the next waypoint.
    pub(crate) next_route: Option<NextRoute>,
}

impl NavigationExecution {
    /// The route wanted from the waypoint the hero walks to, for a
    /// destination that has changed.
    pub(crate) fn next_question(&self, over_low: bool) -> Option<RouteQuestion> {
        let to = self.pending_destination?;
        Some(RouteQuestion {
            map: self.map_id.clone(),
            from: *self.waypoints.get(self.waypoint_index)?,
            to,
            over_low,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationReplan {
    pub from: (u16, u16),
    pub server_started_at_ms: u64,
    pub direction: u8,
    pub waypoints: Vec<(u16, u16)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationAdvance {
    Progress,
    Reached,
    /// The emitted route ended, but the live target is not in action range.
    RouteFinished,
    /// The source server rejected a waypoint checkpoint and restored Run start.
    CheckpointRejected,
    Blocked,
    TargetLost,
    MapChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statistics {
    pub running_ms: u64,
    pub combat_ms: u64,
    pub suspended_ms: u64,
    pub deaths: u64,
    pub numen: i64,
    pub pickup_attempts: u64,
    pub gather_attempts: u64,
    pub mining_attempts: u64,
    pub skinning_attempts: u64,
    pub named_items: Vec<AssistantNamedCount>,
    pub named_kills: Vec<AssistantNamedCount>,
    pub named_uses: Vec<AssistantNamedCount>,
    pub kills: u64,
    pub gathered: BTreeMap<String, i64>,
    pub experience: i64,
    pub currencies: BTreeMap<String, i64>,
    pub items_gained: BTreeMap<String, i64>,
    pub items_consumed: BTreeMap<String, i64>,
    pub failures: BTreeMap<&'static str, u64>,
}

impl Default for Statistics {
    fn default() -> Self {
        Self {
            running_ms: 0,
            combat_ms: 0,
            suspended_ms: 0,
            deaths: 0,
            numen: 0,
            pickup_attempts: 0,
            gather_attempts: 0,
            mining_attempts: 0,
            skinning_attempts: 0,
            named_items: Vec::new(),
            named_kills: Vec::new(),
            named_uses: Vec::new(),
            kills: 0,
            gathered: BTreeMap::new(),
            experience: 0,
            currencies: BTreeMap::new(),
            items_gained: BTreeMap::new(),
            items_consumed: BTreeMap::new(),
            failures: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Runtime {
    pub run_id: u64,
    pub revision: u64,
    pub phase: Phase,
    /// Source RunCheck is independent of m_Running/emSwapItem. Button5/6
    /// leave this value alone even when they change the active helper mode.
    pub run_checkbox_checked: bool,
    pub config: Option<Config>,
    pub target: Option<TargetLease>,
    pub pending_navigation_id: Option<u64>,
    /// Only a RandomMove-owned pending ID may repeat its source DoRun call.
    /// Target navigation can be pending without a current target during a
    /// transition, so `pending_navigation_id` alone is not a roam marker.
    pub(super) pending_roam_navigation_id: Option<u64>,
    pub(super) packages_rest_until_ms: u64,
    pub(super) lost_targets: Vec<lost_targets::LostTarget>,
    pub(super) unreachable_targets: Vec<unreachable_targets::UnreachableTarget>,
    pub(super) fights: Vec<fruitless_fights::Fight>,
    pub(super) told: fruitless_fights::Told,
    pub(super) ignored_walks: Vec<ignored_walks::IgnoredWalks>,
    /// The clock of the current decision.
    pub(super) decision_at_ms: u64,
    pub pending_action_id: Option<u64>,
    pub statistics: Statistics,
    pub(super) presented_statistics: AssistantStatistics,
    pub(super) statistics_baseline: (i64, i64),
    pub(super) statistics_refresh_due: bool,
    pub(super) combat_notice: diagnostics::CombatNotice,
    /// Process-unique receipt IDs already observed by this connection. Retain
    /// through Clear/Run/Stop so delayed online-state clones cannot recount;
    /// a bounded window of the newest ids (see `recent_receipts`).
    pub(super) seen_item_receipts: recent_receipts::RecentReceipts,
    pub started_at_server_ms: u64,
    pub current_skill_id: String,
    /// Last authoritative reason for an idle or suspended runtime.  This is
    /// state, not an edge-only notification: the 100 ms snapshot stream must
    /// not erase a death/manual-stop reason immediately after StateChanged.
    pub(super) stop_reason: Option<StopReason>,
    pub(super) next_navigation_id: u64,
    pub(super) next_action_id: u64,
    pub(super) next_preparation_id: u64,
    pub(super) pending_preparation: Option<CombatPreparation>,
    /// Skill action issued by AutoGet/AutoDig/AutoPeel's GetAttackNpc branch.
    /// The source keeps the cached resource target after this spell resolves.
    pub(super) resource_counterattack_action_id: Option<u64>,
    /// AutoGet/AutoDig/AutoPeel retain their cached resource name when their
    /// direct counterattack key cannot run and OnNormal falls through to the
    /// independent AutoAttack branch. Rust has one active lease, so park that
    /// source resource here while the combat lease is driven.
    pub(super) resource_resume_target: Option<TargetLease>,
    /// AutoPickItem can temporarily own the active lease without clearing the
    /// source's cached m_AttNpc. This also nests above a parked resource lease.
    pub(super) pickup_resume_combat_target: Option<TargetLease>,
    /// One source Assistant.cpp m_AttackCount is shared by AutoAttack,
    /// AutoGet, AutoDig and AutoPeel. A newly acquired named target resets
    /// it; resuming a previously cached resource after combat does not.
    /// Attacks, resource commands and failed DoRun attempts increment it.
    /// Unlike the source, a fight that goes forward restarts it
    /// (`combat_progress`).
    pub(super) source_attempt_count: u8,
    pub(super) combat_progress: Option<combat_progress::CombatProgress>,
    /// The last combat DoRun observation is retained only for diagnostics and
    /// invalidation. A later callback must issue a new authoritative DoRun;
    /// it cannot infer success or failure from these stale coordinates.
    pub(super) combat_run_snapshot: Option<CombatRunSnapshot>,
    /// Npc::Delete in the original removes an exhausted NPC only from this
    /// client's map. The authoritative server must instead suppress that
    /// entity only for this assistant run, never despawn it for other players.
    pub(super) ignored_combat_targets: HashSet<String>,
    /// Remake 自动捕捉: combat target whose companions are held off so they
    /// cannot kill it before 捕捉 lands (see `capture::companions`).
    pub(super) capture_hold_target: Option<String>,
    /// Source Npc::Delete is client-local. Resource exhaustion therefore
    /// suppresses the row only for this Assistant run, never for the map.
    pub(super) ignored_resource_targets: HashSet<String>,
    #[cfg(test)]
    pub(super) decision_clock: DecisionClock,
    pub(super) main_loop_clock: medicine::MainLoopClock,
    pub(super) main_loop_ticket: Option<(u64, u64)>,
    pub(super) chat_state: chat::State,
    pub(super) pickup_state: pickup::State,
    /// Source form's m_RandomX/Y, independent from a pursued NPC destination.
    /// Run/Stop/config edits do not reset these fields.
    pub(super) last_random_destination: (u16, u16),
    pub(super) protection_state: protection::State,
    pub(super) next_protection_id: u64,
    pub(super) consumed_protection_id: u64,
    pub(super) medicine_wait_ticks: u8,
    pub(super) medicine_blocks_decision: bool,
    /// Source AddUseItemStat counts attempts, not accepted consumption.
    pub item_use_attempts: BTreeMap<String, u64>,
    pub(super) efficiency_position_ticks: i64,
    pub(super) efficiency_action_ticks: i64,
    pub(super) efficiency_old_position: (u16, u16),
    pub(super) efficiency_valid_action: bool,
    /// The fight went forward since the standing-still window began.
    pub(super) efficiency_fight_went_forward: bool,
    pub(super) slot_timers: SlotTimers,
    /// One assistant death statistic per living-to-dead boundary. The source
    /// main loop keeps running while dead, so repeated suspended callbacks
    /// must not count the same death again.
    pub(super) observed_player_dead: bool,
    /// Source callbacks in a row without any attack skill that can be cast.
    pub(super) callbacks_without_attack: u8,
    /// Where the hero and his monster stood when the last step towards it was
    /// refused: entity ID, hero, monster (`stuck_beside`).
    pub(super) stuck_beside: Option<(String, (u16, u16), (u16, u16))>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            run_id: 0,
            revision: 0,
            phase: Phase::Idle,
            run_checkbox_checked: false,
            config: None,
            target: None,
            pending_navigation_id: None,
            pending_roam_navigation_id: None,
            packages_rest_until_ms: 0,
            lost_targets: Vec::new(),
            unreachable_targets: Vec::new(),
            fights: Vec::new(),
            told: fruitless_fights::Told::default(),
            ignored_walks: Vec::new(),
            decision_at_ms: 0,
            pending_action_id: None,
            statistics: Statistics::default(),
            presented_statistics: AssistantStatistics::default(),
            statistics_baseline: (0, 0),
            statistics_refresh_due: false,
            combat_notice: diagnostics::CombatNotice::default(),
            seen_item_receipts: recent_receipts::RecentReceipts::default(),
            started_at_server_ms: 0,
            current_skill_id: String::new(),
            stop_reason: None,
            next_navigation_id: 0,
            next_action_id: 0,
            next_preparation_id: 0,
            pending_preparation: None,
            resource_counterattack_action_id: None,
            resource_resume_target: None,
            pickup_resume_combat_target: None,
            source_attempt_count: 0,
            combat_progress: None,
            combat_run_snapshot: None,
            ignored_combat_targets: HashSet::new(),
            capture_hold_target: None,
            ignored_resource_targets: HashSet::new(),
            #[cfg(test)]
            decision_clock: DecisionClock::default(),
            main_loop_clock: medicine::MainLoopClock::default(),
            main_loop_ticket: None,
            chat_state: chat::State::default(),
            pickup_state: pickup::State::default(),
            last_random_destination: (0, 0),
            protection_state: protection::State::Normal,
            next_protection_id: 0,
            consumed_protection_id: 0,
            medicine_wait_ticks: 0,
            medicine_blocks_decision: false,
            item_use_attempts: BTreeMap::new(),
            efficiency_position_ticks: 0,
            efficiency_action_ticks: 0,
            efficiency_old_position: (0, 0),
            efficiency_valid_action: false,
            efficiency_fight_went_forward: false,
            slot_timers: SlotTimers::default(),
            observed_player_dead: false,
            callbacks_without_attack: 0,
            stuck_beside: None,
        }
    }
}

