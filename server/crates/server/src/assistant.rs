//! Pure server-hosted assistant reducer.
//!
//! This module deliberately has no socket, storage, Bevy, or world-lock access.
//! The session adapter supplies typed observations and executes returned intents
//! only after revalidating `run_id` and `revision` in the character action arbiter.

pub(crate) mod auto_open;
mod capture;
mod chat;
mod combat_driver;
mod combat_progress;
mod companions;
#[cfg(test)]
mod decision_clock;
pub(crate) mod default_attack;
mod efficiency;
pub(crate) mod escape;
mod filters;
pub(crate) mod item_use;
mod main_loop;
pub(crate) mod maintenance;
pub(crate) mod medicine;
pub(crate) mod meditation;
mod pickup;
mod recent_receipts;
mod profile;
pub(crate) mod protection;
mod resource_competition;
mod resource_observation;
mod roaming;
mod skill_selection;
mod slot_timers;
mod source_npcs;
mod statistics;
use combat_driver::source_distance_in_range;
pub(crate) use combat_driver::CombatPreparation;
pub(crate) use companions::{CompanionRelease, CompanionTarget};
#[cfg(test)]
use decision_clock::DecisionClock;
pub(crate) use profile::migrate_profile;
use slot_timers::{SlotTimers, TimerIndex};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use xlqy3_shared::models::{
    AssistantAmount, AssistantControlResultKind, AssistantNamedCount, AssistantProfile,
    AssistantRuntimePhase, AssistantRuntimeStopReason, AssistantStatistics, C2sMsg, S2cMsg,
    StoredAssistantActivityKind, StoredAssistantBossPolicy, StoredAssistantConfig,
    ASSISTANT_CONFIG_SCHEMA_VERSION,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivityKind {
    Pickup,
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
    fn supports(&self, activity: ActivityKind) -> bool {
        match (activity, self.capability) {
            (ActivityKind::Pickup, TargetCapability::PickupItem) => true,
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
    pub resources_available: bool,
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
struct CombatRunSnapshot {
    navigation_id: u64,
    map_id: String,
    player_position: (u16, u16),
    player_state: (bool, bool, bool),
    target_entity_id: String,
    target_position: (u16, u16),
    rejected: bool,
}

impl CombatRunSnapshot {
    fn same_observation(&self, player: &PlayerObservation, target: &TargetObservation) -> bool {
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
    pending_roam_navigation_id: Option<u64>,
    pub pending_action_id: Option<u64>,
    pub statistics: Statistics,
    presented_statistics: AssistantStatistics,
    statistics_baseline: (i64, i64),
    statistics_refresh_due: bool,
    /// Process-unique receipt IDs already observed by this connection. Retain
    /// through Clear/Run/Stop so delayed online-state clones cannot recount;
    /// a bounded window of the newest ids (see `recent_receipts`).
    seen_item_receipts: recent_receipts::RecentReceipts,
    pub started_at_server_ms: u64,
    pub current_skill_id: String,
    /// Last authoritative reason for an idle or suspended runtime.  This is
    /// state, not an edge-only notification: the 100 ms snapshot stream must
    /// not erase a death/manual-stop reason immediately after StateChanged.
    stop_reason: Option<StopReason>,
    next_navigation_id: u64,
    next_action_id: u64,
    next_preparation_id: u64,
    pending_preparation: Option<CombatPreparation>,
    /// Skill action issued by AutoGet/AutoDig/AutoPeel's GetAttackNpc branch.
    /// The source keeps the cached resource target after this spell resolves.
    resource_counterattack_action_id: Option<u64>,
    /// AutoGet/AutoDig/AutoPeel retain their cached resource name when their
    /// direct counterattack key cannot run and OnNormal falls through to the
    /// independent AutoAttack branch. Rust has one active lease, so park that
    /// source resource here while the combat lease is driven.
    resource_resume_target: Option<TargetLease>,
    /// AutoPickItem can temporarily own the active lease without clearing the
    /// source's cached m_AttNpc. This also nests above a parked resource lease.
    pickup_resume_combat_target: Option<TargetLease>,
    /// One source Assistant.cpp m_AttackCount is shared by AutoAttack,
    /// AutoGet, AutoDig and AutoPeel. A newly acquired named target resets
    /// it; resuming a previously cached resource after combat does not.
    /// Attacks, resource commands and failed DoRun attempts increment it.
    /// Unlike the source, a fight that goes forward restarts it
    /// (`combat_progress`).
    source_attempt_count: u8,
    combat_progress: Option<combat_progress::CombatProgress>,
    /// The last combat DoRun observation is retained only for diagnostics and
    /// invalidation. A later callback must issue a new authoritative DoRun;
    /// it cannot infer success or failure from these stale coordinates.
    combat_run_snapshot: Option<CombatRunSnapshot>,
    /// Npc::Delete in the original removes an exhausted NPC only from this
    /// client's map. The authoritative server must instead suppress that
    /// entity only for this assistant run, never despawn it for other players.
    ignored_combat_targets: HashSet<String>,
    /// Remake 自动捕捉: combat target whose companions are held off so they
    /// cannot kill it before 捕捉 lands (see `capture::companions`).
    capture_hold_target: Option<String>,
    /// Source Npc::Delete is client-local. Resource exhaustion therefore
    /// suppresses the row only for this Assistant run, never for the map.
    ignored_resource_targets: HashSet<String>,
    #[cfg(test)]
    decision_clock: DecisionClock,
    main_loop_clock: medicine::MainLoopClock,
    main_loop_ticket: Option<(u64, u64)>,
    chat_state: chat::State,
    pickup_state: pickup::State,
    /// Source form's m_RandomX/Y, independent from a pursued NPC destination.
    /// Run/Stop/config edits do not reset these fields.
    last_random_destination: (u16, u16),
    protection_state: protection::State,
    next_protection_id: u64,
    consumed_protection_id: u64,
    medicine_wait_ticks: u8,
    medicine_blocks_decision: bool,
    /// Source AddUseItemStat counts attempts, not accepted consumption.
    pub item_use_attempts: BTreeMap<String, u64>,
    efficiency_position_ticks: i64,
    efficiency_action_ticks: i64,
    efficiency_old_position: (u16, u16),
    efficiency_valid_action: bool,
    /// The fight went forward since the standing-still window began.
    efficiency_fight_went_forward: bool,
    slot_timers: SlotTimers,
    /// One assistant death statistic per living-to-dead boundary. The source
    /// main loop keeps running while dead, so repeated suspended callbacks
    /// must not count the same death again.
    observed_player_dead: bool,
    /// Source callbacks in a row without any attack skill that can be cast.
    callbacks_without_attack: u8,
    /// Where the hero and his monster stood when the last step towards it was
    /// refused: entity ID, hero, monster (`stuck_beside`).
    stuck_beside: Option<(String, (u16, u16), (u16, u16))>,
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
            pending_action_id: None,
            statistics: Statistics::default(),
            presented_statistics: AssistantStatistics::default(),
            statistics_baseline: (0, 0),
            statistics_refresh_due: false,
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
    pub(crate) fn attack_stays_missing(&mut self, missing: bool) -> bool {
        const PATIENCE: u8 = 5;
        self.callbacks_without_attack = if missing {
            self.callbacks_without_attack.saturating_add(1)
        } else {
            0
        };
        self.callbacks_without_attack >= PATIENCE
    }

    pub fn update_config(&mut self, config: Config) -> Result<Vec<Intent>, ConfigError> {
        config.validate()?;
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

    fn tick_admitted(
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
        if let Some(selection) = self.efficiency_tick(player, fight_went_forward) {
            return vec![Intent::UseEfficiencyCharm {
                run_id: self.run_id,
                revision: self.revision,
                selection,
            }];
        }

        if let Some(selection) = player.package_to_open.clone() {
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
        let lost_cached_resource = cached_activity
            .filter(|kind| {
                matches!(
                    kind,
                    ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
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
                    if self.combat_attempts_exhausted(target) {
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
            ActivityKind::Gather | ActivityKind::Mine | ActivityKind::Skin => {
                self.drive_resource(player, target, lease.activity)
            }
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
                    ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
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

    fn drive_combat_with_run_snapshot(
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

    fn drive_resource(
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
    fn cancel_lost_active_resource(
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
            ActivityKind::Gather | ActivityKind::Mine | ActivityKind::Skin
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

    fn navigate(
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

    fn navigate_roam(&mut self) -> Intent {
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

    fn continue_or_start_roam(&mut self) -> Option<Intent> {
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

    fn select_target<'a>(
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

    fn select_target_except<'a>(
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

    fn release_target(&mut self) {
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

    fn park_target_for_preemption(&mut self) {
        if let Some(current) = self.target.take() {
            if matches!(
                current.activity,
                ActivityKind::Skin | ActivityKind::Gather | ActivityKind::Mine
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

    fn record_combat_attempt(&mut self) {
        self.source_attempt_count = self.source_attempt_count.saturating_add(1);
    }

    fn record_resource_attempt(&mut self) {
        self.source_attempt_count = self.source_attempt_count.saturating_add(1);
    }

    fn exhaust_combat_target(&mut self, target_entity_id: &str) {
        self.ignored_combat_targets
            .insert(target_entity_id.to_string());
        self.release_target();
    }

    fn exhaust_resource_target(&mut self, target_entity_id: &str) {
        self.ignored_resource_targets
            .insert(target_entity_id.to_string());
        self.release_target();
    }

    fn suspend(&mut self, reason: StopReason) -> Vec<Intent> {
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

    fn state_intent(&self, reason: Option<StopReason>) -> Intent {
        Intent::StateChanged {
            run_id: self.run_id,
            revision: self.revision,
            phase: self.phase,
            reason,
        }
    }
}

impl TargetFilter {
    fn matches(&self, target: &TargetObservation) -> bool {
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
    fn matches(&self, target: &TargetObservation) -> bool {
        (self.template_id.is_empty() || self.template_id == target.template_id)
            && (self.exact_name.is_empty() || self.exact_name == target.display_name)
            && (self.monster_grade == 0 || self.monster_grade == target.monster_grade)
            && (self.boss_kind == 0 || self.boss_kind == target.boss_kind)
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
        let config = Self {
            activities: config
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
                .collect(),
            attack_skills: stored_skill_slots(&config.attack_skills),
            support_skills: stored_skill_slots(&config.support_skills),
        };
        config.validate()?;
        Ok(config)
    }
}

fn stored_skill_slots(slots: &[xlqy3_shared::models::StoredAssistantSkillSlot]) -> Vec<SkillSlot> {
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
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::StaleRevision,
                    "stale-revision",
                )]);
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
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::StaleRun,
                    "stale-run",
                )]);
            }
            if *expected_runtime_revision != runtime.revision {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::StaleRevision,
                    "stale-runtime-revision",
                )]);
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
            run_id,
            expected_runtime_revision,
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
            if *expected_config_revision != profile.config_revision
                || *expected_runtime_revision != runtime.revision
            {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::StaleRevision,
                    "stale-revision",
                )]);
            }
            let expected_run = if runtime.phase == Phase::Idle {
                0
            } else {
                runtime.run_id
            };
            if *run_id != expected_run {
                return Some(vec![control_result(
                    *client_request_id,
                    runtime,
                    profile,
                    AssistantControlResultKind::StaleRun,
                    "stale-run",
                )]);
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

#[derive(Debug)]
pub struct WorldObservation {
    pub player: PlayerObservation,
    pub targets: Vec<TargetObservation>,
    pub skills: Vec<SkillObservation>,
}

pub fn observe_world(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
) -> WorldObservation {
    observe_world_with_visibility(player, world, None)
}

pub(crate) fn observe_world_visible(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    visibility: &crate::world::SessionVisibility,
) -> WorldObservation {
    observe_world_with_visibility(player, world, Some(visibility))
}

fn observe_world_with_visibility(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    visibility: Option<&crate::world::SessionVisibility>,
) -> WorldObservation {
    use xlqy3_shared::models::{
        BossKind, EntityInteraction, EntityKind, EntityState, MonsterGrade, NpcTargetKind,
    };

    let team = world.parties.find_by_member(&player.name);
    let mut targets: Vec<TargetObservation> = world
        .maps
        .get(&player.map)
        .map(|map| {
            map.npcs
                .iter()
                .filter(|npc| {
                    visibility
                        .is_none_or(|visible| visible.source_npc_visible(&player.map, &npc.id))
                })
                .filter_map(|npc| {
                    let capability = match (npc.entity_kind, npc.interaction) {
                        (
                            EntityKind::Enemy,
                            EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack,
                        ) => {
                            if resource_observation::can_skin(player, world, npc) {
                                TargetCapability::SkinnableCorpse
                            } else {
                                TargetCapability::Enemy
                            }
                        }
                        (EntityKind::TaskObject, EntityInteraction::Gather)
                            if resource_observation::can_harvest(
                                player,
                                world,
                                npc,
                                EntityInteraction::Gather,
                            ) =>
                        {
                            TargetCapability::GatherNode
                        }
                        (EntityKind::TaskObject, EntityInteraction::Dig)
                            if resource_observation::can_harvest(
                                player,
                                world,
                                npc,
                                EntityInteraction::Dig,
                            ) =>
                        {
                            TargetCapability::MineNode
                        }
                        _ => return None,
                    };
                    Some(TargetObservation {
                        entity_id: npc.id.clone(),
                        template_id: npc.template.template_id.clone(),
                        display_name: npc.template.name.clone(),
                        capability,
                        level: i32::from(npc.template.level),
                        monster_grade: MonsterGrade::from_source_class(npc.template.source_class)
                            as u8,
                        boss_kind: BossKind::from_chr_file(&npc.chr_file) as u8,
                        targets_player: source_npcs::in_source_npc_list(npc)
                            && npc.target_kind == NpcTargetKind::Player
                            && npc.target_player == player.name,
                        source_attack_eligible: capability != TargetCapability::Enemy
                            || (matches!(npc.source_action, 1 | 2)
                                && npc.state != EntityState::Dead
                                && source_escape_allows_attack(
                                    &player.assistant_profile.config.escape,
                                    npc.template.source_class,
                                )
                                && world
                                    .data
                                    .passability
                                    .is_source_assistant_attack_line_clear(
                                        &player.map,
                                        player.x,
                                        player.y,
                                        npc.x,
                                        npc.y,
                                    )),
                        x: npc.x,
                        y: npc.y,
                        source_dead: npc.state == EntityState::Dead,
                        life: npc.hp,
                        life_max: npc.template.life_max,
                        team_damage: npc
                            .contributions
                            .iter()
                            .filter(|entry| {
                                entry.player_name == player.name
                                    || team.is_some_and(|team| {
                                        crate::party::XlqyPartyExt::contains(
                                            team,
                                            &entry.player_name,
                                        )
                                    })
                            })
                            .map(|entry| i64::from(entry.damage))
                            .sum(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    if let Some(map) = world.maps.get(&player.map) {
        targets.extend(map.floor_items.iter().map(|item| TargetObservation {
            entity_id: item.id.clone(),
            template_id: String::new(),
            display_name: item.item.name.clone(),
            capability: TargetCapability::PickupItem,
            level: 0,
            monster_grade: 0,
            boss_kind: 0,
            targets_player: false,
            source_attack_eligible: true,
            x: item.x,
            y: item.y,
            source_dead: false,
            life: 1,
            life_max: 1,
            team_damage: 0,
        }));
    }

    let skills = player
        .skills
        .iter()
        .filter_map(|entry| {
            let template = world.data.skills.template_for_entry(entry)?;
            let level = crate::skills::runtime_level_for_entry(template, entry)?;
            let function = crate::skills::source_skill_function(template)?;
            let active_castable = function.active_cast_rejection().is_none()
                && function != crate::skills::SourceSkillFunction::Relive
                && crate::skills::source_profession_matches(player, template);
            // Approach until the cast covers the target: an owner-region,
            // line or sector attack cast from the 400x300 limit hits
            // nothing while the companion fights on (player bug #12).
            let range = crate::skills::source_skill_effective_reach(template, &level);
            let aoe = level.timing.aoe_range.max(0).min(i32::from(u16::MAX)) as u16;
            Some(SkillObservation {
                skill_id: entry.skill_id.clone(),
                active_castable,
                offensive: function.is_offensive(),
                requires_enemy_target: function == crate::skills::SourceSkillFunction::Catch
                    || (function.is_offensive() && template.target == "ENTITY"),
                ready: entry.cooldown_ticks == 0 && player.pending_skill_cast.is_none(),
                resources_available: crate::skills::source_cast_resources_available(player, &level)
                    && crate::inventory::has_skill_cast_item(player, &level.req_item),
                target_range_x: range.0,
                target_range_y: range.1,
                aoe_range_x: aoe,
                aoe_range_y: aoe / 2,
            })
        })
        .collect::<Vec<_>>();

    // Source KmSpc::UseSkill resolves a quick key through the learned list.
    // Do not manufacture castable observations from legacy config IDs.

    let active_buffs = player
        .effects
        .active_skills
        .keys()
        .chain(player.effects.received_skills.keys())
        .cloned()
        .collect();
    let pending_resource_target_presence = player.pending_resource_action.as_ref().map(|pending| {
        let present = world
            .maps
            .get(&player.map)
            .and_then(|map| map.find_npc(&pending.npc_id))
            .is_some_and(|_| {
                visibility
                    .is_none_or(|visible| visible.source_npc_visible(&player.map, &pending.npc_id))
            });
        (pending.npc_id.clone(), present)
    });
    WorldObservation {
        player: PlayerObservation {
            experience: player.exp,
            numen: i64::from(player.numen),
            occupied_bag_slots: player.inventory.bag.iter().flatten().count(),
            package_to_open: auto_open::select(
                player.assistant_profile.config.auto_open_package,
                &player.inventory,
            ),
            efficiency: player.assistant_profile.config.efficiency.clone(),
            random_charm: item_use::select_exact(&player.inventory, "随机传送符"),
            capture: capture::observe(player, world),
            protection: match visibility {
                Some(visible) => protection::observe_visible(player, world, visible),
                None => protection::observe(player, world),
            },
            quick_skill_ids: player.quick_skill_ids.clone(),
            basic_attack_target: player.basic_attack_target.clone(),
            has_living_companions: world.maps.get(&player.map).is_some_and(|map| {
                map.npcs.iter().any(|npc| {
                    npc.owner_name == player.name
                        && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                        && npc.is_alive()
                })
            }),
            entity_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            dead: player.dead,
            mounted: player.is_mounted(),
            cast_prepared: crate::session::assistant_cast_is_ready(player),
            casting_or_gathering: matches!(
                player.entity_state,
                xlqy3_shared::models::EntityState::Magic
                    | xlqy3_shared::models::EntityState::Gather
                    | xlqy3_shared::models::EntityState::Dig
            ) || player.pending_skill_cast.is_some()
                || player.pending_resource_action.is_some(),
            pending_resource_target_presence,
            // Assistant.cpp::MainLoop/OnNormal has no gate for vending,
            // crafting, or an item-use delay. Only the source NPC_MAGIC,
            // NPC_GET and NPC_DIG states pause OnNormal above. Individual
            // commands may still be rejected by their ordinary handlers.
            exclusive_activity: false,
            life: player.life,
            life_max: player.life_max,
            mana: player.mana,
            mana_max: player.mana_max,
            thew: player.thew,
            thew_max: player.thew_max,
            active_buffs,
        },
        targets,
        skills,
    }
}

fn source_actor_occupies_on_foot(state: xlqy3_shared::models::EntityState) -> bool {
    use xlqy3_shared::models::EntityState;
    matches!(
        state,
        EntityState::Stand
            | EntityState::MountedStand
            | EntityState::Sit
            | EntityState::Attack
            | EntityState::Dig
            | EntityState::Gather
            | EntityState::Trade
            | EntityState::Channel
            | EntityState::Magic
    )
}

/// `KmNpc::SetObst` writes the current client-side NPC/MPC/PET/SMN/own-SPC
/// position to the mutable on-foot grid while standing or acting. Only actors
/// introduced to this connection can affect its original client pathfinder.
pub(crate) fn source_visible_npc_occupancy(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    visibility: &crate::world::SessionVisibility,
) -> crate::passability::SourceNpcOccupancy {
    let mut occupied = crate::passability::SourceNpcOccupancy::default();
    if !player.dead && source_actor_occupies_on_foot(player.entity_state) {
        occupied.mark(player.x, player.y);
    }
    if let Some(map) = world.maps.get(&player.map) {
        for npc in &map.npcs {
            if npc.state != xlqy3_shared::models::EntityState::Dead
                && source_actor_occupies_on_foot(npc.state)
                && visibility.source_npc_visible(&player.map, &npc.id)
            {
                occupied.mark(npc.x, npc.y);
            }
        }
    }
    for remote in world.online.values() {
        if remote.name != player.name
            && remote.map == player.map
            && !remote.dead
            && source_actor_occupies_on_foot(remote.entity_state)
            && visibility
                .source_npc_visible(&player.map, &crate::world::player_entity_id(&remote.name))
        {
            occupied.mark(remote.x, remote.y);
        }
    }
    occupied
}

#[cfg(test)]
pub fn plan_navigation(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    plan_navigation_with_occupancy(
        player,
        world,
        intent,
        movement_id,
        now_ms,
        &crate::passability::SourceNpcOccupancy::default(),
    )
}

pub(crate) fn resolve_entity_navigation_target(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    intent: &Intent,
) -> Result<(u16, u16), &'static str> {
    let Intent::NavigateToEntity {
        target_entity_id, ..
    } = intent
    else {
        return Err("not-navigation-intent");
    };
    world
        .maps
        .get(&player.map)
        .and_then(|map| {
            map.find_npc(target_entity_id)
                .map(|target| (target.x, target.y))
                .or_else(|| {
                    map.floor_items
                        .iter()
                        .find(|item| item.id == *target_entity_id)
                        .map(|item| (item.x, item.y))
                })
        })
        .ok_or("target-lost")
}

pub(crate) fn build_entity_navigation_with_passability(
    player: &xlqy3_shared::models::PlayerState,
    passability: &crate::passability::PassabilityMap,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    target_pos: (u16, u16),
    occupancy: &crate::passability::SourceNpcOccupancy,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let Intent::NavigateToEntity {
        run_id,
        revision,
        navigation_id,
        activity,
        target_entity_id,
        desired_range_x,
        desired_range_y,
        desired_distance,
        ..
    } = intent
    else {
        return Err("not-navigation-intent");
    };
    let (target_x, target_y) = target_pos;
    // The hero has an attack ready and only has to come into its range: behind
    // a full ring of heroes he looks for a free place which the range covers.
    let into_reach = (*activity == ActivityKind::Combat
        && desired_distance.is_none()
        && *desired_range_x > 0
        && !player.is_mounted())
    .then(|| {
        passability.find_path_into_reach(
            &player.map,
            (player.x, player.y),
            (target_x, target_y),
            (*desired_range_x, *desired_range_y),
            occupancy,
        )
    })
    .flatten();
    if into_reach.is_some() {
        tracing::debug!(
            player = %player.name,
            target = %target_entity_id,
            "assistant goes around the crowd at its target"
        );
    }
    let path = into_reach
        .or_else(|| {
            passability.find_source_path_with_occupancy(
                &player.map,
                player.x,
                player.y,
                target_x,
                target_y,
                player.is_mounted(),
                occupancy,
            )
        })
        .ok_or("navigation-unreachable")?;
    if path.waypoints.is_empty() {
        return Err("navigation-unreachable");
    }
    let speed = u16::from(crate::movement::authoritative_speed(player));
    if speed == 0 {
        return Err("movement-disabled");
    }
    let direction = crate::movement::source_direction_from_vector(
        i32::from(path.waypoints[0].0) - i32::from(player.x),
        i32::from(path.waypoints[0].1) - i32::from(player.y),
    );
    let execution = NavigationExecution {
        movement_id,
        reaffirm_seq: 0,
        navigation_id: *navigation_id,
        run_id: *run_id,
        runtime_revision: *revision,
        map_id: player.map.clone(),
        target_entity_id: target_entity_id.clone(),
        route_destination: (target_x, target_y),
        pending_destination: None,
        fixed_destination: None,
        desired_range_x: *desired_range_x,
        desired_range_y: *desired_range_y,
        desired_distance: *desired_distance,
        waypoints: path.waypoints.clone(),
        waypoint_index: 0,
        last_accepted_checkpoint: crate::movement::source_server_position(player),
        last_advanced_at_ms: now_ms,
        speed,
        presentation_replan: None,
    };
    let plan = S2cMsg::ActorMotionPlan {
        plan: xlqy3_shared::models::ActorMotionPlan {
            movement_id,
            actor_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            server_started_at_ms: now_ms,
            from: xlqy3_shared::models::MovePoint {
                x: player.x,
                y: player.y,
            },
            waypoints: path
                .waypoints
                .into_iter()
                .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                .collect(),
            speed,
            direction,
            mounted: player.is_mounted(),
            source: xlqy3_shared::models::MotionPlanSource::Assistant,
            run_id: *run_id,
            assistant_runtime_revision: *revision,
            requested_destination: Some(xlqy3_shared::models::MovePoint {
                x: target_x,
                y: target_y,
            }),
        },
    };
    Ok((execution, plan))
}

#[cfg(test)]
pub(crate) fn plan_navigation_with_occupancy(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    occupancy: &crate::passability::SourceNpcOccupancy,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let target_pos = resolve_entity_navigation_target(player, world, intent)?;
    build_entity_navigation_with_passability(
        player,
        &world.data.passability,
        intent,
        movement_id,
        now_ms,
        target_pos,
        occupancy,
    )
}

#[cfg(test)]
pub fn plan_roam_navigation(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    plan_roam_navigation_with_occupancy(
        player,
        world,
        intent,
        movement_id,
        now_ms,
        &crate::passability::SourceNpcOccupancy::default(),
    )
}

pub(crate) fn sample_roam_navigation_destination(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    intent: &Intent,
) -> Result<(u16, u16), &'static str> {
    let Intent::NavigateToRoam {
        run_id, revision, ..
    } = intent
    else {
        return Err("not-roam-intent");
    };
    use rand::SeedableRng;
    let runtime = world
        .assistant_runtimes
        .get(&player.name)
        .ok_or("assistant-runtime-missing")?;
    if runtime.phase == Phase::Idle || runtime.run_id != *run_id || runtime.revision != *revision {
        return Err("stale-assistant-roam");
    }
    let deterministic_seed = world.debug_random_seed.filter(|_| {
        !matches!(
            player.entity_state,
            xlqy3_shared::models::EntityState::Run | xlqy3_shared::models::EntityState::MountedRun
        )
    });
    let mut rng = if let Some(seed) = deterministic_seed {
        let counter = world.debug_random_counter;
        world.debug_random_counter = counter.wrapping_add(1);
        rand::rngs::SmallRng::seed_from_u64(seed.wrapping_add(counter))
    } else {
        rand::rngs::SmallRng::from_entropy()
    };
    roaming::destination(player, world, *run_id, *revision, &mut rng)
}

pub(crate) fn build_roam_navigation_with_passability(
    player: &xlqy3_shared::models::PlayerState,
    passability: &crate::passability::PassabilityMap,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    destination: (u16, u16),
    occupancy: &crate::passability::SourceNpcOccupancy,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let Intent::NavigateToRoam {
        run_id,
        revision,
        navigation_id,
        ..
    } = intent
    else {
        return Err("not-roam-intent");
    };
    let path = passability
        .find_source_path_with_occupancy(
            &player.map,
            player.x,
            player.y,
            destination.0,
            destination.1,
            player.is_mounted(),
            occupancy,
        )
        .ok_or("navigation-unreachable")?;
    if path.waypoints.is_empty() {
        return Err("navigation-unreachable");
    }
    let speed = u16::from(crate::movement::authoritative_speed(player));
    if speed == 0 {
        return Err("movement-disabled");
    }
    let direction = crate::movement::source_direction_from_vector(
        i32::from(path.waypoints[0].0) - i32::from(player.x),
        i32::from(path.waypoints[0].1) - i32::from(player.y),
    );
    let execution = NavigationExecution {
        movement_id,
        reaffirm_seq: 0,
        navigation_id: *navigation_id,
        run_id: *run_id,
        runtime_revision: *revision,
        map_id: player.map.clone(),
        target_entity_id: String::new(),
        route_destination: destination,
        pending_destination: None,
        // RandomMove remembers the raw sampled point separately. DoRun follows
        // the source path's effective endpoint (a cell centre, possibly detoured
        // from a blocked destination), not the unattainable raw pixel point.
        fixed_destination: Some(path.effective_end),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
        waypoints: path.waypoints.clone(),
        waypoint_index: 0,
        last_accepted_checkpoint: crate::movement::source_server_position(player),
        last_advanced_at_ms: now_ms,
        speed,
        presentation_replan: None,
    };
    let plan = S2cMsg::ActorMotionPlan {
        plan: xlqy3_shared::models::ActorMotionPlan {
            movement_id,
            actor_id: crate::world::player_entity_id(&player.name),
            map_id: player.map.clone(),
            server_started_at_ms: now_ms,
            from: xlqy3_shared::models::MovePoint {
                x: player.x,
                y: player.y,
            },
            waypoints: path
                .waypoints
                .into_iter()
                .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                .collect(),
            speed,
            direction,
            mounted: player.is_mounted(),
            source: xlqy3_shared::models::MotionPlanSource::Assistant,
            run_id: *run_id,
            assistant_runtime_revision: *revision,
            requested_destination: Some(xlqy3_shared::models::MovePoint {
                x: destination.0,
                y: destination.1,
            }),
        },
    };
    Ok((execution, plan))
}

#[cfg(test)]
pub(crate) fn plan_roam_navigation_with_occupancy(
    player: &xlqy3_shared::models::PlayerState,
    world: &mut crate::world::World,
    intent: &Intent,
    movement_id: u64,
    now_ms: u64,
    occupancy: &crate::passability::SourceNpcOccupancy,
) -> Result<(NavigationExecution, S2cMsg), &'static str> {
    let destination = sample_roam_navigation_destination(player, world, intent)?;
    build_roam_navigation_with_passability(
        player,
        &world.data.passability,
        intent,
        movement_id,
        now_ms,
        destination,
        occupancy,
    )
}

#[cfg(test)]
pub fn advance_navigation(
    execution: &mut NavigationExecution,
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    now_ms: u64,
) -> NavigationAdvance {
    advance_navigation_with_occupancy(
        execution,
        player,
        world,
        now_ms,
        &crate::passability::SourceNpcOccupancy::default(),
    )
}

pub(crate) fn advance_navigation_visible(
    execution: &mut NavigationExecution,
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    visibility: &crate::world::SessionVisibility,
    now_ms: u64,
) -> NavigationAdvance {
    let occupancy = source_visible_npc_occupancy(player, world, visibility);
    advance_navigation_with_occupancy(execution, player, world, now_ms, &occupancy)
}

fn accept_assistant_waypoint_checkpoint(
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    frame_ms: u64,
    last_accepted_checkpoint: (u16, u16),
) -> bool {
    // Production sessions initialize this window on connection. Direct
    // navigation tests without a session only exercise the path cursor.
    if player.move_window_started.is_none()
        || !player.move_running
        || !matches!(
            player.entity_state,
            xlqy3_shared::models::EntityState::Run | xlqy3_shared::models::EntityState::MountedRun
        )
    {
        return true;
    }
    // A delayed Assistant tick can simulate several 40 ms OnRun frames at
    // once. Check each reached waypoint in its own source timer interval,
    // rather than assigning every packet to the tick's final interval.
    let clock_now = world.simulation_clock.now();
    let clock_ms = world.simulation_clock.unix_time_ms();
    let frame_at = clock_now
        .checked_sub(Duration::from_millis(clock_ms.saturating_sub(frame_ms)))
        .unwrap_or(clock_now);
    crate::movement::refresh_checkpoint_window(player, frame_at);
    // Web actor coordinates track every rendered source frame. RecvSpcPos
    // compares the waypoint with the server's *last accepted* position, not
    // with the actor's already-rendered waypoint (which would give delta 0).
    match crate::movement::source_checkpoint_decision_from(
        player,
        last_accepted_checkpoint,
        player.x,
        player.y,
    ) {
        crate::movement::SourceCheckpointDecision::Accepted => {
            let distance = crate::movement::checkpoint_distance(
                last_accepted_checkpoint,
                (player.x, player.y),
            );
            crate::movement::record_checkpoint(player, distance);
            true
        }
        crate::movement::SourceCheckpointDecision::RollbackTooFar
        | crate::movement::SourceCheckpointDecision::RollbackTooFast => {
            crate::movement::rollback_to_run_start(player);
            false
        }
        crate::movement::SourceCheckpointDecision::Ignored => false,
    }
}

fn advance_navigation_with_occupancy(
    execution: &mut NavigationExecution,
    player: &mut xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
    now_ms: u64,
    occupancy: &crate::passability::SourceNpcOccupancy,
) -> NavigationAdvance {
    if player.map != execution.map_id {
        return NavigationAdvance::MapChanged;
    }
    let (mut target_x, mut target_y) = if let Some(destination) = execution.fixed_destination {
        destination
    } else {
        let Some(position) = world.maps.get(&player.map).and_then(|map| {
            map.find_npc(&execution.target_entity_id)
                .map(|target| (target.x, target.y))
                .or_else(|| {
                    map.floor_items
                        .iter()
                        .find(|item| item.id == execution.target_entity_id)
                        .map(|item| (item.x, item.y))
                })
        }) else {
            return NavigationAdvance::TargetLost;
        };
        position
    };
    // A DoRun received during NPC_RUN does not end the old route merely
    // because its previous endpoint is reached. OnRun first consumes the
    // deferred destination at the next non-terminal waypoint.
    let at_current_waypoint =
        execution.waypoints.get(execution.waypoint_index) == Some(&(player.x, player.y));
    if !at_current_waypoint
        && execution.pending_destination.is_none()
        && navigation_in_range(execution, player.x, player.y, target_x, target_y)
    {
        return NavigationAdvance::Reached;
    }

    // KmNpc::OnRun reads m_Speed on every source frame. A retained assistant
    // path may outlive a speed effect or equipment change, so its start speed
    // is not a movement authority after planning.
    execution.speed = u16::from(crate::movement::authoritative_speed(player));
    let elapsed_ms = now_ms.saturating_sub(execution.last_advanced_at_ms);
    let frames = (elapsed_ms / 40).min(25);
    if frames == 0 {
        return NavigationAdvance::Progress;
    }
    let batch_started_at_ms = execution.last_advanced_at_ms;
    execution.last_advanced_at_ms = execution
        .last_advanced_at_ms
        .saturating_add(frames.saturating_mul(40));
    let x_step = execution.speed.saturating_mul(2);
    let y_step = execution.speed;
    for frame in 0..frames {
        let mut consumed_nonterminal_node = false;
        let mut replanned_this_frame = false;
        let Some(&(mut waypoint_x, mut waypoint_y)) =
            execution.waypoints.get(execution.waypoint_index)
        else {
            // KmNpc::OnRun ends a completed path with DoStand. A moving target
            // or adjusted source endpoint is not evidence of an obstacle.
            return if execution.waypoints.last() == Some(&(player.x, player.y)) {
                NavigationAdvance::RouteFinished
            } else {
                NavigationAdvance::Blocked
            };
        };
        // KmNpc::OnRun checks the live destination cell before advancing a
        // frame. A standing actor can enter a previously planned waypoint.
        if (!player.is_mounted() && occupancy.contains_point(waypoint_x, waypoint_y))
            || !world.data.passability.is_passable(
                &player.map,
                waypoint_x,
                waypoint_y,
                player.is_mounted(),
            )
        {
            return NavigationAdvance::Blocked;
        }
        if (player.x, player.y) == (waypoint_x, waypoint_y) {
            let frame_ms =
                batch_started_at_ms.saturating_add(frame.saturating_add(1).saturating_mul(40));
            if !accept_assistant_waypoint_checkpoint(
                player,
                world,
                frame_ms,
                execution.last_accepted_checkpoint,
            ) {
                return NavigationAdvance::CheckpointRejected;
            }
            execution.last_accepted_checkpoint = (player.x, player.y);
            if execution.pending_destination.is_none()
                && navigation_in_range(execution, player.x, player.y, target_x, target_y)
            {
                return NavigationAdvance::Reached;
            }
            execution.waypoint_index = execution.waypoint_index.saturating_add(1);
            if execution.waypoint_index == execution.waypoints.len() {
                return NavigationAdvance::RouteFinished;
            }
            // OnRun checks a newly selected terminal node before FindPath,
            // even for mounted actors. A nonterminal node is checked at the
            // beginning of the next source frame, not before this frame's step.
            if execution.waypoint_index + 1 == execution.waypoints.len() {
                let (terminal_x, terminal_y) = execution.waypoints[execution.waypoint_index];
                if occupancy.contains_point(terminal_x, terminal_y)
                    || !world.data.passability.is_passable(
                        &player.map,
                        terminal_x,
                        terminal_y,
                        false,
                    )
                {
                    return NavigationAdvance::Blocked;
                }
            }
            if let Some(destination) = execution.pending_destination.take() {
                let Some(path) = world.data.passability.find_source_path_with_occupancy(
                    &player.map,
                    player.x,
                    player.y,
                    destination.0,
                    destination.1,
                    player.is_mounted(),
                    occupancy,
                ) else {
                    return NavigationAdvance::Blocked;
                };
                if path.waypoints.is_empty() {
                    return NavigationAdvance::Blocked;
                }
                execution.route_destination = destination;
                if execution.fixed_destination.is_some() {
                    execution.fixed_destination = Some(path.effective_end);
                    (target_x, target_y) = path.effective_end;
                }
                execution.waypoints = path.waypoints;
                execution.waypoint_index = 0;
                let direction = crate::movement::source_direction_from_vector(
                    i32::from(execution.waypoints[0].0) - i32::from(player.x),
                    i32::from(execution.waypoints[0].1) - i32::from(player.y),
                );
                execution.presentation_replan = Some(NavigationReplan {
                    from: (player.x, player.y),
                    server_started_at_ms: batch_started_at_ms
                        .saturating_add(frame.saturating_mul(40)),
                    direction,
                    waypoints: execution.waypoints.clone(),
                });
                replanned_this_frame = true;
            }
            // KmNpc::OnRun consumes the node (and any deferred FindPath),
            // then moves toward the new node in this same source frame.
            // Continuing the frame loop here adds an idle 40 ms per node.
            (waypoint_x, waypoint_y) = execution.waypoints[execution.waypoint_index];
            // A fresh FindPath already validated a route from this origin,
            // which may be off-centre. Only the retained old-path boundary
            // needs the delayed nonterminal obstacle check below.
            consumed_nonterminal_node =
                !replanned_this_frame && execution.waypoint_index + 1 < execution.waypoints.len();
        }
        player.move_direction = crate::movement::source_direction_from_vector(
            i32::from(waypoint_x) - i32::from(player.x),
            i32::from(waypoint_y) - i32::from(player.y),
        );
        let next_x = approach(player.x, waypoint_x, x_step);
        let next_y = approach(player.y, waypoint_y, y_step);
        // Like KmNpc::OnRun, this cursor is server-authored. Keep the next
        // waypoint in the collision check so a legal diagonal vertex or an
        // off-centre departure is not rejected as an unrelated wall crossing.
        let step_passable = if consumed_nonterminal_node {
            // Source checks the newly selected nonterminal waypoint on the
            // NEXT frame. This partial step must still follow a validated
            // adjacent source node and stay in passable actual cells.
            let (cell_w, cell_h) = (
                crate::passability::CELL_WIDTH,
                crate::passability::CELL_HEIGHT,
            );
            player.x % cell_w == cell_w / 2
                && player.y % cell_h == cell_h / 2
                && waypoint_x % cell_w == cell_w / 2
                && waypoint_y % cell_h == cell_h / 2
                && (player.x / cell_w).abs_diff(waypoint_x / cell_w) <= 1
                && (player.y / cell_h).abs_diff(waypoint_y / cell_h) <= 1
                && world.data.passability.is_segment_passable(
                    &player.map,
                    player.x,
                    player.y,
                    next_x,
                    next_y,
                    player.is_mounted(),
                )
        } else {
            world.data.passability.is_source_route_step_passable(
                &player.map,
                (player.x, player.y),
                (next_x, next_y),
                (waypoint_x, waypoint_y),
                player.is_mounted(),
            )
        };
        if !step_passable {
            return NavigationAdvance::Blocked;
        }
        player.x = next_x;
        player.y = next_y;
        player.move_running = true;
        player.move_run_dest = Some((waypoint_x, waypoint_y));
        player.entity_state = if player.is_mounted() {
            xlqy3_shared::models::EntityState::MountedRun
        } else {
            xlqy3_shared::models::EntityState::Run
        };
        if execution.pending_destination.is_none()
            && (player.x, player.y) != (waypoint_x, waypoint_y)
            && navigation_in_range(execution, player.x, player.y, target_x, target_y)
        {
            return NavigationAdvance::Reached;
        }
    }
    NavigationAdvance::Progress
}

fn navigation_in_range(execution: &NavigationExecution, x: u16, y: u16, tx: u16, ty: u16) -> bool {
    if let Some(distance) = execution.desired_distance {
        source_distance_in_range(x, y, tx, ty, distance)
    } else {
        within_rect(
            x,
            y,
            tx,
            ty,
            execution.desired_range_x,
            execution.desired_range_y,
        )
    }
}

fn approach(current: u16, target: u16, step: u16) -> u16 {
    if current < target {
        current.saturating_add(step).min(target)
    } else {
        current.saturating_sub(step).max(target)
    }
}

pub fn motion_stopped(
    execution: &NavigationExecution,
    player: &xlqy3_shared::models::PlayerState,
    now_ms: u64,
    reason: xlqy3_shared::models::MotionStopReason,
) -> S2cMsg {
    S2cMsg::ActorMotionStopped {
        movement_id: execution.movement_id,
        actor_id: crate::world::player_entity_id(&player.name),
        map_id: execution.map_id.clone(),
        server_time_ms: now_ms,
        position: xlqy3_shared::models::MovePoint {
            x: player.x,
            y: player.y,
        },
        direction: player.move_direction,
        reason,
    }
}

/// Replace the owner's immutable interpolation plan when source OnRun finally
/// consumes a destination deferred by DoRun. The authoritative route already
/// changed; this only projects that exact boundary to the browser.
pub fn motion_replanned(
    execution: &mut NavigationExecution,
    player: &xlqy3_shared::models::PlayerState,
    movement_id: u64,
) -> Option<[S2cMsg; 2]> {
    let replan = execution.presentation_replan.take()?;
    let old_movement_id = execution.movement_id;
    execution.movement_id = movement_id;
    execution.reaffirm_seq = 0;
    let actor_id = crate::world::player_entity_id(&player.name);
    let position = xlqy3_shared::models::MovePoint {
        x: replan.from.0,
        y: replan.from.1,
    };
    Some([
        S2cMsg::ActorMotionStopped {
            movement_id: old_movement_id,
            actor_id: actor_id.clone(),
            map_id: execution.map_id.clone(),
            server_time_ms: replan.server_started_at_ms,
            position: position.clone(),
            direction: replan.direction,
            reason: xlqy3_shared::models::MotionStopReason::Replanned,
        },
        S2cMsg::ActorMotionPlan {
            plan: xlqy3_shared::models::ActorMotionPlan {
                movement_id,
                actor_id,
                map_id: execution.map_id.clone(),
                server_started_at_ms: replan.server_started_at_ms,
                from: position,
                waypoints: replan
                    .waypoints
                    .into_iter()
                    .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                    .collect(),
                speed: execution.speed,
                direction: replan.direction,
                mounted: player.is_mounted(),
                source: xlqy3_shared::models::MotionPlanSource::Assistant,
                run_id: execution.run_id,
                assistant_runtime_revision: execution.runtime_revision,
                requested_destination: Some(xlqy3_shared::models::MovePoint {
                    x: execution.route_destination.0,
                    y: execution.route_destination.1,
                }),
            },
        },
    ])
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

fn control_result(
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

fn phase_to_model(phase: Phase) -> AssistantRuntimePhase {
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

fn statistics_to_model(statistics: &Statistics) -> AssistantStatistics {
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

fn within_rect(
    player_x: u16,
    player_y: u16,
    target_x: u16,
    target_y: u16,
    range_x: u16,
    range_y: u16,
) -> bool {
    player_x.abs_diff(target_x) <= range_x && player_y.abs_diff(target_y) <= range_y
}

fn source_resource_in_range(player_x: u16, player_y: u16, target_x: u16, target_y: u16) -> bool {
    let dx = i64::from(target_x) - i64::from(player_x);
    let dy = i64::from(target_y) - i64::from(player_y);
    dx * dx + 4 * dy * dy < 101 * 101
}

const fn source_resource_attempt_limit(activity: ActivityKind) -> Option<u8> {
    match activity {
        ActivityKind::Gather => Some(5),
        ActivityKind::Mine => Some(6),
        ActivityKind::Skin => Some(1),
        ActivityKind::Pickup | ActivityKind::Combat => None,
    }
}

fn elliptical_distance_sq(player: &PlayerObservation, target: &TargetObservation) -> u64 {
    let dx = u64::from(player.x.abs_diff(target.x));
    let dy = u64::from(player.y.abs_diff(target.y));
    dx.saturating_mul(dx)
        .saturating_add(4_u64.saturating_mul(dy.saturating_mul(dy)))
}

fn source_escape_allows_attack(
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

const fn activity_rank(activity: ActivityKind) -> u8 {
    match activity {
        ActivityKind::Pickup => 0,
        ActivityKind::Skin => 1,
        ActivityKind::Gather => 2,
        ActivityKind::Mine => 3,
        ActivityKind::Combat => 4,
    }
}

fn percent(current: i32, maximum: i32) -> u8 {
    if maximum <= 0 {
        return 0;
    }
    ((i64::from(current.clamp(0, maximum)) * 100) / i64::from(maximum)) as u8
}

#[cfg(test)]
mod tests {
    mod source_filters {
        include!("assistant/filters/runtime_tests.rs");
    }
    mod source_target_eligibility {
        include!("assistant/source_target_eligibility_tests.rs");
    }
    mod source_navigation {
        include!("assistant/source_navigation_tests.rs");
    }
    mod source_live_occupancy {
        include!("assistant/source_live_occupancy_tests.rs");
    }
    mod source_companions {
        include!("assistant/source_companion_tests.rs");
    }
    mod source_quick_keys {
        include!("assistant/source_quick_key_tests.rs");
    }
    mod source_slots {
        include!("assistant/source_slots_tests.rs");
    }
    mod source_timing {
        include!("assistant/source_timing_tests.rs");
    }
    mod source_decision {
        include!("assistant/source_decision_tests.rs");
    }
    mod source_restart_cache {
        include!("assistant/source_restart_cache_tests.rs");
    }
    mod source_exchange_cache {
        include!("assistant/source_exchange_cache_tests.rs");
    }
    mod source_combat_preparation {
        include!("assistant/source_combat_preparation_tests.rs");
    }
    mod source_unavailable_attack {
        include!("assistant/source_unavailable_attack_tests.rs");
    }
    mod combat_progress {
        include!("assistant/combat_progress_tests.rs");
    }
    mod source_support {
        include!("assistant/source_support_tests.rs");
    }
    mod source_resource_competition {
        include!("assistant/source_resource_competition_tests.rs");
    }
    mod source_resource_attempts {
        include!("assistant/source_resource_attempt_tests.rs");
    }
    mod source_pickup {
        include!("assistant/source_pickup_tests.rs");
    }
    mod source_pickup_navigation {
        include!("assistant/source_pickup_navigation_tests.rs");
    }
    mod source_statistics {
        include!("assistant/source_statistics_tests.rs");
    }
    mod empty_config {
        include!("assistant/empty_config_tests.rs");
    }
    mod source_capture {
        include!("assistant/source_capture_tests.rs");
    }
    use super::*;

    pub(super) fn player() -> PlayerObservation {
        PlayerObservation {
            experience: 0,
            numen: 0,
            occupied_bag_slots: 0,
            package_to_open: None,
            efficiency: Default::default(),
            random_charm: None,
            protection: Default::default(),
            capture: Default::default(),
            has_living_companions: false,
            basic_attack_target: String::new(),
            quick_skill_ids: [
                "fire",
                "learned-server-skill",
                "aoe-fire",
                "fire-shield",
                "",
                "",
                "shield",
                "",
                "",
                "",
            ]
            .map(str::to_owned),
            entity_id: "player".into(),
            map_id: "武夷山".into(),
            x: 1_000,
            y: 1_000,
            dead: false,
            mounted: false,
            cast_prepared: true,
            casting_or_gathering: false,
            pending_resource_target_presence: None,
            exclusive_activity: false,
            life: 1_000,
            life_max: 1_000,
            mana: 1_000,
            mana_max: 1_000,
            thew: 1_000,
            thew_max: 1_000,
            active_buffs: Vec::new(),
        }
    }

    fn target(id: &str, name: &str, capability: TargetCapability, x: u16) -> TargetObservation {
        TargetObservation {
            entity_id: id.into(),
            template_id: format!("template-{id}"),
            display_name: name.into(),
            capability,
            level: 20,
            monster_grade: 1,
            boss_kind: 0,
            targets_player: false,
            source_attack_eligible: true,
            x,
            y: 1_000,
            source_dead: capability == TargetCapability::SkinnableCorpse,
            life: if capability == TargetCapability::SkinnableCorpse {
                0
            } else {
                100
            },
            life_max: 100,
            team_damage: 0,
        }
    }

    fn activity(kind: ActivityKind) -> ActivityConfig {
        ActivityConfig {
            kind,
            enabled: true,
            filter: TargetFilter::default(),
        }
    }

    fn config(activities: Vec<ActivityConfig>) -> Config {
        Config {
            activities,
            attack_skills: vec![SkillSlot {
                disabled: false,
                quick_slot: Some(0),
                min_interval_ms: 0,
                min_nearby_targets: 1,
                target_life_below_percent: 100,
                actor_life_above_percent: 0,
                actor_mana_above_percent: 0,
                actor_thew_above_percent: 0,
                boss_only: false,
                require_buff_absent: String::new(),
            }],
            support_skills: Vec::new(),
        }
    }

    fn skill(id: &str, range: u16) -> SkillObservation {
        SkillObservation {
            skill_id: id.into(),
            active_castable: true,
            offensive: true,
            requires_enemy_target: false,
            ready: true,
            resources_available: true,
            target_range_x: range,
            target_range_y: range,
            aoe_range_x: range,
            aoe_range_y: range,
        }
    }

    fn running(config: Config) -> Runtime {
        let mut runtime = Runtime::default();
        runtime.start(7, 0, config).unwrap();
        runtime
    }

    #[test]
    fn death_suspension_reason_survives_the_following_snapshot() {
        // Arrange
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let mut dead_player = player();
        dead_player.dead = true;

        // Act
        let intents = runtime.tick(1, &dead_player, &[], &[]);
        let projected = snapshot(&runtime, &AssistantProfile::default());

        // Assert
        assert!(matches!(
            intents.as_slice(),
            [Intent::StateChanged {
                phase: Phase::Suspended,
                reason: Some(StopReason::Dead),
                ..
            }]
        ));
        assert!(matches!(
            projected,
            S2cMsg::AssistantSnapshot {
                phase: AssistantRuntimePhase::Suspended,
                reason: AssistantRuntimeStopReason::Dead,
                ..
            }
        ));
    }

    #[test]
    fn leaving_death_suspension_clears_the_snapshot_reason() {
        // Arrange
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let mut actor = player();
        actor.dead = true;
        runtime.tick(1, &actor, &[], &[]);
        actor.dead = false;

        // Act
        runtime.tick(1_000, &actor, &[], &[]);
        let projected = snapshot(&runtime, &AssistantProfile::default());

        // Assert
        assert!(matches!(
            projected,
            S2cMsg::AssistantSnapshot {
                reason: AssistantRuntimeStopReason::None,
                ..
            }
        ));
        assert_ne!(runtime.phase, Phase::Suspended);
    }

    #[test]
    fn exact_name_filter_does_not_accept_substrings() {
        let mut combat = activity(ActivityKind::Combat);
        combat.filter.include_exact_names = vec!["强盗".into()];
        let mut runtime = running(config(vec![combat]));
        let targets = [target(
            "bandit",
            "武夷山强盗",
            TargetCapability::Enemy,
            1_010,
        )];
        assert!(matches!(
            runtime
                .tick(1, &player(), &targets, &[skill("fire", 100)])
                .as_slice(),
            [Intent::NavigateToRoam { .. }]
        ));
        assert!(runtime.target.is_none());
    }

    #[test]
    fn roaming_is_fallback_and_any_enabled_activity_can_interrupt_it() {
        let mut runtime = running(config(vec![
            activity(ActivityKind::Combat),
            activity(ActivityKind::Gather),
        ]));
        let roam = runtime.tick(1, &player(), &[], &[skill("fire", 100)]);
        let roam_id = match roam.as_slice() {
            [Intent::NavigateToRoam { navigation_id, .. }] => *navigation_id,
            other => panic!("expected roam, got {other:?}"),
        };
        let herb = target("herb", "初级药草", TargetCapability::GatherNode, 1_200);
        assert!(runtime
            .tick(2, &player(), &[herb.clone()], &[skill("fire", 100)])
            .is_empty());
        let intents = runtime.tick(1_000, &player(), &[herb], &[skill("fire", 100)]);
        assert!(matches!(
            intents.as_slice(),
            [
                Intent::CancelNavigation { navigation_id, .. },
                Intent::NavigateToEntity {
                    activity: ActivityKind::Gather,
                    ..
                }
            ] if *navigation_id == roam_id
        ));
    }

    #[test]
    fn random_move_reissues_pending_dorun_each_admitted_callback() {
        // Arrange: source RandomMove retains m_RandomX/Y while NPC_RUN, but
        // still calls DoRun on every normal Assistant callback.
        let mut runtime = running(config(vec![]));
        let first = runtime.tick(1, &player(), &[], &[]);
        let navigation_id = match first.as_slice() {
            [Intent::NavigateToRoam { navigation_id, .. }] => *navigation_id,
            other => panic!("expected initial roam, got {other:?}"),
        };
        let run_id = runtime.run_id;

        // Act
        let repeated = runtime.tick(1_000, &player(), &[], &[]);

        // Assert: the session can defer the remembered destination without
        // starting a second route or replacing the correlated navigation ID.
        assert!(matches!(
            repeated.as_slice(),
            [Intent::NavigateToRoam {
                run_id: repeated_run_id,
                navigation_id: repeated_id,
                allow_auto_mount,
                ..
            }] if *repeated_run_id == run_id && *repeated_id == navigation_id && *allow_auto_mount
        ));
        assert_eq!(runtime.pending_navigation_id, Some(navigation_id));
    }

    #[test]
    fn targetless_callback_does_not_reissue_an_unowned_pending_navigation_as_roam() {
        // Arrange: a target can disappear from the visible list while its
        // earlier entity navigation is still pending. It is not RandomMove.
        let mut runtime = running(config(vec![]));
        runtime.pending_navigation_id = Some(37);
        let run_id = runtime.run_id;

        // Act
        let intents = runtime.tick(1, &player(), &[], &[]);

        // Assert
        assert!(intents.is_empty());
        assert_eq!(runtime.pending_navigation_id, Some(37));
        assert_eq!(runtime.run_id, run_id);
    }

    #[test]
    fn fixed_scheduler_selects_gather_before_farther_combat() {
        let mut runtime = running(config(vec![
            activity(ActivityKind::Combat),
            activity(ActivityKind::Gather),
        ]));
        let targets = [
            target("enemy", "强盗", TargetCapability::Enemy, 1_015),
            target("herb", "初级药草", TargetCapability::GatherNode, 1_010),
        ];
        let intents = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
        assert!(matches!(
            intents.as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "herb"
        ));
    }

    #[test]
    fn fixed_scheduler_selects_pickup_before_every_world_activity() {
        let mut runtime = running(config(vec![
            activity(ActivityKind::Combat),
            activity(ActivityKind::Mine),
            activity(ActivityKind::Gather),
            activity(ActivityKind::Skin),
            activity(ActivityKind::Pickup),
        ]));
        let targets = [
            target("enemy", "强盗", TargetCapability::Enemy, 1_005),
            target("herb", "药草", TargetCapability::GatherNode, 1_006),
            target("drop", "铜钱", TargetCapability::PickupItem, 1_010),
        ];
        assert!(matches!(
            runtime.tick(1, &player(), &targets, &[skill("fire", 100)]).as_slice(),
            [Intent::PickupItem { drop_id, .. }] if drop_id == "drop"
        ));
    }

    #[test]
    fn support_slots_run_before_attack_slots_and_skip_existing_buff() {
        let buff_slot = SkillSlot {
            disabled: false,
            quick_slot: Some(3),
            min_interval_ms: 0,
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: "火盾".into(),
        };
        let mut configured = config(vec![activity(ActivityKind::Combat)]);
        configured.support_skills.push(buff_slot);
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let mut buff = skill("fire-shield", 100);
        buff.offensive = false;
        let skills = [buff, skill("fire", 100)];

        let mut runtime = running(configured.clone());
        assert!(matches!(
            runtime.tick(1, &player(), &targets, &skills).as_slice(),
            [Intent::UseSkill { skill_id, .. }] if skill_id == "fire-shield"
        ));

        let mut actor = player();
        actor.active_buffs.push("火盾".into());
        let mut runtime = running(configured);
        assert!(matches!(
            runtime.tick(1, &actor, &targets, &skills).as_slice(),
            [Intent::UseSkill { skill_id, .. }] if skill_id == "fire"
        ));
    }

    #[test]
    fn each_resource_activity_has_a_distinct_typed_target() {
        for (activity_kind, capability) in [
            (ActivityKind::Gather, TargetCapability::GatherNode),
            (ActivityKind::Mine, TargetCapability::MineNode),
            (ActivityKind::Skin, TargetCapability::SkinnableCorpse),
        ] {
            let mut runtime = running(config(vec![activity(activity_kind)]));
            let targets = [target("node", "目标", capability, 1_010)];
            let intents = runtime.tick(1, &player(), &targets, &[]);
            assert!(matches!(
                intents.as_slice(),
                [Intent::ResourceAction { activity, .. }] if *activity == activity_kind
            ));
        }
    }

    #[test]
    fn resource_actions_share_the_authoritative_source_ellipse() {
        let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
        let at_axis_boundary = target("node", "初级药草", TargetCapability::GatherNode, 1_100);
        assert!(matches!(
            runtime
                .tick(1, &player(), &[at_axis_boundary], &[])
                .as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Gather,
                ..
            }]
        ));

        let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
        let outside = target("node", "初级药草", TargetCapability::GatherNode, 1_101);
        assert!(matches!(
            runtime.tick(1, &player(), &[outside], &[]).as_slice(),
            [Intent::NavigateToEntity {
                activity: ActivityKind::Gather,
                desired_range_x: 71,
                desired_range_y: 35,
                ..
            }]
        ));

        assert!(source_resource_in_range(1_000, 1_000, 1_071, 1_035));
        assert!(!source_resource_in_range(1_000, 1_000, 1_101, 1_000));
    }

    #[test]
    fn rejected_resource_action_returns_to_pursuit_not_skill_selection() {
        let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
        let node = target("node", "初级药草", TargetCapability::GatherNode, 1_010);
        let action_id = match runtime.tick(1, &player(), &[node], &[]).as_slice() {
            [Intent::ResourceAction { action_id, .. }] => *action_id,
            other => panic!("expected resource action, got {other:?}"),
        };
        runtime.action_resolved(action_id, false, false, 2);
        assert_eq!(runtime.phase, Phase::Pursuing);
    }

    #[test]
    fn empty_filter_accepts_every_target_and_explicit_exclusions_win() {
        let mut combat = activity(ActivityKind::Combat);
        combat.filter.exclude_template_ids = vec!["template-blocked".into()];
        combat.filter.excluded_monster_grades = vec![5];
        combat.filter.boss_policy = BossPolicy::ExcludeBosses;
        let mut runtime = running(config(vec![combat]));
        let blocked = target("blocked", "任意名称", TargetCapability::Enemy, 1_010);
        let mut gold = target("gold", "金怪", TargetCapability::Enemy, 1_015);
        gold.monster_grade = 5;
        let mut boss = target("boss", "首领", TargetCapability::Enemy, 1_018);
        boss.boss_kind = 2;
        let valid = target("valid", "未配置名称", TargetCapability::Enemy, 1_020);
        let intents = runtime.tick(
            1,
            &player(),
            &[blocked, gold, boss, valid],
            &[skill("fire", 100)],
        );
        assert!(matches!(
            intents.as_slice(),
            [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "valid"
        ));
    }

    #[test]
    fn target_preference_beats_distance_within_one_activity() {
        let mut combat = activity(ActivityKind::Combat);
        combat.filter.preferences = vec![TargetPreference {
            exact_name: "优先怪".into(),
            priority: 1,
            ..Default::default()
        }];
        let mut runtime = running(config(vec![combat]));
        let near = target("near", "普通怪", TargetCapability::Enemy, 1_005);
        let preferred = target("preferred", "优先怪", TargetCapability::Enemy, 1_050);
        let intents = runtime.tick(1, &player(), &[near, preferred], &[skill("fire", 100)]);
        assert!(matches!(
            intents.as_slice(),
            [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "preferred"
        ));
    }

    #[test]
    fn only_bosses_policy_does_not_treat_gold_monsters_as_bosses() {
        let mut combat = activity(ActivityKind::Combat);
        combat.filter.boss_policy = BossPolicy::OnlyBosses;
        let mut runtime = running(config(vec![combat]));
        let mut gold = target("gold", "金怪", TargetCapability::Enemy, 1_005);
        gold.monster_grade = 5;
        gold.boss_kind = 1;
        let mut boss = target("boss", "真正首领", TargetCapability::Enemy, 1_010);
        boss.monster_grade = 1;
        boss.boss_kind = 2;
        let intents = runtime.tick(1, &player(), &[gold, boss], &[skill("fire", 100)]);
        assert!(matches!(
            intents.as_slice(),
            [Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "boss"
        ));
    }

    #[test]
    fn source_combat_has_no_city_zone_filter() {
        // Arrange: Assistant.cpp::IsNpcCanBeAttack checks action, state,
        // escape classes and obstacles, but never applies IsInCity to targets.
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map_with_city(
            "杭州城",
            16,
            32,
            vec![0; 16 * 32],
            [[320, 128], [128, 320], [320, 512], [512, 320]],
        );
        let mut world = crate::world::World::new(
            std::collections::HashMap::from([(
                "enemy".into(),
                xlqy3_shared::models::NpcTemplate {
                    template_id: "enemy".into(),
                    name: "城内敌人".into(),
                    entity_kind: xlqy3_shared::models::EntityKind::Enemy,
                    interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
                    life_max: 100,
                    ..Default::default()
                },
            )]),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.spawn_map("杭州城", &[("enemy".into(), 1, 320, 320)]);
        let player = xlqy3_shared::models::PlayerState {
            name: "测试者".into(),
            map: "杭州城".into(),
            x: 300,
            y: 320,
            ..Default::default()
        };

        // Act
        let observed = observe_world(&player, &world);

        // Assert
        assert!(world
            .data
            .passability
            .source_city_contains(&player.map, 320, 320));
        assert_eq!(observed.targets.len(), 1);
        assert_eq!(observed.targets[0].display_name, "城内敌人");
        assert_eq!(observed.targets[0].capability, TargetCapability::Enemy);
    }

    #[test]
    fn combat_skill_selection_resolves_the_configured_quickbar_key() {
        let mut configured = config(vec![activity(ActivityKind::Combat)]);
        configured.attack_skills[0].quick_slot = Some(1);
        let mut runtime = running(configured);
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let intents = runtime.tick(
            1,
            &player(),
            &targets,
            &[SkillObservation {
                skill_id: "learned-server-skill".into(),
                active_castable: true,
                offensive: true,
                requires_enemy_target: false,
                ready: true,
                resources_available: true,
                target_range_x: 100,
                target_range_y: 100,
                aoe_range_x: 100,
                aoe_range_y: 100,
            }],
        );
        assert!(matches!(
            intents.as_slice(),
            [Intent::UseSkill { skill_id, .. }] if skill_id == "learned-server-skill"
        ));
    }

    #[test]
    fn target_lease_stays_sticky_when_a_nearer_target_appears() {
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let first = target("first", "强盗", TargetCapability::Enemy, 1_050);
        runtime.tick(1, &player(), &[first.clone()], &[skill("fire", 100)]);
        runtime.pending_action_id = None;
        runtime.phase = Phase::SelectingSkill;
        let nearer = target("nearer", "强盗", TargetCapability::Enemy, 1_005);
        runtime.tick(1_000, &player(), &[first, nearer], &[skill("fire", 100)]);
        assert_eq!(runtime.target.as_ref().unwrap().entity_id, "first");
    }

    #[test]
    fn distant_target_reuses_one_navigation_identity_until_correlated_response() {
        // Arrange
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_500)];
        // Act
        let first = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
        let navigation_id = match first.as_slice() {
            [Intent::NavigateToEntity { navigation_id, .. }] => *navigation_id,
            other => panic!("expected navigation, got {other:?}"),
        };
        let repeated = runtime.tick(1_000, &player(), &targets, &[skill("fire", 100)]);
        // Assert: Assistant.cpp calls DoRun again, but NPC_RUN only updates
        // m_Dest and therefore retains the same correlated navigation ID.
        assert!(matches!(
            repeated.as_slice(),
            [Intent::NavigateToEntity {
                navigation_id: repeated_id,
                ..
            }] if *repeated_id == navigation_id
        ));
        runtime.navigation_reached(navigation_id.saturating_add(1));
        assert_eq!(runtime.pending_navigation_id, Some(navigation_id));
        runtime.navigation_reached(navigation_id);
        assert_eq!(runtime.pending_navigation_id, None);
    }

    #[test]
    fn manual_override_invalidates_run_before_cancelling_navigation() {
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_500)];
        runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
        let previous_revision = runtime.revision;
        let intents = runtime.manual_override();
        assert_eq!(runtime.phase, Phase::Idle);
        assert!(runtime.revision > previous_revision);
        assert!(matches!(
            intents.as_slice(),
            [
                Intent::CancelNavigation { .. },
                Intent::StateChanged {
                    phase: Phase::Idle,
                    reason: Some(StopReason::ManualOverride),
                    ..
                }
            ]
        ));
    }

    #[test]
    fn stale_action_result_cannot_advance_current_attempt() {
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let intents = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
        let action_id = match intents.as_slice() {
            [Intent::UseSkill { action_id, .. }] => *action_id,
            other => panic!("expected skill, got {other:?}"),
        };
        runtime.action_resolved(action_id.saturating_add(1), true, true, 2);
        assert_eq!(runtime.pending_action_id, Some(action_id));
        runtime.action_resolved(action_id, true, true, 2);
        assert_eq!(runtime.phase, Phase::Recovering);
    }

    #[test]
    fn invalid_config_fails_closed() {
        // Arrange: duplicate activity entries remain malformed, unlike an empty
        // configuration which the original assistant explicitly permits.
        let mut runtime = Runtime::default();
        let malformed = config(vec![
            activity(ActivityKind::Combat),
            activity(ActivityKind::Combat),
        ]);
        // Act
        let result = runtime.start(1, 0, malformed);
        // Assert
        assert_eq!(
            result,
            Err(StartError::InvalidConfig(ConfigError::DuplicateActivity(
                ActivityKind::Combat
            )))
        );
        assert_eq!(runtime.phase, Phase::Idle);
    }

    #[test]
    fn configured_attack_slot_applies_resource_life_buff_boss_and_nearby_conditions() {
        let mut runtime = running(Config {
            activities: vec![activity(ActivityKind::Combat)],
            attack_skills: vec![SkillSlot {
                disabled: false,
                quick_slot: Some(2),
                min_interval_ms: 3_000,
                min_nearby_targets: 2,
                target_life_below_percent: 80,
                actor_life_above_percent: 50,
                actor_mana_above_percent: 20,
                actor_thew_above_percent: 10,
                boss_only: true,
                require_buff_absent: "烈火诀".into(),
            }],
            support_skills: Vec::new(),
        });
        let mut boss = target("boss", "Boss", TargetCapability::Enemy, 1_010);
        boss.boss_kind = 1;
        boss.life = 70;
        let nearby = target("add", "小怪", TargetCapability::Enemy, 1_020);
        let targets = [boss, nearby];
        let mut actor = player();
        actor.mana = 100;
        let no_mana = runtime.tick(1, &actor, &targets, &[skill("aoe-fire", 100)]);
        assert!(matches!(
            no_mana.as_slice(),
            [Intent::NavigateToEntity {
                desired_range_x: 0,
                desired_range_y: 0,
                ..
            }]
        ));

        actor.mana = 500;
        let cast = runtime.tick(1_000, &actor, &targets, &[skill("aoe-fire", 100)]);
        assert!(matches!(
            cast.as_slice(),
            [Intent::CancelNavigation { .. }, Intent::UseSkill { skill_id, .. }]
                if skill_id == "aoe-fire"
        ));
    }

    fn stored_combat_config() -> StoredAssistantConfig {
        StoredAssistantConfig {
            chat: Default::default(),
            medicine: Default::default(),
            meditation: Default::default(),
            escape: Default::default(),
            auto_mount: false,
            auto_team: false,
            auto_repair: false,
            auto_identify: false,
            auto_open_package: false,
            efficiency: Default::default(),
            show_life: true,
            auto_capture: false,
            activities: vec![xlqy3_shared::models::StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Combat,
                enabled: true,
                filter: xlqy3_shared::models::StoredAssistantTargetFilter::default(),
            }],
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
        }
    }

    #[test]
    fn typed_control_handler_updates_starts_and_stops_with_separate_revisions() {
        let mut profile = AssistantProfile::default();
        let mut runtime = Runtime::default();
        let mut next_run_id = 0;
        let config = stored_combat_config();

        let updated = handle_control_command(
            &C2sMsg::AssistantUpdateConfig {
                client_request_id: 10,
                run_id: 0,
                expected_runtime_revision: 0,
                expected_config_revision: 0,
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                config: config.clone(),
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            100,
        )
        .expect("assistant command");
        assert_eq!(profile.config_revision, 1);
        assert_eq!(profile.config, config);
        assert_eq!(runtime.revision, 0);
        assert!(matches!(
            updated.as_slice(),
            [
                S2cMsg::AssistantControlResult {
                    kind: AssistantControlResultKind::Accepted,
                    config_revision: 1,
                    runtime_revision: 0,
                    ..
                },
                S2cMsg::AssistantConfigChanged {
                    config_revision: 1,
                    ..
                }
            ]
        ));

        let started = handle_control_command(
            &C2sMsg::AssistantStart {
                client_request_id: 11,
                expected_runtime_revision: 0,
                expected_config_revision: 1,
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            200,
        )
        .expect("assistant command");
        assert_eq!(runtime.run_id, 1);
        assert_eq!(runtime.revision, 1);
        assert_eq!(runtime.started_at_server_ms, 200);
        assert!(runtime.run_checkbox_checked);
        assert!(matches!(
            started.last(),
            Some(S2cMsg::AssistantStateChanged {
                phase: AssistantRuntimePhase::Searching,
                runtime_revision: 1,
                config_revision: 1,
                ..
            })
        ));

        let stopped = handle_control_command(
            &C2sMsg::AssistantStop {
                client_request_id: 12,
                run_id: 1,
                expected_runtime_revision: 1,
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            300,
        )
        .expect("assistant command");
        assert_eq!(runtime.phase, Phase::Idle);
        assert_eq!(runtime.revision, 2);
        assert!(!runtime.run_checkbox_checked);
        assert!(matches!(
            stopped.last(),
            Some(S2cMsg::AssistantStateChanged {
                reason: AssistantRuntimeStopReason::UserRequested,
                runtime_revision: 2,
                ..
            })
        ));
    }

    #[test]
    fn checking_run_during_idle_origin_exchange_switches_the_same_run_to_normal() {
        // Arrange: Button5Click starts emSwapItem while the source RunCheck is
        // unchecked. It owns an active run and an already advancing clock.
        let mut profile = AssistantProfile {
            config_revision: 1,
            config: stored_combat_config(),
            ..AssistantProfile::default()
        };
        let mut runtime = Runtime::default();
        let mut next_run_id = 1;
        runtime.main_loop_clock.advance(0);
        runtime.main_loop_clock.advance(1_000);
        runtime.statistics.running_ms = 1_000;
        runtime.enter_exchange(1, 1_000);
        let exchange_revision = runtime.revision;
        let source_timer = runtime.debug_main_loop_phase();

        // Act: RunCheckClick invokes Run(), changing emSwapItem to emNormal.
        let response = handle_control_command(
            &C2sMsg::AssistantStart {
                client_request_id: 47,
                expected_runtime_revision: exchange_revision,
                expected_config_revision: profile.config_revision,
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            2_000,
        )
        .expect("assistant command");

        // Assert: this is a CAS-protected mode transition, never Stop+Start.
        assert!(matches!(
            response.as_slice(),
            [
                S2cMsg::AssistantControlResult {
                    kind: AssistantControlResultKind::Accepted,
                    run_id: 1,
                    ..
                },
                S2cMsg::AssistantStateChanged {
                    phase: AssistantRuntimePhase::Searching,
                    run_id: 1,
                    ..
                }
            ]
        ));
        assert_eq!(runtime.run_id, 1);
        assert_eq!(runtime.started_at_server_ms, 1_000);
        assert_eq!(runtime.revision, exchange_revision + 1);
        assert!(runtime.run_checkbox_checked);
        assert_eq!(runtime.debug_main_loop_phase(), source_timer);
        assert_eq!(runtime.statistics.running_ms, 1_000);
        assert_eq!(next_run_id, 1);
    }

    #[test]
    fn stale_run_click_during_exchange_cannot_change_mode_or_clock() {
        // Arrange
        let mut profile = AssistantProfile {
            config_revision: 1,
            config: stored_combat_config(),
            ..AssistantProfile::default()
        };
        let mut runtime = Runtime::default();
        let mut next_run_id = 3;
        runtime.enter_exchange(3, 1_000);
        let exchange_revision = runtime.revision;

        // Act
        let response = handle_control_command(
            &C2sMsg::AssistantStart {
                client_request_id: 48,
                expected_runtime_revision: exchange_revision - 1,
                expected_config_revision: profile.config_revision,
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            2_000,
        )
        .expect("assistant command");

        // Assert
        assert!(matches!(
            response.as_slice(),
            [S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            }]
        ));
        assert_eq!(runtime.phase, Phase::Exchanging);
        assert_eq!(runtime.run_id, 3);
        assert_eq!(runtime.revision, exchange_revision);
        assert_eq!(runtime.started_at_server_ms, 1_000);
        assert!(!runtime.run_checkbox_checked);
        assert_eq!(next_run_id, 3);
    }

    #[test]
    fn unchecking_after_normal_origin_exchange_completion_clears_source_checkbox() {
        // Arrange: Button6/OnSwapItem stops m_Running but leaves RunCheck as it
        // was. A checked normal-origin exchange therefore ends idle+checked.
        let mut profile = AssistantProfile {
            config_revision: 1,
            config: stored_combat_config(),
            ..AssistantProfile::default()
        };
        let mut runtime = Runtime::default();
        runtime
            .start_at(7, 0, Config::try_from(&profile.config).unwrap(), 1_000)
            .unwrap();
        runtime.enter_exchange(7, 1_500);
        assert!(runtime.finish_exchange());
        assert_eq!(runtime.phase, Phase::Idle);
        assert!(runtime.run_checkbox_checked);
        let revision = runtime.revision;
        let mut next_run_id = 7;

        // Act: the user unchecks the still-checked source RunCheck.
        let response = handle_control_command(
            &C2sMsg::AssistantStop {
                client_request_id: 49,
                run_id: 7,
                expected_runtime_revision: revision,
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            2_000,
        )
        .expect("assistant command");

        // Assert
        assert!(matches!(
            response.as_slice(),
            [
                S2cMsg::AssistantControlResult {
                    kind: AssistantControlResultKind::Accepted,
                    run_id: 7,
                    ..
                },
                S2cMsg::AssistantStateChanged {
                    phase: AssistantRuntimePhase::Idle,
                    run_checkbox_checked: false,
                    ..
                }
            ]
        ));
        assert_eq!(runtime.run_id, 7);
        assert_eq!(runtime.revision, revision + 1);
        assert_eq!(runtime.started_at_server_ms, 1_000);
        assert_eq!(next_run_id, 7);
    }

    #[test]
    fn stale_config_update_fails_closed_without_mutating_profile_or_runtime() {
        let mut profile = AssistantProfile {
            config_revision: 5,
            config: stored_combat_config(),
            ..AssistantProfile::default()
        };
        let before = profile.clone();
        let mut runtime = Runtime::default();
        let mut next_run_id = 9;
        let response = handle_control_command(
            &C2sMsg::AssistantUpdateConfig {
                client_request_id: 20,
                run_id: 0,
                expected_runtime_revision: 0,
                expected_config_revision: 4,
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                config: stored_combat_config(),
            },
            &mut profile,
            &mut runtime,
            &mut next_run_id,
            400,
        )
        .expect("assistant command");
        assert_eq!(profile, before);
        assert_eq!(runtime.revision, 0);
        assert_eq!(next_run_id, 9);
        assert!(matches!(
            response.as_slice(),
            [S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            }]
        ));
    }

    fn assert_command_preserves_active_assistant(command: C2sMsg) {
        // Arrange: a running Assistant with a stable run/revision, as the
        // source's `m_Running` remains set across ordinary gameplay input.
        let profile = AssistantProfile {
            config_revision: 1,
            config: stored_combat_config(),
            ..AssistantProfile::default()
        };
        let mut runtime = Runtime::default();
        runtime
            .start_at(7, 0, Config::try_from(&profile.config).unwrap(), 100)
            .unwrap();
        let before = (runtime.phase, runtime.run_id, runtime.revision);

        // Act: mirror the session's pre-dispatch manual-override branch.
        if is_manual_override_command(&command) {
            let _ = manual_override(&mut runtime, &profile, 500);
        }

        // Assert: neither an accepted input nor a rejected input may revoke
        // the source Assistant's run before command validation/execution.
        assert_eq!(
            (runtime.phase, runtime.run_id, runtime.revision),
            before,
            "{command:?} revoked a running Assistant"
        );
    }

    #[test]
    fn source_manual_attack_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::Attack {
            target_id: "monster/test".into(),
        });
    }

    #[test]
    fn rejected_manual_attack_does_not_stop_the_assistant_before_validation() {
        assert_command_preserves_active_assistant(C2sMsg::Attack {
            target_id: String::new(),
        });
    }

    #[test]
    fn source_manual_skill_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::UseSkill {
            skill_id: "skill/test".into(),
            skill_name: "测试技能".into(),
            target_type: 0,
            target_id: String::new(),
            target_x: 100,
            target_y: 100,
            client_action_id: 1,
        });
    }

    #[test]
    fn rejected_manual_skill_does_not_stop_the_assistant_before_validation() {
        assert_command_preserves_active_assistant(C2sMsg::UseSkill {
            skill_id: String::new(),
            skill_name: String::new(),
            target_type: 0,
            target_id: String::new(),
            target_x: 0,
            target_y: 0,
            client_action_id: 0,
        });
    }

    #[test]
    fn source_manual_item_use_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::UseItem {
            container: xlqy3_shared::models::ItemContainer::Bag,
            slot: 1,
        });
    }

    #[test]
    fn rejected_manual_item_use_does_not_stop_the_assistant_before_validation() {
        assert_command_preserves_active_assistant(C2sMsg::UseItem {
            container: xlqy3_shared::models::ItemContainer::Unspecified,
            slot: u8::MAX,
        });
    }

    #[test]
    fn source_manual_sit_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::Sit);
    }

    #[test]
    fn source_manual_mount_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::SetMount { mounted: true });
    }

    #[test]
    fn source_revival_command_does_not_stop_a_running_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::Revive { method: 0 });
    }

    #[test]
    fn source_npc_dialogue_response_does_not_stop_the_assistant() {
        assert_command_preserves_active_assistant(C2sMsg::DialogueResponse {
            interaction_id: "interaction/test".into(),
            node_id: "node/test".into(),
            kind: xlqy3_shared::models::DialogueResponseKind::Choose,
            choice_id: "choice/test".into(),
            input_value: String::new(),
        });
    }

    #[test]
    fn automatic_screen_fade_ack_is_not_a_manual_assistant_stop() {
        assert_command_preserves_active_assistant(C2sMsg::ScreenFadeComplete {
            interaction_id: "interaction/test".into(),
            fade_id: "fade/test".into(),
        });
    }

    #[test]
    fn unpaired_web_command_is_not_claimed_as_a_source_manual_stop() {
        assert_command_preserves_active_assistant(C2sMsg::SortBag);
    }

    #[test]
    fn source_ground_movement_packets_do_not_override_an_active_assistant() {
        // Arrange
        let movement = [
            C2sMsg::Run {
                x: 10,
                y: 20,
                dest_x: 30,
                dest_y: 40,
                speed: 4,
            },
            C2sMsg::Move {
                dest_x: 20,
                dest_y: 20,
            },
            C2sMsg::Stand {
                x: 20,
                y: 20,
                direction: 6,
                appearance_action: 0,
                contact_name: String::new(),
            },
        ];

        // Act / Assert
        for packet in movement {
            assert!(!is_manual_override_command(&packet), "{packet:?}");
        }
    }

    #[test]
    fn unsupported_duel_command_does_not_stop_the_assistant() {
        // Arrange
        let command = C2sMsg::Duel {
            target: "另一个玩家".into(),
        };

        // Act
        let takeover = is_manual_override_command(&command);

        // Assert
        assert!(!takeover);
    }
}
