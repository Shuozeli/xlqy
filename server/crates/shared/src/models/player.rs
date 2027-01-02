use super::{
    AscClass, AscPath, AssistantProfile, ClientKind, CoupleConsent, EntityState, Gender, Inventory,
    PendingCraft, PendingItemUse, PendingResourceAction, PendingSkillCast, PendingSkillImpact,
    PendingSkillImpactBudget, Profession, RunAllowance, RuntimeEffects, SkillEntry,
    SkillReleaseTail, StoppedRouteCheckpoint, TaskState, UnfinishedRun, VendingWord,
    QUICK_SKILL_SLOTS,
};
use crate::shared_part::Shared;
use crate::wu_xing::WuXing;
use serde::{Deserialize, Serialize};
use std::time::Instant;

fn default_sale_ad() -> String {
    crate::tr!("物美价廉").to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    // Identity
    pub name: String,
    /// Connection-owned source `KmTcpLink::m_AccountKind`. Account metadata is
    /// loaded at admission and must never leak into the character save.
    #[serde(skip)]
    pub account_kind: i32,
    /// Connection-owned source `KmTcpLink::m_RemainSecond`.
    #[serde(skip)]
    pub member_remaining_seconds: i64,
    pub profession: Profession,
    pub gender: Gender,
    /// Source `KsSpc::m_Portrait`, saved as `Task/头像`. Existing web saves
    /// predate portrait selection and deserialize to the Windows default 000.
    #[serde(default)]
    pub portrait: u8,
    pub menpai: String, // 门派 affiliation name
    /// Source `KsSpc::m_Flower`, persisted in task-string section `Task/花名`.
    #[serde(default)]
    pub flower: String,
    pub asc_class: AscClass,

    // Levels
    pub level: u8,
    pub exp: i64,
    pub numen: i32, // 元神
    /// Source `KsSpc::m_Point` / persisted `Task/积分` 藏珍阁 balance.
    /// It is intentionally not a character-stat protocol field: the selected
    /// Windows client observes changes only through `AddSpcPoint` feedback.
    #[serde(default)]
    pub treasure_points: i32,
    /// Source `KsSpc::m_QuestPoint` / persisted `Task/文采` balance.
    #[serde(default)]
    pub quest_points: i32,
    /// Source `m_OnlineTime`, used among other things to phase each player's
    /// 10-second active-NPC scan. It is saved with the character.
    #[serde(default)]
    pub online_time_secs: i32,
    /// Source `m_AwardTime`, persisted by the Windows server as
    /// `Task/奖励时间`. `GiveAwardItem` advances this checkpoint by only the
    /// complete intervals it actually awards, retaining any remainder.
    #[serde(default)]
    pub award_time_secs: i32,
    /// Process-local client kind of the connection that owns this character
    /// (presented: `Desktop` or `Web`). Projected as 客户端在线/网页端在线 to
    /// self, friends, guild and team. Never serialized into character data.
    #[serde(skip)]
    pub online_client: ClientKind,
    /// Source `KsSpc::m_Flags[20]`: durable remaining seconds for combat,
    /// automatic-reward, moderation, exile, and temporary-stat effects.
    /// The Windows timer subtracts 60 at each player-local online minute.
    #[serde(default)]
    pub source_flags: [i32; 20],
    /// Source `KsSpc::m_Recover[4]`, saved by the Windows server as
    /// `Flag/生命`, `Flag/体力`, `Flag/法力`, and `Flag/怒气`. Positive
    /// balances are consumed by the one-second player timer only while the
    /// corresponding pool is below its current maximum.
    #[serde(default)]
    pub recovery_reserves: [i32; 4],
    /// XLQY 3.0 exact Unix millisecond expiry of the active `免死丹` buff
    /// (`0` = no active buff). Persisted with the character save; while active
    /// (`> now_ms`) the player cannot consume another `免死丹` and is shielded
    /// from NPC death on maps where `allow_death_immunity` is true.
    #[serde(default)]
    pub death_immunity_expires_at_ms: u64,
    /// Exact Unix millisecond timestamp when the mythic pet `寒月庇护` cheat-death
    /// passive is next ready (`0` = ready immediately). Persisted so relogging
    /// neither bypasses an active cooldown nor locks out a fresh login.
    #[serde(default)]
    pub pet_guard_ready_at_ms: u64,
    /// A dungeon run this character paid for that was open at this save. An
    /// older server drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfinished_run: Option<UnfinishedRun>,
    /// The stall was open when the server stopped, at this time. An older
    /// server drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stall_open_at_ms: Option<u64>,

    // Skill points
    pub base_pts: i32,  // 潜能点 (5 per level)
    pub fight_pts: i32, // 战斗技能点
    pub live_pts: i32,  // 生活技能点

    // Primary stats (base, before equipment)
    pub strength: i32,
    pub celerity: i32,
    pub body: i32,
    pub soul: i32,

    // Derived combat stats (recalculated; not stored in DB)
    #[serde(skip)]
    pub phys_atk: i32,
    #[serde(skip)]
    pub magic_atk: i32,
    #[serde(skip)]
    pub phys_def: i32,
    #[serde(skip)]
    pub magic_def: i32,
    #[serde(skip)]
    pub fire_atk: i32,
    #[serde(skip)]
    pub fire_def: i32,
    #[serde(skip)]
    pub lightning_atk: i32,
    #[serde(skip)]
    pub lightning_def: i32,
    #[serde(skip)]
    pub ice_atk: i32,
    #[serde(skip)]
    pub ice_def: i32,
    #[serde(skip)]
    pub poison_atk: i32,
    #[serde(skip)]
    pub poison_def: i32,
    #[serde(skip)]
    pub accuracy: i32,
    #[serde(skip)]
    pub dodge: i32,
    /// Equipment-derived base checkpoints per source one-second timer. Active
    /// skill speed is runtime-only and resolved from `effects`.
    #[serde(skip)]
    pub speed: u8,

    // Resource pools
    pub life: i32,
    #[serde(skip)]
    pub life_max: i32,
    pub thew: i32,
    #[serde(skip)]
    pub thew_max: i32,
    pub mana: i32,
    #[serde(skip)]
    pub mana_max: i32,
    /// 怒气. The selected `SendSpcDie` path does not reset it.
    pub dander: i32,
    #[serde(skip)]
    pub dander_max: i32,

    // Economy
    pub gold: u64,       // 仙币
    pub store_gold: u64, // 客栈存款
    pub item_gold: u64,  // 仙侣元宝
    /// Runtime-only source `m_KillNum` continuation amount for the selected
    /// cash-shop reward script. It is set and consumed within one purchase.
    #[serde(skip)]
    pub source_cash_award_units: i32,

    // Social
    /// Current source PK mode: 0=和平, 1=切磋, 2=仇杀. This is a mode,
    /// not the criminal score and it does not decay while offline.
    pub pk: i32,
    pub fame: i32, // 声望
    /// Legacy criminal/PK score preserved read-only for pre-3.0.8 saves so
    /// existing characters are never penalized retroactively.
    pub honor: i32,
    /// 3.0.8 PK criminal score (`+30` per unprovoked white-player kill; `-1`
    /// per finished daily task). `>= 1` marks a character red.
    #[serde(default)]
    pub honor_v2: i32,
    /// Remaining online milliseconds during which 仇杀 mode cannot be turned
    /// off (24h online lock; pauses while offline).
    #[serde(default)]
    pub feud_lock_remaining_ms: u64,
    /// Whether the character is currently in the 24h online 仇杀 lock.
    #[serde(default)]
    pub feud_locked: bool,
    #[serde(skip)]
    pub luck: i32,
    pub rank: i32,

    /// Equipment-only source accumulators. They are rebuilt from the ten
    /// equipment instances and intentionally never persisted or fed back into
    /// the next pass.
    #[serde(skip)]
    pub equipment_enhance: [i32; 4],
    #[serde(skip)]
    pub equipment_restore: [i32; 3],
    #[serde(skip)]
    pub equipment_fetch: [i32; 3],
    /// Last equipment aggregate produced by `equipment::recalculate_player`.
    /// Level-up recomputes the complete `GetSpcState` totals from it, so a
    /// caller of `formulas::add_exp` can never leave placeholder stats.
    #[serde(skip)]
    pub equipment_totals: crate::formulas::SourceEquipmentTotals,
    /// 反转五行 (attack, defend) states the equipment relation pass in
    /// `equipment_totals` was computed under (GameMain.cpp:5243-5246).
    #[serde(skip)]
    pub source_turned_wu_relation: [bool; 2],
    /// Source `m_TotalPoint[4]` cache (`TotalPoint`): learned skill levels per
    /// school kind 1..4. Slot 3 (kind 4, life skills) gates level-up life
    /// points in `AddSpcExp`.
    #[serde(skip)]
    pub source_total_points: [i32; 4],
    /// Source `m_Check[9]` physical-attack interval check. `RecvNpcBeAttack`
    /// accepts a hit only at zero (then sets one); an early hit increments it,
    /// and `SpcOnTimer` decrements it once per source second.
    #[serde(skip)]
    pub source_attack_check: i32,

    // Relationships
    pub married: bool,
    pub partner: String,
    pub master: String,   // 师傅
    pub prentice: String, // 徒弟 (first apprentice)
    /// Every name before the present one. A partner who was away during a
    /// rename finds the character by them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former_names: Vec<String>,
    #[serde(default)]
    pub guild_name: String, // 帮派 name (empty = no guild)
    /// Source `KsSpc::m_Place`: process-local guild position loaded from the
    /// guild member row when the character enters the game. It is deliberately
    /// excluded from character persistence and can lag a live registry edit
    /// until the owning online player is updated or reconnects.
    #[serde(skip)]
    pub guild_place: String,
    /// Source `KsSpc::m_Title`: the guild member row's 称号, loaded alongside
    /// 职位 (`GameMain.cpp:10071-10072`). `SetSpcTitle` broadcasts it to the map
    /// so `KmMpc::DrawMenpai` can paint `帮派名[称号]` above the actor. Like
    /// `guild_place` it is process-local and re-read from the registry.
    #[serde(skip)]
    pub guild_title: String,
    /// XLQY 3.0 Title System: player-worn cosmetic overhead title ("" = hidden).
    /// Persisted in `V3SqliteStore::titles_json` and synced on login/unlock/equip.
    #[serde(skip)]
    pub active_title: String,
    /// XLQY 3.0 Title System: worn title tier (`0` 凡 .. `4` 神) for overhead color.
    #[serde(skip)]
    pub active_title_tier: u8,
    /// XLQY 3.0 Title System: capped cumulative passive attribute bonuses from all
    /// owned active titles and reached collection milestones (decoupled from wear).
    #[serde(skip)]
    pub title_bonuses: crate::v3::titles::TitleBonus,
    /// What the worn 3.0 attributes and enchantments add up to.
    #[serde(skip)]
    pub perks: crate::v3::perks::Perks,
    #[serde(skip)]
    pub perk_state: crate::v3::perks::PerkState,
    #[serde(default)]
    pub favor: i32, // 好感度 (partner affection)
    #[serde(default)]
    pub asc_path: AscPath, // ascension path (修仙/修魔)

    // Wu Xing affinities
    #[serde(skip)]
    pub wu_xing_atk: WuXing,
    #[serde(skip)]
    pub wu_xing_def: WuXing,

    // Inventory + skills
    pub inventory: Inventory,
    pub skills: Shared<Vec<SkillEntry>>,
    /// Durable source `m_QuickSkill` order. Empty strings represent empty
    /// `Init(197,3,37,37,1,10)` cells. The current `m_UseSkill` index remains
    /// client-local, matching the selected Windows client.
    #[serde(default)]
    pub quick_skill_ids: [String; QUICK_SKILL_SLOTS],
    /// One server-owned configuration shared by desktop, web, and mobile.
    /// Clients may edit drafts, but only an accepted revision changes this
    /// durable profile. Active assistant runtime remains connection/process
    /// state and is never serialized here.
    #[serde(default)]
    pub assistant_profile: Shared<AssistantProfile>,
    /// 通天塔 weekly/all-time progress. Instances themselves are runtime-only.
    #[serde(default)]
    pub tower: Shared<crate::tower::TowerProgress>,
    /// Active effects never survive reconnect in the selected server: player
    /// saves retain skill identity/level/cooldown but omit `m_LastTimer`,
    /// `m_Effect`, and `m_StateEffect`.
    #[serde(skip)]
    pub effects: RuntimeEffects,
    /// Active riding state. Owning/equipping a mount is tracked separately in
    /// inventory slot 8, matching the source low-byte/bit-8 split.
    #[serde(default)]
    pub mount_active: bool,
    /// Source mount equipment id (`m_Mount & 0xff`). It is resolved
    /// server-side from the equipped item catalogue and is never client-owned.
    #[serde(skip)]
    pub mount_id: u8,

    /// Source `m_OnSale` vending state. It is durable while a character is
    /// online, but the normal disconnect path writes it back as false just
    /// before saving, matching `LinkLogout`.
    #[serde(default)]
    pub on_sale: bool,
    /// Source `Task/摆摊广告`, retained with listings across reconnects.
    #[serde(default = "default_sale_ad")]
    pub sale_ad: String,
    /// Durable source `TaskVar/摆摊留言` rows, oldest first.
    #[serde(default)]
    pub sale_words: Shared<Vec<VendingWord>>,
    /// Connection-local seconds toward the source once-per-minute stall fee.
    #[serde(skip)]
    pub sale_fee_elapsed_secs: u8,
    /// Source `m_ItemLock`, reconstructed by the Windows server from the
    /// durable `Task/装备加锁` character setting. The password/UI workflow is
    /// separate, but this authoritative bit must guard destructive actions.
    #[serde(default)]
    pub item_lock: bool,
    /// Durable source `Task/装备加锁` value. It is intentionally never exposed
    /// through an S2C message; only the locked bit is synchronized.
    #[serde(default)]
    pub item_lock_password: String,
    /// Source `m_Cloth` appearance word. The high byte is the scripted body
    /// transformation id and the low byte is that body's cloth variant.
    /// Unlike transient combat/action state, transformations are part of the
    /// saved character task variables in the Windows server.
    #[serde(default)]
    pub cloth_appearance: u16,
    /// Source `m_Weapon` equipment appearance id. Scripted body changes clear
    /// it; normal equipment rebuilds derive it from source equipment slot 7.
    #[serde(default)]
    pub weapon_appearance: u16,
    /// Visible source equipment-effect classes, derived from slots 5/7 by
    /// `equipment::project_source_equipment_appearance`; never persisted.
    #[serde(skip)]
    pub cloth_class: u8,
    #[serde(skip)]
    pub weapon_class: u8,
    /// XLQY 3.0 Wardrobe active cosmetic overrides hydrated from `V3PlayerRecord.wardrobe`.
    #[serde(skip)]
    pub cosmetics: crate::v3::wardrobe::ActiveCosmetics,

    /// Runtime `NPC_DIE` state. It is deliberately separate from `life`: the
    /// Windows weak/city revival paths can stand with zero life, and reconnect
    /// initializes the source character state to Stand while preserving HP.
    #[serde(skip)]
    pub dead: bool,
    /// Connection-local source `NPC_*` presentation state. Unspecified is the
    /// deserialization/default sentinel and is interpreted as Stand.
    #[serde(skip)]
    pub entity_state: EntityState,
    /// Source `KsSpc::m_AppeAct`; single-player ActionMenu values 20..=28
    /// persist while standing and are cleared by any other pose transition.
    #[serde(skip)]
    pub appearance_action: u8,
    /// Arena on-site revival count (`m_ReliveTime`), reset on reconnect.
    #[serde(skip)]
    pub relive_count: u8,

    // Quest state (character.md §Quest Tracking)
    /// `task_vars`: counters / flags written by quest VM.
    pub task_vars: Shared<std::collections::HashMap<String, i32>>,
    /// String half of the source `任务变量` namespace. The Windows script VM
    /// and character task store are typed; keeping strings separate prevents
    /// timestamps, names, and input values from being coerced into integers.
    #[serde(default)]
    pub task_strings: Shared<std::collections::HashMap<String, String>>,
    /// `task_log`: completed quest names (permanent).
    pub task_log: Shared<Vec<String>>,
    /// TASK-003 lifecycle ledger. The two legacy fields above remain the exact
    /// source script namespaces; this versioned layer owns explicit state.
    #[serde(default)]
    pub task_state: Shared<TaskState>,
    /// Remake divergence (user decision 2026-11-20, docs/new-character-starter-pack.md):
    /// the 飞升 stage whose free rank-1 grant of every profession and 生活
    /// skill has been applied. `None` on saves written before the rule; the
    /// login backfill grants once and records the current stage.
    #[serde(default)]
    pub stage_skill_grant: Option<AscClass>,
    /// Remake divergence (owner decision 2026-12-13, docs/new-character-starter-pack.md):
    /// the free rank 采矿, 摘取 and 剥取 were last raised to. 0 on saves written
    /// before the rule; the login backfill raises them once and records it.
    #[serde(default)]
    pub life_skill_grant: u8,
    /// Remake divergence (owner decision 2026-12-17, docs/new-character-starter-pack.md):
    /// whether this character was checked for skills missing after a 转职.
    /// `false` on saves written before the rule; checked once at login.
    #[serde(default)]
    pub class_change_skills_checked: bool,

    // Friends
    pub friends: Shared<Vec<String>>, // max 100
    #[serde(default)]
    pub enemies: Shared<Vec<String>>,
    #[serde(default)]
    pub blocked: Shared<Vec<String>>,

    // Authoritative location. These fields used to be skipped, which made a
    // reconnect fall through to a process-random HashMap map. The explicit
    // serde defaults migrate existing JSON rows to the selected-build
    // Hangzhou spawn while new saves retain the exact accepted location.
    #[serde(default = "default_player_map")]
    pub map: String,
    #[serde(default = "default_player_x")]
    pub x: u16,
    #[serde(default = "default_player_y")]
    pub y: u16,
    /// Source inn/return point used by city revival and dead disconnects.
    #[serde(default = "default_player_map")]
    pub return_map: String,
    #[serde(default = "default_player_x")]
    pub return_x: u16,
    #[serde(default = "default_player_y")]
    pub return_y: u16,
    /// Last source PK-mode-1 position saved by `ReturnCity`, used by
    /// `ReturnBack`/inverse return items.
    #[serde(default)]
    pub fight_map: String,
    #[serde(default)]
    pub fight_x: u16,
    #[serde(default)]
    pub fight_y: u16,
    /// Source `Task/定位` bookmark written by the five-elements locator.
    #[serde(default)]
    pub fixed_map: String,
    #[serde(default)]
    pub fixed_x: u16,
    #[serde(default)]
    pub fixed_y: u16,
    // Server runtime (not persisted)
    #[serde(skip)]
    pub party_leader: String,
    /// Source client throttles mount transitions to one per second.
    #[serde(skip)]
    pub last_mount_toggle: Option<Instant>,
    /// Whether that last transition was a hit that knocked the rider off.
    #[serde(skip)]
    pub knocked_off_mount: bool,
    /// Source ActionMenu's process-local one-second click throttle.
    #[serde(skip)]
    pub last_appearance_action: Option<Instant>,
    /// Source `m_Check[11]`: a successful PK-mode change starts a 180-second
    /// server-authoritative cooldown. It is connection-local.
    #[serde(skip)]
    pub last_pk_toggle: Option<Instant>,
    /// Source `KsSpc::m_PetName` scratch identity shared by team invitations
    /// and applications. Runtime-only: reconnecting creates a fresh source
    /// player session and must not inherit this throttle identity.
    #[serde(skip)]
    pub last_team_request_target: String,
    /// Source `KsSpc::m_Timer` deadline used by repeated requests to the same
    /// team target. Runtime-only for the same reason as the target identity.
    #[serde(skip)]
    pub team_request_cooldown_until: Option<Instant>,
    /// What the player was last told about a quest for two, and when.
    #[serde(skip)]
    pub two_person_quest_told: Option<(Instant, &'static str)>,
    /// What this character answered when asked to become a couple or to marry.
    /// Runtime-only: after a reconnect it is asked again.
    #[serde(skip)]
    pub couple_consent: Option<CoupleConsent>,
    /// When this character last heard what a divorce costs.
    #[serde(skip)]
    pub divorce_warned: Option<Instant>,
    /// Start of the current server-global one-second movement timer interval.
    /// Runtime-only so reconnecting never inherits a stale budget.
    #[serde(skip)]
    pub move_window_started: Option<Instant>,
    /// Accepted position checkpoints in `move_window_started`.
    #[serde(skip)]
    pub move_checkpoints: u8,
    #[serde(skip)]
    pub run_allowance: RunAllowance,
    /// Whether the server has accepted a source-style Run intent. Position
    /// checkpoints are ignored until this is true.
    #[serde(skip)]
    pub move_running: bool,
    /// Authoritative rollback origin recorded when the latest Run was
    /// accepted. Client-claimed Run coordinates never populate these fields.
    #[serde(skip)]
    pub move_run_start_x: u16,
    #[serde(skip)]
    pub move_run_start_y: u16,
    /// Where the current Run is heading (the clicked point, or the next
    /// waypoint of a server-driven route). Only meaningful while
    /// `move_running`; owned companions walk ahead toward it.
    #[serde(skip)]
    pub move_run_dest: Option<(u16, u16)>,
    /// Used only for the next Run after a route stops between source Pos
    /// packets. The map and presented position guard against stale reuse.
    #[serde(skip)]
    pub move_stopped_route_checkpoint: Option<StoppedRouteCheckpoint>,
    /// Movement Protocol v2: latest accepted owning-client command sequence.
    /// Runtime-only; reset on character select/reconnect.
    #[serde(skip)]
    pub move_last_client_seq: u32,
    /// Movement Protocol v2: server-issued movement sequence for owner ack and
    /// remote replication ordering. Runtime-only.
    #[serde(skip)]
    pub move_server_seq: u32,
    /// Last accepted source direction (0..7). The Windows character record
    /// saves facing beside map/X/Y, so this survives reconnect while Run
    /// authority and checkpoint accounting remain process-local.
    #[serde(default)]
    pub move_direction: u8,
    /// Source basic-attack state is connection-local.  The Windows client
    /// starts an animation, asks for the hit at its trigger frame, then waits
    /// for the animation and attack timer before repeating.  The web server
    /// owns those deadlines, so none of this state may survive reconnect.
    #[serde(skip)]
    pub basic_attack_target: String,
    /// Source `m_Spc.m_Object` combat object selected by a plain left click
    /// (`GameMain.cpp:686`). Owned pet/summon AI adopts it while idle, before
    /// the owner reaches the target. Connection-local like the attack cycle.
    #[serde(skip)]
    pub combat_object: String,
    /// 0=idle, 1=wind-up, 2=recovery/auto-repeat wait.
    #[serde(skip)]
    pub basic_attack_phase: u8,
    /// Source action index 13 (`攻01`) or 14 (`攻02`).
    #[serde(skip)]
    pub basic_attack_action: u8,
    #[serde(skip)]
    pub basic_attack_cycle_started: Option<Instant>,
    #[serde(skip)]
    pub basic_attack_action_until: Option<Instant>,
    #[serde(skip)]
    pub basic_attack_deadline: Option<Instant>,
    /// The cycle came from a Ctrl+click forced attack (`m_Object = NULL`):
    /// one swing, no auto-repeat, and a missed victim is not a rejection.
    #[serde(skip)]
    pub basic_attack_forced: bool,
    /// Source `m_CombTimer`/`m_CombAction`/`m_CombName`; never persisted.
    #[serde(skip)]
    pub pending_craft: Option<PendingCraft>,
    /// Source `m_ItemTimer`/`m_ItemName`; a reconnect cancels preparation.
    #[serde(skip)]
    pub pending_item_use: Option<PendingItemUse>,
    /// Source life-skill `m_ReadyTimer` plus the selected resource target.
    #[serde(skip)]
    pub pending_resource_action: Option<PendingResourceAction>,
    /// Source `KsSkill::m_ReadyTimer` plus the selected cast intent.
    #[serde(skip)]
    pub pending_skill_cast: Option<PendingSkillCast>,
    /// Source NPC_MAGIC frames N-3..N-1. Reconnect discards the actor timer.
    #[serde(skip)]
    pub skill_release_tail: Option<SkillReleaseTail>,
    /// Source `SubEquipWear` moves the worn piece to the tail of
    /// `m_EquipItem`; this is the equip slot checked first next time.
    #[serde(skip)]
    pub equip_wear_cursor: u8,
    /// Released magic objects whose authoritative impact is still in flight.
    #[serde(skip)]
    pub pending_skill_impacts: Shared<Vec<PendingSkillImpact>>,
    /// Cast-wide hit accounting shared by the released objects above.
    #[serde(skip)]
    pub pending_skill_impact_budgets: Vec<PendingSkillImpactBudget>,
    /// Source `m_Check[3]`: magic-hit reports still accepted. Each cast adds
    /// its `伤害上限` up to `最大法攻次数` = 10 (GameMain.cpp:1974-1976); every
    /// report spends one (4407); sitting clears it (1994).
    #[serde(skip)]
    pub source_magic_hit_pool: i32,
    /// Source `m_Check[4]`: reports that may still repeat a target, reset to
    /// the cast's `伤害次数` (GameMain.cpp:1978, 4410-4416).
    #[serde(skip)]
    pub source_magic_repeat_hits: i32,
    /// Source `m_Object`: the last target recorded while `m_Check[4] > 0`.
    #[serde(skip)]
    pub source_magic_last_target: String,
    /// Source `m_Check[6]`: `法术有效时间` = 3 one-second boundaries after a
    /// release (GameMain.cpp:1925, 11871, 12099-12101); sitting clears it.
    #[serde(skip)]
    pub source_magic_window_secs: i32,
    /// Source `m_Check[0]`, reset on each global one-second player boundary.
    #[serde(skip)]
    pub skill_cast_attempts_this_second: u8,
    /// Source `m_Check[10]`: free world-chat lines, +1 per ten online
    /// minutes (GameMain.cpp:12277) and -1 per world line (3439-3440).
    #[serde(skip)]
    pub source_free_world_chat: i32,
    /// Source `m_ChatList`: recent world/map lines with their remaining
    /// minutes (GameMain.cpp:3410-3478, ClearChatList 19690).
    #[serde(skip)]
    pub source_chat_history: Shared<Vec<(String, i32)>>,
    /// Alt+click jump in flight plus the server-side repeat cooldown.
    #[serde(skip)]
    /// Shared copy-on-write: avoids a Box malloc/free on every PlayerState clone.
    pub jump: Shared<crate::jump::JumpRuntime>,
    /// 日志: transient in-transaction staging buffer for uncommitted player
    /// events (`crate::player_log`). Committed entries are flushed to the
    /// standalone `event_log.sqlite3` WAL store; never serialized in saves
    /// (legacy v10..=13 saves still deserialize here for one-time migration).
    #[serde(default, skip_serializing)]
    pub event_log: crate::player_log::PlayerEventLog,
    /// What it owned after each step, for the server's item ledger. Never
    /// saved or sent.
    #[serde(skip)]
    pub trail: crate::item_ledger::Trail,
    /// 福利: 活跃度, 签到, weekly 元宝 counter and the 满级经验转元神
    /// remainder (`crate::welfare`, schema 1). Missing only in saves made
    /// before 2026-11-19, which start from the default (empty) state.
    #[serde(default)]
    pub welfare: Shared<crate::welfare::WelfareState>,
    /// 邮箱: system mails whose attachments wait to be claimed
    /// (`crate::mailbox`, schema 1). Missing only in saves made before
    /// 2026-11-30, which start from the default (empty) mailbox.
    #[serde(default)]
    pub mailbox: Shared<crate::mailbox::MailboxState>,
    /// 挂机 batch 3: 每日委托, 活动任务 and 离线挂机 (`crate::afk`, schema 3;
    /// schemas 1-2 also held the removed 任务挂机 settings and migrate on
    /// load). Missing only in saves made before batch 3.
    #[serde(default)]
    pub afk: Shared<crate::afk::AfkState>,
    /// Batch 4: 赛季 track and 成就 (`crate::goals`, schema 1). Missing only
    /// in saves made before batch 4.
    #[serde(default)]
    pub goals: Shared<crate::goals::GoalsState>,
    /// 强化保底 and 洗练 pity counters (equipment progression v2).
    #[serde(
        default,
        skip_serializing_if = "crate::equipment_progression::EquipmentProgress::is_default"
    )]
    pub equipment_progress: Shared<crate::equipment_progression::EquipmentProgress>,
    /// 灵兽谷 / 御风台 daily reward runs (pet/mount progression, schema 1).
    #[serde(
        default,
        skip_serializing_if = "crate::pet_mount::TrialProgress::is_default"
    )]
    pub trials: Shared<crate::pet_mount::TrialProgress>,
}

impl Default for PlayerState {
    fn default() -> Self {
        PlayerState {
            name: String::new(),
            account_kind: 0,
            member_remaining_seconds: 0,
            profession: Profession::None,
            gender: Gender::Male,
            portrait: 0,
            menpai: String::new(),
            flower: String::new(),
            asc_class: AscClass::Mortal,
            level: 1,
            exp: 0,
            numen: 0,
            treasure_points: 0,
            quest_points: 0,
            online_time_secs: 0,
            award_time_secs: 0,
            online_client: ClientKind::Unspecified,
            source_flags: [0; 20],
            recovery_reserves: [0; 4],
            death_immunity_expires_at_ms: 0,
            pet_guard_ready_at_ms: 0,
            unfinished_run: None,
            stall_open_at_ms: None,
            base_pts: 0,
            fight_pts: 0,
            live_pts: 0,
            strength: 5,
            celerity: 5,
            body: 5,
            soul: 5,
            phys_atk: 10,
            magic_atk: 10,
            phys_def: 5,
            magic_def: 0,
            fire_atk: 0,
            fire_def: 0,
            lightning_atk: 0,
            lightning_def: 0,
            ice_atk: 0,
            ice_def: 0,
            poison_atk: 0,
            poison_def: 0,
            accuracy: 5,
            dodge: 2,
            speed: 4,
            life: 100,
            life_max: 100,
            thew: 50,
            thew_max: 50,
            mana: 40,
            mana_max: 40,
            dander: 0,
            dander_max: 100,
            gold: 500,
            store_gold: 0,
            item_gold: 0,
            source_cash_award_units: 0,
            pk: 0,
            fame: 0,
            honor: 0,
            honor_v2: 0,
            feud_lock_remaining_ms: 0,
            feud_locked: false,
            luck: 0,
            rank: 0,
            equipment_enhance: [0; 4],
            equipment_restore: [0; 3],
            equipment_fetch: [0; 3],
            equipment_totals: Default::default(),
            source_turned_wu_relation: [false; 2],
            source_total_points: [0; 4],
            source_attack_check: 0,
            married: false,
            partner: String::new(),
            master: String::new(),
            prentice: String::new(),
            former_names: Vec::new(),
            guild_name: String::new(),
            guild_place: String::new(),
            guild_title: String::new(),
            active_title: String::new(),
            active_title_tier: 0,
            title_bonuses: crate::v3::titles::TitleBonus::default(),
            perks: crate::v3::perks::Perks::default(),
            perk_state: crate::v3::perks::PerkState::default(),
            favor: 0,
            asc_path: AscPath::None,
            wu_xing_atk: WuXing::None,
            wu_xing_def: WuXing::None,
            inventory: Inventory::default(),
            skills: Vec::new().into(),
            quick_skill_ids: Default::default(),
            assistant_profile: AssistantProfile::default().into(),
            tower: crate::tower::TowerProgress::default().into(),
            effects: RuntimeEffects::default(),
            mount_active: false,
            mount_id: 0,
            on_sale: false,
            sale_ad: default_sale_ad(),
            sale_words: Shared::default(),
            sale_fee_elapsed_secs: 0,
            item_lock: false,
            item_lock_password: String::new(),
            cloth_appearance: 0,
            weapon_appearance: 0,
            cloth_class: 0,
            weapon_class: 0,
            cosmetics: crate::v3::wardrobe::ActiveCosmetics::default(),
            dead: false,
            entity_state: EntityState::Stand,
            appearance_action: 0,
            relive_count: 0,
            task_vars: std::collections::HashMap::new().into(),
            task_strings: std::collections::HashMap::new().into(),
            task_log: Vec::new().into(),
            task_state: TaskState::default().into(),
            stage_skill_grant: None,
            life_skill_grant: 0,
            class_change_skills_checked: false,
            friends: Shared::default(),
            enemies: Shared::default(),
            blocked: Shared::default(),
            map: String::new(),
            x: 0,
            y: 0,
            return_map: String::new(),
            return_x: 0,
            return_y: 0,
            fight_map: String::new(),
            fight_x: 0,
            fight_y: 0,
            fixed_map: String::new(),
            fixed_x: 0,
            fixed_y: 0,
            party_leader: String::new(),
            last_mount_toggle: None,
            knocked_off_mount: false,
            last_appearance_action: None,
            last_pk_toggle: None,
            last_team_request_target: String::new(),
            team_request_cooldown_until: None,
            two_person_quest_told: None,
            couple_consent: None,
            divorce_warned: None,
            move_window_started: None,
            move_checkpoints: 0,
            run_allowance: RunAllowance::default(),
            move_running: false,
            move_run_start_x: 0,
            move_run_start_y: 0,
            move_run_dest: None,
            move_stopped_route_checkpoint: None,
            move_last_client_seq: 0,
            move_server_seq: 0,
            move_direction: 0,
            basic_attack_target: String::new(),
            combat_object: String::new(),
            basic_attack_phase: 0,
            basic_attack_action: 0,
            basic_attack_cycle_started: None,
            basic_attack_action_until: None,
            basic_attack_deadline: None,
            basic_attack_forced: false,
            pending_craft: None,
            pending_item_use: None,
            pending_resource_action: None,
            pending_skill_cast: None,
            skill_release_tail: None,
            equip_wear_cursor: 0,
            pending_skill_impacts: Vec::new().into(),
            pending_skill_impact_budgets: Vec::new(),
            source_magic_hit_pool: 0,
            source_magic_repeat_hits: 0,
            source_magic_last_target: String::new(),
            source_magic_window_secs: 0,
            skill_cast_attempts_this_second: 0,
            source_free_world_chat: 0,
            source_chat_history: Shared::default(),
            jump: Shared::default(),
            event_log: Default::default(),
            trail: Default::default(),
            welfare: Default::default(),
            mailbox: Default::default(),
            afk: Default::default(),
            goals: Default::default(),
            equipment_progress: Default::default(),
            trials: Default::default(),
        }
    }
}

fn default_player_map() -> String {
    "杭州城".into()
}

fn default_player_x() -> u16 {
    6_500
}

fn default_player_y() -> u16 {
    8_400
}

impl PlayerState {
    pub fn has_mount_equipped(&self) -> bool {
        self.inventory.equip.get(8).is_some_and(Option::is_some)
    }

    /// Whether the player is actively riding an equipped mount.
    pub fn is_mounted(&self) -> bool {
        self.mount_active
            && self.mount_id > 0
            && self.has_mount_equipped()
            && !self.dead
            && !self.on_sale
            && !self.is_body_transformed()
    }

    /// Exact runtime death state; zero life alone is not sufficient.
    pub fn is_dead(&self) -> bool {
        self.dead
    }

    /// Whether a task script has replaced the equipped player body.
    pub fn is_body_transformed(&self) -> bool {
        self.cloth_appearance >> 8 != 0
    }

    pub fn normalize_mount_state(&mut self) {
        if !self.has_mount_equipped() {
            self.mount_id = 0;
            self.mount_active = false;
        } else if self.mount_id == 0 || self.dead || self.on_sale || self.is_body_transformed() {
            self.mount_active = false;
        }
        if !self.mount_active {
            self.speed = 4;
        }
    }
}

