//! world.rs — shared mutable game world: maps, NPCs, floor items.
//!
//! NPC AI and party rules; parity audits: docs/parity-audit/world-combat.md and
//! docs/parity-audit/social.md.
//! No xlqy2 code reused.

use crate::death_scripts::SourceDeathScriptCatalogue;
use crate::guild::GuildRegistry;
use crate::items::ItemCatalogue;
use crate::loot::SourceDropCatalogue;
use crate::mounts::MountCatalogue;
use crate::party::PartyList;
use crate::passability::PassabilityMap;
use crate::teleport::SourcePortalCatalogue;
use anyhow::{bail, Result};
use chrono::Datelike;
use engine_clock::SharedSimulationClock;
use rand::Rng;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
#[cfg(test)]
use tokio::sync::broadcast;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, AscClass, BossKind, EntityInteraction, EntityKind, EntityState,
    FloorItem, FloorItemView, ItemSlot, MonsterGrade, NpcInstance, NpcSpawnOrigin,
    NpcSpawnProvenance, NpcTargetKind, NpcTemplate, NpcView, PlayerState, S2cMsg,
};
use xlqy3_shared::wu_xing::WuXing;

pub(crate) mod assistant_exchange;
mod client_view;
mod combat_rules;
pub(crate) mod companion_control;
mod companion_fight;
#[cfg(test)]
mod edge_visibility_tests;
mod floor_projection;
mod forced_attack;
mod kept_stalls;
mod kept_teams;
mod ledger;
pub(crate) mod mailboxes;
mod map_instance;
mod near_notice;
#[cfg(test)]
mod map_entrances_tests;
#[cfg(test)]
mod near_refresh_traffic_tests;
pub(crate) mod npc_catalogue;
mod npc_index;
pub(crate) mod npc_magic_presentation;
mod npc_navigation;
mod npc_wander;
pub mod online;
pub(crate) mod open_requests;
mod owned_follow;
mod pickup_showcase;
mod planned_restart;
pub(crate) mod pvp_skill;
pub(crate) mod quest_target_spawns;
pub(crate) mod recent_takeovers;
pub(crate) mod route_planning;
mod session_visibility;
pub(crate) mod social_notices;
mod source_activity_minute;
pub(crate) mod task_dialogues;
pub(crate) mod team_projection;
mod title_unlock;
mod elite_tide;
mod resting;
mod world_bosses;
mod worker_report;
pub(crate) mod worker_steps;
mod debug_showcases;
mod map_lifecycle;
mod npc_ai_helpers;
mod owned_companions;
mod snapshots;
mod social_routing;
mod targeting_views;
mod task_world_actions;
mod tick_loop;
use companion_fight::source_combat_object;
pub use client_view::{ClientView, MapPixelSize};
pub use map_instance::MapInstance;
pub use npc_catalogue::load_npc_templates;
#[cfg(test)]
pub(crate) use npc_catalogue::source_floor_respawn_secs;
pub(crate) use npc_catalogue::{
    source_instance, source_script_npc_lifetime_secs, SourceMapNpcCatalogue,
};
#[cfg(test)]
use npc_catalogue::{PopulationSpawnEntry, SpawnEntry};
#[cfg(test)]
use npc_navigation::NavigationFrame;
use npc_navigation::RouteWish;
#[cfg(test)]
use npc_navigation::{NpcNavigationRoute, NpcNavigationState};
pub(crate) use session_visibility::player_lifecycle_snapshot_for_event_in;
pub use session_visibility::SessionVisibility;
pub(crate) use source_activity_minute::welfare_kill_class;

pub(crate) use debug_showcases::{DebugAssistantPollPhase, DebugWorldTickPhase};
pub use map_lifecycle::{load_maps_lazy, FloorItemReservation};
#[cfg(test)]
pub use map_lifecycle::load_and_spawn_all_maps;
#[cfg(test)]
pub(crate) use map_lifecycle::PUBLIC_MAP_IDLE_EVICT_SECS;
pub(crate) use map_lifecycle::{start_view, MapEventDelivery, MapSubscription, SessionView};
pub use npc_ai_helpers::{
    CombatReward, CombatSessionEvent, NpcAggroHit, NpcAttackKind, OwnedSummonAttack,
    PlayerSkillEffect, PvpHit, PvpHitSource, PvpKillCredit,
};
#[cfg(test)]
pub(crate) use npc_ai_helpers::advance_npc_navigation;
pub(crate) use npc_ai_helpers::{source_npc_magic_file, OwnedPetHitPlan};
use npc_ai_helpers::{
    active_npc_chase_offset, chase_npc_to_position, npc_attack_action,
    source_owned_warp_destination, NpcAggroTargetSnapshot, NpcPlayerSnapshot, OwnedTargetSnapshot,
    PendingNpcHit,
};
pub(crate) use snapshots::{
    SourceCarryItemSnapshot, SourceClientPlayerSnapshot, SourceConnectionSnapshot,
    SourceItemAuditSnapshot, SourceOnlinePlayerSnapshot,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use snapshots::{
    SourceClientFriendSnapshot, SourceConnectedPlayerOwner, SourceMapPlayerOwner,
    SourcePlayerListSnapshot, SourceTeammateQuerySnapshot,
};
pub use social_routing::{
    FriendListSessionEvent, GoldUpdateSessionEvent, GuildProjectionSessionEvent,
    RemoteRecallSessionEvent, TimedRealmExitEvent,
};
pub(crate) use social_routing::SourceChatRoute;
use social_routing::rekey_name_entry;
pub use targeting_views::{
    floor_item_view, npc_view, player_entity_id, player_view, runtime_entity_id,
    template_id_for_name, EntityIntent, EntityTargetError,
};
#[allow(unused_imports)]
pub use targeting_views::player_view_with;
#[cfg(test)]
pub(crate) use targeting_views::{test_data_with_items, test_game_data};
pub(crate) use task_world_actions::MapNpcResetOutcome;
pub use tick_loop::{tick_loop, tick_once, TickHooks, TickPass};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use tick_loop::{
    decision_tick_in, tick_npc_movement, tick_npc_movement_in, SOURCE_WORLD_PACING,
};
pub(crate) use tick_loop::source_global_experience_at;
use tick_loop::source_time_between;

/// Original `SendMapNpc` visibility rectangle (`SMALL_WIDTH/HEIGHT`).
pub const SOURCE_NPC_VIEW_WIDTH: u16 = 1_024;
pub const SOURCE_NPC_VIEW_HEIGHT: u16 = 768;
/// Original `BroadCastMap` rectangle (`NEAR_WIDTH/HEIGHT`) used by player
/// Run/Stand broadcasts. This is larger than the introduction rectangle.
pub const SOURCE_PLAYER_BROADCAST_WIDTH: u16 = 1_280;
pub const SOURCE_PLAYER_BROADCAST_HEIGHT: u16 = 960;
/// 画面缩放: clients may zoom the world out to 50% (design doc decision 35,
/// 2026-11-25; 70% before), showing `800/0.5 x 600/0.5` world pixels. Half
/// of that widest view, rounded up.
pub const WIDEST_CLIENT_VIEW_PERCENT: u16 = 50;
pub const WIDEST_CLIENT_VIEW_HALF_X: u16 = (400_u16 * 100).div_ceil(WIDEST_CLIENT_VIEW_PERCENT);
pub const WIDEST_CLIENT_VIEW_HALF_Y: u16 = (300_u16 * 100).div_ceil(WIDEST_CLIENT_VIEW_PERCENT);
/// The original `UpdateNearList` thresholds (`SMALL_* / 2` = 512 x 384) leave
/// a 112 x 84 margin beyond the 400 x 300 half view. A refresh must happen
/// before the widest zoomed view (plus that same margin) leaves the 1024 x
/// 768 introduction box, or actors would pop in at the view edge: refresh
/// after `1024 - 800 - 112 = 112` x `768 - 600 - 84 = 84` pixels instead.
/// Applies to every client (the zoom is client-local and 70% by default).
pub const SOURCE_NEAR_REFRESH_X: u16 =
    SOURCE_NPC_VIEW_WIDTH - WIDEST_CLIENT_VIEW_HALF_X - (SOURCE_NPC_VIEW_WIDTH / 2 - 400);
pub const SOURCE_NEAR_REFRESH_Y: u16 =
    SOURCE_NPC_VIEW_HEIGHT - WIDEST_CLIENT_VIEW_HALF_Y - (SOURCE_NPC_VIEW_HEIGHT / 2 - 300);
/// Relaxed NPC dialogue range used by both client intent and server validation.
pub const NPC_TALK_RANGE_X: u16 = 200;
pub const NPC_TALK_RANGE_Y: u16 = 100;
/// Original client approach threshold before `AttackObject` starts an attack.
pub const SOURCE_BASIC_ATTACK_APPROACH_X: u16 = 64;
pub const SOURCE_BASIC_ATTACK_APPROACH_Y: u16 = 32;
/// Original server-side physical NPC hit and task-object range.
pub const SOURCE_ENTITY_ACTION_RANGE_X: u16 = 128;
pub const SOURCE_ENTITY_ACTION_RANGE_Y: u16 = 64;
/// `GetNearNpcByName` strict rectangle used by `HideNpc` and `RandomNpcPos`.
pub const SOURCE_SCRIPT_NEAR_NPC_X: u16 = 256;
pub const SOURCE_SCRIPT_NEAR_NPC_Y: u16 = 128;
/// `FindNpcAttackSpc` uses this rectangular acquisition window. It does not
/// ask the obstacle map whether NPC and player have line of sight.
pub const SOURCE_NPC_DETECTION_X: u16 = 300;
pub const SOURCE_NPC_DETECTION_Y: u16 = 200;
/// `RecvNpcAttackSpc` accepts the source client script's explicit target only
/// inside this inclusive square.
pub const SOURCE_SCRIPT_NPC_ATTACK_X: u16 = 200;
pub const SOURCE_SCRIPT_NPC_ATTACK_Y: u16 = 200;
/// Both `ProcessNpcAI` and `ProcessActNpcAI` abandon targets at these
/// inclusive rectangular boundaries.
pub const SOURCE_NPC_TARGET_LOSS_X: u16 = 400;
pub const SOURCE_NPC_TARGET_LOSS_Y: u16 = 200;
pub const SOURCE_NPC_MAGIC_RANGE_X: u16 = 300;
pub const SOURCE_NPC_MAGIC_RANGE_Y: u16 = 200;
/// Owner-controlled pet/summon AI thresholds from the selected client's
/// shared `TYPE_PET`/`TYPE_SMN` `KmNpc::ProcessAI` branch.
pub const SOURCE_OWNED_WARP_X: u16 = 800;
pub const SOURCE_OWNED_WARP_Y: u16 = 600;
/// Keep a blocked source `FlyToSpc` landing local to the owner's intended
/// adjacent cell. The original client simply retried the same blocked cell;
/// server-owned map transitions need a bounded fallback so the companion is
/// not inserted into the new map at stale coordinates from the old map.
const SOURCE_OWNED_WARP_FALLBACK_X: u16 = 128;
const SOURCE_OWNED_WARP_FALLBACK_Y: u16 = 64;
pub const SOURCE_OWNED_FOLLOW_X: u16 = 400;
pub const SOURCE_OWNED_FOLLOW_Y: u16 = 300;
pub const SOURCE_OWNED_ATTACK_X: u16 = 80;
pub const SOURCE_OWNED_ATTACK_Y: u16 = 40;

thread_local! {
    /// Every map event broadcast by this thread's world, so the world can
    /// tell cheaply whether there is anything to deliver after an access.
    static MAP_EVENTS_BROADCAST: Cell<u64> = const { Cell::new(0) };
}



/// Step two of an event that waited for storage ([`World::ask_storage`]) or
/// for a worker ([`World::ask_worker`]). It arrives on the session's `later`
/// lane and runs as a turn of its own.
pub(crate) enum LaterStep {
    /// Goes on in one piece on the game thread.
    Use(FollowUp),
    /// The 仙侣助手 sets out along a planned route.
    Walk(crate::assistant::walks::PlannedWalk),
    /// An answer that is ready to be sent.
    Frame(Vec<u8>),
    /// 3.0's state was changed from outside; the client has to see it.
    V3Changed,
}

type FollowUp = Box<dyn FnOnce(&mut World, &mut PlayerState) -> StepReply + Send>;

/// What a session does after a [`LaterStep::Use`].
#[derive(Debug, Default)]
pub struct StepReply {
    pub messages: Vec<S2cMsg>,
    /// The character changed and has to be saved.
    pub changed: bool,
}

impl std::fmt::Debug for LaterStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LaterStep")
    }
}

impl World {
    /// Read storage for `name` without waiting: `read` runs on the storage
    /// thread, and `then` runs with its result in a later turn of that
    /// character's session. A session that is gone by then gets nothing.
    pub(crate) fn ask_storage<T: Send + 'static>(
        &self,
        name: &str,
        read: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut World, &mut PlayerState, T) -> StepReply + Send + 'static,
    ) {
        let Some(mailbox) = self.mailboxes.later.address(name) else {
            return;
        };
        self.storage_writer.submit(read, move |answer| {
            let _ = mailbox.send(LaterStep::Use(Box::new(move |world, player| {
                then(world, player, answer)
            })));
        });
    }
}



// ── World ─────────────────────────────────────────────────────────────────────

/// Who owns each online character: linked sessions and owners without a
/// client (characters still owned by this process after a
/// takeover stay in `online`, maps, parties, stalls and
/// owned-entity projections).
pub(crate) type CharacterOwners =
    engine_session::online::Online<ActiveCharacterSession, ManagedCharacterHandle>;

/// The game's state of a character's linked session (its account and token
/// are the engine's, `engine_session::online::Linked`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveCharacterSession {
    /// Selected-client canvas brightness is connection-local presentation
    /// state. It is never serialized into the durable PlayerState row.
    pub(crate) screen_fade: crate::task_ir::SourceScreenFadeState,
    /// Windows `KmDialog::m_ItemSel`, retained for this connection only.
    pub(crate) dialogue_selection: i64,
    /// Raised when a newer login of the same account takes over.
    pub(crate) takeover: engine_session::takeover::Takeover,
    /// Display language chosen by this connection's client (i18n). It only
    /// selects how text is presented when sent; it is never saved.
    pub(crate) locale: xlqy3_shared::i18n::Locale,
}

/// Mutable owner queues transferred between a connected session and the
/// actor of a parked character. NPC-hit queues are
/// intentionally connection-only and are recreated on reconnect.
#[derive(Debug)]
pub(crate) struct ManagedCharacterTransfer {
    pub player: PlayerState,
    pub revision: i64,
    pub combat_reward_rx: mpsc::Receiver<CombatSessionEvent>,
    pub remote_recall_rx: mpsc::Receiver<RemoteRecallSessionEvent>,
}

#[derive(Debug)]
pub(crate) enum ManagedCharacterCommand {
    Takeover {
        claim_token: String,
        response: oneshot::Sender<ManagedCharacterTransfer>,
    },
    /// Save and release a character parked by a takeover now (the newer
    /// login chose another character); answers whether it was released.
    Release { response: oneshot::Sender<bool> },
}

/// A character whose session a newer login took over (stage 3a): it stays in
/// the world for `TAKEOVER_DETACH_GRACE`, so that login rebinds it instead of
/// reloading it. Analogue of a linkless `KsSpc` retained in `m_PlayerList`.
/// The actor owns mutable state; this registry entry supplies exact-account
/// admission and a single-winner reconnect lease.
#[derive(Debug, Clone)]
pub(crate) struct ManagedCharacterHandle {
    pub actor_token: String,
    pub claim_token: Option<String>,
    pub command_tx: mpsc::Sender<ManagedCharacterCommand>,
}

/// The game's read-only data: every catalogue loaded at start-up (design
/// §4.4, `G::Data`). [`World`] holds it in an `Arc`, so code can clone it
/// out and use it while the world changes; everyone shares one
/// copy. Start-up and tests fill it through [`World::data_mut`] before
/// anything else holds it; afterwards it never changes.
pub struct GameData {
    pub npc_templates: HashMap<String, Arc<NpcTemplate>>,
    /// The static login catalogue per locale, encoded once at startup
    /// (`login_catalogue`). Empty in unit-test worlds: logins then encode it.
    pub login_catalogues: crate::login_catalogue::LoginCatalogues,
    /// Selected `GameServer.ini` PK switches (compiled into `world_tables.fbs`).
    pub pk_rules: crate::social::PkRules,
    /// Selected-build `ItemList.txt`, keyed by stable catalogue id and by the
    /// original effective section name used by Windows scripts and packets.
    pub items: ItemCatalogue,
    /// PET-001 selected item, character, and action provenance. Runtime pet
    /// ownership remains deliberately absent until PET-002.
    pub pets: crate::pets::PetCatalogue,
    /// Client shop layouts, dialogue/NPC bindings, server cash definitions,
    /// and selected-build authorization metadata.
    pub shops: crate::shop::ShopCatalogue,
    /// Selected-build life skills, recipes, and all twenty-one crafting rules.
    pub crafting: crate::crafting::CraftingCatalogue,
    /// Validated equipment line declaration (欧冶子 upgrades).
    pub equipment_lines: crate::equipment_lines::EquipmentLineCatalogue,
    /// Validated 洗练 declaration (equipment progression v2).
    pub equipment_refine: crate::equipment_progression::refine::RefineRules,
    /// Validated uncapped single-attribute gem inlay declaration.
    pub equipment_inlay: crate::equipment_progression::inlay::InlayRules,
    /// Validated batch equipment recycle declaration.
    pub equipment_recycle: crate::equipment_progression::recycle::RecycleRules,
    /// Selected `Data/Flower.ini` row order used by task-script `SetFlower`.
    pub source_flowers: crate::flowers::SourceFlowerCatalogue,
    /// Versioned selected-source IR and capability-scoped per-player dialogue
    /// executions. The browser receives presentation nodes only.
    pub task_ir: Option<crate::task_ir::TaskIrCatalogue>,
    pub task_objectives: crate::task_objectives::TaskObjectiveCatalogue,
    pub skills: crate::skills::SkillCatalogue,
    pub passability: PassabilityMap,
    /// Exact `.map` TrapN quads, source script-derived transitions, NPC travel
    /// options, prerequisites, and static `GameServer.inc` PK modes.
    pub source_portals: SourcePortalCatalogue,
    /// Immutable MapList and fixed `.npc` definitions retained so selected
    /// `LoadNpc` task calls can construct clean populations after startup.
    pub source_map_npcs: SourceMapNpcCatalogue,
    pub mounts: MountCatalogue,
    /// Operations (design §3.8): the event calendar consulted by the
    /// minute-script dispatcher and the GM start/stop overrides.
    pub event_calendar: crate::operations::calendar::EventCalendar,
    /// Batch 4: 周活跃 chests, 赛季 track and 成就 (`data/goals`). None
    /// when the declarations are not loaded: those features answer
    /// "unavailable".
    pub goals: Option<Arc<crate::goals::GoalRules>>,
    /// TaskNPC.ini / VIP.ini / Task\*.txt / .npc tables behind the ! and ?
    /// marks over NPC heads. None when not loaded: no marks are sent.
    pub npc_task_marks: Option<Arc<crate::npc_task_marks::MarkCatalogue>>,
    /// The actor sprite catalogue (under `data/sprites/`): the sprites
    /// snapshots name for enemies, NPCs and players. Empty until start-up
    /// loads it.
    pub sprites: Arc<crate::snapshot::ActorSpriteCatalogue>,
    /// The mount sprite declaration (under `data/items/`): the mounted
    /// composites. None until start-up loads it: riders are then drawn
    /// without a mount.
    pub mount_render: Option<Arc<crate::mount_render::MountRenderer>>,
    /// 每日委托 reward texts and the 活动任务 declarations, as the task
    /// snapshot and the 活动任务 rows show them. None until start-up loads
    /// the declarations.
    pub afk_display: Option<Arc<crate::afk::activity::Display>>,
}

pub struct World {
    /// Enables deterministic, process-local visual E2E setup commands.
    /// Never inferred from a client request and false in production by default.
    pub debug_simulation: bool,
    /// The dedicated server is shutting down for a restart: sessions save
    /// and close with code 1012, and new connections are refused.
    pub(crate) restarting: bool,
    /// A stop that everybody was told of ([`planned_restart`]).
    planned_restart: Option<planned_restart::PlannedRestart>,
    /// The number of this run of a dedicated server, which gives the fee of a
    /// broken-off dungeon back (`dungeon/run_fee.rs`).
    pub(crate) returns_run_fees: Option<u64>,
    /// When this dedicated server started; it opens the stalls of the last
    /// one again (`world/kept_stalls.rs`).
    pub(crate) started_at_ms: Option<u64>,
    /// Characters whose players chose 退出游戏, until they have left. They
    /// give up a paid run; a lost connection does not (`dungeon/run_fee.rs`).
    pub(crate) quitting: std::collections::HashSet<String>,
    /// Deterministic gameplay entropy for declaration-driven E2E worlds.
    /// This is accepted only together with `debug_simulation`; production
    /// sessions continue to use operating-system entropy.
    pub debug_random_seed: Option<u64>,
    pub(crate) debug_random_counter: u64,
    /// Injected monotonic time source for all gameplay scheduling. Network and
    /// storage I/O deliberately remain on wall time while this clock is paused.
    pub simulation_clock: SharedSimulationClock,
    pub(crate) debug_world_tick_phase: DebugWorldTickPhase,
    pub(crate) debug_assistant_poll_phase: HashMap<String, DebugAssistantPollPhase>,
    /// The world tick runs; there is only one.
    ticking: bool,
    pub(crate) work_stats: owner::WorkStats,
    pub maps: HashMap<String, MapInstance>,
    /// O(1) index from owner character name to the map holding their active
    /// runtime pet (`EntityKind::Pet`).
    owned_pet_maps: HashMap<String, String>,
    /// O(1) index from owner character name to the map holding their active
    /// runtime summon (`EntityKind::Summon`).
    owned_summon_maps: HashMap<String, String>,
    /// The game's read-only catalogues (`GameData`), shared by
    /// everyone.
    pub data: Arc<GameData>,
    pub online: online::OnlinePlayers, // name → live state
    /// Source `m_GameServer`/`LinkList` accept order. Unlike `online`, this
    /// includes connections still in version/login/character-select phases.
    source_connection_order: Vec<String>,
    /// Non-null `KmTcpLink::m_Spc` analogue for accepted connections that have
    /// selected and admitted a character.
    source_connection_players: HashMap<String, String>,
    /// Source `m_PlayerList` traversal order and each player's connection-time
    /// phase for the 10-second `FindNpcAttackSpc` boundary.
    npc_detection_order: Vec<String>,
    npc_detection_ticks: HashMap<String, u8>,
    /// Source `KsMap::m_SpcList` order and the last observed map membership
    /// for each process-owned player. A map transition removes the old node
    /// and appends it to the destination tail.
    source_map_player_order: HashMap<String, Vec<String>>,
    source_player_maps: HashMap<String, String>,
    /// Selected `GameServer.ini` `怪物主动模式`; defaults enabled.
    pub npc_find_players: bool,
    /// Global phase for the source 10-second `ProcessMapNpc` pass.
    npc_map_ticks: u8,
    /// Source client `NpcRandomRun` idle wander (one call per player every
    /// 4 s). Off by default so unit worlds keep their monsters still; the
    /// production runtime turns it on outside debug simulation.
    pub npc_random_run: bool,
    npc_random_run_ticks: u8,
    /// Source `m_Top1000` (全区排名), name to 1-based level rank, reloaded
    /// at start-up and every 15 minutes; login copies it into `PlayerState::rank`.
    pub(crate) source_level_ranks: HashMap<String, i32>,
    /// Cached top-10 rows for `C2sTopTenRequest` categories (`0,1,3,4,5,7,8`),
    /// refreshed at start-up and every 15 minutes with live online overlay.
    pub(crate) ranking_cache: crate::ranking::RankingCache,
    /// Every online character's typed delivery lanes (`world::mailboxes`).
    pub(crate) mailboxes: mailboxes::Mailboxes,
    pending_npc_hits: Vec<PendingNpcHit>,
    /// Source `KsSpc::m_HurtList` entries queued by `SpcPkMpc` for player
    /// skills; `tick_once` resolves them like `DelSpcHurt`.
    pub(crate) pending_pvp_hurts: Vec<crate::world::pvp_skill::PendingPvpHurt>,
    /// Process-local invitation and active state for selected-client direct
    /// player trade. Durable character rows change only at final two-row CAS.
    pub direct_trades: crate::direct_trade::DirectTradeRegistry,
    /// Process-local server-owned assistant execution state. Durable user
    /// configuration remains in `PlayerState::assistant_profile` and is
    /// snapshotted independently through the storage layer.
    pub(crate) assistant_runtimes: crate::assistant::AssistantRuntimes,
    /// Newest source item receipt id whose RecvSpcGetItem line each character
    /// was shown. Owner and `online` copies can both carry one receipt.
    pub(crate) item_receipt_line_watermarks: HashMap<String, u64>,
    pub(crate) next_assistant_run_id: u64,
    pub(crate) assistant_navigations: HashMap<String, crate::assistant::NavigationExecution>,
    /// Process-local source `emSwapItem` execution. The selected kind is a
    /// closed value; item names, coordinates and scripts are server-owned.
    pub(crate) assistant_exchanges: HashMap<String, assistant_exchange::Runtime>,
    pub(crate) next_assistant_movement_id: u64,
    /// Process-local private map instances (副本) and the 通天塔 declaration.
    pub(crate) dungeons: crate::dungeon::DungeonRegistry,
    /// One pending proposal per target character. Proposals are process-local
    /// capabilities and are consumed by `MarryAccept`.
    pub pending_marriage_proposals: HashMap<String, String>,
    /// Party invitations by target character. Invitations are process-local
    /// capabilities and are consumed by `TeamAccept`.
    pub pending_party_invites: open_requests::OpenRequests,
    /// Source Team.cpp applications by party leader. Applications are
    /// process-local capabilities consumed by AcceptApplication.
    pub pending_party_applications: open_requests::OpenRequests,
    /// Source Friend.cpp AddFriendPassive requests by target.  This is a
    /// transient connection capability; durable lists change only on accept.
    pub pending_friend_invites: open_requests::OpenRequests,
    /// Requests for a direct trade by the player asked; `direct_trades` only
    /// sees the one that is accepted.
    pub pending_trade_requests: open_requests::OpenRequests,
    /// Who owns each online character (the engine's account-level online
    /// table, `engine_session::online`): a linked session (`owners.linked`)
    /// or an owner without a client (`owners.parked`: a character
    /// kept for a newer login). Character display names are
    /// globally unique in the Windows runtime, so it is keyed by name; an
    /// account owns at most one character.
    pub(crate) owners: CharacterOwners,
    /// Recent account takeovers (guards against legacy auto-reconnect).
    pub(crate) recent_takeovers: recent_takeovers::RecentTakeovers,
    /// On-demand diagnostic log upload requests (3.0.8).
    pub(crate) diag_logs: crate::diag_log::DiagLogLedger,
    /// 3.0.8 anti-alt IP index: account -> known login IPs loaded from `account_login_ips`.
    pub(crate) account_login_ips: HashMap<String, std::collections::HashSet<String>>,
    /// 3.0.8 self-defense ledger: `(aggressor_name, victim_name) -> last hostile hit unix ms`.
    pub(crate) feud_attacks: HashMap<(String, String), u64>,
    /// Characters whose disconnect save is being written outside the world
    /// lock. They stay in `owners.linked` (so admission keeps waiting)
    /// until the write has ended; a forced takeover release skips them.
    pub parties: PartyList,
    /// Mutable global `DropItem.txt`/`TaskItem.txt` row order.
    pub source_drops: SourceDropCatalogue,
    /// Converted `m_DieScript` catalogue plus the Windows server's process-wide
    /// script variables and duplicate-reward log.
    pub source_death_scripts: SourceDeathScriptCatalogue,
    /// Source `OnTimerEvent` uptime phase for the process-wide `m_TaskList`.
    /// The list is volatile across restart and clears every 86,400 one-second
    /// ticks rather than at a wall-clock calendar boundary.
    source_reward_timer_ticks: u32,
    /// Selected minute script's process-global `$国庆攻城` value. The source
    /// resets it before the Sunday window, advances to one after the first
    /// four-gate wave, then to two after the proxy wave appears.
    source_monster_siege_state: u8,
    /// Selected `TMainForm::m_AddTeamExp`: process-volatile contributor-count
    /// cap for the NPC-kill activity multiplier. Zero and one both disable it.
    pub(crate) source_team_exp_limit: i32,
    /// Players whose 欧冶子 upgrade window is open, keyed by name, with the
    /// map the dialogue opened it on. Transient; never persisted.
    pub equipment_upgrade_windows: HashMap<String, String>,
    /// 洗练 candidates held between a roll and keep/discard, keyed by player
    /// name. Transient; a closed window or a disconnect drops them.
    pub equipment_refine_pending:
        HashMap<String, crate::equipment_progression::refine::PendingRefine>,
    /// Mutable selected `DigItem.txt`/`GetItem.txt` key-list order.
    pub source_gathering: crate::gathering::SourceGatheringCatalogue,
    pub task_dialogues: task_dialogues::TaskDialogues,
    /// Per-connection selected-client `KmScript::m_VarList` integers. These
    /// survive client script loads but are cleared when the authenticated
    /// character connection closes; they are never serialized to durable storage.
    pub client_script_variables: HashMap<String, HashMap<String, i64>>,
    pub guilds: GuildRegistry,
    guild_revision: i64,
    snapshot_sink: Option<crate::storage_snapshot::GameSaves>,
    pub(crate) saving_rules: crate::storage_snapshot::SavingRules,
    /// A session's turn is going on; its saves leave at its end.
    in_turn: bool,
    /// Characters whose client is told of a change only once it is in
    /// storage (see [`World::answer_after_saves`]).
    answers_after_saves: HashMap<String, crate::storage_snapshot::Saved>,
    /// 礼包码: who may still use which.
    pub(crate) gift_codes: crate::gift_codes::GiftCodes,
    pub(crate) holiday_gifts: crate::holiday_gifts::HolidayGifts,
    /// 问题反馈 of the players.
    pub(crate) feedback: crate::feedback::FeedbackDesk,
    /// Who may trade.
    pub(crate) trading: crate::trading::TradingRules,
    /// How far pets go, and how hard they hit players.
    pub(crate) pet_rules: crate::pet_rules::PetRules,
    /// What couples get for fighting side by side.
    pub(crate) couples: crate::couple_rules::CoupleRules,
    /// Who may use 回城卷轴 and its like now.
    pub(crate) travel: crate::travel_scrolls::Travel,
    pub(crate) assistant_sight: crate::assistant::sight::Sight,
    /// The odds of the 八仙 ring.
    pub(crate) quest_ring: Arc<crate::quest_ring::QuestRingRules>,
    /// The character whose turn this is, if its client hears of the turn
    /// only once what it saved is in storage.
    answer_once_saved: Option<String>,
    /// Storage jobs whose result a session waits for as an event
    /// (`engine_persist::writer`), run in order on one thread.
    pub(crate) storage_writer: engine_persist::writer::Writer,
    /// The durable row revision of each character with an owner, the one
    /// its next revision-checked commit compares against (stage 3a). An
    /// owner keeps its own copy in step at every handler; revisions only
    /// grow, so the newer of two copies is the larger.
    pub(crate) storage_revisions: HashMap<String, i64>,
    /// Characters the admin tool changed in storage ([`Self::note_offline_edit`]).
    pub(crate) offline_edits: HashMap<String, saves::OfflineEdit>,
    pub(crate) character_names: crate::character_names::CharacterNames,
    pub(crate) workers: worker_steps::Workers,
    /// `MAP_EVENTS_BROADCAST` when the world last delivered map events.
    map_events_delivered: u64,
    /// True once the production 25 Hz owner tick loop has started; coalesces
    /// `deliver_map_events` onto the 40 ms world frame instead of flushing on
    /// every lease drop. Disabled in passive unit tests and debug simulation.
    tick_coalesces_map_events: bool,
    /// Each connected session's view, while the session is not in a
    /// handler ([`SessionView`]).
    pub(crate) session_views: HashMap<String, SessionView>,
    /// 活跃度 chest claimers per account for the current day (decision 5),
    /// seeded from the reward ledger at startup.
    pub(crate) reward_claims: crate::rewards::AccountChestClaims,
    /// The newest reward ledger rows recorded by this process (GM/tests);
    /// the durable copy goes through the snapshot sink.
    pub(crate) reward_ledger_recent:
        std::collections::VecDeque<crate::rewards::ledger::RewardLedgerEntry>,
    pub(crate) event_overrides:
        HashMap<crate::operations::calendar::MinuteEvent, crate::operations::EventOverride>,
    /// Counter of GM grants to all online characters (ledger detail).
    pub(crate) next_gm_grant: u64,
    /// Open 活动大使 menus by character name.
    pub(crate) ambassador_dialogues:
        HashMap<String, crate::rewards::ambassador::AmbassadorDialogue>,
    pub(crate) next_ambassador_interaction: u64,
    /// 挂机 batch 3: 每日委托 declaration and online efficiency baselines
    /// (`crate::afk`).
    pub(crate) afk: crate::afk::AfkRegistry,
    /// Anchor for the source server's global 1 Hz `TIME_PERIODIC` tick. Every
    /// online player's movement checkpoint counter resets on these boundaries.
    pub movement_timer_epoch: Instant,
    /// Authoritative XLQY 3.0 runtime service (startup-loaded dynamic rates,
    /// 90-min 华中「灵气潮汐」, World Bosses, infinite bag, gacha, weekly Tower),
    /// stored behind [`crate::v3_service::V3RuntimeService`] so [`SharedWorld::v3`] can
    /// serve V3 economy / bag / gacha / alchemy traffic outside `world.lease()`.
    pub v3: crate::v3_service::V3RuntimeService,
}

/// Selected Windows chat routing result before transport delivery.

impl World {
    /// The read-only data, to fill at start-up or in a test. Panics once
    /// anything else holds it: after start-up it never changes.
    pub fn data_mut(&mut self) -> &mut GameData {
        Arc::get_mut(&mut self.data)
            .expect("game data is shared; it can only change before start-up ends")
    }

    /// [`Self::data_mut`] for debug tools that may run after start-up:
    /// `None` once anything else holds the data.
    pub fn try_data_mut(&mut self) -> Option<&mut GameData> {
        Arc::get_mut(&mut self.data)
    }

    pub fn new(
        npc_templates: HashMap<String, NpcTemplate>,
        skills: crate::skills::SkillCatalogue,
        passability: PassabilityMap,
        mounts: MountCatalogue,
    ) -> Self {
        Self {
            debug_simulation: false,
            restarting: false,
            planned_restart: None,
            returns_run_fees: None,
            started_at_ms: None,
            quitting: Default::default(),
            debug_random_seed: None,
            debug_random_counter: 0,
            simulation_clock: engine_clock::system_clock(),
            debug_world_tick_phase: DebugWorldTickPhase::default(),
            debug_assistant_poll_phase: HashMap::new(),
            ticking: false,
            work_stats: Default::default(),
            maps: HashMap::new(),
            owned_pet_maps: HashMap::new(),
            owned_summon_maps: HashMap::new(),
            data: Arc::new(GameData {
                npc_templates: npc_templates
                    .into_iter()
                    .map(|(id, template)| (id, Arc::new(template)))
                    .collect(),
                login_catalogues: Default::default(),
                pk_rules: crate::social::PkRules::default(),
                items: ItemCatalogue::default(),
                pets: crate::pets::PetCatalogue::default(),
                shops: crate::shop::ShopCatalogue::default(),
                crafting: crate::crafting::CraftingCatalogue::default(),
                equipment_lines: crate::equipment_lines::EquipmentLineCatalogue::default(),
                equipment_refine: Default::default(),
                equipment_inlay: Default::default(),
                equipment_recycle: Default::default(),
                source_flowers: crate::flowers::SourceFlowerCatalogue::default(),
                task_ir: None,
                task_objectives: crate::task_objectives::TaskObjectiveCatalogue::default(),
                skills,
                passability,
                source_portals: SourcePortalCatalogue::default(),
                source_map_npcs: SourceMapNpcCatalogue::default(),
                mounts,
                event_calendar: Default::default(),
                goals: crate::goals::initial_rules(),
                npc_task_marks: crate::npc_task_marks::initial_catalogue(),
                sprites: crate::snapshot::initial_sprite_catalogue(),
                mount_render: crate::mount_render::initial(),
                afk_display: crate::afk::activity::initial_display(),
            }),
            online: online::OnlinePlayers::default(),
            source_connection_order: Vec::new(),
            source_connection_players: HashMap::new(),
            npc_detection_order: Vec::new(),
            npc_detection_ticks: HashMap::new(),
            source_map_player_order: HashMap::new(),
            source_player_maps: HashMap::new(),
            npc_find_players: true,
            npc_map_ticks: 0,
            npc_random_run: false,
            npc_random_run_ticks: 0,
            source_level_ranks: HashMap::new(),
            ranking_cache: crate::ranking::RankingCache::default(),
            mailboxes: Default::default(),
            pending_npc_hits: Vec::new(),
            pending_pvp_hurts: Vec::new(),
            direct_trades: crate::direct_trade::new_registry(),
            assistant_runtimes: crate::assistant::AssistantRuntimes::new(),
            item_receipt_line_watermarks: HashMap::new(),
            next_assistant_run_id: 0,
            assistant_navigations: HashMap::new(),
            assistant_exchanges: HashMap::new(),
            next_assistant_movement_id: 0,
            dungeons: crate::dungeon::DungeonRegistry::default(),
            pending_marriage_proposals: HashMap::new(),
            pending_party_invites: Default::default(),
            pending_party_applications: Default::default(),
            pending_friend_invites: Default::default(),
            pending_trade_requests: Default::default(),
            owners: CharacterOwners::default(),
            recent_takeovers: Default::default(),
            diag_logs: Default::default(),
            account_login_ips: HashMap::new(),
            feud_attacks: HashMap::new(),
            parties: PartyList::new(),
            source_drops: SourceDropCatalogue::default(),
            source_death_scripts: SourceDeathScriptCatalogue::default(),
            source_reward_timer_ticks: 0,
            source_monster_siege_state: 0,
            source_team_exp_limit: 0,
            equipment_upgrade_windows: HashMap::new(),
            equipment_refine_pending: HashMap::new(),
            source_gathering: crate::gathering::SourceGatheringCatalogue::default(),
            task_dialogues: task_dialogues::TaskDialogues::new(),
            client_script_variables: HashMap::new(),
            guilds: GuildRegistry::new(),
            guild_revision: 0,
            snapshot_sink: None,
            saving_rules: Default::default(),
            in_turn: false,
            answers_after_saves: HashMap::new(),
            gift_codes: Default::default(),
            holiday_gifts: Default::default(),
            feedback: Default::default(),
            trading: Default::default(),
            pet_rules: Default::default(),
            couples: Default::default(),
            travel: Default::default(),
            assistant_sight: Default::default(),
            quest_ring: Default::default(),
            answer_once_saved: None,
            storage_writer: engine_persist::writer::Writer::start("xlqy-storage")
                .expect("start the storage writer thread"),
            storage_revisions: HashMap::new(),
            offline_edits: HashMap::new(),
            character_names: Default::default(),
            workers: Default::default(),
            map_events_delivered: 0,
            tick_coalesces_map_events: false,
            session_views: HashMap::new(),
            reward_claims: Default::default(),
            reward_ledger_recent: Default::default(),
            event_overrides: HashMap::new(),
            next_gm_grant: 0,
            ambassador_dialogues: HashMap::new(),
            next_ambassador_interaction: 0,
            afk: Default::default(),
            movement_timer_epoch: Instant::now(),
            v3: crate::v3_service::V3RuntimeService::without_storage(),
        }
    }

    pub fn set_simulation_clock(&mut self, clock: SharedSimulationClock) {
        self.movement_timer_epoch = clock.now();
        self.simulation_clock = clock;
    }

    pub(crate) fn set_snapshot_sink(&mut self, sink: crate::storage_snapshot::SnapshotSink) {
        self.snapshot_sink = Some(crate::storage_snapshot::GameSaves::new(sink));
    }

    /// The saver, for a task outside the game that waits until a character
    /// is in storage.
    pub(crate) fn snapshot_sink(&self) -> Option<crate::storage_snapshot::SnapshotSink> {
        self.snapshot_sink.as_ref().map(|saves| saves.sink())
    }
}

mod map_event;
pub(crate) use map_event::MapEvent;
mod owner;
pub(crate) use owner::LongestTurn;
mod saves;
pub(crate) use saves::SavingFailed;
mod shared;
pub use shared::{share, SharedWorld};

#[cfg(test)]
mod map_delivery_tests;

#[cfg(test)]
mod session_view_tests;

#[cfg(test)]
mod tests;
