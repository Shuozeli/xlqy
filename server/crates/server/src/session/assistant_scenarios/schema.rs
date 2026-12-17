//! Strict scenario declaration. Every struct rejects unknown fields so a typo
//! in a fixture fails the test instead of silently weakening it.
#![cfg(test)]

use serde::Deserialize;
use xlqy3_shared::{
    assistant_escape, assistant_medicine, assistant_meditation,
    models::{AssistantRuntimePhase, AssistantRuntimeStopReason},
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scenario {
    pub description: String,
    /// Original C++ lines (GameClient/Src/Assistant.cpp) that define the
    /// expected behaviour. Required: a scenario without a source is a guess.
    pub source: Vec<String>,
    pub world: WorldRef,
    #[serde(default)]
    pub assistant: AssistantSettings,
    #[serde(default)]
    pub state: StateOverrides,
    pub run: RunSpec,
    pub expect: Vec<Expectation>,
}

/// Exactly one of `fixture` (a file under test-world/tests/fixtures),
/// `inline` (a complete TestWorld) or `fresh` (a character made by the real
/// CreateChar onboarding) must be present.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WorldRef {
    #[serde(default)]
    pub fixture: Option<String>,
    #[serde(default)]
    pub inline: Option<xlqy3_test_world::TestWorld>,
    #[serde(default)]
    pub fresh: Option<FreshCharacter>,
    /// Character id (not display name) that runs the assistant; the display
    /// name of a `fresh` character.
    pub character: String,
}

/// A brand-new character: source constructor, newcomer script, starter
/// pack swap and default F1–F10 bar, exactly as
/// `create_authenticated_character`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::session) struct FreshCharacter {
    /// `释家`, `儒家` or `道家`.
    pub profession: String,
    #[serde(default)]
    pub female: bool,
    /// A new character is a level-1 白名 whose gated skills (most of the
    /// default bar) are held at rank 0 and cannot be cast. A scenario that
    /// needs a casting bar sets this to raise the new character to this
    /// level as a 三转 and learn, at rank 1, every held skill whose rank-one
    /// gate it then meets.
    #[serde(default)]
    pub trained_to_level: Option<u8>,
    /// Then use a 转职丹 through its real script (`释家`, `儒家`, `道家`).
    #[serde(default)]
    pub change_class_to: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct AssistantSettings {
    pub combat: Option<ActivitySettings>,
    pub gather: Option<ActivitySettings>,
    pub mine: Option<ActivitySettings>,
    pub skin: Option<ActivitySettings>,
    pub pickup: Option<ActivitySettings>,
    pub attack_skills: Vec<SkillSlotSettings>,
    pub support_skills: Vec<SkillSlotSettings>,
    pub medicine: Option<assistant_medicine::Config>,
    pub meditation: Option<assistant_meditation::Config>,
    pub escape: Option<assistant_escape::Config>,
    /// 效率保护: seconds without movement or valid action until a
    /// 随机传送符 is used; absent switches it off.
    pub efficiency_seconds: Option<i32>,
    pub auto_open_package: bool,
    pub auto_mount: bool,
    /// Remake-only 自动捕捉 (config schema v13).
    pub auto_capture: bool,
    /// Start with the character's own stored config (a new character's
    /// first-open defaults) instead of these form settings, which must then
    /// all be left out.
    pub character_defaults: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ActivitySettings {
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// Source `[打怪过滤]`/`[采集过滤]`/... whitelist (`基本设置` filter
    /// checkbox on when non-empty). Names must exist in the catalogues.
    #[serde(default)]
    pub only_names: Vec<String>,
    /// Web-only advanced fields. The validator rejects them for runnable
    /// configs; scenarios use them only to pin that rejection.
    #[serde(default)]
    pub exclude_names: Vec<String>,
    #[serde(default)]
    pub boss_policy: BossPolicySetting,
}

const fn enabled() -> bool {
    true
}

#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum BossPolicySetting {
    #[default]
    Any,
    ExcludeBosses,
    OnlyBosses,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SkillSlotSettings {
    /// F1..F10 quick-skill row index (0-based), as the source `攻击技能N`.
    pub quick_slot: u8,
    #[serde(default)]
    pub interval_ms: u32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct StateOverrides {
    pub location: Option<Location>,
    /// How the character ended up without an attack skill in the assistant.
    pub no_attack: Option<NoAttack>,
    pub life_percent: Option<u8>,
    pub mana_percent: Option<u8>,
    pub thew_percent: Option<u8>,
    /// Items added to free bag slots after admission.
    pub bag: Vec<BagItem>,
    /// Fill this many additional free bag slots with one item each
    /// (source `m_CarryItem.GetCount()` counts entries, not quantities).
    pub fill_bag: Option<FillBag>,
    /// Real catalogue NPCs (monsters and resource nodes) placed on the map.
    pub npcs: Vec<NpcSpec>,
    pub ground_items: Vec<GroundItem>,
    /// Other characters from the same world, admitted as real sessions.
    pub other_players: Vec<OtherPlayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum NoAttack {
    /// The player took every skill off the F1–F10 bar.
    EmptyBar,
    /// The same, but five seconds into the run.
    EmptyBarWhileRunning,
    /// The player switched every 攻击技能 row off.
    RowsOff,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Location {
    pub map: String,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BagItem {
    pub item: String,
    #[serde(default = "one")]
    pub quantity: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FillBag {
    pub item: String,
    /// Exact number of free slots to fill; absent fills every free slot.
    #[serde(default)]
    pub slots: Option<u16>,
}

const fn one() -> u16 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NpcSpec {
    /// Scenario-local handle used by expectations; defaults to `name`.
    #[serde(default)]
    pub label: Option<String>,
    /// Exact catalogue display name (must be unique, or give `template_id`).
    pub name: String,
    #[serde(default)]
    pub template_id: Option<String>,
    pub x: u16,
    pub y: u16,
    #[serde(default)]
    pub life_percent: Option<u8>,
    /// Source `KmNpc::m_Object == GpSpc`: the NPC has already chosen this
    /// player as its target (an attacker).
    #[serde(default)]
    pub targets_player: bool,
    /// The NPC already fights this other character (display name).
    #[serde(default)]
    pub targets_other_player: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GroundItem {
    #[serde(default)]
    pub label: Option<String>,
    pub item: String,
    #[serde(default = "one")]
    pub quantity: u16,
    pub x: u16,
    pub y: u16,
    /// Loot protected for another player (source drop ownership).
    #[serde(default)]
    pub owner: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OtherPlayer {
    pub character: String,
    pub x: u16,
    pub y: u16,
    #[serde(default)]
    pub commands: Vec<TimedCommand>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimedCommand {
    pub at_ms: u64,
    /// NPC label: send the ordinary C2s ResourceAction for this node.
    pub resource_action: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RunSpec {
    pub duration_ms: u64,
    /// Scheduler resolution; must divide the 40 ms world frame and the
    /// 100 ms assistant poll.
    #[serde(default = "default_step")]
    pub step_ms: u64,
    /// Press 运行 after saving the settings. `false` saves them only; the
    /// source MainLoop still runs AutoEatItem while m_Running is off.
    #[serde(default = "start")]
    pub start: bool,
}

const fn start() -> bool {
    true
}

const fn default_step() -> u64 {
    20
}

#[derive(Debug, Deserialize)]
#[serde(tag = "expect", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Expectation {
    /// AssistantStart is refused with this control reason.
    StartRejected { reason: String },
    /// The first decision intent (roam, chase, skill, resource, pickup,
    /// open-package, counterattack stand) matches.
    FirstIntent {
        intent: IntentKind,
        #[serde(default)]
        target: Option<String>,
    },
    /// Matches after the previous ordered expectation's match.
    Eventually {
        event: EventPattern,
        /// Earliest simulated time (inclusive) the match may happen at.
        #[serde(default)]
        after_ms: Option<u64>,
        #[serde(default)]
        within_ms: Option<u64>,
    },
    /// Never matches anywhere in the trace.
    Never { event: EventPattern },
    /// Number of matches over the whole trace.
    Count {
        event: EventPattern,
        #[serde(default)]
        at_least: Option<usize>,
        #[serde(default)]
        at_most: Option<usize>,
    },
    /// Checks the state at the end of the run.
    Final {
        #[serde(default)]
        phase: Option<PhaseName>,
        #[serde(default)]
        item: Option<String>,
        #[serde(default)]
        item_at_least: Option<u32>,
        #[serde(default)]
        item_at_most: Option<u32>,
        /// Life gained between the post-override start and the end of the
        /// run (potion amounts; docs/potion-scaling-design.md).
        #[serde(default)]
        life_gain_at_least: Option<i32>,
        #[serde(default)]
        life_gain_at_most: Option<i32>,
        #[serde(default)]
        mana_gain_at_least: Option<i32>,
        #[serde(default)]
        mana_gain_at_most: Option<i32>,
        /// Skills behind the switched-on attack rows, in order, read back
        /// from the saved character.
        #[serde(default)]
        saved_attacks: Option<Vec<String>>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum EventPattern {
    Intent {
        intent: IntentKind,
        #[serde(default)]
        target: Option<String>,
        /// Substring of the rendered intent detail (e.g. a protection command).
        #[serde(default)]
        detail: Option<String>,
    },
    ItemGained {
        #[serde(default)]
        item: Option<String>,
    },
    ItemConsumed {
        item: String,
    },
    NpcDied {
        npc: String,
    },
    ResourceFinished {
        #[serde(default)]
        npc: Option<String>,
    },
    ActionRejected {
        #[serde(default)]
        reason: Option<String>,
    },
    Phase {
        phase: PhaseName,
    },
    Stopped {
        reason: StopName,
    },
    Chat {
        contains: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum IntentKind {
    NavigateToEntity,
    NavigateToRoam,
    UseSkill,
    ResourceAction,
    PickupItem,
    OpenPackage,
    BasicAttack,
    StandForResourceCounterattack,
    CancelResourceAction,
    CancelNavigation,
    PrepareCombat,
    CoordinateCompanions,
    ReleaseCompanions,
    UseEfficiencyCharm,
    Protection,
}

impl IntentKind {
    pub fn is_decision(self) -> bool {
        matches!(
            self,
            Self::NavigateToEntity
                | Self::NavigateToRoam
                | Self::UseSkill
                | Self::ResourceAction
                | Self::PickupItem
                | Self::OpenPackage
                | Self::BasicAttack
                | Self::StandForResourceCounterattack
                | Self::UseEfficiencyCharm
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PhaseName {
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

impl PhaseName {
    pub fn matches(self, phase: AssistantRuntimePhase) -> bool {
        use AssistantRuntimePhase as P;
        phase
            == match self {
                Self::Idle => P::Idle,
                Self::Searching => P::Searching,
                Self::Pursuing => P::Pursuing,
                Self::Dismounting => P::Dismounting,
                Self::SelectingSkill => P::SelectingSkill,
                Self::AwaitingAction => P::AwaitingAction,
                Self::PreparingCast => P::PreparingCast,
                Self::Recovering => P::Recovering,
                Self::Suspended => P::Suspended,
                Self::Stopping => P::Stopping,
                Self::Meditating => P::Meditating,
                Self::Escaping => P::Escaping,
                Self::Exchanging => P::Exchanging,
            }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StopName {
    UserRequested,
    ManualOverride,
    Dead,
    MapChanged,
    ExclusiveActivity,
    NoUsableSkill,
}

impl StopName {
    pub fn matches(self, reason: AssistantRuntimeStopReason) -> bool {
        use AssistantRuntimeStopReason as R;
        reason
            == match self {
                Self::UserRequested => R::UserRequested,
                Self::ManualOverride => R::ManualOverride,
                Self::Dead => R::Dead,
                Self::MapChanged => R::MapChanged,
                Self::ExclusiveActivity => R::ExclusiveActivity,
                Self::NoUsableSkill => R::NoUsableSkill,
            }
    }
}
