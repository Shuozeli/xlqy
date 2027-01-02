use super::{BossKind, EntityInteraction, ItemContainer, ItemSlot, MonsterGrade};
use serde::{Deserialize, Serialize};
use std::time::Instant;

// ── Skill entry ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEntry {
    /// Stable selected-source catalogue path (for example `儒家/电系/015`).
    ///
    /// Saves written before schema v6 contain only `name`; the authoritative
    /// session boundary resolves that legacy alias before the character is
    /// admitted. Runtime code must use this identity for template lookup and
    /// retain `name` only for display and exact-name task-script semantics.
    #[serde(default)]
    pub skill_id: String,
    pub name: String,
    pub level: u8,
    /// Source life-skill proficiency (`KsSkill::m_Exp`).
    #[serde(default)]
    pub exp: i32,
    /// Remaining source server cooldown in seconds (`KsSkill::m_Timer`).
    pub cooldown_ticks: u16,
}

/// Connection-local source crafting timer and selected operation.
#[derive(Debug, Clone, Default)]
pub struct PendingCraft {
    pub discard_guard: u64,
    pub action: u8,
    pub recipe: String,
    pub ticks_remaining: u8,
    pub quantity_remaining: u8,
}

/// Connection-local four-second `准备使用` state for task/object names that
/// contain `符`. The Windows client cannot act during this delay; retaining the
/// exact selected instance lets the authoritative web server reject a moved or
/// replaced slot instead of applying a script to a different item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingItemUse {
    pub container: ItemContainer,
    pub slot: u16,
    pub expected_item: ItemSlot,
    pub script_file: String,
    pub ticks_remaining: u8,
}

/// Connection-local selected Windows mining/gathering readiness. Reconnecting,
/// moving, standing, dying, or starting another action cancels this intent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingResourceAction {
    /// Distinguishes live ACT_ITEM treasure from dead-enemy peeling.
    pub treasure: bool,
    pub interaction: EntityInteraction,
    pub npc_id: String,
    pub map_id: String,
    pub resource_name: String,
    pub skill_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub ticks_remaining: u8,
}

/// Connection-local Windows `NPC_MAGIC` preparation.
///
/// The selected server saves a skill's cooldown but not `m_ReadyTimer`, cast
/// target, or destination. A reconnect therefore cancels this record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillCast {
    pub skill_id: String,
    pub client_action_id: u64,
    pub learned_level: u8,
    pub target_type: u8,
    pub target_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub map_id: String,
    pub actor_x: u16,
    pub actor_y: u16,
    pub direction: u8,
    pub geometry_seed: u64,
    pub ready_at: Instant,
}

/// Connection-local actor frames after a skill has already released its effects.
/// Not a pending cast: these frames must never spend resources or release twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillReleaseTail {
    pub map_id: String,
    pub ends_at: Instant,
}

/// Server-owned projectile/area impact released by a completed cast.
///
/// Unlike preparation, movement after release does not cancel a flying magic
/// object. The originating map and position remain fixed while a tracking
/// target is revalidated at impact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillImpact {
    /// Server-generated identity shared by every magic object from one cast.
    pub cast_token: u64,
    pub skill_id: String,
    pub client_action_id: u64,
    pub learned_level: u8,
    pub target_type: u8,
    pub target_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub map_id: String,
    pub actor_x: u16,
    pub actor_y: u16,
    pub direction: u8,
    pub geometry_seed: u64,
    /// Source object index inside the selected movement pattern.
    pub geometry_phase: u16,
    /// One-based 25 Hz activation after this object's construction delay.
    pub geometry_step: u16,
    /// Inclusive/exclusive source `CheckObst` distance multipliers.
    pub projectile_begin: u16,
    pub projectile_end: u16,
    /// `KmObj::m_Timer` retained if this activation changes to MAGIC_BLOW.
    pub timer_carry: u8,
    /// The final scheduled check for this source object.
    pub completes_object: bool,
    pub impact_at: Instant,
}

/// Connection-local object lifecycle shared by every object from one cast.
///
/// The `RecvNpcBeMagic` hit allowances (`m_Check[3]`, `m_Check[4]`,
/// `m_Check[6]`) are character-wide and live on `PlayerState`; this record
/// only tracks the released objects. The browser cannot create or replenish
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillImpactBudget {
    pub cast_token: u64,
    pub remaining_impacts: u16,
    /// Projectile objects stop after their first target or obstacle. Retain
    /// that server-owned retirement across later queued frame checks.
    pub retired_objects: std::collections::HashSet<u16>,
}

/// Source-compatible transient skill/effect storage.
///
/// The selected server keeps 31 numeric `m_Effect` slots and 23
/// `m_StateEffect` slots.  Active skill lifetimes (`KsSkill::m_LastTimer`) are
/// connection/runtime state and are not written by `KsSkill::Save`, so this
/// complete structure is deliberately skipped by `PlayerState` persistence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum StatusEffectKind {
    SelfSkill = 1,
    ReceivedSkill = 2,
    System = 3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveStatusEffect {
    pub kind: StatusEffectKind,
    pub effect_id: String,
    pub level: u8,
    pub remaining_seconds: i32,
    /// `KmSkill::DrawUseHint` lines shown while the cursor rests on the icon.
    #[serde(default)]
    pub hint: Vec<String>,
}

/// Owner-visible `m_StateEffect` countdowns carried by `NM_SPC_STATEEFFECT`
/// (`Effect[EFFECT_SPEEDTIME]`, `[EFFECT_FIXUP]`, `[EFFECT_FAINT]`,
/// `[EFFECT_HIDE]`, `[EFFECT_FIND_HIDE]`, `[EFFECT_IMMUNITY]`), in whole
/// source seconds. Zero means inactive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlTimers {
    pub speed_seconds: i32,
    pub fixup_seconds: i32,
    pub faint_seconds: i32,
    #[serde(default)]
    pub hide_seconds: i32,
    #[serde(default)]
    pub find_hide_seconds: i32,
    #[serde(default)]
    pub immunity_seconds: i32,
    /// What `speed_seconds` counts: `-1` 减速, `1` 加速, `0` nothing.
    #[serde(default)]
    pub speed_change: i8,
}

/// Client-only `m_BeSkillList` identity retained by the authoritative
/// recipient session. The shared numeric slots still own combat semantics;
/// this record preserves only the source icon/level/countdown presentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedSkillStatus {
    pub level: u8,
    pub remaining_seconds: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeEffects {
    pub values: [i32; 31],
    pub timers: [i32; 23],
    pub active_skills: std::collections::HashMap<String, i32>,
    /// `KmUseSkillList::AddTail` order for locally activated skill icons.
    pub active_skill_order: Vec<String>,
    /// `KmMenu::m_BeSkillList` entries keyed by stable skill identity.
    pub received_skills: std::collections::HashMap<String, ReceivedSkillStatus>,
    /// First-receipt `AddTail` order; refreshing an existing skill does not
    /// move it in the selected client.
    pub received_skill_order: Vec<String>,
    /// Source `KsSpc::m_Timer`, shared by item/shop/team requests, scripted
    /// reward throttles, and question deadlines. The global one-second player
    /// timer decrements it, and reconnect creates it afresh.
    pub item_use_cooldown: i32,
    /// Source `m_TotalAdd[0..2]` / `m_SecondAdd[0..2]` food recovery state.
    pub food_total: [i32; 3],
    pub food_per_second: [i32; 3],
    /// Pet-food recovery is retained until PET-003 supplies a live pet target.
    pub pet_food_total: i32,
    pub pet_food_per_second: i32,
    /// Seconds during which no new 减速 / 定身 can land after one ended.
    pub slow_immunity: i32,
    pub root_immunity: i32,
}

impl Default for RuntimeEffects {
    fn default() -> Self {
        Self {
            values: [0; 31],
            timers: [0; 23],
            active_skills: std::collections::HashMap::new(),
            active_skill_order: Vec::new(),
            received_skills: std::collections::HashMap::new(),
            received_skill_order: Vec::new(),
            item_use_cooldown: 0,
            food_total: [0; 3],
            food_per_second: [0; 3],
            pet_food_total: 0,
            pet_food_per_second: 0,
            slow_immunity: 0,
            root_immunity: 0,
        }
    }
}

// ── Player state (authoritative server copy) ──────────────────────────────────

/// Selected Windows `m_QuickSkill` geometry: one row of ten F1–F10 slots.
pub const QUICK_SKILL_SLOTS: usize = 10;

pub const ASSISTANT_CONFIG_SCHEMA_VERSION: u32 = 13;
pub use crate::assistant_statistics::{AssistantNamedCount, StoredAssistantStatistics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredAssistantActivityKind {
    #[default]
    Pickup,
    Skin,
    Gather,
    Mine,
    Combat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredAssistantBossPolicy {
    #[default]
    Any,
    ExcludeBosses,
    OnlyBosses,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantTargetPreference {
    pub template_id: String,
    pub exact_name: String,
    pub monster_grade: MonsterGrade,
    pub boss_kind: BossKind,
    pub priority: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantTargetFilter {
    #[serde(default)]
    pub name_filter_enabled: Option<bool>,
    pub include_template_ids: Vec<String>,
    pub exclude_template_ids: Vec<String>,
    pub include_exact_names: Vec<String>,
    pub exclude_exact_names: Vec<String>,
    pub excluded_monster_grades: Vec<MonsterGrade>,
    pub boss_policy: StoredAssistantBossPolicy,
    pub preferences: Vec<StoredAssistantTargetPreference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantActivityConfig {
    pub kind: StoredAssistantActivityKind,
    pub enabled: bool,
    pub filter: StoredAssistantTargetFilter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantSkillCondition {
    pub min_nearby_targets: u16,
    pub target_life_below_percent: u8,
    pub actor_life_above_percent: u8,
    pub actor_mana_above_percent: u8,
    pub actor_thew_above_percent: u8,
    pub boss_only: bool,
    pub require_buff_absent: String,
}

impl Default for StoredAssistantSkillCondition {
    fn default() -> Self {
        Self {
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantSkillSlot {
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub quick_slot: Option<u8>,
    // Legacy identity is preserved for explicit reassignment, never guessed.
    pub skill_id: String,
    pub min_interval_ms: u32,
    pub condition: StoredAssistantSkillCondition,
}

impl Default for StoredAssistantSkillSlot {
    fn default() -> Self {
        Self {
            disabled: false,
            quick_slot: None,
            skill_id: String::new(),
            min_interval_ms: 0,
            condition: StoredAssistantSkillCondition::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantConfig {
    pub activities: Vec<StoredAssistantActivityConfig>,
    pub attack_skills: Vec<StoredAssistantSkillSlot>,
    pub support_skills: Vec<StoredAssistantSkillSlot>,
    #[serde(default)]
    pub medicine: crate::assistant_medicine::Config,
    #[serde(default)]
    pub meditation: crate::assistant_meditation::Config,
    #[serde(default)]
    pub escape: crate::assistant_escape::Config,
    #[serde(default)]
    pub auto_mount: bool,
    #[serde(default)]
    pub chat: crate::assistant_chat::Config,
    #[serde(default)]
    pub auto_team: bool,
    #[serde(default)]
    pub auto_repair: bool,
    /// Has no effect: nothing is unidentified in 3.0. Clients up to 3.0.1
    /// wait for the settings they saved to come back unchanged, so it is kept
    /// for them.
    #[serde(default)]
    pub auto_identify: bool,
    #[serde(default)]
    pub auto_open_package: bool,
    #[serde(default)]
    pub efficiency: StoredAssistantEfficiencyConfig,
    /// Original CheckBox15 / `[基本设置]生命显示`, applied to
    /// `GpOption->m_DrawLifeNum`. Introduced in schema v12; v1..=11 saves
    /// never stored it and always displayed life numbers, so a missing key
    /// keeps that observed ON behavior.
    #[serde(default = "default_show_life")]
    pub show_life: bool,
    /// Remake-only 自动捕捉 (schema v13; the original 仙侣助手 has no pet
    /// capture). When on, a 自动打怪 target that 捕捉宠物 can catch is cast
    /// on with the learned catch skill instead of being attacked. v1..=12
    /// saves never stored it, so a missing key means OFF.
    #[serde(default)]
    pub auto_capture: bool,
    /// Remake-only 自动开宝箱. When on, the assistant approaches and opens any
    /// live keyed field chest for which the player carries an unexpired key.
    #[serde(default)]
    pub auto_open_treasure: bool,
}

fn default_show_life() -> bool {
    true
}

impl Default for StoredAssistantConfig {
    fn default() -> Self {
        Self {
            activities: Vec::new(),
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
            medicine: Default::default(),
            meditation: Default::default(),
            escape: Default::default(),
            auto_mount: false,
            chat: Default::default(),
            auto_team: false,
            auto_repair: false,
            auto_identify: false,
            auto_open_package: false,
            efficiency: Default::default(),
            show_life: default_show_life(),
            auto_capture: false,
            auto_open_treasure: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredAssistantEfficiencyConfig {
    pub enabled: bool,
    pub interval_seconds: i32,
}

impl Default for StoredAssistantEfficiencyConfig {
    fn default() -> Self {
        Self {
            // Do not silently enable a newly introduced running behavior.
            enabled: false,
            interval_seconds: 60,
        }
    }
}

/// Durable, server-owned assistant profile. Runtime phase, target leases,
/// pending actions, and deadlines intentionally live outside this structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantProfile {
    pub schema_version: u32,
    pub config_revision: u64,
    pub config: StoredAssistantConfig,
    /// Missing only in legacy saves; an explicitly versioned malformed record
    /// is rejected by the durable reader rather than silently reset.
    #[serde(default)]
    pub statistics: StoredAssistantStatistics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantRuntimePhase {
    #[default]
    Idle,
    Searching,
    Pursuing,
    Dismounting,
    SelectingSkill,
    AwaitingAction,
    PreparingCast,
    Recovering,
    Suspended,
    Stopping,
    Meditating,
    Escaping,
    Exchanging,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantRuntimeStopReason {
    #[default]
    None,
    UserRequested,
    ManualOverride,
    Dead,
    MapChanged,
    ExclusiveActivity,
    NoControllerPresent,
    NoUsableSkill,
    ProtocolDesync,
    ServerRestart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantControlResultKind {
    #[default]
    Accepted,
    StaleRevision,
    AlreadyRunning,
    NotRunning,
    InvalidConfig,
    CapabilityDenied,
    StaleRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantExchangeKind {
    #[default]
    ImmortalDew,
    DemonSoul,
    TrialStone,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantAmount {
    pub stable_id: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantStatistics {
    pub sequence: u64,
    pub running_ms: u64,
    pub combat_ms: u64,
    pub suspended_ms: u64,
    pub kills: u64,
    pub deaths: u64,
    pub experience: i64,
    pub currencies: Vec<AssistantAmount>,
    pub items_gained: Vec<AssistantAmount>,
    pub items_consumed: Vec<AssistantAmount>,
    pub numen: i64,
    pub pickup_attempts: u64,
    pub gather_attempts: u64,
    pub mining_attempts: u64,
    pub skinning_attempts: u64,
    pub named_items: Vec<AssistantNamedCount>,
    pub named_kills: Vec<AssistantNamedCount>,
    pub named_uses: Vec<AssistantNamedCount>,
}

impl Default for AssistantProfile {
    fn default() -> Self {
        Self {
            schema_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config_revision: 0,
            config: StoredAssistantConfig::default(),
            statistics: StoredAssistantStatistics::default(),
        }
    }
}

/// Connection-local authority carried across removal of an Assistant route.
/// The Windows server retains its last accepted Pos after Stand, even when
/// the client presents a partly advanced frame to nearby players.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedRouteCheckpoint {
    pub map_id: String,
    pub presented_position: (u16, u16),
    pub accepted_position: (u16, u16),
}

/// How far a player may still run before the server refuses a position:
/// distance saved up in real time and spent by every accepted step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RunAllowance {
    /// Map cells left at `at`.
    pub cells: f32,
    /// `None` before the first step of a connection.
    pub at: Option<Instant>,
}

/// See [`PlayerState::unfinished_run`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfinishedRun {
    /// The run of the server that has it.
    pub server: u64,
    /// The kind of its instance.
    pub kind: String,
    pub fee: u64,
}

/// What two characters agree to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouplePurpose {
    Couple,
    Wedding,
    /// 拜师.
    Apprentice,
    /// 出师.
    Release,
}

/// One was asked about `with`, and since `agreed` has said yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoupleConsent {
    pub with: String,
    pub purpose: CouplePurpose,
    pub asked: Instant,
    pub agreed: Option<Instant>,
}

