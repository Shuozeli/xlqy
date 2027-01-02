use super::{
    EntityInteraction, EntityKind, EntityState, Gender, ItemSlot, Profession, RuntimeEffects,
};
use crate::wu_xing::WuXing;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// ── NPC template (loaded from data/monsters/*.json) ───────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcTemplate {
    /// Stable catalogue identity. Display names are presentation data, not keys.
    #[serde(default)]
    pub template_id: String,
    /// True when the template was loaded through the source `NpcList.txt`
    /// `GetNpcData` path. Placement-only records keep the `KsNpc::Init`
    /// defaults instead.
    #[serde(default)]
    pub npc_list_backed: bool,
    #[serde(default)]
    pub entity_kind: EntityKind,
    #[serde(default)]
    pub chr_file: String,
    #[serde(default)]
    pub death_script: String,
    #[serde(default)]
    pub interaction: EntityInteraction,
    /// Exact original `ACT_*` numeric value from `NpcList.txt`.
    #[serde(default)]
    pub source_action: u8,
    #[serde(default)]
    pub source_type: u8,
    #[serde(default)]
    pub source_class: u8,
    /// Exact source element number: 0=random at load, 1=Metal ... 5=Earth.
    #[serde(default)]
    pub source_wu_xing: u8,
    #[serde(default)]
    pub fixed_position: bool,
    pub name: String,
    pub level: u8,
    pub life_max: i32,
    /// Original `NpcList.txt` 命中 value.
    #[serde(default)]
    pub accuracy: i32,
    /// Original `NpcList.txt` 闪避 value.
    #[serde(default)]
    pub dodge: i32,
    pub phys_atk: i32,
    pub phys_def: i32,
    #[serde(default)]
    pub magic_atk: i32,
    #[serde(default)]
    pub magic_def: i32,
    #[serde(default)]
    pub fire_atk: i32,
    #[serde(default)]
    pub fire_def: i32,
    #[serde(default)]
    pub lightning_atk: i32,
    #[serde(default)]
    pub lightning_def: i32,
    #[serde(default)]
    pub ice_atk: i32,
    #[serde(default)]
    pub ice_def: i32,
    #[serde(default)]
    pub poison_atk: i32,
    #[serde(default)]
    pub poison_def: i32,
    pub element: WuXing,
    #[serde(default)]
    pub speed: u8,
    /// Exact client `.chr` `[Init] 飞行` flag. Flying NPC-like entities may
    /// traverse `LOW_OBST` cells but still cannot traverse `MAP_OBST`.
    #[serde(default)]
    pub flying: bool,
    #[serde(default)]
    pub attack_interval_secs: u32,
    #[serde(default)]
    pub magic_count: u8,
    #[serde(default)]
    pub magic_level: u8,
    #[serde(default)]
    pub magic_interval_secs: u32,
    #[serde(default)]
    pub magic_files: Vec<String>,
    /// 0=friendly/task object, 1=ordinary enemy, 2=classed enemy/boss.
    /// Passive versus active acquisition is the separate exact source action.
    pub behavior: u8,
    #[serde(default)]
    pub source_respawn_secs: u32,
    pub respawn_secs: u32,
    #[serde(default)]
    pub min_drop_count: u8,
    #[serde(default)]
    pub max_drop_count: u8,
    #[serde(default)]
    pub immune_slow: bool,
    #[serde(default)]
    pub immune_fixup: bool,
    #[serde(default)]
    pub immune_faint: bool,
    pub exp_reward: i64,
    /// Exact `DropItem.txt` section key, or empty when the source has none.
    pub drop_table: String,
}

// ── NPC instance (live, one per spawn) ───────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcContribution {
    pub player_name: String,
    pub damage: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcSpawnOrigin {
    #[default]
    Runtime,
    Fixed,
    MapList,
    /// Remake quest-target overlay (`world::quest_target_spawns`): a quest
    /// kill target the source only created by task script, kept as a fixed
    /// spawn.
    QuestTargetOverlay,
    /// Remake always-open treasure-cave roster
    /// (`world::source_activity_minute::always_open`): a timed activity row
    /// kept on its map as an ordinary respawning monster.
    AlwaysOpenActivity,
}

/// Exact source location that produced one live NPC slot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NpcSpawnProvenance {
    pub origin: NpcSpawnOrigin,
    pub source_file: String,
    /// Fixed `.npc` section or `MapList.txt` row, depending on `origin`.
    pub source_index: u32,
    /// One-based deterministic slot within a `MapList.txt` count.
    pub source_slot: u32,
}

/// Source `KsNpc::m_AppeAct`: which entity owned by `target_player` the NPC
/// is pursuing. Pets and summons share their owner's player name in the
/// Windows protocol, so the kind must remain a separate runtime value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum NpcTargetKind {
    #[default]
    Player = 0,
    Pet = 1,
    Summon = 2,
}

#[derive(Debug, Clone)]
pub struct NpcInstance {
    /// Runtime entity identity used by commands and snapshots.
    pub id: String,
    /// Stable identity of the source placement that created this entity.
    pub spawn_id: String,
    /// Exact owning character name for transient pet/summon entities. Empty
    /// for source map NPCs. This runtime relationship is intentionally not
    /// part of durable player serialization.
    pub owner_name: String,
    pub entity_kind: EntityKind,
    pub chr_file: String,
    pub direction: u8,
    pub state: EntityState,
    pub interaction: EntityInteraction,
    pub source_action: u8,
    pub anchor_x: u16,
    pub anchor_y: u16,
    pub has_anchor: bool,
    pub home_x: u16,
    pub home_y: u16,
    pub provenance: NpcSpawnProvenance,
    /// Immutable source template shared by every runtime slot with the same
    /// template identity. A source world can contain tens of thousands of
    /// MapList slots; cloning every owned string/vector per slot multiplies
    /// startup memory by hundreds of MiB. Debug/test-only mutations must use
    /// `Arc::make_mut`, preserving per-instance copy-on-write semantics.
    pub template: Arc<NpcTemplate>,
    /// Per-instance source element. `NpcList` zero values are randomized once
    /// at map load and retained across respawns.
    pub element: WuXing,
    pub hp: i32,
    pub x: u16,
    pub y: u16,
    pub relive_timer: u32, // seconds until respawn (>0 means dead)
    /// Remaining `m_ReliveTime` lifetime for source type-1 task NPCs. Zero
    /// denotes an ordinary persistent map entity.
    pub temporary_lifetime_secs: u32,
    /// Source `KsNpc::m_Timer` while alive. It advances on the global
    /// one-second active-NPC pass and drives both physical and magic cadence.
    pub ai_timer: u32,
    /// A killed NPC that was in the source active list receives one final
    /// effect tick and then `NpcSkillEffect(..., 100000)` on the next pass.
    pub death_effect_cleanup_pending: bool,
    /// NPC state/debuff slots are runtime-only and are cleared on death or
    /// when the NPC stops combat in the selected server.
    pub effects: RuntimeEffects,
    /// Empty while idle; otherwise the exact source player/owner name held in
    /// `KsNpc::m_SpcName`.
    pub target_player: String,
    pub target_kind: NpcTargetKind,
    /// Client-side `KmNpc::m_Object` equivalent for an owner-controlled pet or
    /// summon. Map NPCs keep this empty and continue to use
    /// `target_player`/`target_kind`; owned entities need the stable runtime
    /// identity because their target can be an NPC, player, pet, or summon.
    pub owned_target_id: String,
    /// Membership in the selected server's process-wide `m_ActNpcList`.
    ///
    /// This cannot be inferred solely from `target_player`: `RandomNpcPos`
    /// removes an NPC from the active list without clearing `m_SpcName`, and
    /// `SendNpcToMap` does not add it back.
    pub active_ai: bool,
    /// Source `m_SpcList`, kept in first-hit order. Damage is the applied
    /// (life-capped) amount accumulated across player, pet, and summon hits.
    pub contributions: Vec<NpcContribution>,
    /// Original pet species name (e.g. `"齐天大圣"`) for `EntityKind::Pet`; empty otherwise.
    pub pet_species: String,
    /// Active pet transmog appearance name (e.g. `"冬之仙子"`); empty when not transmogged.
    pub transmog_skin: String,
}

impl NpcInstance {
    pub fn template_mut(&mut self) -> &mut NpcTemplate {
        Arc::make_mut(&mut self.template)
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0 && self.relive_timer == 0
    }

    /// Source `KsNpc::AddToSpcList` (KsNpc.cpp:59). Every accepted
    /// `NpcBeAttackBySpc` call adds the attacker, including a zero-damage hit
    /// or debuff, so such players still share kill EXP and the team count.
    pub fn record_contribution(&mut self, player_name: &str, damage: i32) {
        let damage = damage.max(0);
        if let Some(entry) = self
            .contributions
            .iter_mut()
            .find(|entry| entry.player_name == player_name)
        {
            entry.damage = entry.damage.saturating_add(damage);
        } else {
            self.contributions.push(NpcContribution {
                player_name: player_name.to_string(),
                damage,
            });
        }
    }

    /// Apply the source retaliation/hate decision after a player-owned hit.
    /// An idle NPC always retaliates. Once engaged, it switches to the player
    /// who currently owns the strictly greatest accumulated damage; equal
    /// totals retain the first contributor because `NpcHateSpc` uses `>`.
    pub fn select_player_target_after_attack(&mut self, player_name: &str) -> bool {
        if self.target_player.is_empty() {
            self.target_player = player_name.to_string();
            self.target_kind = NpcTargetKind::Player;
            self.active_ai = true;
            return true;
        }
        if self.target_player == player_name {
            return false;
        }
        let mut highest = None;
        let mut highest_damage = 0;
        for entry in &self.contributions {
            if entry.damage > highest_damage {
                highest = Some(entry.player_name.as_str());
                highest_damage = entry.damage;
            }
        }
        if highest == Some(player_name) {
            self.target_player = player_name.to_string();
            self.target_kind = NpcTargetKind::Player;
            return true;
        }
        false
    }

    pub fn clear_target(&mut self) -> bool {
        if self.target_player.is_empty() && !self.active_ai {
            return false;
        }
        self.target_player.clear();
        self.target_kind = NpcTargetKind::Player;
        self.active_ai = false;
        true
    }
}

// ── Floor item ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FloorItem {
    /// Source-style ten-character opaque map identity used for pickup.
    pub id: String,
    /// Complete source item instance. Windows `NM_MAP_ITEM` carries the item
    /// record itself; pickup must not recreate it from only a display name.
    pub item: ItemSlot,
    pub x: u16,
    pub y: u16,
    /// Owner player name; empty = anyone may pick up.
    pub owner: String,
    /// Remaining source seconds before ownership protection clears.
    pub protect_ticks: i32,
    /// Remaining source seconds before auto-despawn.
    pub life_ticks: i32,
    /// Account of the red player who dropped this item on PvP death (empty for normal drops).
    /// Used in 3.0.8 to block same-IP accounts from picking up a red player's dropped gear.
    pub dropped_by_account: String,
}

// ── Protocol messages (lightweight in-memory; not FlatBuffers structs) ────────

/// Brief character info for the char-select screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharBrief {
    pub name: String,
    pub level: u8,
    pub profession: Profession,
    pub gender: Gender,
    pub map: String,
    pub portrait: u8,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FriendRelationKind {
    Enemy,
    Blocked,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveCommandKind {
    Start,
    Checkpoint,
    Stop,
    Cancel,
    TeleportRequest,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveInputKind {
    Unknown,
    ClickToMove,
    Keyboard,
    AutoPath,
    Scripted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveAckKind {
    Ack,
    Stale,
    Correction,
    Resync,
    Rejected,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveRejectReason {
    None,
    StaleSequence,
    InvalidMap,
    Blocked,
    SpeedLimit,
    TooFarFromConfirmed,
    SessionNotReady,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EntityMoveKind {
    Start,
    Checkpoint,
    Stop,
    Teleport,
    Despawn,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MotionPlanSource {
    Manual,
    Assistant,
    Scripted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MotionStopReason {
    Arrived,
    ManualOverride,
    Replanned,
    Blocked,
    ActorStateChanged,
    MapChanged,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct MovePoint {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MoveCommand {
    pub client_move_seq: u32,
    pub client_time_ms: u64,
    pub map_id: String,
    pub kind: MoveCommandKind,
    pub input: MoveInputKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MoveAck {
    pub acked_client_move_seq: u32,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub map_id: String,
    pub kind: MoveAckKind,
    pub reason: MoveRejectReason,
    pub position: MovePoint,
    pub direction: u8,
    pub speed: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntityMovement {
    pub entity_id: String,
    pub map_id: String,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub kind: EntityMoveKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActorMotionPlan {
    pub movement_id: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_started_at_ms: u64,
    pub from: MovePoint,
    pub waypoints: Vec<MovePoint>,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
    pub source: MotionPlanSource,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
    /// Original DoRun request, not the path's effective endpoint.
    #[serde(default)]
    pub requested_destination: Option<MovePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActorRunReaffirmed {
    pub movement_id: u64,
    pub reaffirm_seq: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_time_ms: u64,
    pub position: MovePoint,
    /// Raw DoRun destination, not the path's effective endpoint.
    pub destination: MovePoint,
    pub speed: u16,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildDecision {
    Reject,
    Accept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildViewScope {
    Own,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildOperation {
    Inspect,
    Create,
    Apply,
    DecideApplication,
    Invite,
    DecideInvitation,
    PublishNotice,
    DeleteNotice,
    AssignRank,
    AssignTitle,
    Kick,
    Leave,
    TransferMaster,
    Dissolve,
    Donate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildMemberDeltaKind {
    Upsert,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildNoticeDeltaKind {
    Upsert,
    Remove,
}

