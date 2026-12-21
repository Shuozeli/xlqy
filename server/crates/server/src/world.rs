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

mod client_view;
mod combat_rules;
pub(crate) mod companion_control;
mod floor_projection;
mod forced_attack;
pub(crate) mod mailboxes;
mod npc_index;
pub(crate) mod npc_magic_presentation;
mod near_notice;
mod npc_navigation;
mod npc_wander;
mod pickup_showcase;
pub(crate) mod pvp_skill;
pub(crate) mod quest_target_spawns;
pub(crate) mod assistant_exchange;
pub(crate) mod recent_takeovers;
pub(crate) mod social_notices;
pub(crate) mod task_dialogues;
pub(crate) mod team_projection;
mod source_activity_minute;
#[cfg(test)]
mod edge_visibility_tests;
#[cfg(test)]
mod near_refresh_traffic_tests;
pub use client_view::{ClientView, MapPixelSize};
#[cfg(test)]
use npc_navigation::NavigationFrame;
use npc_navigation::{NpcNavigationRoute, NpcNavigationState};
pub(crate) use source_activity_minute::welfare_kill_class;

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
/// `GmRandom(1, m_MagicNum)` selects key `法术文件N` (GameMain.cpp:19094).
/// `magic_files[N - 1]` holds that key; an absent/empty key yields the empty
/// file the source still casts (its hurt then carries no skill effect).
pub(crate) fn source_npc_magic_file(template: &NpcTemplate, rng: &mut impl Rng) -> String {
    let number = rng.gen_range(1..=usize::from(template.magic_count.max(1)));
    template
        .magic_files
        .get(number - 1)
        .cloned()
        .unwrap_or_default()
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityIntent {
    Talk,
    Attack,
    Item,
    Dig,
    Gather,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityTargetError {
    UnknownMap,
    UnknownOrCrossMapEntity,
    WrongKind,
    WrongInteraction,
    InvalidState,
    OutOfRange,
    BlockedPath,
}

/// Per-connection copy of the original server's nearby-entity list.
///
/// The complete list is rebuilt after the player moves beyond the source
/// half-window threshold. Between rebuilds, map events are converted into
/// enter/change/leave deltas relative to this session only.
#[derive(Debug, Clone)]
pub struct SessionVisibility {
    viewer_name: String,
    viewer_id: String,
    map_id: String,
    /// The client's view at the last complete near-list refresh. Its map
    /// size also clamps every later per-event view on this map.
    origin: ClientView,
    /// Actors introduced to the client: everything its clamped (画面缩放)
    /// camera can show. Wire filtering uses this set.
    visible_ids: engine_sync::Known<String>,
    /// The source `m_NpcList` subset of `visible_ids`: actors the original
    /// player-centred `SendMapNpc` box introduced. The assistant scans only
    /// these, exactly as before the zoomed view widened the wire set.
    source_ids: engine_sync::Known<String>,
    /// Player actors introduced by source team packets. A roster removal
    /// stops future team relays but does not delete an already introduced
    /// actor; only a real map leave (or our own map change) does that.
    team_introduced_players: HashMap<String, NpcView>,
    current_team_member_ids: HashSet<String>,
    /// A former teammate removed by source DeleteMapObject must not be
    /// reintroduced by an older private join packet selected afterward.
    pruned_former_team_player_ids: HashSet<String>,
    /// A queued private far introduction can precede its older map spawn.
    /// Use the authoritative actor for that next map projection instead of
    /// rolling the private introduction back to stale coordinates.
    pending_old_map_departures: HashSet<String>,
    /// Exact client-side `GpMap->m_MpcList` projection. Unlike a fresh range
    /// query, this is retained until the session processes the matching
    /// introduce/change/delete event.
    visible_players: HashMap<String, NpcView>,
    /// Client RecvMapItem uses AddTail: admission order is pickup priority.
    visible_floor_items: Vec<FloorItemView>,
    /// Floor items the source player-centred box admitted (assistant pickup).
    source_floor_ids: HashSet<String>,
    /// AutoPickItem deletes its client node while the server near-list still
    /// remembers the ID. Ordinary nearby refreshes must not introduce it again.
    locally_rejected_floor_ids: HashSet<String>,
}

/// Current server-owned player projection for reconciling the map broadcast
/// channel with the reliable private team channel. It never goes on the wire.
#[derive(Clone)]
pub(crate) struct PlayerLifecycleSnapshot {
    map_id: String,
    npc: NpcView,
    same_party_as_viewer: bool,
}

fn player_lifecycle_event_id(event: &S2cMsg) -> Option<&str> {
    match event {
        S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc }
            if npc.entity_kind == EntityKind::Player =>
        {
            Some(&npc.id)
        }
        S2cMsg::NpcDespawned { id } if id.starts_with("entity/player/") => Some(id),
        _ => None,
    }
}

/// The player a lifecycle event is about, as the world has them now.
pub(crate) fn player_lifecycle_snapshot_for_event_in(
    world: &mut crate::world::World,
    event: &S2cMsg,
    viewer_name: &str,
) -> Option<PlayerLifecycleSnapshot> {
    let name = player_lifecycle_event_id(event)?.strip_prefix("entity/player/")?;
    let player = world.online.get(name)?;
    Some(PlayerLifecycleSnapshot {
        map_id: player.map.clone(),
        npc: player_view(player, &world.data),
        same_party_as_viewer: world.players_share_party(viewer_name, name),
    })
}

impl SessionVisibility {
    #[cfg(test)]
    pub fn new(
        viewer_name: &str,
        map_id: &str,
        origin_x: u16,
        origin_y: u16,
        npcs: &[NpcView],
    ) -> Self {
        Self::new_with_items(
            viewer_name,
            map_id,
            ClientView::player_centred(origin_x, origin_y),
            npcs,
            &[],
        )
    }

    pub fn new_with_items(
        viewer_name: &str,
        map_id: &str,
        origin: ClientView,
        npcs: &[NpcView],
        items: &[FloorItemView],
    ) -> Self {
        let visible_ids: engine_sync::Known<String> = npcs
            .iter()
            .filter(|npc| origin.introduces(npc.x, npc.y))
            .map(|npc| npc.id.clone())
            .collect();
        let source_ids = npcs
            .iter()
            .filter(|npc| visible_ids.knows(&npc.id) && origin.source_introduces(npc.x, npc.y))
            .map(|npc| npc.id.clone())
            .collect();
        let visible_floor_items = Self::source_item_list(items);
        let source_floor_ids = Self::source_floor_ids_in(&visible_floor_items, &origin);
        Self {
            viewer_name: viewer_name.to_string(),
            viewer_id: player_entity_id(viewer_name),
            map_id: map_id.to_string(),
            origin,
            visible_ids,
            source_ids,
            team_introduced_players: npcs
                .iter()
                .filter(|npc| {
                    npc.entity_kind == EntityKind::Player
                        && npc.name != viewer_name
                        && !origin.introduces(npc.x, npc.y)
                })
                .cloned()
                .map(|npc| (npc.id.clone(), npc))
                .collect(),
            current_team_member_ids: HashSet::new(),
            pruned_former_team_player_ids: HashSet::new(),
            pending_old_map_departures: HashSet::new(),
            visible_players: npcs
                .iter()
                .filter(|npc| {
                    npc.entity_kind == xlqy3_shared::models::EntityKind::Player
                        && npc.name != viewer_name
                })
                .cloned()
                .map(|player| (player.name.clone(), player))
                .collect(),
            visible_floor_items,
            source_floor_ids,
            locally_rejected_floor_ids: HashSet::new(),
        }
    }

    /// This session's view of `(x, y)` on its current map: the single
    /// place every introduction / refresh / nearby-broadcast decision of a
    /// session derives its rectangle from.
    pub(crate) fn view_at(&self, x: u16, y: u16) -> ClientView {
        ClientView::at(self.origin.map_size(), x, y)
    }

    /// Refresh before the widest camera (plus the source margin) leaves the
    /// introduction box (`SOURCE_NEAR_REFRESH_*` of camera movement), and at
    /// the latest after the source `SMALL_* / 2` of player movement, so the
    /// assistant's player-centred `m_NpcList` is never staler than the
    /// source's while the camera rests against a map edge.
    pub fn needs_refresh(&self, map_id: &str, x: u16, y: u16) -> bool {
        if self.map_id != map_id {
            return true;
        }
        let view = self.view_at(x, y);
        let (camera_x, camera_y) = view.centre_moved_from(&self.origin);
        camera_x > SOURCE_NEAR_REFRESH_X
            || camera_y > SOURCE_NEAR_REFRESH_Y
            || self.origin.player_x.abs_diff(x) > SOURCE_NPC_VIEW_WIDTH / 2
            || self.origin.player_y.abs_diff(y) > SOURCE_NPC_VIEW_HEIGHT / 2
    }

    /// The original assistant scans the client's introduced `m_NpcList`, not
    /// every authoritative NPC in the map or a fresh distance query. That is
    /// the source player-centred subset, not the wider zoomed wire set.
    pub(crate) fn source_npc_visible(&self, map_id: &str, id: &str) -> bool {
        self.map_id == map_id
            && (self.source_ids.knows(id) || self.team_introduced_players.contains_key(id))
    }

    /// Whether the client itself has this actor (it may be drawn).
    #[cfg(test)]
    pub(crate) fn wire_visible(&self, map_id: &str, id: &str) -> bool {
        self.map_id == map_id
            && (self.visible_ids.knows(id) || self.team_introduced_players.contains_key(id))
    }

    fn insert_visible(&mut self, id: &str, view: &ClientView, x: u16, y: u16) {
        self.visible_ids.introduce(id.to_owned());
        if view.source_introduces(x, y) {
            self.source_ids.introduce(id.to_owned());
        }
    }

    fn remove_visible(&mut self, id: &str) -> bool {
        self.source_ids.forget(id);
        self.visible_ids.forget(id)
    }

    /// Reconcile direct source team introduction/removal packets before a
    /// later near-list snapshot replaces the client's whole entity map.
    /// TeamUpdate affects future relay membership, not actor destruction.
    pub(crate) fn observe_private_event(&mut self, event: &S2cMsg) {
        match event {
            S2cMsg::TeamUpdate { members, .. } => {
                self.current_team_member_ids = members
                    .iter()
                    .filter(|member| member.name != self.viewer_name)
                    .map(|member| player_entity_id(&member.name))
                    .collect();
                self.pruned_former_team_player_ids
                    .retain(|id| !self.current_team_member_ids.contains(id));
                self.pending_old_map_departures
                    .retain(|id| self.current_team_member_ids.contains(id));
                for player in self.visible_players.values() {
                    if self.current_team_member_ids.contains(&player.id) {
                        self.team_introduced_players
                            .insert(player.id.clone(), player.clone());
                    }
                }
            }
            S2cMsg::NpcSpawned { npc }
                if npc.entity_kind == EntityKind::Player && npc.id != self.viewer_id =>
            {
                self.team_introduced_players
                    .insert(npc.id.clone(), npc.clone());
                self.visible_players.insert(npc.name.clone(), npc.clone());
            }
            S2cMsg::NpcDespawned { id } => {
                self.team_introduced_players.remove(id);
                self.remove_visible(id);
                self.visible_players.retain(|_, player| &player.id != id);
            }
            _ => {}
        }
    }

    /// Source sends these packets on one ordered link. Our map and private
    /// queues are independently selected, so reconcile an older private
    /// lifecycle packet before it can roll back a newer map introduction.
    pub(crate) fn reconcile_private_player_lifecycle(
        &mut self,
        event: S2cMsg,
        authoritative: Option<&PlayerLifecycleSnapshot>,
        viewer_x: u16,
        viewer_y: u16,
    ) -> Option<S2cMsg> {
        let view = self.view_at(viewer_x, viewer_y);
        match event {
            S2cMsg::NpcSpawned { npc }
                if npc.entity_kind == EntityKind::Player && npc.id != self.viewer_id =>
            {
                if self.pruned_former_team_player_ids.contains(&npc.id) {
                    return None;
                }
                let current = authoritative
                    .filter(|current| current.map_id == self.map_id && current.npc.id == npc.id)?;
                if !view.introduces(current.npc.x, current.npc.y)
                    && self.visible_ids.knows(&npc.id)
                    && self
                        .visible_players
                        .get(&npc.name)
                        .is_some_and(|presented| view.introduces(presented.x, presented.y))
                {
                    self.pending_old_map_departures.insert(npc.id.clone());
                    // The private introduction now represents the client
                    // actor. The old near-list membership must not linger if
                    // its map departure drained before this private packet.
                    self.remove_visible(&npc.id);
                }
                Some(S2cMsg::NpcSpawned {
                    npc: current.npc.clone(),
                })
            }
            S2cMsg::NpcDespawned { id } if id.starts_with("entity/player/") => {
                let still_source_visible = authoritative.is_some_and(|current| {
                    current.map_id == self.map_id
                        && current.npc.id == id
                        && (view.introduces(current.npc.x, current.npc.y)
                            || current.same_party_as_viewer)
                });
                (!still_source_visible).then_some(S2cMsg::NpcDespawned { id })
            }
            event => Some(event),
        }
    }

    /// The production entry point for map events on every transport. Unit
    /// tests of ordinary near-list filtering still use `filter_map_event`.
    #[cfg(test)]
    pub(crate) async fn filter_map_event_with_world(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        world: &SharedWorld,
    ) -> Option<S2cMsg> {
        self.filter_map_event_in(
            event,
            player_map,
            player_x,
            player_y,
            &mut *world.lease().await,
        )
    }

    /// The part of a map event this session's client is told; the world
    /// settles where a player the event is about is now.
    pub(crate) fn filter_map_event_in(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        world: &mut World,
    ) -> Option<S2cMsg> {
        if player_lifecycle_event_id(&event).is_none() {
            return self.filter_map_event(event, player_map, player_x, player_y);
        }
        let authoritative =
            player_lifecycle_snapshot_for_event_in(world, &event, &self.viewer_name);
        self.filter_map_player_lifecycle(
            event,
            player_map,
            player_x,
            player_y,
            authoritative.as_ref(),
        )
    }

    fn filter_map_player_lifecycle(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        authoritative: Option<&PlayerLifecycleSnapshot>,
    ) -> Option<S2cMsg> {
        match event {
            S2cMsg::NpcSpawned { npc } if npc.entity_kind == EntityKind::Player => {
                let current = authoritative
                    .filter(|current| current.map_id == player_map && current.npc.id == npc.id)?;
                let id = npc.id.clone();
                // Preserve a first source introduction even if the actor ran
                // before this observer drained the map queue. Once the actor
                // has a newer private introduction, its one-shot marker
                // prevents an old map spawn from rolling it back.
                let npc = if self.pending_old_map_departures.remove(&id) {
                    current.npc.clone()
                } else {
                    npc
                };
                let was_near_actor = self.visible_ids.knows(&id);
                let introduced = self.filter_map_event(
                    S2cMsg::NpcSpawned { npc },
                    player_map,
                    player_x,
                    player_y,
                );
                match introduced {
                    // Its preceding stale departure was suppressed, so this
                    // is an update to the still-present client actor.
                    Some(S2cMsg::NpcSpawned { npc }) if was_near_actor => {
                        Some(S2cMsg::NpcChanged { npc })
                    }
                    other => other,
                }
            }
            S2cMsg::NpcChanged { npc } if npc.entity_kind == EntityKind::Player => {
                let current = authoritative
                    .filter(|current| current.map_id == player_map && current.npc.id == npc.id)?;
                let npc = if self.pending_old_map_departures.remove(&npc.id) {
                    current.npc.clone()
                } else {
                    npc
                };
                self.filter_map_event(S2cMsg::NpcChanged { npc }, player_map, player_x, player_y)
            }
            S2cMsg::NpcDespawned { id } if id.starts_with("entity/player/") => {
                self.pending_old_map_departures.remove(&id);
                let view = self.view_at(player_x, player_y);
                let still_source_visible = authoritative.is_some_and(|current| {
                    current.map_id == player_map
                        && current.npc.id == id
                        && (view.introduces(current.npc.x, current.npc.y)
                            || current.same_party_as_viewer)
                });
                if still_source_visible {
                    // The corresponding new introduction has not yet been
                    // selected. Retain the client's current actor until it
                    // arrives instead of making the assistant view disappear.
                    if let Some(current) = authoritative.filter(|current| {
                        view.introduces(current.npc.x, current.npc.y)
                            && self.team_introduced_players.contains_key(&id)
                    }) {
                        self.insert_visible(&id, &view, current.npc.x, current.npc.y);
                    }
                    None
                } else {
                    // A true map exit or logout must also remove an actor
                    // previously introduced through the private team link.
                    // That far actor is not in the nearby `visible_ids` set.
                    let was_near = self.remove_visible(&id);
                    let was_team = self.team_introduced_players.remove(&id).is_some();
                    if was_near || was_team {
                        self.visible_players.retain(|_, npc| npc.id != id);
                        Some(S2cMsg::NpcDespawned { id })
                    } else {
                        None
                    }
                }
            }
            event => self.filter_map_event(event, player_map, player_x, player_y),
        }
    }

    /// Adopt a committed local-player identity before processing the matching
    /// map despawn/spawn pair. This prevents the renamed actor from rendering
    /// its new projection as a nearby remote player.
    pub(crate) fn rename_viewer(&mut self, old_name: &str, new_name: &str) {
        if self.viewer_name != old_name {
            return;
        }
        let old_id = std::mem::replace(&mut self.viewer_id, player_entity_id(new_name));
        self.viewer_name = new_name.to_string();
        self.remove_visible(&old_id);
        self.visible_players.remove(old_name);
    }

    #[cfg(test)]
    pub fn replace(
        &mut self,
        map_id: &str,
        origin_x: u16,
        origin_y: u16,
        npcs: &[NpcView],
    ) -> S2cMsg {
        let origin = if self.map_id == map_id {
            self.view_at(origin_x, origin_y)
        } else {
            ClientView::player_centred(origin_x, origin_y)
        };
        self.replace_with_items(map_id, origin, npcs, &[])
    }

    pub fn replace_with_items(
        &mut self,
        map_id: &str,
        origin: ClientView,
        npcs: &[NpcView],
        items: &[FloorItemView],
    ) -> S2cMsg {
        let mut retained_team = if self.map_id == map_id {
            std::mem::take(&mut self.team_introduced_players)
        } else {
            HashMap::new()
        };
        self.pruned_former_team_player_ids.extend(
            retained_team
                .iter()
                .filter(|(id, player)| {
                    !self.current_team_member_ids.contains(*id)
                        && !npcs.iter().any(|npc| &npc.id == *id)
                        && !origin.retains(player.x, player.y)
                })
                .map(|(id, _)| id.clone()),
        );
        // Client `更新附近` calls DeleteMapObject: an already introduced
        // far player survives while present in TeamList, but a former team
        // member is pruned on this refresh (not on the roster update itself).
        // IsFarAway uses strict > 1024/768, so preserve exact-boundary actors.
        retained_team.retain(|id, player| {
            self.current_team_member_ids.contains(id) || origin.retains(player.x, player.y)
        });
        let locally_rejected = if self.map_id == map_id {
            std::mem::take(&mut self.locally_rejected_floor_ids)
        } else {
            HashSet::new()
        };
        self.reset_with_items(map_id, origin, npcs, items);
        for (id, player) in retained_team {
            self.team_introduced_players
                .entry(id)
                .or_insert_with(|| player.clone());
            self.visible_players
                .entry(player.name.clone())
                .or_insert(player);
        }
        self.locally_rejected_floor_ids = locally_rejected;
        self.visible_floor_items
            .retain(|item| !self.locally_rejected_floor_ids.contains(&item.id));
        self.source_floor_ids
            .retain(|id| !self.locally_rejected_floor_ids.contains(id));
        let mut merged_npcs = npcs.to_vec();
        let mut retained = self
            .team_introduced_players
            .values()
            .filter(|player| !merged_npcs.iter().any(|npc| npc.id == player.id))
            .cloned()
            .collect::<Vec<_>>();
        retained.sort_by(|left, right| left.id.cmp(&right.id));
        merged_npcs.extend(retained);
        S2cMsg::NpcVisibility {
            map_id: map_id.to_string(),
            origin_x: origin.player_x,
            origin_y: origin.player_y,
            npcs: merged_npcs,
            items: self.visible_floor_items.clone(),
        }
    }

    pub fn reset_with_items(
        &mut self,
        map_id: &str,
        origin: ClientView,
        npcs: &[NpcView],
        items: &[FloorItemView],
    ) {
        if self.map_id != map_id {
            self.pruned_former_team_player_ids.clear();
            self.pending_old_map_departures.clear();
        }
        self.map_id = map_id.to_string();
        self.origin = origin;
        self.visible_ids = npcs
            .iter()
            .filter(|npc| origin.introduces(npc.x, npc.y))
            .map(|npc| npc.id.clone())
            .collect();
        self.source_ids = npcs
            .iter()
            .filter(|npc| self.visible_ids.knows(&npc.id) && origin.source_introduces(npc.x, npc.y))
            .map(|npc| npc.id.clone())
            .collect();
        self.team_introduced_players.clear();
        for npc in npcs {
            if npc.entity_kind == EntityKind::Player
                && npc.id != self.viewer_id
                && (self.current_team_member_ids.contains(&npc.id)
                    || !origin.introduces(npc.x, npc.y))
            {
                self.team_introduced_players
                    .insert(npc.id.clone(), npc.clone());
            }
        }
        self.visible_players = npcs
            .iter()
            .filter(|npc| {
                npc.entity_kind == xlqy3_shared::models::EntityKind::Player
                    && npc.id != self.viewer_id
            })
            .cloned()
            .map(|player| (player.name.clone(), player))
            .collect();
        for player in self.team_introduced_players.values() {
            self.visible_players
                .entry(player.name.clone())
                .or_insert_with(|| player.clone());
        }
        self.visible_floor_items = Self::source_item_list(items);
        self.source_floor_ids = Self::source_floor_ids_in(&self.visible_floor_items, &origin);
        self.locally_rejected_floor_ids.clear();
    }

    /// Filter one map-wide broadcast into a message valid for this session.
    pub fn filter_map_event(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
    ) -> Option<S2cMsg> {
        if self.map_id != player_map {
            return None;
        }
        let view = self.view_at(player_x, player_y);

        match event {
            S2cMsg::ActorMotionPlan { ref plan } => (plan.map_id == player_map
                && plan.actor_id != self.viewer_id
                && self.visible_ids.knows(&plan.actor_id))
            .then_some(event),
            S2cMsg::ActorRunReaffirmed { ref reaffirmed } => (reaffirmed.map_id == player_map
                && reaffirmed.actor_id != self.viewer_id
                && self.visible_ids.knows(&reaffirmed.actor_id))
            .then_some(event),
            S2cMsg::ActorMotionStopped {
                ref map_id,
                ref actor_id,
                ..
            } => (map_id == player_map
                && actor_id != &self.viewer_id
                && self.visible_ids.knows(actor_id))
            .then_some(event),
            S2cMsg::NpcUpdate { ref id, .. } | S2cMsg::NpcDied { ref id, .. } => {
                self.visible_ids.knows(id).then_some(event)
            }
            S2cMsg::NpcSpawned { ref npc } => {
                if npc.id == self.viewer_id {
                    return None;
                }
                if view.introduces(npc.x, npc.y) {
                    self.insert_visible(&npc.id, &view, npc.x, npc.y);
                    if npc.entity_kind == xlqy3_shared::models::EntityKind::Player {
                        self.visible_players.insert(npc.name.clone(), npc.clone());
                    }
                    if self.team_introduced_players.contains_key(&npc.id) {
                        self.team_introduced_players
                            .insert(npc.id.clone(), npc.clone());
                        Some(S2cMsg::NpcChanged { npc: npc.clone() })
                    } else {
                        Some(event)
                    }
                } else {
                    None
                }
            }
            S2cMsg::NpcChanged { npc } => {
                if npc.id == self.viewer_id {
                    return None;
                }
                let was_visible = self.visible_ids.knows(&npc.id);
                let is_visible = view.introduces(npc.x, npc.y);
                match (was_visible, is_visible) {
                    (true, true) => {
                        // The source list follows the source box on its own:
                        // an actor leaving it is deleted from `m_NpcList`
                        // while the zoomed client still draws it.
                        if view.source_introduces(npc.x, npc.y) {
                            self.source_ids.introduce(npc.id.clone());
                        } else {
                            self.source_ids.forget(&npc.id);
                        }
                        if npc.entity_kind == xlqy3_shared::models::EntityKind::Player {
                            self.visible_players.insert(npc.name.clone(), npc.clone());
                            if self.team_introduced_players.contains_key(&npc.id) {
                                self.team_introduced_players
                                    .insert(npc.id.clone(), npc.clone());
                            }
                        }
                        Some(S2cMsg::NpcChanged { npc })
                    }
                    (true, false) => {
                        self.remove_visible(&npc.id);
                        if self.team_introduced_players.contains_key(&npc.id) {
                            self.team_introduced_players
                                .insert(npc.id.clone(), npc.clone());
                            self.visible_players.insert(npc.name.clone(), npc.clone());
                            Some(S2cMsg::NpcChanged { npc })
                        } else {
                            self.visible_players.remove(&npc.name);
                            Some(S2cMsg::NpcDespawned { id: npc.id })
                        }
                    }
                    (false, true) => {
                        self.insert_visible(&npc.id, &view, npc.x, npc.y);
                        if npc.entity_kind == xlqy3_shared::models::EntityKind::Player {
                            self.visible_players.insert(npc.name.clone(), npc.clone());
                        }
                        if self.team_introduced_players.contains_key(&npc.id) {
                            self.team_introduced_players
                                .insert(npc.id.clone(), npc.clone());
                            Some(S2cMsg::NpcChanged { npc })
                        } else {
                            Some(S2cMsg::NpcSpawned { npc })
                        }
                    }
                    (false, false) => None,
                }
            }
            S2cMsg::NpcDespawned { id } => {
                let removed = self.remove_visible(&id);
                if removed {
                    self.team_introduced_players.remove(&id);
                    self.visible_players.retain(|_, player| player.id != id);
                }
                removed.then_some(S2cMsg::NpcDespawned { id })
            }
            S2cMsg::PlayerRun { ref id, x, y, .. } | S2cMsg::PlayerStand { ref id, x, y, .. } => {
                (id != &self.viewer_id
                    && self.visible_ids.knows(id)
                    && view.broadcast_reaches(x, y))
                .then_some(event)
            }
            S2cMsg::PlayerSit { ref id } => {
                (id != &self.viewer_id && self.visible_ids.knows(id)).then_some(event)
            }
            S2cMsg::ActionResult {
                kind,
                result,
                ref actor_id,
                ref target_id,
                ..
            } => {
                if target_id == &self.viewer_id
                    && matches!(kind, ActionKind::BasicAttack | ActionKind::Skill)
                    && result != ActionResultKind::Accepted
                {
                    None
                } else if actor_id == &self.viewer_id {
                    None
                } else {
                    (target_id == &self.viewer_id || self.visible_ids.knows(actor_id))
                        .then_some(event)
                }
            }
            S2cMsg::SkillPresentation {
                kind,
                ref actor_id,
                ref target_id,
                actor_x,
                actor_y,
                ..
            } => {
                if actor_id == &self.viewer_id {
                    None
                } else if kind == xlqy3_shared::models::SkillPresentationKind::ActorEffect {
                    (self.visible_ids.knows(actor_id) && view.broadcast_reaches(actor_x, actor_y))
                        .then_some(event)
                } else {
                    (target_id == &self.viewer_id || self.visible_ids.knows(actor_id))
                        .then_some(event)
                }
            }
            S2cMsg::PlayerHit { ref target, .. } => (target != &self.viewer_name).then_some(event),
            S2cMsg::FloorItem {
                ref item,
                appeared: true,
            } => {
                if view.introduces(item.x, item.y) {
                    self.locally_rejected_floor_ids.remove(&item.id);
                    if self.visible_floor_items.iter().any(|i| i.id == item.id) {
                        return None; // RecvMapItem ignores an already introduced ID.
                    }
                    if view.source_introduces(item.x, item.y) {
                        self.source_floor_ids.insert(item.id.clone());
                    }
                    self.visible_floor_items.push(item.clone());
                    Some(event)
                } else {
                    None
                }
            }
            S2cMsg::FloorItem {
                ref item,
                appeared: false,
            } => self.forget_floor_item(player_map, &item.id),
            S2cMsg::NpcVisibility { map_id, .. } if map_id != player_map => None,
            other => Some(other),
        }
    }

    fn source_client_players(&self) -> Vec<SourceClientPlayerSnapshot> {
        let mut players = self
            .visible_players
            .values()
            .map(|player| SourceClientPlayerSnapshot {
                name: player.name.clone(),
                gender: player.gender,
                level: player.level,
                // Shared Profession is semantic (None/Buddhist/Taoist/
                // Scholar = 0/1/2/3); the selected Windows field is
                // Buddhist/Scholar/Taoist = 0/1/2.
                profession: match player.profession {
                    1 => 0,
                    3 => 1,
                    2 => 2,
                    _ => 0,
                },
                asc_class: player.asc_class as u8,
            })
            .collect::<Vec<_>>();
        players.sort_by(|left, right| left.name.cmp(&right.name));
        players
    }
}


// ── Map instance ──────────────────────────────────────────────────────────────

pub struct MapInstance {
    /// Authoritative map key. Public maps use the source name; private
    /// dungeon copies use `<base>@<kind>:<id>` (see `xlqy3_shared::map_key`).
    pub name: String,
    /// Source `KsMap::m_PkMode`. Missing `[Pk]` configuration defaults to 1;
    /// event scripts can temporarily set arena modes 0, 3, or 4.
    pub pk_mode: u8,
    pub npcs: Vec<NpcInstance>,
    npc_index: npc_index::NpcIndex,
    pub floor_items: Vec<FloorItem>,
    /// Test observers of the map's events ([`Self::observe`]).
    #[cfg(test)]
    pub events: broadcast::Sender<S2cMsg>,
    npc_routes: HashMap<String, npc_navigation::NpcMotion>,
    /// Whether this map's authoritative NPC population is currently loaded in
    /// memory. Public maps loaded via [`load_maps_lazy`] start unpopulated
    /// (`false`) and are populated on first player entry via
    /// [`World::ensure_map_populated`], then evicted back to `false` after
    /// [`PUBLIC_MAP_IDLE_EVICT_SECS`] with no players.
    pub(crate) populated: bool,
    /// Wall-clock instant when a populated public map was first observed with
    /// zero online players, used for idle eviction.
    pub(crate) empty_since: Option<Instant>,
    next_npc_motion_id: u64,
    /// `LoadMapNpc` constructs new KsNpc objects with fresh `m_Name` values.
    /// Keep the source placement id stable, but never recycle a command id
    /// after a complete map population replacement.
    source_npc_reset_generation: u64,
    motion_time_ms: u64,
    /// Distinct from `motion_time_ms`, which the one-second AI pass also sets.
    /// A debug snapshot may only certify an NPC position after the 40 ms
    /// movement pass has actually finished for that logical time.
    last_npc_movement_pass_ms: u64,
    motion_clock: Instant,
    /// Lifecycle seconds each `kill_settlement_pending` corpse has been held.
    /// A hold older than [`KILL_SETTLEMENT_ABANDON_SECS`] is treated as
    /// abandoned so a leaked hold can never keep a corpse forever.
    kill_settlement_wait_secs: HashMap<String, u32>,
    /// The sequence number of the next event this map broadcasts.
    next_event_seq: std::sync::atomic::AtomicU64,
    /// Events broadcast since the world last delivered them (stage 3c, see
    /// [`World::deliver_map_events`]).
    undelivered: std::sync::Mutex<Vec<(u64, S2cMsg)>>,
    /// Mirrors whether `undelivered` is non-empty so `deliver_map_events` can
    /// skip clean maps without locking their mutex.
    has_undelivered: std::sync::atomic::AtomicBool,
}

/// Every map event broadcast in this process, so the world can tell cheaply
/// whether there is anything to deliver after an access.
static MAP_EVENTS_BROADCAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A session's subscription to a map's events: the map, and the first event
/// it receives. Events broadcast before [`MapInstance::subscribe`] are not
/// for it, exactly as a channel subscription would not see them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MapSubscription {
    pub map_id: String,
    pub from_seq: u64,
}

impl MapSubscription {
    /// Whether `delivery` belongs to this subscription.
    pub(crate) fn accepts(&self, delivery: &MapEventDelivery) -> bool {
        delivery.map_id == self.map_id && delivery.seq >= self.from_seq
    }
}

/// A connected session's view of its map (stage 3c): what its client was
/// told ([`SessionVisibility`]) and which map events it takes
/// ([`MapSubscription`]). It rests in the world between the session's
/// handlers, so a change made in the world can update it; the session takes
/// it for each handler and puts it back.
#[derive(Debug)]
pub(crate) struct SessionView {
    pub visibility: SessionVisibility,
    pub subscription: Option<MapSubscription>,
}

impl SessionView {
    /// Move a session's view out of its handler so it can rest in the world:
    /// the handler keeps an empty placeholder until it takes the view back.
    pub(crate) fn rest(
        player: &PlayerState,
        visibility: &mut SessionVisibility,
        subscription: &mut Option<MapSubscription>,
    ) -> Self {
        let placeholder = SessionVisibility::new_with_items(
            &player.name,
            &player.map,
            ClientView::at(None, player.x, player.y),
            &[],
            &[],
        );
        Self {
            visibility: std::mem::replace(visibility, placeholder),
            subscription: subscription.take(),
        }
    }
}

impl World {
    /// An owner's first view (a session entering the game, the offline-trust
    /// actor taking a character over). It replaces whatever an earlier owner
    /// of the character left.
    pub(crate) fn start_session_view(&mut self, name: &str, view: SessionView) {
        self.session_views.insert(name.to_owned(), view);
    }

    /// Take a session's view for a handler (see [`SessionView`]).
    pub(crate) fn take_session_view(&mut self, name: &str) -> Option<SessionView> {
        self.session_views.remove(name)
    }

    /// Put a session's view back after a handler. A view the world put there
    /// while the handler ran (one that moved the character to another map)
    /// is newer than the handler's, so it stays and the handler's is dropped.
    pub(crate) fn rest_session_view(&mut self, name: &str, view: SessionView) {
        self.session_views.entry(name.to_owned()).or_insert(view);
    }
}

/// Take `name`'s view from the world for a handler (see [`SessionView`]).
pub(crate) async fn take_view(
    world: &SharedWorld,
    name: &str,
    visibility: &mut SessionVisibility,
    subscription: &mut Option<MapSubscription>,
) {
    if let Some(view) = world.lease().await.take_session_view(name) {
        *visibility = view.visibility;
        *subscription = view.subscription;
    }
}

/// Put `player`'s view back into the world after a handler.
pub(crate) async fn put_view(
    world: &SharedWorld,
    player: &PlayerState,
    visibility: &mut SessionVisibility,
    subscription: &mut Option<MapSubscription>,
) {
    let view = SessionView::rest(player, visibility, subscription);
    world.lease().await.rest_session_view(&player.name, view);
}

/// Give `player`'s first view to the world (see
/// [`World::start_session_view`]).
pub(crate) async fn start_view(
    world: &SharedWorld,
    player: &PlayerState,
    visibility: &mut SessionVisibility,
    subscription: &mut Option<MapSubscription>,
) {
    let view = SessionView::rest(player, visibility, subscription);
    world.lease().await.start_session_view(&player.name, view);
}

/// One map event delivered to a player by the world.
#[derive(Debug, Clone)]
pub(crate) struct MapEventDelivery {
    pub map_id: String,
    pub seq: u64,
    pub event: S2cMsg,
}

/// A kill settlement waits only for the death-script gate and the world lock.
/// Holding its corpse for a minute of lifecycle passes means the settlement
/// was lost without releasing its hold.
pub(crate) const KILL_SETTLEMENT_ABANDON_SECS: u32 = 60;

/// A floor item removed tentatively while the owning player transaction is
/// committed. The source-list position is retained so rollback is exact.
#[derive(Debug, Clone)]
pub struct FloorItemReservation {
    pub item: FloorItem,
    pub index: usize,
}

/// Source owner-assist object (`KmNpc.cpp:1137`, `GpSpc->m_Object`): the
/// plain-click selection made before the owner arrives, otherwise the target of
/// the basic attack cycle the owner is already performing.
fn source_combat_object(player: &PlayerState) -> String {
    if player.combat_object.is_empty() {
        player.basic_attack_target.clone()
    } else {
        player.combat_object.clone()
    }
}

#[derive(Debug, Clone)]
struct NpcPlayerSnapshot {
    name: String,
    map: String,
    x: u16,
    y: u16,
    direction: u8,
    basic_attack_target: String,
    life: i32,
    life_max: i32,
    dead: bool,
    hidden: bool,
}

#[derive(Debug, Clone)]
struct OwnedTargetSnapshot {
    id: String,
    entity_kind: EntityKind,
    player_name: String,
    source_action: u8,
    x: u16,
    y: u16,
    hp: i32,
    state: EntityState,
    target_player: String,
    target_kind: NpcTargetKind,
}

#[derive(Debug, Clone)]
struct NpcAggroTargetSnapshot {
    entity_id: String,
    owner_name: String,
    map: String,
    x: u16,
    y: u16,
    life: i32,
    life_max: i32,
    target_kind: NpcTargetKind,
}

impl MapInstance {
    pub fn new(name: String) -> Self {
        // Selected `LoadNpc("七星洞二层")` clears 340 old rows and sends 340
        // replacements in one synchronous source update; a test observer
        // keeps the complete old-then-new burst. Sessions get map events from
        // the world on their lanes, which do not drop any.
        #[cfg(test)]
        let (tx, _) = broadcast::channel(4_096);
        Self {
            name,
            pk_mode: 1,
            npcs: vec![],
            npc_index: npc_index::NpcIndex::new(),
            floor_items: vec![],
            #[cfg(test)]
            events: tx,
            npc_routes: HashMap::new(),
            populated: true,
            empty_since: None,
            next_npc_motion_id: 0,
            source_npc_reset_generation: 0,
            motion_time_ms: 0,
            last_npc_movement_pass_ms: 0,
            motion_clock: Instant::now(),
            kill_settlement_wait_secs: HashMap::new(),
            next_event_seq: std::sync::atomic::AtomicU64::new(0),
            undelivered: std::sync::Mutex::new(Vec::new()),
            has_undelivered: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Broadcast `msg` to the map: the world delivers it to every connected
    /// player on the map after this access (stage 3c, see
    /// [`World::deliver_map_events`]).
    pub fn broadcast(&self, msg: S2cMsg) {
        const MAX_UNDELIVERED_MAP_EVENTS: usize = 8_192;
        let seq = self
            .next_event_seq
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        #[cfg(test)]
        let _ = self.events.send(msg.clone());
        let mut queue = self
            .undelivered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if queue.len() >= MAX_UNDELIVERED_MAP_EVENTS {
            let drop_count = queue.len() / 2;
            queue.drain(..drop_count);
            tracing::warn!(
                map = %self.name,
                dropped = drop_count,
                "map undelivered broadcast queue capped to prevent unbounded memory growth"
            );
        }
        queue.push((seq, msg));
        self.has_undelivered
            .store(true, std::sync::atomic::Ordering::Release);
        drop(queue);
        MAP_EVENTS_BROADCAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// A session's subscription from now on (see [`MapSubscription`]).
    pub(crate) fn subscribe(&self) -> MapSubscription {
        MapSubscription {
            map_id: self.name.clone(),
            from_seq: self
                .next_event_seq
                .load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Every event broadcast from now on, as a channel (test observers).
    #[cfg(test)]
    pub fn observe(&self) -> broadcast::Receiver<S2cMsg> {
        self.events.subscribe()
    }

    /// Retire every process-local reference to a debug actor before its stable
    /// runtime id is reused for a different source template. Production map
    /// spawns have a respawn delay in which the ordinary one-second AI pass
    /// observes the dead actor and clears companion targets. The visual test
    /// fixture intentionally replaces that actor immediately, so it must make
    /// the same transition explicitly or an equipped pet can attack the next
    /// fixture case as if it were the old monster.
    fn retire_debug_actor_target(&mut self, runtime_id: &str) {
        self.npc_routes.remove(runtime_id);
        for npc in &mut self.npcs {
            if npc.owned_target_id == runtime_id {
                npc.owned_target_id.clear();
                if matches!(npc.state, EntityState::Attack | EntityState::Magic) {
                    npc.state = EntityState::Stand;
                }
            }
        }
    }

    #[cfg(test)]
    pub fn alive_npcs(&self) -> Vec<NpcView> {
        self.npcs
            .iter()
            .filter(|n| n.entity_kind != EntityKind::Enemy || n.is_alive())
            .map(npc_view)
            .collect()
    }

    /// Initial source-equivalent nearby NPC snapshot.
    ///
    /// The Windows server's `SendMapNpc` uses strict comparisons against
    /// `SMALL_WIDTH=1024` and `SMALL_HEIGHT=768`. It includes dead entities;
    /// their state/life tells the client whether to render them.
    pub fn visible_npcs_in(&self, view: &ClientView) -> Vec<NpcView> {
        self.npcs
            .iter()
            .filter(|npc| view.introduces(npc.x, npc.y))
            .map(npc_view)
            .collect()
    }

    pub(crate) fn push_npc(&mut self, npc: NpcInstance) {
        let index = self.npcs.len();
        self.npcs.push(npc);
        self.npc_index.on_push(index, &self.npcs[index], &self.npcs);
    }

    pub(crate) fn insert_npc_at(&mut self, index: usize, npc: NpcInstance) {
        let pos = index.min(self.npcs.len());
        self.npcs.insert(pos, npc);
        self.npc_index.rebuild(&self.npcs);
    }

    pub(crate) fn remove_npc_at(&mut self, index: usize) -> NpcInstance {
        let removed = self.npcs.swap_remove(index);
        self.npc_index.on_swap_remove(index, &removed, &self.npcs);
        removed
    }

    pub(crate) fn retain_npcs(&mut self, f: impl FnMut(&NpcInstance) -> bool) {
        self.npcs.retain(f);
        self.npc_index.rebuild(&self.npcs);
    }

    pub(crate) fn set_npcs(&mut self, npcs: Vec<NpcInstance>) {
        self.npcs = npcs;
        self.npc_index.rebuild(&self.npcs);
    }

    pub(crate) fn clear_npcs(&mut self) {
        self.npcs.clear();
        self.npcs.shrink_to_fit();
        self.npc_index.rebuild(&self.npcs);
    }

    pub(crate) fn take_owned_pet(&mut self, owner_name: &str) -> Option<NpcInstance> {
        let index = self.npc_index.find_pet_mut(&self.npcs, owner_name)?;
        Some(self.remove_npc_at(index))
    }

    pub(crate) fn take_owned_summon(&mut self, owner_name: &str) -> Option<NpcInstance> {
        let index = self.npc_index.find_summon_mut(&self.npcs, owner_name)?;
        Some(self.remove_npc_at(index))
    }

    pub fn find_npc_mut(&mut self, id: &str) -> Option<&mut NpcInstance> {
        let index = self.npc_index.find_id_mut(&self.npcs, id)?;
        self.npcs.get_mut(index)
    }

    pub fn find_npc(&self, id: &str) -> Option<&NpcInstance> {
        let index = self.npc_index.find_id(&self.npcs, id)?;
        self.npcs.get(index)
    }

    /// Reset an owned actor before a debug-only combat fixture assigns its new
    /// target. This removes any previous follow/combat route so fixture
    /// geometry is independent of the pet's position before the command.
    pub(crate) fn reset_debug_owned_actor_position(&mut self, id: &str, x: u16, y: u16) -> bool {
        let Some(index) = self.npc_index.find_id_mut(&self.npcs, id) else {
            return false;
        };
        let npc = &self.npcs[index];
        if npc.owner_name.is_empty()
            || !matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
        {
            return false;
        }
        self.npc_routes.remove(id);
        let npc = &mut self.npcs[index];
        npc.x = x;
        npc.y = y;
        npc.state = EntityState::Stand;
        npc.ai_timer = 0;
        npc.owned_target_id.clear();
        true
    }

    #[cfg(test)]
    /// Apply an authoritative transform/action change and publish a full upsert.
    pub fn change_npc(
        &mut self,
        id: &str,
        x: u16,
        y: u16,
        direction: u8,
        state: EntityState,
    ) -> bool {
        let Some(npc) = self.find_npc_mut(id) else {
            return false;
        };
        npc.x = x;
        npc.y = y;
        npc.direction = direction;
        npc.state = state;
        let view = npc_view(npc);
        self.broadcast(S2cMsg::NpcChanged { npc: view });
        true
    }

    #[cfg(test)]
    /// Permanently remove an entity and publish its leave delta.
    pub fn despawn_npc(&mut self, id: &str) -> bool {
        let Some(index) = self.npc_index.find_id_mut(&self.npcs, id) else {
            return false;
        };
        let removed = self.remove_npc_at(index);
        self.broadcast(S2cMsg::NpcDespawned { id: removed.id });
        true
    }

    #[cfg(test)]
    /// Drop a complete item instance on the floor.
    ///
    /// `KsItem::RandomName` generates ten lowercase ASCII letters/digits. The
    /// source does not expose an inventory-slot identity separately, so this
    /// opaque map identity is also the pickup key.
    pub fn drop_item(&mut self, item: ItemSlot, x: u16, y: u16, owner: String) -> String {
        let mut rng = rand::thread_rng();
        self.drop_item_with_rng(item, x, y, owner, &mut rng)
    }

    pub(crate) fn drop_item_with_rng<R: Rng>(
        &mut self,
        item: ItemSlot,
        x: u16,
        y: u16,
        owner: String,
        rng: &mut R,
    ) -> String {
        const SOURCE_ID_CHARS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        // `KsItem::RandomName` performs exactly ten `random(36)` calls and
        // `KmList::AddTail` does not perform a uniqueness check. Preserve a
        // colliding source name instead of consuming a second identity.
        let id: String = (0..10)
            .map(|_| SOURCE_ID_CHARS[rng.gen_range(0..SOURCE_ID_CHARS.len())] as char)
            .collect();
        self.floor_items.push(FloorItem {
            id: id.clone(),
            item,
            x,
            y,
            owner,
            protect_ticks: 30,
            life_ticks: 90,
        });
        id
    }

    /// Validate ownership/range and take a floor item.
    ///
    /// The caller publishes the removal only after the inventory mutation has
    /// succeeded, so a full bag cannot make the authoritative item disappear.
    pub fn pickup_item(
        &mut self,
        drop_id: &str,
        px: u16,
        py: u16,
        player: &str,
        free_party_owner: Option<&str>,
    ) -> Result<FloorItemReservation, &'static str> {
        // `GetDistance` truncates `sqrt(dx*dx + dy*dy*4)` to an integer
        // before the source compares it to 200. Therefore every squared
        // distance below 201² is accepted, including the fractional shell
        // between exact distances 200 and 201.
        const SOURCE_PICKUP_REJECT_SQUARED: i64 = 201 * 201;
        // `KmHashList::FindName` resolves the first colliding RandomName and
        // never continues to a later duplicate when that first item fails an
        // ownership or distance check.
        let index = self
            .floor_items
            .iter()
            .position(|item| item.id == drop_id)
            .ok_or("pickup-not-found")?;
        let item = &self.floor_items[index];
        let owned = item.owner.is_empty()
            || item.owner == player
            || free_party_owner.is_some_and(|party| item.owner == party);
        let dx = i64::from(item.x) - i64::from(px);
        let dy = i64::from(item.y) - i64::from(py);
        // GameMain.cpp:3050-3072: distance is checked first and is silent;
        // only an ownership refusal names itself.
        if dx * dx + 4 * dy * dy >= SOURCE_PICKUP_REJECT_SQUARED {
            return Err("pickup-out-of-range");
        }
        if !owned {
            return Err("pickup-not-owner");
        }
        Ok(FloorItemReservation {
            item: self.floor_items.remove(index),
            index,
        })
    }

    #[cfg(test)]
    pub fn floor_item_views(&self) -> Vec<FloorItemView> {
        self.floor_items.iter().map(floor_item_view).collect()
    }

    /// Source `SendMapItem` admission for one client view.
    pub fn floor_item_views_in(&self, view: &ClientView) -> Vec<FloorItemView> {
        self.floor_items
            .iter()
            .map(floor_item_view)
            .filter(|item| view.introduces(item.x, item.y))
            .collect()
    }

    /// Advance clocks that the selected server evaluates every second.
    /// NPC lifetime and relive timers deliberately do not live here: Windows
    /// advances those only from its quantized 10-second `ProcessMapNpc` pass.
    pub fn tick_realtime(&mut self, _secs: u32) {
        // A dead NPC that was still in `m_ActNpcList` receives the source's
        // final `NpcSkillEffect(npc, 1)` call and is then cleared on this pass.
        for npc in &mut self.npcs {
            if npc.state == EntityState::Dead && npc.death_effect_cleanup_pending {
                crate::effects::tick_npc_effects(npc, 1);
                npc.effects = Default::default();
                npc.death_effect_cleanup_pending = false;
            }
        }
    }

    /// Exact `ProcessMapItem` pass, called on the process-wide ten-second
    /// boundary. Ownership clears at 30 seconds and items disappear at 90;
    /// neither timer advances on the intervening one-second world ticks.
    fn process_source_floor_lifecycle(&mut self, secs: u32) {
        let secs = i32::try_from(secs).unwrap_or(i32::MAX);
        for item in &mut self.floor_items {
            item.protect_ticks = item.protect_ticks.saturating_sub(secs);
            item.life_ticks = item.life_ticks.saturating_sub(secs);
            if item.protect_ticks <= 0 {
                item.owner.clear();
            }
        }
        let expired: Vec<FloorItemView> = self
            .floor_items
            .iter()
            .filter(|item| item.life_ticks <= 0)
            .map(floor_item_view)
            .collect();
        self.floor_items.retain(|item| item.life_ticks > 0);
        for item in expired {
            self.broadcast(S2cMsg::FloorItem {
                item,
                appeared: false,
            });
        }
    }

    /// Exact 10-second `ProcessMapNpc` lifecycle pass.
    ///
    /// Type-1 task entities expire instead of respawning. Persistent fixed
    /// entities return to their source coordinate; random populations choose
    /// a new source-style 64x32 cell centre outside the configured city quad.
    /// A reinitialization is a delete followed by a spawn with the same stable
    /// runtime identity, matching `DeleteMapNpc` + `SendMapNpc`.
    pub(crate) fn process_source_npc_lifecycle(
        &mut self,
        secs: u32,
        passability: &PassabilityMap,
        rng: &mut impl Rng,
    ) -> Vec<String> {
        let map_name = self.name.clone();
        let mut events = Vec::new();
        let mut reset_ids = Vec::new();
        let mut index = 0_usize;

        while index < self.npcs.len() {
            // Player-owned slots are not members of ProcessMapNpc. A dead
            // summon remains dead until replacement/disconnect/map leave; it
            // must never receive an ordinary map-NPC relive initialization.
            if !self.npcs[index].owner_name.is_empty()
                && matches!(
                    self.npcs[index].entity_kind,
                    EntityKind::Pet | EntityKind::Summon
                )
            {
                index += 1;
                continue;
            }
            if self.npcs[index].source_action > 3 {
                index += 1;
                continue;
            }
            // The source kill is atomic with the lethal hit. A kill whose
            // settlement is still waiting (for the death-script gate or the
            // world lock) keeps its corpse until the killer settles it.
            if self.npcs[index].kill_settlement_pending {
                let waited = self
                    .kill_settlement_wait_secs
                    .entry(self.npcs[index].id.clone())
                    .or_default();
                *waited = waited.saturating_add(secs);
                if *waited < KILL_SETTLEMENT_ABANDON_SECS {
                    index += 1;
                    continue;
                }
                tracing::error!(
                    map = %map_name,
                    npc = %self.npcs[index].id,
                    waited_secs = *waited,
                    "kill settlement hold outlived its settlement; releasing the corpse"
                );
                self.kill_settlement_wait_secs.remove(&self.npcs[index].id);
                self.npcs[index].kill_settlement_pending = false;
            }

            if self.npcs[index].template.source_type == 1 {
                let dead = self.npcs[index].state == EntityState::Dead
                    || (matches!(
                        self.npcs[index].entity_kind,
                        EntityKind::Enemy | EntityKind::Pet | EntityKind::Summon
                    ) && self.npcs[index].hp <= 0);
                let had_lifetime = self.npcs[index].temporary_lifetime_secs > 0;
                if !dead && had_lifetime {
                    self.npcs[index].temporary_lifetime_secs = self.npcs[index]
                        .temporary_lifetime_secs
                        .saturating_sub(secs);
                }
                if dead || (had_lifetime && self.npcs[index].temporary_lifetime_secs == 0) {
                    let removed = self.remove_npc_at(index);
                    reset_ids.push(removed.id.clone());
                    events.push(S2cMsg::NpcDespawned { id: removed.id });
                    continue;
                }
                index += 1;
                continue;
            }

            // Friendly NPCs and task objects legitimately use zero combat
            // life while standing. Treating that source representation as a
            // corpse randomly reinitialized shops and travel providers every
            // ten-second map pass.
            let is_dead = self.npcs[index].state == EntityState::Dead
                || (matches!(
                    self.npcs[index].entity_kind,
                    EntityKind::Enemy | EntityKind::Pet | EntityKind::Summon
                ) && self.npcs[index].hp <= 0);
            let mut needs_init = false;
            if is_dead {
                self.npcs[index].relive_timer = self.npcs[index].relive_timer.saturating_sub(secs);
                needs_init = self.npcs[index].relive_timer == 0;
            } else if (self.npcs[index].template.fixed_position
                || self.npcs[index].template.source_class > 0)
                && !passability.is_passable(
                    &map_name,
                    self.npcs[index].x,
                    self.npcs[index].y,
                    false,
                )
            {
                needs_init = true;
            }

            if !needs_init {
                index += 1;
                continue;
            }

            let position = if self.npcs[index].template.fixed_position {
                Some(crate::passability::SourceNpcPosition {
                    x: self.npcs[index].home_x,
                    y: self.npcs[index].home_y,
                    direction: self.npcs[index].direction,
                })
            } else {
                passability.random_source_npc_position(&map_name, rng)
            };
            let Some(position) = position else {
                // Keep the corpse/invalid entity unavailable and retry on the
                // next source lifecycle pass when no legal random cell exists.
                index += 1;
                continue;
            };

            let npc = &mut self.npcs[index];
            events.push(S2cMsg::NpcDespawned { id: npc.id.clone() });
            reset_ids.push(npc.id.clone());
            npc.x = position.x;
            npc.y = position.y;
            npc.direction = position.direction;
            npc.hp = npc.template.life_max;
            npc.state = EntityState::Stand;
            npc.entity_kind = npc.template.entity_kind;
            npc.interaction = npc.template.interaction;
            npc.source_action = npc.template.source_action;
            npc.relive_timer = 0;
            npc.ai_timer = 0;
            npc.death_effect_cleanup_pending = false;
            npc.clear_target();
            events.push(S2cMsg::NpcSpawned { npc: npc_view(npc) });
            index += 1;
        }

        if !self.kill_settlement_wait_secs.is_empty() {
            let npcs = &self.npcs;
            self.kill_settlement_wait_secs.retain(|id, _| {
                npcs.iter()
                    .any(|npc| npc.kill_settlement_pending && &npc.id == id)
            });
        }
        for event in events {
            self.broadcast(event);
        }
        reset_ids
    }

    /// Source 10-second `ProcessMapNpc` idle pass. The server restores Stand
    /// and heals one third of max life only while they have no target. The
    /// contribution ledger clears when healing reaches full life. Idle wander
    /// (`NpcRandomRun`) is the separate 4 s pass in `npc_wander`; a target-free
    /// NPC still on its wander route keeps running here (the source server
    /// had already placed it at the destination).
    fn process_idle_npcs(&mut self) {
        let mut changed = Vec::new();
        let routes = &self.npc_routes;
        for npc in &mut self.npcs {
            if !npc.owner_name.is_empty()
                && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
            {
                continue;
            }
            if npc.source_action > 3 || !npc.is_alive() {
                continue;
            }
            let before_state = npc.state;
            let before_hp = npc.hp;
            if !(npc.target_player.is_empty() && routes.contains_key(&npc.id)) {
                npc.state = EntityState::Stand;
            }
            if npc.target_player.is_empty() && npc.hp < npc.template.life_max {
                npc.hp = npc
                    .hp
                    .saturating_add(npc.template.life_max / 3)
                    .min(npc.template.life_max);
                if npc.hp >= npc.template.life_max {
                    npc.contributions.clear();
                }
            }
            if npc.state != before_state || npc.hp != before_hp {
                changed.push(npc_view(npc));
            }
        }
        for npc in changed {
            self.broadcast(S2cMsg::NpcChanged { npc });
        }
    }

    /// Stop combat when the target is gone, dead, on another map, or reaches
    /// the source's inclusive loss boundary. Hiding after acquisition does
    /// not shed an existing target in the selected Windows server.
    fn maintain_npc_targets(&mut self, players: &HashMap<String, NpcPlayerSnapshot>) {
        let owned_targets: Vec<NpcAggroTargetSnapshot> = self
            .npcs
            .iter()
            .filter_map(|target| {
                let target_kind = match target.entity_kind {
                    EntityKind::Pet => NpcTargetKind::Pet,
                    EntityKind::Summon => NpcTargetKind::Summon,
                    _ => return None,
                };
                (!target.owner_name.is_empty()).then(|| NpcAggroTargetSnapshot {
                    entity_id: target.id.clone(),
                    owner_name: target.owner_name.clone(),
                    map: self.name.clone(),
                    x: target.x,
                    y: target.y,
                    life: target.hp,
                    life_max: target.template.life_max,
                    target_kind,
                })
            })
            .collect();
        let mut changed = Vec::new();
        for npc in &mut self.npcs {
            if !npc.active_ai || npc.target_player.is_empty() {
                continue;
            }
            let owner_valid = players
                .get(&npc.target_player)
                .is_some_and(|player| !player.dead && player.map == self.name);
            let target_position = match npc.target_kind {
                NpcTargetKind::Player => players
                    .get(&npc.target_player)
                    .filter(|player| !player.dead && player.map == self.name)
                    .map(|player| (player.x, player.y)),
                NpcTargetKind::Pet | NpcTargetKind::Summon if owner_valid => owned_targets
                    .iter()
                    .find(|target| {
                        target.owner_name == npc.target_player
                            && target.target_kind == npc.target_kind
                            && target.life > 0
                    })
                    .map(|target| (target.x, target.y)),
                NpcTargetKind::Pet | NpcTargetKind::Summon => None,
            };
            let valid = target_position.is_some_and(|(x, y)| {
                npc.x.abs_diff(x) < SOURCE_NPC_TARGET_LOSS_X
                    && npc.y.abs_diff(y) < SOURCE_NPC_TARGET_LOSS_Y
            });
            if !valid {
                npc.clear_target();
                npc.state = EntityState::Stand;
                npc.effects = Default::default();
                if npc.source_action == 2 && npc.template.source_action == 0 {
                    npc.source_action = npc.template.source_action;
                    npc.entity_kind = npc.template.entity_kind;
                    npc.interaction = npc.template.interaction;
                }
                changed.push(npc_view(npc));
            }
        }
        for npc in changed {
            self.broadcast(S2cMsg::NpcChanged { npc });
        }
    }

    /// Apply the client `NpcAttack` command pair after the owning task save.
    /// The client selects the first same-display-name NPC in nearby-list order,
    /// converts a talk NPC to `ACT_INIT`, then the server independently accepts
    /// the player target only within 200×200 and when the player is not hidden.
    fn activate_script_npc_attack(&mut self, npc_name: &str, player: &NpcPlayerSnapshot) {
        if player.map != self.name {
            return;
        }
        let Some(index) = self.npcs.iter().position(|npc| {
            npc.template.name == npc_name
                && npc.x.abs_diff(player.x) < SOURCE_NPC_VIEW_WIDTH
                && npc.y.abs_diff(player.y) < SOURCE_NPC_VIEW_HEIGHT
        }) else {
            return;
        };

        let npc = &mut self.npcs[index];
        let mut changed = false;
        if npc.source_action == 0 {
            npc.source_action = 2;
            npc.entity_kind = EntityKind::Enemy;
            npc.interaction = EntityInteraction::ActiveAttack;
            changed = true;
        }

        let accepted = !player.hidden
            && npc.x.abs_diff(player.x) <= SOURCE_SCRIPT_NPC_ATTACK_X
            && npc.y.abs_diff(player.y) <= SOURCE_SCRIPT_NPC_ATTACK_Y
            && (npc.target_player.is_empty() || npc.target_player == player.name);
        if accepted && npc.target_player.is_empty() {
            npc.target_player.clone_from(&player.name);
            npc.target_kind = NpcTargetKind::Player;
            npc.active_ai = true;
            changed = true;
        }

        // The selected server re-broadcasts NM_NPC_ATTACK_SPC even when this
        // player was already the target. A complete upsert is the typed web
        // equivalent; the converted action also needs immediate convergence.
        if changed || accepted {
            let view = npc_view(npc);
            self.broadcast(S2cMsg::NpcChanged { npc: view });
        }
    }

    fn near_script_npc_index(&self, npc_name: &str, player: &NpcPlayerSnapshot) -> Option<usize> {
        if player.map != self.name {
            return None;
        }
        self.npcs.iter().position(|npc| {
            npc.template.name == npc_name
                && npc.state != EntityState::Dead
                && npc.x.abs_diff(player.x) < SOURCE_SCRIPT_NEAR_NPC_X
                && npc.y.abs_diff(player.y) < SOURCE_SCRIPT_NEAR_NPC_Y
        })
    }

    /// `GetNearNpcByName` + `HideNpc`: select the first non-dead exact display
    /// name inside the strict 256×128 rectangle, enter the death state, and
    /// start the template respawn timer without running kill/drop rewards.
    fn hide_near_script_npc(&mut self, npc_name: &str, player: &NpcPlayerSnapshot) {
        let Some(index) = self.near_script_npc_index(npc_name, player) else {
            return;
        };
        let npc = &mut self.npcs[index];
        npc.state = EntityState::Dead;
        npc.relive_timer = npc.template.respawn_secs;
        // Source GmFuncHideNpc calls SendNpcDie (GameFunc.cpp:1696-1706): the
        // client runs RecvNpcDie, so a `尸体=0` object fades out on screen.
        let died = S2cMsg::NpcDied {
            id: npc.id.clone(),
            name: npc.template.name.clone(),
            drops: Vec::new(),
            life_before_death: npc.hp.max(0),
        };
        self.broadcast(died);
    }

    /// `GetNearNpcByName` + `DeleteMapNpc` + `RandomNpcPos` + `SendNpcToMap`.
    ///
    /// Deleting from the source active-NPC list does not clear the target,
    /// effects, contributor ledger, or attack timer. The random helper changes
    /// only coordinates/origin/direction/state/life before the complete NPC is
    /// introduced again at its new point.
    fn randomize_near_script_npc(
        &mut self,
        npc_name: &str,
        player: &NpcPlayerSnapshot,
        position: crate::passability::SourceNpcPosition,
    ) -> Option<String> {
        let index = self.near_script_npc_index(npc_name, player)?;
        let id = self.npcs[index].id.clone();
        self.broadcast(S2cMsg::NpcDespawned { id: id.clone() });
        let view = {
            let npc = &mut self.npcs[index];
            npc.x = position.x;
            npc.y = position.y;
            npc.home_x = position.x;
            npc.home_y = position.y;
            npc.direction = position.direction;
            npc.state = EntityState::Stand;
            npc.hp = npc.template.life_max;
            npc.active_ai = false;
            npc_view(npc)
        };
        self.broadcast(S2cMsg::NpcSpawned { npc: view });
        Some(id)
    }

    /// `FindNpcAttackSpc`: one due player scans NPCs in map/source order and
    /// claims every untargeted active enemy inside the rectangular window.
    /// There is intentionally no nearest-target, party, or passability check.
    fn acquire_active_npcs_for_player(&mut self, player: &NpcPlayerSnapshot) -> Vec<String> {
        if self.pk_mode == 0 || player.dead || player.hidden || player.map != self.name {
            return Vec::new();
        }
        let mut acquired = Vec::new();
        for npc in &mut self.npcs {
            if npc.entity_kind == EntityKind::Enemy
                && npc.source_action == 2
                && npc.is_alive()
                && npc.target_player.is_empty()
                && npc.x.abs_diff(player.x) <= SOURCE_NPC_DETECTION_X
                && npc.y.abs_diff(player.y) <= SOURCE_NPC_DETECTION_Y
            {
                npc.target_player.clone_from(&player.name);
                npc.target_kind = NpcTargetKind::Player;
                npc.active_ai = true;
                acquired.push(npc.id.clone());
            }
        }
        acquired
    }

    /// One server-owned slice of the selected client's shared pet/summon AI.
    ///
    /// Windows trusted the owning client to advance movement every 40 ms.
    /// This one-second decision pass starts authoritative routes; the separate
    /// frame scheduler advances them without accelerating attack/life timers.
    fn process_owned_summon_ai(
        &mut self,
        players: &HashMap<String, NpcPlayerSnapshot>,
        allowed_pvp_pairs: &HashSet<(String, String)>,
        passability: &PassabilityMap,
        rng: &mut impl Rng,
    ) -> Vec<OwnedSummonAttack> {
        let map_name = self.name.clone();
        let mut targets: Vec<OwnedTargetSnapshot> = self
            .npcs
            .iter()
            .filter(|npc| npc.entity_kind == EntityKind::Enemy)
            .map(|npc| OwnedTargetSnapshot {
                id: npc.id.clone(),
                entity_kind: npc.entity_kind,
                player_name: String::new(),
                source_action: npc.source_action,
                x: npc.x,
                y: npc.y,
                hp: npc.hp,
                state: npc.state,
                target_player: npc.target_player.clone(),
                target_kind: npc.target_kind,
            })
            .collect();
        targets.extend(
            self.npcs
                .iter()
                .filter(|npc| npc.entity_kind == EntityKind::Summon && !npc.owner_name.is_empty())
                .map(|npc| OwnedTargetSnapshot {
                    id: npc.id.clone(),
                    entity_kind: npc.entity_kind,
                    player_name: npc.owner_name.clone(),
                    source_action: npc.source_action,
                    x: npc.x,
                    y: npc.y,
                    hp: npc.hp,
                    state: npc.state,
                    target_player: String::new(),
                    target_kind: NpcTargetKind::Summon,
                }),
        );
        targets.extend(
            players
                .values()
                .filter(|player| {
                    player.map == map_name && !player.dead && player.life > 0 && !player.hidden
                })
                .map(|player| OwnedTargetSnapshot {
                    id: player_entity_id(&player.name),
                    entity_kind: EntityKind::Player,
                    player_name: player.name.clone(),
                    source_action: 0,
                    x: player.x,
                    y: player.y,
                    hp: player.life,
                    state: EntityState::Stand,
                    target_player: String::new(),
                    target_kind: NpcTargetKind::Player,
                }),
        );
        let mut changed = Vec::new();
        let mut attacks = Vec::new();
        let mut routes = Vec::new();

        for summon in self.npcs.iter_mut().filter(|npc| {
            matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                && !npc.owner_name.is_empty()
        }) {
            let before = (
                summon.x,
                summon.y,
                summon.direction,
                summon.state,
                summon.owned_target_id.clone(),
            );
            let Some(owner) = players
                .get(&summon.owner_name)
                .filter(|owner| owner.map == map_name)
            else {
                summon.owned_target_id.clear();
                summon.state = EntityState::Stand;
                if (
                    summon.x,
                    summon.y,
                    summon.direction,
                    summon.state,
                    summon.owned_target_id.clone(),
                ) != before
                {
                    changed.push(npc_view(summon));
                }
                continue;
            };

            if summon.hp <= 0 || summon.state == EntityState::Dead {
                summon.owned_target_id.clear();
                continue;
            }
            // `RecvSpcDie` clears both owned combat objects without deleting
            // or killing either slot. The shared TYPE_PET/TYPE_SMN client AI
            // can still follow/warp to the corpse, but it must not retain,
            // reacquire, or submit damage while the owner is dead.
            if owner.dead {
                summon.owned_target_id.clear();
            }
            // Attack/magic animation has completed before the next one-second
            // slice. `KmNpc::OnAttack` returns to Stand and calls ProcessAI.
            if matches!(summon.state, EntityState::Attack | EntityState::Magic) {
                summon.state = EntityState::Stand;
            }

            let owner_dx = summon.x.abs_diff(owner.x);
            let owner_dy = summon.y.abs_diff(owner.y);
            if owner_dx > SOURCE_OWNED_WARP_X || owner_dy > SOURCE_OWNED_WARP_Y {
                if let Some((x, y)) = source_owned_warp_destination(
                    &map_name,
                    owner.x,
                    owner.y,
                    owner.direction,
                    passability,
                ) {
                    summon.x = x;
                    summon.y = y;
                    summon.home_x = x;
                    summon.home_y = y;
                    summon.state = EntityState::Stand;
                }
            } else if owner_dx > SOURCE_OWNED_FOLLOW_X || owner_dy > SOURCE_OWNED_FOLLOW_Y {
                summon.owned_target_id.clear();
                let active_motion = self.npc_routes.get_mut(&summon.id);
                if let Some(route) = chase_npc_to_position(
                    summon,
                    &map_name,
                    owner.x,
                    owner.y,
                    passability,
                    rng.gen_range(-64_i32..=64),
                    rng.gen_range(-32_i32..=32),
                    active_motion,
                ) {
                    routes.push((summon.id.clone(), route));
                }
            } else if owner.dead {
                if summon.state == EntityState::Run && !self.npc_routes.contains_key(&summon.id) {
                    summon.state = EntityState::Stand;
                }
            } else {
                let summon_kind = summon.entity_kind;
                let summon_x = summon.x;
                let summon_y = summon.y;
                let within_owner_leash = |target: &OwnedTargetSnapshot| {
                    owner.x.abs_diff(target.x) <= SOURCE_OWNED_FOLLOW_X
                        && owner.y.abs_diff(target.y) <= SOURCE_OWNED_FOLLOW_Y
                };
                let is_direct_attacker_of_self = |target: &OwnedTargetSnapshot| {
                    target.entity_kind == EntityKind::Enemy
                        && target.hp > 0
                        && target.state != EntityState::Dead
                        && target.target_player == owner.name
                        && matches!(
                            (summon_kind, target.target_kind),
                            (EntityKind::Pet, NpcTargetKind::Pet)
                                | (EntityKind::Summon, NpcTargetKind::Summon)
                        )
                };
                let can_engage = |target: &OwnedTargetSnapshot, current_target: &str| {
                    within_owner_leash(target)
                        || (is_direct_attacker_of_self(target)
                            && summon_x.abs_diff(target.x) <= SOURCE_ENTITY_ACTION_RANGE_X
                            && summon_y.abs_diff(target.y) <= SOURCE_ENTITY_ACTION_RANGE_Y)
                        || (target.entity_kind == EntityKind::Enemy
                            && target.id == current_target
                            && summon_x.abs_diff(target.x) <= SOURCE_OWNED_ATTACK_X
                            && summon_y.abs_diff(target.y) <= SOURCE_OWNED_ATTACK_Y)
                };
                let retained = targets.iter().find(|target| {
                    target.id == summon.owned_target_id
                        && matches!(
                            target.entity_kind,
                            EntityKind::Enemy | EntityKind::Player | EntityKind::Summon
                        )
                        && target.hp > 0
                        && target.state != EntityState::Dead
                });
                if retained.is_none() {
                    summon.owned_target_id.clear();
                    // KmNpc::ProcessAI first scans for an enemy attacking the
                    // owner (priority) or this owned actor. Skip candidates
                    // outside engagement reach so a distant enemy cannot shadow
                    // a reachable attacker. The subsequent owner-assistance
                    // check only overrides when the owner's combat object is
                    // itself within the owner leash; a stale out-of-range
                    // combat object must not wipe out a valid retaliation lock.
                    if let Some(target) = targets
                        .iter()
                        .find(|target| {
                            target.entity_kind == EntityKind::Enemy
                                && target.hp > 0
                                && target.state != EntityState::Dead
                                && target.target_player == owner.name
                                && target.target_kind == NpcTargetKind::Player
                                && can_engage(target, "")
                        })
                        .or_else(|| {
                            targets.iter().find(|target| {
                                is_direct_attacker_of_self(target) && can_engage(target, "")
                            })
                        })
                    {
                        summon.owned_target_id.clone_from(&target.id);
                    }
                    if let Some(target) = targets.iter().find(|target| {
                        target.id == owner.basic_attack_target
                            && target.hp > 0
                            && target.state != EntityState::Dead
                            && (target.entity_kind == EntityKind::Player
                                || target.entity_kind == EntityKind::Summon
                                || (target.entity_kind == EntityKind::Enemy
                                    && matches!(target.source_action, 1 | 2)))
                            && within_owner_leash(target)
                    }) {
                        summon.owned_target_id.clone_from(&target.id);
                    }
                }

                let target = targets
                    .iter()
                    .find(|target| target.id == summon.owned_target_id);
                if let Some(target) = target {
                    if !can_engage(target, &summon.owned_target_id) {
                        summon.owned_target_id.clear();
                        summon.state = EntityState::Stand;
                    } else if summon.x.abs_diff(target.x) <= SOURCE_OWNED_ATTACK_X
                        && summon.y.abs_diff(target.y) <= SOURCE_OWNED_ATTACK_Y
                    {
                        let can_attack =
                            !matches!(target.entity_kind, EntityKind::Player | EntityKind::Summon)
                                || allowed_pvp_pairs.contains(&(
                                    summon.owner_name.clone(),
                                    target.player_name.clone(),
                                ));
                        if !can_attack {
                            summon.state = EntityState::Stand;
                        } else {
                            summon.direction = crate::movement::source_direction_from_vector(
                                i32::from(target.x) - i32::from(summon.x),
                                i32::from(target.y) - i32::from(summon.y),
                            );
                            summon.state = EntityState::Attack;
                            attacks.push(OwnedSummonAttack {
                                owner_name: summon.owner_name.clone(),
                                map_id: map_name.clone(),
                                summon_id: summon.id.clone(),
                                target_id: target.id.clone(),
                                target_kind: target.entity_kind,
                                target_player: target.player_name.clone(),
                            });
                        }
                    } else {
                        let active_motion = self.npc_routes.get_mut(&summon.id);
                        if let Some(route) = chase_npc_to_position(
                            summon,
                            &map_name,
                            target.x,
                            target.y,
                            passability,
                            rng.gen_range(-64_i32..=64),
                            rng.gen_range(-32_i32..=32),
                            active_motion,
                        ) {
                            routes.push((summon.id.clone(), route));
                        }
                    }
                } else if summon.state == EntityState::Run
                    && !self.npc_routes.contains_key(&summon.id)
                {
                    summon.state = EntityState::Stand;
                }
            }

            if (
                summon.x,
                summon.y,
                summon.direction,
                summon.state,
                summon.owned_target_id.clone(),
            ) != before
            {
                changed.push(npc_view(summon));
            }
        }

        for summon in changed {
            self.broadcast(S2cMsg::NpcChanged { npc: summon });
        }
        for (id, route) in routes {
            self.install_npc_route(id, route);
        }
        attacks
    }

    /// One source one-second `ProcessActNpcAI` pass, with the Windows
    /// client's NPC-run handshake folded into server authority. The source
    /// client updates its destination once per second, refinds the route at a
    /// waypoint, and advances at `speed*2` X / `speed` Y every 40 ms.
    fn process_active_npcs(
        &mut self,
        players: &HashMap<String, NpcPlayerSnapshot>,
        passability: &PassabilityMap,
        rng: &mut impl Rng,
    ) -> Vec<NpcAggroHit> {
        let owned_targets: Vec<NpcAggroTargetSnapshot> = self
            .npcs
            .iter()
            .filter_map(|target| {
                let target_kind = match target.entity_kind {
                    EntityKind::Pet => NpcTargetKind::Pet,
                    EntityKind::Summon => NpcTargetKind::Summon,
                    _ => return None,
                };
                (!target.owner_name.is_empty()).then(|| NpcAggroTargetSnapshot {
                    entity_id: target.id.clone(),
                    owner_name: target.owner_name.clone(),
                    map: self.name.clone(),
                    x: target.x,
                    y: target.y,
                    life: target.hp,
                    life_max: target.template.life_max,
                    target_kind,
                })
            })
            .collect();
        let mut changed = Vec::new();
        let mut actions = Vec::new();
        let mut hits = Vec::new();
        let mut routes = Vec::new();

        for npc in &mut self.npcs {
            if !npc.active_ai || npc.target_player.is_empty() || !npc.is_alive() {
                continue;
            }
            // NPC lower-state durations are stored in the source's ten-unit
            // representation but decremented by one on each active 1 Hz pass.
            crate::effects::tick_npc_effects(npc, 1);
            let target = match npc.target_kind {
                NpcTargetKind::Player => players
                    .get(&npc.target_player)
                    .filter(|target| !target.dead && target.map == self.name)
                    .map(|target| NpcAggroTargetSnapshot {
                        entity_id: player_entity_id(&target.name),
                        owner_name: target.name.clone(),
                        map: target.map.clone(),
                        x: target.x,
                        y: target.y,
                        life: target.life,
                        life_max: target.life_max,
                        target_kind: NpcTargetKind::Player,
                    }),
                NpcTargetKind::Pet | NpcTargetKind::Summon => players
                    .get(&npc.target_player)
                    .filter(|owner| !owner.dead && owner.map == self.name)
                    .and_then(|_| {
                        owned_targets
                            .iter()
                            .find(|target| {
                                target.owner_name == npc.target_player
                                    && target.target_kind == npc.target_kind
                                    && target.life > 0
                            })
                            .cloned()
                    }),
            };
            let Some(target) = target else {
                continue;
            };

            let before = (npc.x, npc.y, npc.direction, npc.state);
            let dx = npc.x.abs_diff(target.x);
            let dy = npc.y.abs_diff(target.y);
            npc.ai_timer = npc.ai_timer.saturating_add(1);
            // A 眩晕 monster neither attacks, casts, nor moves:
            // `KmNpc::DoAttack`/`DoMagic`/`DoRun` return while
            // `m_StateEffect[EFFECT_FAINT] > 0` (KmNpc.cpp:331, 376, 429).
            // The Stand projection (and the 40 ms route pass) freezes it on
            // every client until the faint countdown expires.
            if npc.effects.timers[crate::effects::TIMER_FAINT] > 0 {
                npc.state = EntityState::Stand;
                if (npc.x, npc.y, npc.direction, npc.state) != before {
                    changed.push(npc_view(npc));
                }
                continue;
            }

            let magic_interval = npc.template.magic_interval_secs.max(1);
            let magic_due = npc.template.magic_count > 0 && npc.ai_timer % magic_interval == 1;
            if magic_due && dx <= SOURCE_NPC_MAGIC_RANGE_X && dy <= SOURCE_NPC_MAGIC_RANGE_Y {
                let ability = source_npc_magic_file(&npc.template, rng);
                npc.direction = crate::movement::source_direction_from_vector(
                    i32::from(target.x) - i32::from(npc.x),
                    i32::from(target.y) - i32::from(npc.y),
                );
                npc.state = EntityState::Magic;
                actions.push(npc_attack_action(
                    npc,
                    &target,
                    NpcAttackKind::Magic,
                    &ability,
                ));
                hits.push(NpcAggroHit {
                    map_id: self.name.clone(),
                    npc_id: npc.id.clone(),
                    npc_name: npc.template.name.clone(),
                    target_player: target.owner_name.clone(),
                    target_kind: target.target_kind,
                    target_entity_id: target.entity_id.clone(),
                    attack_kind: NpcAttackKind::Magic,
                    ability,
                    target_origin_x: target.x,
                    target_origin_y: target.y,
                });
            } else {
                let attack_interval = npc.template.attack_interval_secs.max(1);
                let physical_due = npc.ai_timer % attack_interval == 1;
                if physical_due
                    && dx <= SOURCE_ENTITY_ACTION_RANGE_X
                    && dy <= SOURCE_ENTITY_ACTION_RANGE_Y
                {
                    npc.direction = crate::movement::source_direction_from_vector(
                        i32::from(target.x) - i32::from(npc.x),
                        i32::from(target.y) - i32::from(npc.y),
                    );
                    npc.state = EntityState::Attack;
                    actions.push(npc_attack_action(
                        npc,
                        &target,
                        NpcAttackKind::Physical,
                        xlqy3_shared::tr!("普通攻击"),
                    ));
                    hits.push(NpcAggroHit {
                        map_id: self.name.clone(),
                        npc_id: npc.id.clone(),
                        npc_name: npc.template.name.clone(),
                        target_player: target.owner_name.clone(),
                        target_kind: target.target_kind,
                        target_entity_id: target.entity_id.clone(),
                        attack_kind: NpcAttackKind::Physical,
                        ability: xlqy3_shared::tr!("普通攻击").into(),
                        target_origin_x: target.x,
                        target_origin_y: target.y,
                    });
                    hits.extend(combat_rules::source_swing_bystander_hits(
                        npc,
                        &self.name,
                        &target.entity_id,
                        players,
                        &owned_targets,
                    ));
                } else if dx > SOURCE_BASIC_ATTACK_APPROACH_X || dy > SOURCE_BASIC_ATTACK_APPROACH_Y
                {
                    let active_motion = self.npc_routes.get_mut(&npc.id);
                    let (offset_x, offset_y) = active_npc_chase_offset(npc, rng);
                    if let Some(route) = chase_npc_to_position(
                        npc,
                        &self.name,
                        target.x,
                        target.y,
                        passability,
                        offset_x,
                        offset_y,
                        active_motion,
                    ) {
                        routes.push((npc.id.clone(), route));
                    }
                } else {
                    npc.state = EntityState::Stand;
                }
            }

            if (npc.x, npc.y, npc.direction, npc.state) != before {
                changed.push(npc_view(npc));
            }
        }

        for npc in changed {
            self.broadcast(S2cMsg::NpcChanged { npc });
        }
        for (id, route) in routes {
            self.install_npc_route(id, route);
        }
        for action in actions {
            self.broadcast(action);
        }
        hits
    }

    /// Resolve a delayed NPC-to-pet hit without mutating map state. The
    /// authenticated owner session persists `target_life_after` before it
    /// commits this plan, keeping the durable item and runtime projection on
    /// the same transaction boundary.
    pub(crate) fn prepare_owned_pet_hit(
        &self,
        hit: &NpcAggroHit,
        skills: &crate::skills::SkillCatalogue,
        rng: &mut impl Rng,
    ) -> Option<OwnedPetHitPlan> {
        if hit.target_kind != NpcTargetKind::Pet {
            return None;
        }
        let attacker = self
            .find_npc(&hit.npc_id)
            .filter(|npc| npc.is_alive())?
            .clone();
        let target_before = self
            .find_npc(&hit.target_entity_id)
            .filter(|target| {
                target.is_alive()
                    && target.entity_kind == EntityKind::Pet
                    && target.owner_name == hit.target_player
            })?
            .clone();
        let resolved = crate::combat::resolve_npc_owned_entity_hit(
            &attacker,
            &target_before,
            skills,
            hit.attack_kind,
            &hit.ability,
            rng,
        );
        let impact_x = match hit.attack_kind {
            NpcAttackKind::Physical => 64,
            NpcAttackKind::Magic => resolved.impact_range,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        let impact_y = match hit.attack_kind {
            NpcAttackKind::Physical => 32,
            NpcAttackKind::Magic => resolved.impact_range / 2,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        if target_before.x.abs_diff(hit.target_origin_x) > impact_x
            || target_before.y.abs_diff(hit.target_origin_y) > impact_y
        {
            return None;
        }
        let damage = if resolved.hit.is_miss {
            0
        } else {
            resolved.hit.damage.max(0)
        };
        Some(OwnedPetHitPlan {
            hit: hit.clone(),
            attacker,
            target_life_after: target_before.hp.saturating_sub(damage).max(0),
            target_before,
            resolved,
        })
    }

    /// Publish a previously prepared pet hit after the owning character row
    /// has committed. Exact pre-hit identity/life checks prevent a stale plan
    /// from being applied to a replacement or independently changed pet.
    pub(crate) fn commit_owned_pet_hit(&mut self, plan: OwnedPetHitPlan) -> bool {
        let attacker_is_current = self
            .find_npc(&plan.hit.npc_id)
            .is_some_and(|npc| npc.is_alive() && npc.id == plan.attacker.id);
        let target_is_current = self
            .find_npc(&plan.hit.target_entity_id)
            .is_some_and(|target| {
                target.is_alive()
                    && target.entity_kind == EntityKind::Pet
                    && target.owner_name == plan.hit.target_player
                    && target.hp == plan.target_before.hp
            });
        if !attacker_is_current || !target_is_current {
            return false;
        }

        let (target_x, target_y, target_life_max, target_name, changed, died) = {
            let Some(target) = self.find_npc_mut(&plan.hit.target_entity_id) else {
                return false;
            };
            if let Some((template, level)) = &plan.resolved.skill {
                crate::effects::apply_npc_skill(target, template, level);
            }
            target.effects.values[crate::effects::VALUE_SUCK] =
                plan.resolved.hit.shield_remaining.max(0);
            target.hp = plan.target_life_after;
            let died = target.hp == 0;
            if died {
                target.state = EntityState::Dead;
                target.ai_timer = 0;
                target.owned_target_id.clear();
            } else if target.owned_target_id.is_empty() {
                // KmNpc::BeAttacked / BeMagiced (blade2/src/KmNpc.cpp:1679-1686):
                // a struck idle pet immediately locks onto its attacker, even when
                // the hit arrived via bystander splash or an enemy targeting someone else.
                target.owned_target_id.clone_from(&plan.attacker.id);
            }
            (
                target.x,
                target.y,
                target.template.life_max,
                target.template.name.clone(),
                npc_view(target),
                died,
            )
        };
        let direction = crate::movement::source_direction_from_vector(
            i32::from(target_x) - i32::from(plan.attacker.x),
            i32::from(target_y) - i32::from(plan.attacker.y),
        );
        let damage = if plan.resolved.hit.is_miss {
            0
        } else {
            plan.resolved.hit.damage.max(0)
        };
        self.broadcast(S2cMsg::ActionResult {
            kind: match plan.hit.attack_kind {
                NpcAttackKind::Physical => ActionKind::BasicAttack,
                NpcAttackKind::Magic => ActionKind::Skill,
            },
            result: if plan.resolved.hit.is_miss {
                ActionResultKind::Miss
            } else if died {
                ActionResultKind::Killed
            } else {
                ActionResultKind::Hit
            },
            actor_id: plan.attacker.id,
            target_id: plan.hit.target_entity_id.clone(),
            ability: plan.hit.ability,
            actor_x: plan.attacker.x,
            actor_y: plan.attacker.y,
            target_x,
            target_y,
            direction,
            damage,
            target_life: plan.target_life_after,
            target_life_max,
            critical: plan.resolved.hit.is_crit && !plan.resolved.hit.is_miss,
            item_name: String::new(),
            quantity: 0,
            map_id: self.name.clone(),
            skill_id: String::new(),
            client_action_id: 0,
            reason: String::new(),
        });
        self.broadcast(S2cMsg::PlayerHit {
            target: target_name,
            attacker: plan.hit.npc_name,
            damage,
            element: plan.resolved.hit.element,
            is_crit: plan.resolved.hit.is_crit,
            is_miss: plan.resolved.hit.is_miss,
        });
        self.broadcast(S2cMsg::NpcChanged { npc: changed });
        true
    }

    /// Resolve one delayed `AddSpcPetHurt`/`AddSpcSumHurt` entry.
    ///
    /// Owned combat entities are transient map state, so this settlement does
    /// not enter the owner's character-save transaction. The hit still
    /// revalidates the exact runtime slot and source displacement rectangle
    /// before publishing life or death.
    fn apply_owned_entity_hit(
        &mut self,
        hit: &NpcAggroHit,
        skills: &crate::skills::SkillCatalogue,
        rng: &mut impl Rng,
    ) -> bool {
        if !matches!(hit.target_kind, NpcTargetKind::Pet | NpcTargetKind::Summon) {
            return false;
        }
        let Some(attacker) = self
            .find_npc(&hit.npc_id)
            .filter(|npc| npc.is_alive())
            .cloned()
        else {
            return false;
        };
        let Some(target_before) = self
            .find_npc(&hit.target_entity_id)
            .filter(|target| {
                target.is_alive()
                    && target.owner_name == hit.target_player
                    && matches!(
                        (target.entity_kind, hit.target_kind),
                        (EntityKind::Pet, NpcTargetKind::Pet)
                            | (EntityKind::Summon, NpcTargetKind::Summon)
                    )
            })
            .cloned()
        else {
            return false;
        };
        let resolved = crate::combat::resolve_npc_owned_entity_hit(
            &attacker,
            &target_before,
            skills,
            hit.attack_kind,
            &hit.ability,
            rng,
        );
        let impact_x = match hit.attack_kind {
            NpcAttackKind::Physical => 64,
            NpcAttackKind::Magic => resolved.impact_range,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        let impact_y = match hit.attack_kind {
            NpcAttackKind::Physical => 32,
            NpcAttackKind::Magic => resolved.impact_range / 2,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        if target_before.x.abs_diff(hit.target_origin_x) > impact_x
            || target_before.y.abs_diff(hit.target_origin_y) > impact_y
        {
            return false;
        }

        let (target_x, target_y, target_life, target_life_max, target_name, changed, died) = {
            let Some(target) = self.find_npc_mut(&hit.target_entity_id) else {
                return false;
            };
            if let Some((template, level)) = &resolved.skill {
                crate::effects::apply_npc_skill(target, template, level);
            }
            target.effects.values[crate::effects::VALUE_SUCK] =
                resolved.hit.shield_remaining.max(0);
            let damage = if resolved.hit.is_miss {
                0
            } else {
                resolved.hit.damage.max(0)
            };
            target.hp = target.hp.saturating_sub(damage).max(0);
            let died = target.hp == 0;
            if died {
                target.state = EntityState::Dead;
                target.ai_timer = 0;
                target.owned_target_id.clear();
            } else if target.owned_target_id.is_empty() {
                // KmNpc::BeAttacked / BeMagiced (blade2/src/KmNpc.cpp:1679-1686):
                // a struck idle summon/pet immediately locks onto its attacker.
                target.owned_target_id.clone_from(&attacker.id);
            }
            (
                target.x,
                target.y,
                target.hp,
                target.template.life_max,
                target.template.name.clone(),
                npc_view(target),
                died,
            )
        };
        let direction = crate::movement::source_direction_from_vector(
            i32::from(target_x) - i32::from(attacker.x),
            i32::from(target_y) - i32::from(attacker.y),
        );
        let damage = if resolved.hit.is_miss {
            0
        } else {
            resolved.hit.damage.max(0)
        };
        self.broadcast(S2cMsg::ActionResult {
            kind: match hit.attack_kind {
                NpcAttackKind::Physical => ActionKind::BasicAttack,
                NpcAttackKind::Magic => ActionKind::Skill,
            },
            result: if resolved.hit.is_miss {
                ActionResultKind::Miss
            } else if died {
                ActionResultKind::Killed
            } else {
                ActionResultKind::Hit
            },
            actor_id: attacker.id,
            target_id: hit.target_entity_id.clone(),
            ability: hit.ability.clone(),
            actor_x: attacker.x,
            actor_y: attacker.y,
            target_x,
            target_y,
            direction,
            damage,
            target_life,
            target_life_max,
            critical: resolved.hit.is_crit && !resolved.hit.is_miss,
            item_name: String::new(),
            skill_id: String::new(),
            client_action_id: 0,
            quantity: 0,
            map_id: self.name.clone(),
            reason: String::new(),
        });
        self.broadcast(S2cMsg::PlayerHit {
            target: target_name,
            attacker: hit.npc_name.clone(),
            damage,
            element: resolved.hit.element,
            is_crit: resolved.hit.is_crit,
            is_miss: resolved.hit.is_miss,
        });
        self.broadcast(S2cMsg::NpcChanged { npc: changed });
        true
    }

    /// Apply the player timer's `AddPetLife` / `AddSummonLife` meditation
    /// recovery to the connection-local owned slots.
    ///
    /// The source heals only a living slot in `NPC_STAND`, by exactly one
    /// percent of maximum life plus five. Owned slots do not participate in
    /// ordinary map-NPC regeneration.
    pub(crate) fn standing_pet_recovery(&self, owner_name: &str) -> Option<(i32, i32)> {
        let index = self.npc_index.find_pet_matching(&self.npcs, owner_name, |pet| {
            pet.state == EntityState::Stand && pet.hp > 0 && pet.hp < pet.template.life_max
        })?;
        let pet = self.npcs.get(index)?;
        let amount = pet.template.life_max / 100 + 5;
        Some((
            pet.hp,
            pet.hp
                .saturating_add(amount)
                .clamp(0, pet.template.life_max.max(0)),
        ))
    }

    /// Move the owner's live runtime pet from `before` to `after` life in
    /// place (神兽自动回血), keeping its route, timers and effects, and
    /// broadcast the change. A pet whose life no longer matches `before` (a
    /// hit or rebuild got there first) or that is dead is left alone.
    pub(crate) fn set_owned_pet_life(&mut self, owner_name: &str, before: i32, after: i32) -> bool {
        let Some(index) = self
            .npc_index
            .find_pet_mut_matching(&self.npcs, owner_name, |pet| {
                pet.hp > 0 && pet.hp == before
            })
        else {
            return false;
        };
        let pet = &mut self.npcs[index];
        pet.hp = after.clamp(0, pet.template.life_max.max(0));
        let view = npc_view(pet);
        self.broadcast(S2cMsg::NpcChanged { npc: view });
        true
    }

    pub(crate) fn recover_standing_owned_entities(&mut self, owner_name: &str) -> Vec<NpcView> {
        let mut changed = Vec::new();
        let indices = self.npc_index.summon_indices_mut(&self.npcs, owner_name);
        for index in indices {
            let Some(entity) = self.npcs.get_mut(index) else {
                continue;
            };
            if entity.owner_name != owner_name
                || entity.entity_kind != EntityKind::Summon
                || entity.state != EntityState::Stand
                || entity.hp <= 0
                || entity.hp >= entity.template.life_max
            {
                continue;
            }
            let amount = entity.template.life_max / 100 + 5;
            let before = entity.hp;
            entity.hp = entity
                .hp
                .saturating_add(amount)
                .clamp(0, entity.template.life_max.max(0));
            if entity.hp != before {
                changed.push(npc_view(entity));
            }
        }
        for npc in &changed {
            self.broadcast(S2cMsg::NpcChanged { npc: npc.clone() });
        }
        changed
    }
}

/// Advance one Windows one-second NPC movement slice (25 × 40 ms frames).
///
/// `flying` is the NPC `.chr` flag, not player mount state. Both select the
/// same alternate path grid: `LOW_OBST` becomes traversable while `MAP_OBST`
/// remains blocked. A source-spawned actor may leave its occupied blocked
/// origin toward the next passable path cell. Segment validation still rejects
/// every subsequent blocked cell; player movement has no origin exception.
#[cfg(test)]
pub(crate) fn advance_npc_navigation(
    actor: &mut NpcNavigationState,
    map_name: &str,
    destination_x: u16,
    destination_y: u16,
    passability: &PassabilityMap,
) {
    if !matches!(
        actor.entity_kind,
        EntityKind::Enemy | EntityKind::Pet | EntityKind::Summon
    ) || actor.speed == 0
    {
        actor.state = EntityState::Stand;
        return;
    }
    let Some(mut route) =
        NpcNavigationRoute::start(actor, map_name, (destination_x, destination_y), passability)
    else {
        return;
    };
    for _ in 0..25 {
        if route.advance_frame(actor, map_name, passability) != NavigationFrame::Moved {
            break;
        }
    }
}

fn chase_npc_to_position(
    npc: &mut NpcInstance,
    map_name: &str,
    target_x: u16,
    target_y: u16,
    passability: &PassabilityMap,
    offset_x: i32,
    offset_y: i32,
    active_motion: Option<&mut npc_navigation::NpcMotion>,
) -> Option<NpcNavigationRoute> {
    if npc.effects.timers[crate::effects::TIMER_FIXUP] > 0
        || npc.effects.timers[crate::effects::TIMER_FAINT] > 0
        || npc.template.speed == 0
    {
        npc.state = EntityState::Stand;
        return None;
    }
    let destination_x = (i32::from(target_x) + offset_x).clamp(0, i32::from(u16::MAX)) as u16;
    let destination_y = (i32::from(target_y) + offset_y).clamp(0, i32::from(u16::MAX)) as u16;
    if active_motion
        .is_some_and(|motion| motion.retarget(npc, map_name, (destination_x, destination_y)))
    {
        return None;
    }
    let mut actor = NpcNavigationState {
        entity_kind: npc.entity_kind,
        x: npc.x,
        y: npc.y,
        direction: npc.direction,
        state: npc.state,
        speed: npc.template.speed,
        flying: npc.template.flying,
    };
    let route = NpcNavigationRoute::start(
        &mut actor,
        map_name,
        (destination_x, destination_y),
        passability,
    );
    npc.x = actor.x;
    npc.y = actor.y;
    npc.direction = actor.direction;
    npc.state = actor.state;
    route
}

/// Source client `KmNpc::SetObst(NPC_OBST)`: every standing, living actor
/// (NPC, monster, pet, summon, or player) marks its cell in the walker's
/// obstacle grid, and the player's `KmMapPath` routes around it. Mounted and
/// flying walkers use the source's separate grid, which never receives
/// `NPC_OBST`, so they get no occupancy.
pub(crate) fn source_player_path_occupancy(
    world: &World,
    map_name: &str,
    mounted: bool,
) -> crate::passability::SourceNpcOccupancy {
    let mut occupancy = crate::passability::SourceNpcOccupancy::default();
    if mounted {
        return occupancy;
    }
    if let Some(map) = world.maps.get(map_name) {
        for npc in &map.npcs {
            if npc.state == EntityState::Stand {
                occupancy.mark(npc.x, npc.y);
            }
        }
    }
    for player in world.online.values() {
        if player.map == map_name && !player.dead && !player.move_running {
            occupancy.mark(player.x, player.y);
        }
    }
    occupancy
}

fn active_npc_chase_offset(npc: &NpcInstance, rng: &mut impl Rng) -> (i32, i32) {
    // The process-local preview still travels through ordinary source AI and
    // navigation, but its destination is fixed to the equipped pet. Random
    // source scatter can select an obstacle-backed fallback endpoint and make
    // a deterministic atlas E2E observe only the following Stand projection.
    if npc.spawn_id == "npc-spawn/debug-preview/actor" {
        (0, 0)
    } else {
        (rng.gen_range(-64_i32..=64), rng.gen_range(-32_i32..=32))
    }
}

fn source_owned_warp_destination(
    map_name: &str,
    owner_x: u16,
    owner_y: u16,
    owner_direction: u8,
    passability: &PassabilityMap,
) -> Option<(u16, u16)> {
    let offsets = [
        (64, 0),
        (64, 32),
        (0, 32),
        (-64, 23),
        (-64, 0),
        (-64, 32),
        (0, -32),
        (-64, -32),
    ];
    let (offset_x, offset_y) = offsets[usize::from(owner_direction & 7)];
    let raw_x = i32::from(owner_x) + offset_x;
    let raw_y = i32::from(owner_y) + offset_y;
    let x = ((raw_x - raw_x % 64) + 32).clamp(0, i32::from(u16::MAX)) as u16;
    let y = ((raw_y - raw_y % 32) + 16).clamp(0, i32::from(u16::MAX)) as u16;
    if passability.is_passable(map_name, x, y, false) {
        return Some((x, y));
    }

    passability
        .nearest_passable_point(map_name, x, y, false)
        .filter(|(fallback_x, fallback_y)| {
            fallback_x.abs_diff(x) <= SOURCE_OWNED_WARP_FALLBACK_X
                && fallback_y.abs_diff(y) <= SOURCE_OWNED_WARP_FALLBACK_Y
        })
}

fn npc_attack_action(
    npc: &NpcInstance,
    target: &NpcAggroTargetSnapshot,
    attack_kind: NpcAttackKind,
    ability: &str,
) -> S2cMsg {
    S2cMsg::ActionResult {
        kind: match attack_kind {
            NpcAttackKind::Physical => ActionKind::BasicAttack,
            NpcAttackKind::Magic => ActionKind::Skill,
        },
        result: ActionResultKind::Accepted,
        actor_id: npc.id.clone(),
        target_id: target.entity_id.clone(),
        ability: ability.to_string(),
        actor_x: npc.x,
        actor_y: npc.y,
        target_x: target.x,
        target_y: target.y,
        direction: npc.direction,
        damage: 0,
        target_life: target.life,
        target_life_max: target.life_max,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: target.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    }
}

/// An NPC auto-attack hit from the aggro tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcAttackKind {
    Physical,
    Magic,
}

#[derive(Debug, Clone)]
pub struct NpcAggroHit {
    pub map_id: String,
    pub npc_id: String,
    pub npc_name: String,
    /// The source owner name retained in `KsNpc::m_SpcName`.
    pub target_player: String,
    /// `KsNpc::m_AppeAct`: player, pet, or summon slot under that owner.
    pub target_kind: NpcTargetKind,
    /// Stable runtime ID captured when the attack animation begins.
    pub target_entity_id: String,
    pub attack_kind: NpcAttackKind,
    pub ability: String,
    /// Target coordinates captured when the attack animation begins. The
    /// source delayed-hurt list tests displacement from this origin at impact.
    pub target_origin_x: u16,
    pub target_origin_y: u16,
}

#[derive(Debug, Clone)]
pub(crate) struct OwnedPetHitPlan {
    hit: NpcAggroHit,
    attacker: NpcInstance,
    target_before: NpcInstance,
    resolved: crate::combat::ResolvedNpcPlayerHit,
    target_life_after: i32,
}

impl OwnedPetHitPlan {
    pub(crate) fn target_life_before(&self) -> i32 {
        self.target_before.hp
    }

    pub(crate) fn target_life_after(&self) -> i32 {
        self.target_life_after
    }
}

#[derive(Debug, Clone)]
struct PendingNpcHit {
    remaining_ticks: u8,
    hit: NpcAggroHit,
}

/// A private, durable combat reward queued to the owning authenticated
/// session. Multi-player settlement never mutates another session's
/// connection-local player copy directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatReward {
    pub target_player: String,
    pub map_id: String,
    pub npc_name: String,
    /// Fight EXP of each source `AddSpcFightExp` call, before player
    /// double/triple flags. The source derives pet EXP per call from this
    /// local value before applying the owner's character EXP flags.
    pub pet_exp_calls: Vec<i64>,
    pub exp: i64,
    pub numen: i32,
    /// Source partner favor awarded inside the maximum-contributor block.
    pub favor: i32,
    pub honor: i32,
    pub kill_credit: bool,
    /// True only for a contributor tied at the source maximum-damage value.
    /// Equipment 摄取 applies to that owner after death-script operations.
    pub fetch_on_kill: bool,
    /// Typed effects produced by a source NPC death script. The recipient's
    /// authenticated session applies and persists these with the base reward.
    pub script_operations: Vec<crate::death_scripts::SourcePlayerOperation>,
    pub script_messages: Vec<crate::death_scripts::ScriptLine>,
    /// Empty for standard NPC reward text; populated by PvP settlement.
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct PvpHit {
    pub target_player: String,
    pub attacker_name: String,
    /// Runtime actor identity. Direct attacks use the player entity; an owned
    /// summon uses its stable owner-qualified transient ID while all PK,
    /// punishment, and reward accounting still belongs to `attacker_name`.
    pub attacker_entity_id: String,
    pub map_id: String,
    pub action_kind: ActionKind,
    pub ability: String,
    pub attacker_x: u16,
    pub attacker_y: u16,
    pub direction: u8,
    pub damage: i32,
    pub shield_remaining: i32,
    pub critical: bool,
    pub is_miss: bool,
    pub element: WuXing,
    pub source: PvpHitSource,
}

/// Which source path produced a player-on-player hit.
#[derive(Debug, Clone)]
pub enum PvpHitSource {
    /// The attacking player's own basic attack (`RecvSpcBeAttack` TYPE_MPC).
    Basic,
    /// The attacker's pet or summon physical hit (TYPE_PET / TYPE_SMN);
    /// `attacker_entity_id` names the owned actor.
    Owned,
    /// A queued `SpcPkMpc` hurt resolved like `DelSpcHurt`. The victim applies
    /// the skill's state effects (`SetSpcStateEffect`) with this level.
    Skill {
        skill_id: String,
        level: Box<crate::skills::SkillLevel>,
        learned_level: u8,
    },
    /// `EFFECT_REBOUND_ATTACK/MAGIC` damage sent back to the original
    /// attacker through `SpcBeAttackByMpc`. A rebound never rebounds again.
    Rebound,
}

/// Private owner-session request produced by the authoritative version of the
/// selected client's shared pet/summon AI. The session revalidates the owned
/// slot and target, settles rewards through the ordinary NPC death
/// transaction, and only then releases the public hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedSummonAttack {
    pub owner_name: String,
    pub map_id: String,
    pub summon_id: String,
    pub target_id: String,
    pub target_kind: EntityKind,
    /// Populated for a player target so the world can route the source-owned
    /// attack to that character's authenticated victim session.
    pub target_player: String,
}

/// Post-caster-commit delivery for a non-offensive skill aimed at another
/// authenticated player. The recipient session owns its durable state and
/// revalidates the selected level and target state before applying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSkillEffect {
    pub target_player: String,
    pub caster_name: String,
    pub map_id: String,
    pub skill_id: String,
    pub learned_level: u8,
}

#[derive(Debug, Clone)]
pub enum CombatSessionEvent {
    Reward(CombatReward),
    PlayerHit(PvpHit),
    OwnedSummonAttack(OwnedSummonAttack),
    PlayerSkillEffect(PlayerSkillEffect),
}

/// Private cross-player currency projection. The authoritative transaction
/// updates `World::online` first, then the owning session adopts this absolute
/// snapshot and persists/sends it to its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldUpdateSessionEvent {
    pub gold: u64,
    pub store_gold: u64,
    pub item_gold: u64,
    pub reason: String,
}

/// The result of a storage job a session submitted to the storage writer
/// (`World::storage_writer`), posted back to that session's `storage` lane.
#[derive(Debug)]
pub enum StorageResult {
    /// The stored characters a 排行榜 (top ten) page ranks.
    TopTen {
        category: u8,
        players: anyhow::Result<Vec<PlayerState>>,
    },
}

/// Private friend-list refresh emitted when a listed character's online/map
/// status changes. The browser receives a complete typed snapshot, never a
/// client-authored status delta.
#[derive(Debug, Clone)]
pub struct FriendListSessionEvent {
    pub friends: Vec<xlqy3_shared::models::FriendEntry>,
}

/// Absolute guild identity projection delivered to the character's owning
/// session after an authoritative registry mutation. This prevents the next
/// ordinary player publication from restoring a stale guild_name/place copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildProjectionSessionEvent {
    pub guild_name: String,
    pub guild_place: String,
    /// `GameMain.cpp:10072` loads 称号 next to 职位, and `SetSpcTitle` broadcasts
    /// it so the actor label can repaint. It travels with the position for the
    /// same reason: both are process-local reads of the guild member row.
    pub guild_title: String,
}

#[derive(Debug)]
pub enum RemoteRecallSessionEvent {
    GuildProjection(GuildProjectionSessionEvent),
    /// Private dungeon transfer or 通天塔 floor result for this character.
    Dungeon(crate::dungeon::DungeonSessionEvent),
    /// GM operations (ledger revocation, grant to all online).
    Operations(crate::operations::OperationsSessionEvent),
    /// The killer's half of a player kill: `AddSpcHonor(Mpc, 1)` with its
    /// 通缉 announcement and automatic exile.
    PvpKill(PvpKillCredit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvpKillCredit {
    pub killer: String,
    pub victim: String,
    pub map_id: String,
    /// Criminal points to add (source `AddSpcHonor(Mpc, 1)`).
    pub honor: i32,
}

#[derive(Debug, Clone)]
pub(crate) struct SourceConnectedPlayerOwner {
    pub name: String,
    pub account: String,
}

#[derive(Debug, Clone)]
pub(crate) struct SourceMapPlayerOwner {
    pub name: String,
    pub account: String,
    pub connected: bool,
}

/// Immutable view of one authenticated character in source connection order.
///
/// Task hosts must never borrow or mutate another session's live `PlayerState`
/// directly. The selected Windows server nevertheless reads these fields while
/// resolving partner/random-destination teleports and live map-player queries,
/// so each VM advance gets a point-in-time copy made while the World lock is
/// held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceOnlinePlayerSnapshot {
    pub name: String,
    pub gender: xlqy3_shared::models::Gender,
    pub partner: String,
    pub master: String,
    pub prentice: String,
    pub map: String,
    pub x: u16,
    pub y: u16,
    pub level: u8,
    pub dead: bool,
    pub favor: i32,
    pub asc_class: xlqy3_shared::models::AscClass,
    pub fame: i32,
    pub honor: i32,
    pub on_sale: bool,
    pub punished: bool,
    /// Read-only cross-owner fields reached through the selected server's
    /// exact-two `GetTeamMember` helper. Keep this projection immutable so one
    /// task VM never borrows another session's live `PlayerState`.
    pub teammate_query: SourceTeammateQuerySnapshot,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceCarryItemSnapshot {
    /// Stable server-owned identity of the exact carry-list node. Teammate
    /// consumes carry this through the immutable VM snapshot so the target
    /// owner can reject a changed first-qualifying stack instead of silently
    /// consuming a different node.
    pub source_instance_id: u64,
    pub name: String,
    pub quantity: u16,
    pub expires_at_day: i32,
    /// Exact fields inspected or written by selected-server `ItemLog`.
    /// Keeping them beside the node identity lets the target owner reject an
    /// audit-relevant item mutation between the VM snapshot and preparation.
    pub audit: SourceItemAuditSnapshot,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceItemAuditSnapshot {
    pub cash_shop: bool,
    pub item_class: i32,
    pub quality: i32,
    pub wu_xing: xlqy3_shared::wu_xing::WuXing,
    pub gem_count: u8,
    pub appearance_flags: u32,
    pub enchant: u8,
}

impl SourceItemAuditSnapshot {
    pub(crate) fn from_item(item: &ItemSlot) -> Self {
        Self {
            cash_shop: item.cash_shop,
            item_class: item.item_class,
            quality: item.quality,
            wu_xing: item.wu_xing,
            gem_count: item.gem_count,
            appearance_flags: item.appearance_flags,
            enchant: item.enchant,
        }
    }

    pub(crate) fn source_loggable(&self) -> bool {
        self.cash_shop || self.item_class >= 3 || self.enchant >= 3
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceTeammateQuerySnapshot {
    /// Source `KsSpc::m_Flower`, read by actor-owned `SetTeamFlower`.
    pub flower: String,
    /// Source `m_CarryItem` order, represented by occupied web bag slots.
    pub carry_items: Vec<SourceCarryItemSnapshot>,
    /// Canonical selected-server `任务变量` namespace.
    pub task_variables: std::collections::BTreeMap<String, i32>,
    /// Canonical selected-server `任务记录` namespace.
    pub task_logs: std::collections::BTreeMap<String, i32>,
    /// Canonical selected-server `杀怪记录` namespace.
    pub kill_counts: std::collections::BTreeMap<String, u32>,
    /// Per-name values from the selected-server `好友列表` section.
    pub friend_favors: std::collections::BTreeMap<String, i32>,
}

/// Cached fields available through the selected Windows client's
/// `GpMap->m_MpcList`. This is intentionally session-local rather than a
/// second range query over the authoritative online-player list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceClientPlayerSnapshot {
    pub name: String,
    pub gender: u8,
    pub level: u8,
    pub profession: u8,
    pub asc_class: u8,
}

/// Fields installed in the selected Windows client's `m_FriendList` by
/// `SendSpcFriend`. The server assigns both packet values from the same
/// per-character `好友列表` integer, but retain the two client keys explicitly
/// because `GetFriendFavor` and `GetTeamFriendFavor` read different keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceClientFriendSnapshot {
    pub name: String,
    pub favor: i32,
    pub other_favor: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceConnectionSnapshot {
    /// Exact `LinkList->Items->Count`: every accepted game connection,
    /// including sockets that have not selected a character yet.
    pub connection_count: usize,
    /// Only connections whose `KmTcpLink::m_Spc` is non-null, retained in
    /// connection-accept order.
    pub players: Vec<SourceOnlinePlayerSnapshot>,
    /// Stable party identities and source join-order rosters at the same
    /// world-lock boundary as the online-player projection.
    pub parties: Vec<crate::party::SourcePartySnapshot>,
    /// Immutable loaded-guild name/master/member-position projection captured
    /// at the same world-lock boundary as players and parties.
    pub guilds: HashMap<String, crate::guild::SourceGuildSnapshot>,
    /// Present only after the owning connection attaches its retained
    /// client-side nearby-player list.
    pub client_players: Option<Vec<SourceClientPlayerSnapshot>>,
    /// Present only after the owning connection attaches the client friend
    /// list seeded by the selected server's `SendSpcFriend` packet stream.
    pub client_friends: Option<Vec<SourceClientFriendSnapshot>>,
    /// Exact process-wide `TMainForm::m_PlayerList` projection.
    ///
    /// This is deliberately distinct from `players`: selected hosts such as
    /// `GotoPlayer` resolve characters that remain in the process/map while
    /// offline trust management owns them, whereas RandomTransmit and
    /// RandomRecall must continue traversing only accepted connections.
    pub player_list: SourcePlayerListSnapshot,
    /// Exact `KsMap::m_SpcList` insertion order for every loaded source map.
    /// Only process-owned characters appear; ownerless debug projections are
    /// not source player nodes.
    pub map_players: HashMap<String, Vec<SourceOnlinePlayerSnapshot>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourcePlayerListSnapshot {
    /// Source `m_PlayerList` order, including active authenticated characters
    /// and any disconnected trust-managed characters retained by the world.
    pub players: Vec<SourceOnlinePlayerSnapshot>,
}

fn source_online_player_snapshot(player: &PlayerState) -> SourceOnlinePlayerSnapshot {
    SourceOnlinePlayerSnapshot {
        name: player.name.clone(),
        gender: player.gender,
        partner: player.partner.clone(),
        master: player.master.clone(),
        prentice: player.prentice.clone(),
        map: player.map.clone(),
        x: player.x,
        y: player.y,
        level: player.level,
        dead: player.dead,
        favor: player.favor,
        asc_class: player.asc_class,
        fame: player.fame,
        honor: player.honor,
        on_sale: player.on_sale,
        punished: crate::source_flags::active(player, crate::source_flags::PUNISH),
        teammate_query: SourceTeammateQuerySnapshot {
            flower: player.flower.clone(),
            carry_items: player
                .inventory
                .source_ordered_bag_indices()
                .into_iter()
                .filter_map(|index| {
                    player.inventory.bag[index]
                        .as_ref()
                        .map(|item| SourceCarryItemSnapshot {
                            source_instance_id: item.source_instance_id,
                            name: item.name.clone(),
                            quantity: item.quantity,
                            expires_at_day: item.expires_at_day,
                            audit: SourceItemAuditSnapshot::from_item(item),
                        })
                })
                .collect(),
            task_variables: player
                .task_vars
                .iter()
                .map(|(name, value)| (name.clone(), *value))
                .collect(),
            task_logs: player.task_state.source_logs.clone(),
            kill_counts: player.task_state.source_kill_counts.clone(),
            friend_favors: player
                .task_state
                .source_values
                .get("好友列表")
                .cloned()
                .unwrap_or_default(),
        },
    }
}

impl SourceConnectionSnapshot {
    pub(crate) fn attach_client_visibility(
        &mut self,
        visibility: &SessionVisibility,
        player: &PlayerState,
    ) {
        self.client_players = Some(visibility.source_client_players());
        self.client_friends = Some(
            player
                .task_state
                .source_values
                .get("好友列表")
                .into_iter()
                .flat_map(|values| values.iter())
                .map(|(name, value)| SourceClientFriendSnapshot {
                    name: name.clone(),
                    favor: *value,
                    other_favor: *value,
                })
                .collect(),
        );
    }
}

// ── World ─────────────────────────────────────────────────────────────────────

/// Who owns each online character: linked sessions and owners without a
/// client (characters still owned by this process after an offline-trust
/// handoff or a takeover stay in `online`, maps, parties, stalls and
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
/// process-local offline-trust actor. NPC-hit queues are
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

/// Process-local analogue of a linkless `KsSpc` retained in `m_PlayerList`.
/// The actor owns mutable state; this registry entry supplies exact-account
/// admission and a single-winner reconnect lease.
#[derive(Debug, Clone)]
pub(crate) struct ManagedCharacterHandle {
    pub actor_token: String,
    pub claim_token: Option<String>,
    pub command_tx: mpsc::UnboundedSender<ManagedCharacterCommand>,
    /// Set for a character parked by a takeover (stage 3a: the newer login
    /// rebinds it instead of reloading it) rather than by 离线托管: saved
    /// and released at this time if no login has taken it back.
    pub detached_until: Option<std::time::Instant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MapNpcResetOutcome {
    pub maps: Vec<String>,
    pub removed: usize,
    pub spawned: usize,
}

/// Completion acknowledgements emitted only by the ordinary world scheduler.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DebugWorldTickPhase {
    pub completed_frames: u64,
    pub completed_ai_passes: u64,
    pub next_frame_deadline: Option<Instant>,
    pub next_ai_deadline: Option<Instant>,
    /// Tick work still in flight (a storage request, a clear waiting for
    /// the script gate); frames are acknowledged once none is.
    pub work_in_flight: u32,
    /// Frames, and decision passes among them, that ran while work was in
    /// flight.
    pub unacknowledged_frames: u64,
    pub unacknowledged_ai_passes: u64,
}

impl DebugWorldTickPhase {
    /// A frame of the ordinary scheduler ran.
    pub(crate) fn frame_ran(
        &mut self,
        next_frame: Instant,
        next_ai: Option<Instant>,
        ai_pass: bool,
    ) {
        self.next_frame_deadline = Some(next_frame);
        self.next_ai_deadline = next_ai;
        self.unacknowledged_frames += 1;
        self.unacknowledged_ai_passes += u64::from(ai_pass);
        self.acknowledge();
    }

    pub(crate) fn work_started(&mut self) {
        self.work_in_flight += 1;
    }

    pub(crate) fn work_finished(&mut self) {
        self.work_in_flight = self.work_in_flight.saturating_sub(1);
        self.acknowledge();
    }

    fn acknowledge(&mut self) {
        if self.work_in_flight > 0 {
            return;
        }
        self.completed_frames = self
            .completed_frames
            .saturating_add(std::mem::take(&mut self.unacknowledged_frames));
        self.completed_ai_passes = self
            .completed_ai_passes
            .saturating_add(std::mem::take(&mut self.unacknowledged_ai_passes));
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DebugAssistantPollPhase {
    pub session_token: String,
    pub last_poll_ms: Option<u64>,
    pub next_deadline: Instant,
}

/// The game's read-only data: every catalogue loaded at start-up (design
/// §4.4, `G::Data`). [`World`] holds it in an `Arc`, so code can clone it
/// out and use it without the world lock, and every future owner shares
/// one copy. Start-up and tests fill it through [`World::data_mut`] before
/// anything else holds it; afterwards it never changes.
pub struct GameData {
    pub npc_templates: HashMap<String, Arc<NpcTemplate>>,
    /// The static login catalogue per locale, encoded once at startup
    /// (`login_catalogue`). Empty in unit-test worlds: logins then encode it.
    pub login_catalogues: crate::login_catalogue::LoginCatalogues,
    /// Selected `GameServer.ini` PK switches (`data/social/pk.json`).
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
    /// Characters whose session ends with 退出游戏: they leave their team at
    /// once instead of keeping the slot for the reconnect grace.
    pub(crate) team_leaves_on_logout: std::collections::HashSet<String>,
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
    pub maps: HashMap<String, MapInstance>,
    /// O(1) index from owner character name to the map holding their active
    /// runtime pet (`EntityKind::Pet`).
    owned_pet_maps: HashMap<String, String>,
    /// O(1) index from owner character name to the map holding their active
    /// runtime summon (`EntityKind::Summon`).
    owned_summon_maps: HashMap<String, String>,
    /// The game's read-only catalogues (`GameData`), shared without the
    /// world lock.
    pub data: Arc<GameData>,
    pub online: HashMap<String, PlayerState>, // name → live state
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
    /// at start-up and hourly; login copies it into `PlayerState::rank`.
    pub(crate) source_level_ranks: HashMap<String, i32>,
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
    pub(crate) assistant_runtimes: crate::session::source_receipt_context::AssistantRuntimes,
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
    /// One pending party invitation per target character. Invitations are
    /// process-local capabilities and are consumed by `TeamAccept`.
    pub pending_party_invites: HashMap<String, String>,
    /// One pending source Team.cpp application per party leader. Applications
    /// are process-local capabilities consumed by AcceptApplication.
    pub pending_party_applications: HashMap<String, String>,
    /// One source Friend.cpp AddFriendPassive request per target.  This is a
    /// transient connection capability; durable lists change only on accept.
    pub pending_friend_invites: HashMap<String, String>,
    /// Who owns each online character (the engine's account-level online
    /// table, `engine_session::online`): a linked session (`owners.linked`)
    /// or an owner without a client (`owners.parked`: offline trust, or a
    /// character kept for a newer login). Character display names are
    /// globally unique in the Windows runtime, so it is keyed by name; an
    /// account owns at most one character.
    pub(crate) owners: CharacterOwners,
    /// Recent account takeovers (guards against legacy auto-reconnect).
    pub(crate) recent_takeovers: recent_takeovers::RecentTakeovers,
    /// Characters whose disconnect save is being written outside the world
    /// lock. They stay in `owners.linked` (so admission keeps waiting)
    /// until the write has ended; a forced takeover release skips them.
    pub(crate) disconnect_saves_in_flight: HashSet<String>,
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
    /// Which character holds the source-script gate (`script_gate::KEY`
    /// among the world owner's gates), so its own kills re-enter it.
    pub(crate) source_script_gate_holder: crate::script_gate::ScriptGateHolder,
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
    snapshot_sink: Option<crate::storage_snapshot::SnapshotSink>,
    /// Storage jobs whose result a session waits for as an event
    /// (`engine_persist::writer`), run in order on one thread.
    pub(crate) storage_writer: engine_persist::writer::Writer,
    /// Who holds each character key gated for a holder (a session or the
    /// offline-trust actor, `session::world_job::storage`), so the holder
    /// re-enters its own keys.
    pub(crate) key_holders: HashMap<String, u64>,
    /// The durable row revision of each character with an owner, the one
    /// its next revision-checked commit compares against (stage 3a). An
    /// owner keeps its own copy in step at every handler; revisions only
    /// grow, so the newer of two copies is the larger.
    pub(crate) storage_revisions: HashMap<String, i64>,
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
    /// Authoritative XLQY 3.0 runtime service (hot-reloadable dynamic rates,
    /// 90-min 华中「灵气潮汐」, World Bosses, infinite bag, gacha, weekly Tower).
    pub v3: crate::v3_service::V3RuntimeService,
}

/// Selected Windows chat routing result before transport delivery.
///
/// The source client paints its own accepted line while the server sends only
/// to other links. The web client waits for an authoritative echo, so the
/// caller writes that one echo directly and uses these names only for the
/// other connected recipients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceChatRoute {
    Recipients(Vec<String>),
    Unavailable(&'static str),
}

fn rekey_name_entry<T>(entries: &mut HashMap<String, T>, old_name: &str, new_name: &str) {
    if let Some(value) = entries.remove(old_name) {
        debug_assert!(
            !entries.contains_key(new_name),
            "committed rename target unexpectedly exists in a name-keyed registry"
        );
        entries.insert(new_name.to_string(), value);
    }
}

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
            team_leaves_on_logout: Default::default(),
            debug_random_seed: None,
            debug_random_counter: 0,
            simulation_clock: engine_clock::system_clock(),
            debug_world_tick_phase: DebugWorldTickPhase::default(),
            debug_assistant_poll_phase: HashMap::new(),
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
            online: HashMap::new(),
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
            mailboxes: Default::default(),
            pending_npc_hits: Vec::new(),
            pending_pvp_hurts: Vec::new(),
            direct_trades: crate::direct_trade::new_registry(),
            assistant_runtimes: crate::session::source_receipt_context::AssistantRuntimes::new(),
            item_receipt_line_watermarks: HashMap::new(),
            next_assistant_run_id: 0,
            assistant_navigations: HashMap::new(),
            assistant_exchanges: HashMap::new(),
            next_assistant_movement_id: 0,
            dungeons: crate::dungeon::DungeonRegistry::default(),
            pending_marriage_proposals: HashMap::new(),
            pending_party_invites: HashMap::new(),
            pending_party_applications: HashMap::new(),
            pending_friend_invites: HashMap::new(),
            owners: CharacterOwners::default(),
            recent_takeovers: Default::default(),
            disconnect_saves_in_flight: HashSet::new(),
            parties: PartyList::new(),
            source_drops: SourceDropCatalogue::default(),
            source_death_scripts: SourceDeathScriptCatalogue::default(),
            source_reward_timer_ticks: 0,
            source_monster_siege_state: 0,
            source_team_exp_limit: 0,
            source_script_gate_holder: Default::default(),
            equipment_upgrade_windows: HashMap::new(),
            equipment_refine_pending: HashMap::new(),
            source_gathering: crate::gathering::SourceGatheringCatalogue::default(),
            task_dialogues: task_dialogues::TaskDialogues::new(),
            client_script_variables: HashMap::new(),
            guilds: GuildRegistry::new(),
            guild_revision: 0,
            snapshot_sink: None,
            storage_writer: engine_persist::writer::Writer::start("xlqy-storage")
                .expect("start the storage writer thread"),
            key_holders: HashMap::new(),
            storage_revisions: HashMap::new(),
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
            v3: crate::v3_service::V3RuntimeService::new(
                crate::v3_store::V3SqliteStore::open_in_memory()
                    .expect("in-memory v3 sqlite store"),
            ),
        }
    }

    /// Advance the XLQY 3.0 live tick (90-min 华中「灵气潮汐」 & World Boss
    /// spawn scheduler) using the world's authoritative simulation clock.
    pub fn tick_v3_world(&mut self) -> Vec<String> {
        let now_ms = self.simulation_clock.unix_time_ms();
        let mut rng = rand::thread_rng();
        let broadcasts = self.v3.tick(now_ms, &mut rng);
        for line in &broadcasts {
            tracing::info!(broadcast = %line, "XLQY 3.0 world broadcast");
        }
        let boss_maps: Vec<String> = self
            .v3
            .bosses
            .values()
            .filter(|b| b.alive)
            .map(|b| b.map_name.clone())
            .collect();
        for map_id in boss_maps {
            self.sync_v3_world_bosses_on_map(&map_id);
        }
        broadcasts
    }

    /// Record committed reward grants: durable through the snapshot sink,
    /// and kept in the bounded in-process tail.
    pub(crate) fn record_reward_grants(
        &mut self,
        account: &str,
        character: &str,
        grants: Vec<xlqy3_shared::welfare::RewardGrant>,
    ) {
        const RECENT: usize = 512;
        let at = self.simulation_clock.unix_time_ms();
        let mut entries = Vec::with_capacity(grants.len());
        for grant in grants {
            let entry = crate::rewards::ledger::RewardLedgerEntry::from_grant(
                account, character, at, grant,
            );
            if let Err(error) = entry.validate() {
                tracing::warn!(%error, character, "dropping invalid reward ledger row");
                continue;
            }
            if self.reward_ledger_recent.len() >= RECENT {
                self.reward_ledger_recent.pop_front();
            }
            self.reward_ledger_recent.push_back(entry.clone());
            entries.push(entry);
        }
        if let Some(sink) = &self.snapshot_sink {
            sink.append_reward_ledger(entries);
        }
    }

    pub fn set_simulation_clock(&mut self, clock: SharedSimulationClock) {
        self.movement_timer_epoch = clock.now();
        self.simulation_clock = clock;
    }

    pub(crate) fn set_snapshot_sink(&mut self, sink: crate::storage_snapshot::SnapshotSink) {
        self.snapshot_sink = Some(sink);
    }

    pub(crate) fn set_recovered_guild_registry(&mut self, loaded: crate::db::LoadedGuildRegistry) {
        self.guilds = loaded.registry;
        self.guild_revision = loaded.revision.max(0);
    }

    pub(crate) fn snapshot_guilds_nonblocking(&mut self) {
        let revision_hint = self.guild_revision.max(0);
        self.guild_revision = revision_hint.saturating_add(1);
        if let Some(sink) = &self.snapshot_sink {
            sink.snapshot_guild_registry(revision_hint, &self.guilds);
        }
    }

    pub(crate) fn guild_revision(&self) -> u64 {
        self.guild_revision.max(0) as u64
    }

    pub(crate) fn guild_info_message(&self, guild_name: &str) -> Option<S2cMsg> {
        let guild = self.guilds.guilds.get(guild_name)?;
        Some(S2cMsg::GuildInfo {
            revision: self.guild_revision.max(0) as u64,
            scope: xlqy3_shared::models::GuildViewScope::Own,
            name: guild.name.clone(),
            master: guild.master.clone(),
            level: guild.level,
            exp: guild.exp,
            fame: guild.fame,
            money: guild.money,
            members: guild.member_views(),
            notices: guild.notice_views(),
        })
    }

    pub(crate) fn publish_guild_info(&self, guild_name: &str) {
        self.publish_guild_info_except(guild_name, "");
    }

    pub(crate) fn publish_guild_info_except(&self, guild_name: &str, exclude: &str) {
        let Some(message) = self.guild_info_message(guild_name) else {
            return;
        };
        let Some(guild) = self.guilds.guilds.get(guild_name) else {
            return;
        };
        for member_name in &guild.member_order {
            if member_name == exclude {
                continue;
            }
            self.mailboxes.messages.post(member_name, message.clone());
        }
    }

    pub(crate) fn set_guild_member_presence(&mut self, player: &PlayerState, online: bool) {
        let guild_name = player.guild_name.clone();
        let member_exists = self
            .guilds
            .guilds
            .get(&guild_name)
            .is_some_and(|guild| guild.members.contains_key(&player.name));
        if !member_exists {
            return;
        }
        let client = if online {
            player.online_client.presented()
        } else {
            xlqy3_shared::models::ClientKind::Unspecified
        };
        let changed = self.guilds.set_member_presence(
            &player.guild_name,
            &player.name,
            player.level,
            online,
            client,
        );
        if changed.is_some() {
            self.snapshot_guilds_nonblocking();
        }
        if online || changed.is_some() {
            self.publish_guild_info(&guild_name);
        }
    }

    pub(crate) fn snapshot_player_nonblocking(
        &self,
        account: &str,
        revision: &mut i64,
        player: &PlayerState,
    ) {
        let revision_hint = (*revision).max(0);
        *revision = revision_hint.saturating_add(1);
        if let Some(sink) = &self.snapshot_sink {
            let persisted = self.player_with_assistant_statistics(player);
            let v3_rec = self.v3.players.get(&player.name).map(|rec| {
                let mut snap = rec.clone();
                snap.money = persisted.gold;
                (snap, self.simulation_clock.unix_time_ms())
            });
            sink.snapshot_player_with_v3(account.to_string(), revision_hint, &persisted, v3_rec);
        }
    }

    /// Capture live counters, not the source form's minute-old presentation
    /// cache. Run IDs, pending actions, clocks, and EXP baselines stay runtime.
    pub(crate) fn player_with_assistant_statistics(&self, player: &PlayerState) -> PlayerState {
        let mut persisted = player.clone();
        if let Some(runtime) = self.assistant_runtimes.get(&player.name) {
            persisted.assistant_profile.statistics.counters = runtime.export_statistics();
        }
        persisted
    }

    /// Resolve the exact single-process selected-Windows chat topology.
    ///
    /// The `messages` mailbox lane is the accepted-link population. Managed
    /// offline-trust characters intentionally remain in `online`, maps,
    /// parties, and guilds, but have no attached client and are therefore not
    /// recipients. Near chat uses the source `BroadCastMap` strict rectangle.
    pub(crate) fn source_chat_route(
        &self,
        actor: &PlayerState,
        channel: u8,
        private_target: &str,
    ) -> SourceChatRoute {
        use xlqy3_shared::chat_channel::{GUILD, MAP, NEAR, PRIVATE, TEAM, WORLD};

        if channel == WORLD && actor.level < 20 {
            return SourceChatRoute::Unavailable(xlqy3_shared::tr!("20级以下不能使用公聊频道"));
        }
        if channel == MAP && actor.level < 10 {
            return SourceChatRoute::Unavailable(xlqy3_shared::tr!("10级以下不能使用区域频道"));
        }

        let connected = |name: &str| self.mailboxes.messages.is_open(name);
        let mut recipients = match channel {
            WORLD => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .cloned()
                .collect::<Vec<_>>(),
            MAP => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .filter(|name| {
                    self.online
                        .get(name.as_str())
                        .is_some_and(|player| player.map == actor.map)
                })
                .cloned()
                .collect::<Vec<_>>(),
            NEAR => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .filter(|name| {
                    self.online.get(name.as_str()).is_some_and(|player| {
                        player.map == actor.map
                            && player.x.abs_diff(actor.x) < SOURCE_PLAYER_BROADCAST_WIDTH
                            && player.y.abs_diff(actor.y) < SOURCE_PLAYER_BROADCAST_HEIGHT
                    })
                })
                .cloned()
                .collect::<Vec<_>>(),
            TEAM => {
                let Some(party) = self.parties.find_by_member(&actor.name) else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("您还没有组队"));
                };
                party
                    .members()
                    .iter()
                    .map(|member| member.id.clone())
                    .filter(|name| name != &actor.name && connected(name))
                    .collect::<Vec<_>>()
            }
            GUILD => {
                let Some(guild) = self.guilds.find_by_member(&actor.name) else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("您还没有帮派"));
                };
                guild
                    .member_order
                    .iter()
                    .filter(|name| name.as_str() != actor.name && connected(name))
                    .cloned()
                    .collect::<Vec<_>>()
            }
            PRIVATE => {
                if private_target.is_empty() {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("没有私聊对象"));
                }
                if private_target == actor.name {
                    Vec::new()
                } else if self.owners.parked.contains_key(private_target) {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("私聊对象在离线托管"));
                } else if connected(private_target) {
                    vec![private_target.to_string()]
                } else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("私聊对象不在线"));
                }
            }
            _ => return SourceChatRoute::Unavailable(xlqy3_shared::tr!("聊天频道无效")),
        };
        recipients.retain(|name| {
            !self.online.get(name).is_some_and(|recipient| {
                recipient
                    .blocked
                    .iter()
                    .any(|blocked| blocked == &actor.name)
            })
        });
        recipients.sort();
        recipients.dedup();
        SourceChatRoute::Recipients(recipients)
    }

    /// Publish one already-committed character identity migration through all
    /// process-local name keys and source name references. This method is
    /// intentionally infallible: uniqueness and owner revisions were checked
    /// before the durable commit, so publication must never leave a half-rekey.
    pub(crate) fn publish_player_identity_rename(
        &mut self,
        old_name: &str,
        new_name: &str,
        player: &PlayerState,
    ) {
        debug_assert_eq!(player.name, new_name);
        let old_entity_id = player_entity_id(old_name);
        let new_player_view = player_view(player, &self.data);

        for associated in self.source_connection_players.values_mut() {
            if associated == old_name {
                *associated = new_name.to_string();
            }
        }
        for entry in &mut self.npc_detection_order {
            if entry == old_name {
                *entry = new_name.to_string();
            }
        }
        rekey_name_entry(&mut self.npc_detection_ticks, old_name, new_name);

        self.source_player_maps.remove(old_name);
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| name != old_name && name != new_name);
        }
        self.source_map_player_order
            .entry(player.map.clone())
            .or_default()
            .push(new_name.to_string());
        self.source_player_maps
            .insert(new_name.to_string(), player.map.clone());

        self.mailboxes.rekey(old_name, new_name);
        self.assistant_runtimes.rekey(old_name, new_name);
        rekey_name_entry(&mut self.assistant_navigations, old_name, new_name);
        rekey_name_entry(&mut self.assistant_exchanges, old_name, new_name);
        rekey_name_entry(&mut self.pending_marriage_proposals, old_name, new_name);
        for proposer in self.pending_marriage_proposals.values_mut() {
            if proposer == old_name {
                *proposer = new_name.to_string();
            }
        }
        rekey_name_entry(&mut self.pending_party_invites, old_name, new_name);
        for inviter in self.pending_party_invites.values_mut() {
            if inviter == old_name {
                *inviter = new_name.to_string();
            }
        }
        rekey_name_entry(&mut self.pending_party_applications, old_name, new_name);
        for applicant in self.pending_party_applications.values_mut() {
            if applicant == old_name {
                *applicant = new_name.to_string();
            }
        }
        rekey_name_entry(&mut self.pending_friend_invites, old_name, new_name);
        for requester in self.pending_friend_invites.values_mut() {
            if requester == old_name {
                *requester = new_name.to_string();
            }
        }
        self.owners.rekey(old_name, new_name);
        self.task_dialogues.rekey(old_name, new_name);
        rekey_name_entry(&mut self.client_script_variables, old_name, new_name);
        rekey_name_entry(&mut self.storage_revisions, old_name, new_name);
        rekey_name_entry(&mut self.session_views, old_name, new_name);

        self.forget_pvp_hurts_of(old_name);
        for pending in &mut self.pending_npc_hits {
            if pending.hit.target_player == old_name {
                pending.hit.target_player = new_name.to_string();
            }
            if pending.hit.target_entity_id == old_entity_id {
                pending.hit.target_entity_id = new_player_view.id.clone();
            }
        }
        if let Some(map_id) = self.owned_pet_maps.remove(old_name) {
            self.owned_pet_maps.insert(new_name.to_string(), map_id);
        }
        if let Some(map_id) = self.owned_summon_maps.remove(old_name) {
            self.owned_summon_maps.insert(new_name.to_string(), map_id);
        }
        for map in self.maps.values_mut() {
            map.npc_index.rename_owner(old_name, new_name);
            for npc in &mut map.npcs {
                if npc.owner_name == old_name {
                    npc.owner_name = new_name.to_string();
                }
                if npc.target_player == old_name {
                    npc.target_player = new_name.to_string();
                }
                for contribution in &mut npc.contributions {
                    if contribution.player_name == old_name {
                        contribution.player_name = new_name.to_string();
                    }
                }
            }
            for item in &mut map.floor_items {
                if item.owner == old_name {
                    item.owner = new_name.to_string();
                }
            }
        }

        let renamed_guild = self
            .guilds
            .find_by_member(old_name)
            .map(|guild| guild.name.clone());
        self.guilds.rename_member(old_name, new_name);
        let party_update = self.parties.rename_member(old_name, new_name);

        self.online.remove(old_name);
        self.online.insert(new_name.to_string(), player.clone());
        self.v3.rekey_player(old_name, new_name);
        self.publish_friend_status(old_name);
        self.publish_friend_status(new_name);

        if let Some(map) = self.maps.get(&player.map) {
            map.broadcast(S2cMsg::NpcDespawned { id: old_entity_id });
            map.broadcast(S2cMsg::NpcSpawned {
                npc: new_player_view,
            });
        }
        if let Some((message, members)) = party_update {
            for member in members {
                self.mailboxes.messages.post(&member, message.clone());
            }
        }
        if let Some(guild_name) = renamed_guild {
            self.snapshot_guilds_nonblocking();
            self.publish_guild_info(&guild_name);
        }
    }

    /// Remove proposals involving a character that has fully disconnected.
    /// Managed offline-trust actors are not passed here and retain proposals.
    pub(crate) fn clear_marriage_proposals_for(&mut self, name: &str) {
        self.pending_marriage_proposals
            .retain(|target, proposer| target != name && proposer != name);
    }

    /// Remove party invitations involving a character that has fully
    /// disconnected. Managed offline-trust actors retain their capabilities.
    pub(crate) fn clear_party_invites_for(&mut self, name: &str) {
        self.pending_party_invites
            .retain(|target, inviter| target != name && inviter != name);
        self.pending_party_applications
            .retain(|leader, applicant| leader != name && applicant != name);
    }

    pub(crate) fn clear_friend_invites_for(&mut self, name: &str) {
        self.pending_friend_invites
            .retain(|target, requester| target != name && requester != name);
    }

    pub(crate) fn register_npc_detection_player(
        &mut self,
        player_name: &str,
        online_time_secs: i32,
    ) {
        if !self
            .npc_detection_order
            .iter()
            .any(|name| name == player_name)
        {
            self.npc_detection_order.push(player_name.to_string());
        }
        self.npc_detection_ticks
            .entry(player_name.to_string())
            .or_insert(online_time_secs.rem_euclid(10) as u8);
    }

    /// Resolve the owner account of any process-owned character. Connection
    /// algorithms must continue reading `owners.linked` directly; task
    /// hosts that traverse source `m_PlayerList` use this combined projection.
    pub(crate) fn process_player_account(&self, player_name: &str) -> Option<&str> {
        self.owners
            .linked
            .get(player_name)
            .map(|session| session.account.as_str())
            .or_else(|| {
                self.owners
                    .parked
                    .get(player_name)
                    .map(|managed| managed.account.as_str())
            })
    }

    /// Snapshot the source `m_PlayerList` owner population in registration
    /// order. Unlike accepted-link traversal this deliberately includes the
    /// process-local offline-trust actor. Ownerless `online` debug projections
    /// are not members of the source player list.
    /// The characters a session or the offline-trust actor owns, in the
    /// source's process player order.
    pub(crate) fn source_process_players(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for name in &self.npc_detection_order {
            if self.process_player_account(name).is_none() {
                continue;
            }
            if !self.online.contains_key(name) {
                bail!("process player '{name}' has no authoritative online projection");
            }
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(name).is_some(),
                "process player '{name}' has no owner channel"
            );
            names.push(name.clone());
        }
        Ok(names)
    }

    fn reconcile_source_map_player_order(&mut self) {
        let current = self
            .npc_detection_order
            .iter()
            .filter_map(|name| {
                self.process_player_account(name)?;
                self.online
                    .get(name)
                    .map(|player| (name.clone(), player.map.clone()))
            })
            .collect::<Vec<_>>();
        let current_names = current
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<HashSet<_>>();

        self.source_player_maps
            .retain(|name, _| current_names.contains(name));
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| current_names.contains(name));
        }

        for (name, map_id) in current {
            let changed_map = self.source_player_maps.get(&name) != Some(&map_id);
            let already_ordered = self
                .source_map_player_order
                .get(&map_id)
                .is_some_and(|order| order.iter().any(|entry| entry == &name));
            if changed_map || !already_ordered {
                for order in self.source_map_player_order.values_mut() {
                    order.retain(|entry| entry != &name);
                }
                self.source_map_player_order
                    .entry(map_id.clone())
                    .or_default()
                    .push(name.clone());
                self.source_player_maps.insert(name, map_id);
            }
        }
        self.source_map_player_order
            .retain(|_, order| !order.is_empty());
    }

    /// Snapshot one source `KsMap::m_SpcList` owner population in insertion
    /// order. Both connected and linkless offline-managed characters remain
    /// members; ownerless debug projections are excluded.
    pub(crate) fn source_map_player_owners(
        &mut self,
        map_id: &str,
    ) -> Result<Vec<SourceMapPlayerOwner>> {
        self.reconcile_source_map_player_order();
        let names = self
            .source_map_player_order
            .get(map_id)
            .cloned()
            .unwrap_or_default();
        let mut owners = Vec::with_capacity(names.len());
        for name in names {
            let player = self.online.get(&name).ok_or_else(|| {
                anyhow::anyhow!("map player '{name}' has no authoritative online projection")
            })?;
            if player.map != map_id {
                bail!(
                    "map player '{name}' changed from '{}' to '{}'",
                    map_id,
                    player.map
                );
            }
            let account = self
                .process_player_account(&name)
                .ok_or_else(|| anyhow::anyhow!("map player '{name}' has no authoritative owner"))?
                .to_string();
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(&name).is_some(),
                "map player '{name}' has no owner channel"
            );
            owners.push(SourceMapPlayerOwner {
                connected: self.owners.linked.contains_key(&name),
                name,
                account,
            });
        }
        Ok(owners)
    }

    /// Snapshot admitted `KmTcpLink::m_Spc` owners in accepted-link order.
    ///
    /// Unlike `source_process_players`, this is the population traversed
    /// by `TMainForm::GiveItemToAll`: pre-login links have no character,
    /// offline-trust actors have no link, and ownerless debug projections are
    /// not eligible.
    pub(crate) fn source_connected_player_owners(&self) -> Result<Vec<SourceConnectedPlayerOwner>> {
        let names = if self.source_connection_order.is_empty() {
            // Unit-level worlds without transports retain the same
            // authenticated-registration fallback as source_connection_snapshot.
            self.npc_detection_order.clone()
        } else {
            self.source_connection_order
                .iter()
                .filter_map(|id| self.source_connection_players.get(id).cloned())
                .collect()
        };
        let mut owners = Vec::with_capacity(names.len());
        for name in names {
            let Some(session) = self.owners.linked.get(&name) else {
                if self.source_connection_order.is_empty() {
                    continue;
                }
                bail!("connected player '{name}' has no authenticated owner");
            };
            if !self.online.contains_key(&name) {
                bail!("connected player '{name}' has no authoritative online projection");
            }
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(&name).is_some(),
                "connected player '{name}' has no owner channel"
            );
            owners.push(SourceConnectedPlayerOwner {
                name,
                account: session.account.clone(),
            });
        }
        Ok(owners)
    }

    pub(crate) fn unregister_npc_detection_player(&mut self, player_name: &str) {
        self.npc_detection_order.retain(|name| name != player_name);
        self.npc_detection_ticks.remove(player_name);
        self.source_player_maps.remove(player_name);
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| name != player_name);
        }
        self.source_map_player_order
            .retain(|_, order| !order.is_empty());
    }

    fn source_monster_siege_gate_wave_actions() -> Vec<crate::task_ir::TaskWorldAction> {
        use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
        use crate::task_ir::TaskWorldAction;

        const GATES: [(&str, (u16, u16), &[(u16, u16)]); 4] = [
            (
                xlqy3_shared::tr!("北"),
                (20035, 5087),
                &[
                    (20046, 4993),
                    (20205, 5095),
                    (20085, 4867),
                    (20246, 4977),
                    (20351, 5063),
                    (20185, 4789),
                    (20291, 4892),
                    (20368, 4955),
                    (20514, 5040),
                ],
            ),
            (
                xlqy3_shared::tr!("南"),
                (7032, 13033),
                &[
                    (6734, 13085),
                    (6846, 13212),
                    (6541, 13055),
                    (6732, 13225),
                    (6873, 13327),
                    (6372, 13054),
                    (6463, 13221),
                    (6520, 13369),
                    (6705, 13553),
                ],
            ),
            (
                xlqy3_shared::tr!("西"),
                (5166, 6453),
                &[
                    (5149, 6378),
                    (5020, 6430),
                    (5179, 6288),
                    (5005, 6356),
                    (4871, 6416),
                    (4723, 6297),
                    (4890, 6269),
                    (5017, 6210),
                    (5118, 6171),
                ],
            ),
            (
                xlqy3_shared::tr!("东"),
                (20174, 13301),
                &[
                    (20174, 13439),
                    (20313, 13354),
                    (20138, 13540),
                    (20275, 13426),
                    (20381, 13333),
                    (20143, 13642),
                    (20222, 13758),
                    (20387, 13417),
                    (20466, 13327),
                ],
            ),
        ];

        let mut actions = Vec::with_capacity(44);
        for (gate, head, elites) in GATES {
            actions.push(TaskWorldAction::Spawn(SourceSpawnIntent {
                npc_name: "鬼兵头目".into(),
                count: 1,
                location: SourceSpawnLocation::FixedMap {
                    map_id: "杭州城".into(),
                    x: head.0,
                    y: head.1,
                },
            }));
            actions.extend(elites.iter().map(|&(x, y)| {
                TaskWorldAction::Spawn(SourceSpawnIntent {
                    npc_name: "鬼兵精锐".into(),
                    count: 1,
                    location: SourceSpawnLocation::FixedMap {
                        map_id: "杭州城".into(),
                        x,
                        y,
                    },
                })
            }));
            actions.push(TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!(fmt "杭州城{gate}门出现大批鬼王精锐！请将士们奋勇抗敌！"),
            });
        }
        actions
    }

    /// Execute only the selected `GongCheng/gqgc/gqnpc` procedures from the
    /// minute script. This stays explicit like the already-selected
    /// global-EXP branch, while retaining source ordering and inclusive
    /// `CheckTime` endpoints.
    fn run_source_monster_siege_minute(&mut self, now: chrono::DateTime<chrono::Local>) {
        use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
        use crate::task_ir::TaskWorldAction;

        if now.weekday().number_from_monday() <= 6 {
            return;
        }
        let time = now.time();
        if !source_time_between(time, 8, 53, 11, 3) {
            return;
        }

        if source_time_between(time, 8, 55, 8, 59) {
            self.source_monster_siege_state = 0;
        }
        if source_time_between(time, 8, 59, 9, 0) {
            self.publish_task_world_actions(vec![TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!("今天的『怪物攻城』活动还有1分钟就开始啦！").into(),
            }]);
            return;
        }
        if source_time_between(time, 9, 0, 9, 1) {
            self.publish_task_world_actions(vec![TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!("『怪物攻城』活动开始！").into(),
            }]);
        }
        if source_time_between(time, 9, 0, 9, 5) {
            if self.source_monster_siege_state == 0 {
                self.publish_task_world_actions(Self::source_monster_siege_gate_wave_actions());
                self.source_monster_siege_state = 1;
            }
            return;
        }
        if source_time_between(time, 9, 5, 10, 59) {
            if self.source_monster_siege_state == 1 {
                let first_wave_alive = self.maps.get("杭州城").is_some_and(|map| {
                    map.npcs.iter().any(|npc| {
                        npc.state != EntityState::Dead
                            && matches!(npc.template.name.as_str(), "鬼兵头目" | "鬼兵精锐")
                    })
                });
                if !first_wave_alive {
                    let mut actions = vec![
                        TaskWorldAction::Spawn(SourceSpawnIntent {
                            npc_name: "幽冥鬼王分身".into(),
                            count: 10,
                            location: SourceSpawnLocation::RandomMap {
                                map_id: "杭州城".into(),
                            },
                        }),
                        TaskWorldAction::Spawn(SourceSpawnIntent {
                            npc_name: "鬼王援兵".into(),
                            count: 130,
                            location: SourceSpawnLocation::RandomMap {
                                map_id: "杭州城".into(),
                            },
                        }),
                        TaskWorldAction::WorldMessage {
                            text: xlqy3_shared::tr!("幽冥鬼王分身带领援兵出现在杭州城外！").into(),
                        },
                    ];
                    actions.extend(Self::source_monster_siege_gate_wave_actions());
                    self.publish_task_world_actions(actions);
                    self.source_monster_siege_state = 2;
                }
            }
            return;
        }
        if source_time_between(time, 10, 59, 11, 0) {
            self.publish_task_world_actions(vec![TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!("今天的『怪物攻城』活动还有1分钟就结束啦！").into(),
            }]);
        }
        if source_time_between(time, 11, 0, 11, 1) {
            self.publish_task_world_actions(vec![TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!("今天的『怪物攻城』活动结束！").into(),
            }]);
        }
    }

    /// Publish a complete friend snapshot to every connected character that
    /// lists `changed_name`. Call after admission, map transition, or full
    /// disconnect so status does not depend on manual list editing.
    pub(crate) fn publish_friend_status(&self, changed_name: &str) -> usize {
        let mut sent = 0;
        // Presence is a private typed session projection. Every production
        // transport drains the `messages` mailbox lane; the older dedicated
        // friend-list receiver was never consumed by WebSocket, which made
        // disconnect updates silently disappear for the Rust/WASM client.
        for (player_name, sender) in self.mailboxes.messages.addresses() {
            let Some(player) = self.online.get(player_name) else {
                continue;
            };
            if !player.friends.iter().any(|friend| friend == changed_name) {
                continue;
            }
            let friends = player
                .friends
                .iter()
                .map(|name| {
                    let target = self
                        .mailboxes
                        .messages
                        .is_open(name)
                        .then(|| self.online.get(name))
                        .flatten();
                    xlqy3_shared::models::FriendEntry {
                        name: name.clone(),
                        online: target.is_some(),
                        map: target.map_or_else(String::new, |target| target.map.clone()),
                        online_client: target
                            .map(|target| target.online_client.presented())
                            .unwrap_or_default(),
                        favor: player
                            .task_state
                            .source_values
                            .get("好友列表")
                            .and_then(|values| values.get(name))
                            .copied()
                            .unwrap_or(0),
                        other_favor: player
                            .task_state
                            .source_values
                            .get("好友列表")
                            .and_then(|values| values.get(name))
                            .copied()
                            .unwrap_or(0),
                    }
                })
                .collect();
            if sender
                .send(xlqy3_shared::models::S2cMsg::FriendList { friends })
                .is_ok()
            {
                sent += 1;
            }
        }
        sent
    }

    /// Keep test/debug insertions deterministic while production sessions use
    /// registration order, matching the source linked list.
    fn reconcile_npc_detection_players(&mut self) {
        self.npc_detection_order
            .retain(|name| self.online.contains_key(name));
        self.npc_detection_ticks
            .retain(|name, _| self.online.contains_key(name));
        let tracked: HashSet<&str> = self
            .npc_detection_order
            .iter()
            .map(String::as_str)
            .collect();
        let mut missing: Vec<String> = self
            .online
            .keys()
            .filter(|name| !tracked.contains(name.as_str()))
            .cloned()
            .collect();
        missing.sort();
        for name in missing {
            let online_time_secs = self.online[&name].online_time_secs;
            self.register_npc_detection_player(&name, online_time_secs);
        }
    }

    pub(crate) fn register_source_connection(&mut self) -> String {
        let id = Uuid::new_v4().to_string();
        self.source_connection_order.push(id.clone());
        id
    }

    pub(crate) fn associate_source_connection(
        &mut self,
        connection_id: &str,
        player_name: &str,
    ) -> bool {
        if !self
            .source_connection_order
            .iter()
            .any(|id| id == connection_id)
        {
            return false;
        }
        self.source_connection_players
            .insert(connection_id.to_string(), player_name.to_string());
        true
    }

    pub(crate) fn unregister_source_connection(&mut self, connection_id: &str) {
        self.source_connection_order
            .retain(|id| id != connection_id);
        self.source_connection_players.remove(connection_id);
    }

    pub(crate) fn disassociate_source_player(&mut self, player_name: &str) {
        self.source_connection_players
            .retain(|_, associated| associated != player_name);
    }

    /// Snapshot `LinkList->Items->Count` plus non-null `m_Spc` values in
    /// accepted-connection order. Unit-level callers that do not own transport
    /// connections fall back to authenticated registration order.
    pub(crate) fn source_connection_snapshot(&mut self) -> SourceConnectionSnapshot {
        self.reconcile_npc_detection_players();
        self.reconcile_source_map_player_order();
        let ordered_names: Vec<&str> = if self.source_connection_order.is_empty() {
            self.npc_detection_order
                .iter()
                .map(String::as_str)
                .collect()
        } else {
            self.source_connection_order
                .iter()
                .filter_map(|id| self.source_connection_players.get(id).map(String::as_str))
                .collect()
        };
        let players = ordered_names
            .into_iter()
            .filter_map(|name| self.online.get(name))
            .map(source_online_player_snapshot)
            .collect();
        let player_list = SourcePlayerListSnapshot {
            players: self
                .npc_detection_order
                .iter()
                .filter_map(|name| self.online.get(name))
                .map(source_online_player_snapshot)
                .collect(),
        };
        let map_players = self
            .source_map_player_order
            .iter()
            .map(|(map_id, order)| {
                (
                    map_id.clone(),
                    order
                        .iter()
                        .filter_map(|name| self.online.get(name))
                        .map(source_online_player_snapshot)
                        .collect(),
                )
            })
            .collect();
        SourceConnectionSnapshot {
            connection_count: if self.source_connection_order.is_empty() {
                self.npc_detection_order.len()
            } else {
                self.source_connection_order.len()
            },
            players,
            parties: self.parties.source_snapshots(),
            guilds: self.guilds.source_snapshots(),
            client_players: None,
            client_friends: None,
            player_list,
            map_players,
        }
    }

    fn advance_npc_detection_players(&mut self) -> Vec<NpcPlayerSnapshot> {
        self.reconcile_npc_detection_players();
        let mut due = Vec::new();
        for name in self.npc_detection_order.clone() {
            let ticks = self.npc_detection_ticks.entry(name.clone()).or_insert(0);
            *ticks = (*ticks + 1) % 10;
            if *ticks != 0 {
                continue;
            }
            if let Some(player) = self.online.get(&name) {
                let life_max =
                    crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                due.push(NpcPlayerSnapshot {
                    name: player.name.clone(),
                    map: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: player.move_direction,
                    basic_attack_target: source_combat_object(player),
                    life: player.life,
                    life_max,
                    dead: player.dead,
                    hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                        || crate::source_flags::active(player, crate::source_flags::HIDE),
                });
            }
        }
        due
    }

    #[cfg(test)]
    /// Create a map entry and spawn NPCs from a simple spawn table.
    pub fn spawn_map(&mut self, map_name: &str, spawns: &[(String, u32, u16, u16)]) {
        let map = self
            .maps
            .entry(map_name.to_string())
            .or_insert_with(|| MapInstance::new(map_name.to_string()));
        for (template_id, count, base_x, base_y) in spawns {
            let tmpl = match self.data.npc_templates.get(template_id) {
                Some(t) => t.clone(),
                None => {
                    tracing::warn!("NPC template '{}' missing", template_id);
                    continue;
                }
            };
            for i in 0..*count {
                let x = base_x + (i as u16 % 10) * 64;
                let y = base_y + (i as u16 / 10) * 32;
                let spawn_id = format!("npc-spawn/runtime/{map_name}/{template_id}/{i:04}");
                map.push_npc(NpcInstance {
                    id: runtime_entity_id(&spawn_id),
                    spawn_id,
                    owner_name: String::new(),
                    entity_kind: tmpl.entity_kind,
                    chr_file: tmpl.chr_file.clone(),
                    direction: 0,
                    state: EntityState::Stand,
                    interaction: tmpl.interaction,
                    source_action: tmpl.source_action,
                    anchor_x: 0,
                    anchor_y: 0,
                    has_anchor: false,
                    home_x: x,
                    home_y: y,
                    provenance: NpcSpawnProvenance::default(),
                    element: tmpl.element,
                    hp: tmpl.life_max,
                    x,
                    y,
                    relive_timer: 0,
                    temporary_lifetime_secs: if tmpl.source_type == 1 {
                        tmpl.respawn_secs
                    } else {
                        0
                    },
                    ai_timer: 0,
                    death_effect_cleanup_pending: false,
                    kill_settlement_pending: false,
                    effects: Default::default(),
                    target_player: String::new(),
                    target_kind: NpcTargetKind::Player,
                    owned_target_id: String::new(),
                    active_ai: false,
                    contributions: Vec::new(),
                    template: tmpl.clone(),
                });
            }
        }
        tracing::info!("Map '{}': {} NPCs spawned", map_name, map.npcs.len());
    }

    /// Materialize `AddNpc` / `AddMapNpc` after the killing player's durable
    /// transaction commits. The selected server marks both forms type 1, so
    /// they disappear on death instead of joining the normal respawn cycle.
    pub(crate) fn spawn_source_script_npcs(
        &mut self,
        intent: &crate::death_scripts::SourceSpawnIntent,
        rng: &mut impl Rng,
    ) {
        use crate::death_scripts::SourceSpawnLocation;

        let map_id = match &intent.location {
            SourceSpawnLocation::RandomMap { map_id }
            | SourceSpawnLocation::AroundPlayer { map_id, .. }
            | SourceSpawnLocation::FixedMap { map_id, .. } => map_id,
        };
        // Remake rule: on a permanently open treasure-cave map the declared
        // roster respawns by itself, so a script copy (e.g. 骷髅战将.txt's
        // replacement `AddMapNpc`) would only grow the population.
        if self.always_open_suppresses_script_spawn(map_id, &intent.npc_name) {
            return;
        }
        let template_id = template_id_for_name(&intent.npc_name);
        let Some(mut template) = self.data.npc_templates.get(&template_id).cloned() else {
            tracing::warn!(
                npc = %intent.npc_name,
                "source death script requested an unknown NPC template"
            );
            return;
        };
        Arc::make_mut(&mut template).source_type = 1;

        for _ in 0..intent.count {
            let (map_name, x, y, direction) = match &intent.location {
                SourceSpawnLocation::RandomMap { map_id } => {
                    let Some(position) = self
                        .data
                        .passability
                        .random_source_npc_position(map_id, rng)
                    else {
                        tracing::warn!(
                            map = %map_id,
                            npc = %intent.npc_name,
                            "source death script could not find a random NPC position"
                        );
                        continue;
                    };
                    (map_id.clone(), position.x, position.y, position.direction)
                }
                SourceSpawnLocation::AroundPlayer { map_id, x, y } => {
                    let mut candidate = (*x, *y);
                    for _ in 0..100 {
                        candidate = (
                            (i32::from(*x) + rng.gen_range(-320..=320))
                                .clamp(0, i32::from(u16::MAX)) as u16,
                            (i32::from(*y) + rng.gen_range(-240..=240))
                                .clamp(0, i32::from(u16::MAX)) as u16,
                        );
                        if self.data.passability.is_passable(
                            map_id,
                            candidate.0,
                            candidate.1,
                            false,
                        ) {
                            break;
                        }
                    }
                    (map_id.clone(), candidate.0, candidate.1, 0)
                }
                SourceSpawnLocation::FixedMap { map_id, x, y } => (map_id.clone(), *x, *y, 0),
            };
            let Some(map) = self.maps.get_mut(&map_name) else {
                tracing::warn!(
                    map = %map_name,
                    npc = %intent.npc_name,
                    "source death script requested an unloaded map"
                );
                continue;
            };
            let spawn_id = format!("npc-spawn/source-script/{}", Uuid::new_v4());
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                template.entity_kind,
                &template.chr_file,
                direction,
                template.interaction,
                template.source_action,
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            // `AddSpcNpc`/`AddMapNpc` set `m_Type = 1`; `ProcessNpcAI`
            // (GameMain.cpp:6593-6607) counts `m_ReliveTime` down for every such
            // NPC, living or dead, and deletes it at zero. `GetNpcData` floors
            // `m_ReliveTime` to 60 s and `类别 × 3600` s for every NPC
            // (GameMain.cpp:12392-12406), talk NPCs included.
            npc.temporary_lifetime_secs = source_script_npc_lifetime_secs(&template);
            let event = S2cMsg::NpcSpawned {
                npc: npc_view(&npc),
            };
            map.push_npc(npc);
            map.broadcast(event);
        }
    }

    /// Replace the one process-local actor used by the declarative visual
    /// review harness. The lookup is by stable template id; production worlds
    /// never call this method because the session command is debug-gated.
    pub(crate) fn replace_debug_actor_preview(
        &mut self,
        map_id: &str,
        template_id: &str,
        preview_slot: &str,
        x: u16,
        y: u16,
    ) -> Result<()> {
        let template = self
            .data
            .npc_templates
            .get(template_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("unknown debug actor template: {template_id}"))?;
        // The source ten-second lifecycle reinitializes living fixed/classed
        // NPCs on obstacles. A visual fixture must not spawn inside a wall and
        // repeatedly delete/heal its combat target. Preserve valid exact input;
        // otherwise resolve the source grid before replacing any existing actor.
        let (x, y) = if self.data.passability.is_passable(map_id, x, y, false) {
            (x, y)
        } else {
            self.data
                .passability
                .nearest_passable_point(map_id, x, y, false)
                .ok_or_else(|| anyhow::anyhow!("debug actor preview has no passable source cell"))?
        };
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug actor map: {map_id}"))?;
        let spawn_id = format!("npc-spawn/debug-preview/{preview_slot}");
        let runtime_id = runtime_entity_id(&spawn_id);
        map.retire_debug_actor_target(&runtime_id);
        map.retain_npcs(|npc| npc.spawn_id != spawn_id);
        let npc = source_instance(
            template.clone(),
            &spawn_id,
            template.entity_kind,
            &template.chr_file,
            0,
            template.interaction,
            template.source_action,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        map.push_npc(npc);
        Ok(())
    }

    /// Mirror one real source dialogue provider onto a deterministic target
    /// map for browser task tests. Its character template and selected-client
    /// dialogue VM are cloned unchanged; only the map-qualified script lookup
    /// and process-local spawn coordinates are test-owned.
    pub(crate) fn replace_debug_dialogue_showcase(
        &mut self,
        source_map: &str,
        map_id: &str,
        name: &str,
        x: u16,
        y: u16,
    ) -> Result<NpcView> {
        let template = self
            .data
            .npc_templates
            .values()
            .filter(|template| {
                template.name == name
                    && template.entity_kind == EntityKind::FriendlyNpc
                    && template.interaction == EntityInteraction::Talk
            })
            .min_by_key(|template| {
                (
                    !template.template_id.contains(source_map),
                    template.template_id.as_str(),
                )
            })
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing debug dialogue provider template: {name}"))?;
        let (x, y) = self
            .data
            .passability
            .nearest_passable_point(map_id, x, y, false)
            .ok_or_else(|| anyhow::anyhow!("debug dialogue provider is not source-passable"))?;
        let source_script_id = format!("talk/{source_map}/{name}.txt");
        let alias_script_id = format!("talk/{map_id}/{name}.txt");
        let alias_exists = self
            .data
            .task_ir
            .as_ref()
            .is_some_and(|catalogue| catalogue.script(&alias_script_id).is_some());
        if !alias_exists {
            self.try_data_mut()
                .ok_or_else(|| {
                    anyhow::anyhow!("game data is shared; cannot install a debug dialogue alias")
                })?
                .task_ir
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?
                .install_debug_client_script_alias(&source_script_id, &alias_script_id)?;
        }

        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug dialogue map: {map_id}"))?;
        let spawn_id = format!("npc-spawn/debug-dialogue-showcase/{name}");
        let removed_ids = map
            .npcs
            .extract_if(.., |npc| npc.spawn_id == spawn_id)
            .map(|npc| npc.id)
            .collect::<Vec<_>>();
        let npc = source_instance(
            template.clone(),
            &spawn_id,
            EntityKind::FriendlyNpc,
            &template.chr_file,
            0,
            EntityInteraction::Talk,
            template.source_action,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        let view = npc_view(&npc);
        map.push_npc(npc);
        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        map.broadcast(S2cMsg::NpcSpawned { npc: view.clone() });
        Ok(view)
    }

    /// Select source rows without losing the catalogue index used by the
    /// resource action contract and deterministic debug entity id.
    fn debug_resource_showcase_selection(
        names: &[String],
        focus_index: usize,
        full_catalogue: bool,
    ) -> Result<Vec<(usize, String)>> {
        anyhow::ensure!(
            focus_index < names.len(),
            "debug resource index out of range"
        );
        if full_catalogue {
            Ok(names.iter().cloned().enumerate().collect())
        } else {
            Ok(vec![(focus_index, names[focus_index].clone())])
        }
    }

    /// Resource fixtures replace map content, never actors owned by a player.
    /// Pets and summons share `MapInstance::npcs` with ordinary map actors, so
    /// an unconditional drain silently deletes them from a sustained Assistant
    /// run even though their equipped/summoned state remains authoritative.
    fn debug_resource_showcase_replaces(entity_kind: EntityKind) -> bool {
        !matches!(entity_kind, EntityKind::Pet | EntityKind::Summon)
    }

    fn debug_resource_showcase_focus_offset(
        focus_direction: u8,
        at_origin: bool,
    ) -> Result<(i32, i32)> {
        if at_origin {
            return Ok((0, 0));
        }
        const FOCUS_OFFSETS: [(i32, i32); 8] = [
            (0, 32),
            (-64, 32),
            (-64, 0),
            (-64, -32),
            (0, -32),
            (64, -32),
            (64, 0),
            (64, 32),
        ];
        FOCUS_OFFSETS
            .get(usize::from(focus_direction))
            .copied()
            .ok_or_else(|| anyhow::anyhow!("debug resource direction out of range"))
    }

    /// Replace one map's NPC rows with either the complete selected-source
    /// catalogue for visual review, or only the focused source row for routine
    /// browser E2E. The focused mode avoids decoding dozens of unrelated actor
    /// atlases while preserving the production resource action path.
    pub(crate) fn replace_debug_resource_showcase(
        &mut self,
        map_id: &str,
        origin_x: u16,
        origin_y: u16,
        interaction: EntityInteraction,
        focus_index: usize,
        focus_direction: u8,
        focus_at_origin: bool,
        full_catalogue: bool,
    ) -> Result<Vec<NpcView>> {
        let names = self.source_gathering.resource_names(interaction);
        anyhow::ensure!(!names.is_empty(), "empty debug resource category");
        let selected =
            Self::debug_resource_showcase_selection(&names, focus_index, full_catalogue)?;
        let (focus_dx, focus_dy) =
            Self::debug_resource_showcase_focus_offset(focus_direction, focus_at_origin)?;
        if !focus_at_origin {
            debug_assert_eq!(
                crate::movement::source_direction_from_vector(focus_dx, focus_dy),
                focus_direction
            );
        }

        let templates = selected
            .into_iter()
            .map(|(source_index, name)| {
                let template_id = template_id_for_name(&name);
                self.data
                    .npc_templates
                    .get(&template_id)
                    .cloned()
                    .map(|template| (source_index, name, template))
                    .ok_or_else(|| anyhow::anyhow!("missing resource template {template_id}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug resource map: {map_id}"))?;
        let removed_ids = map
            .npcs
            .extract_if(.., |npc| {
                Self::debug_resource_showcase_replaces(npc.entity_kind)
            })
            .map(|npc| npc.id)
            .collect::<Vec<_>>();
        let columns = if templates.len() <= 24 { 6_i32 } else { 9_i32 };
        let item_count = i32::try_from(templates.len()).unwrap_or(i32::MAX);
        let row_count = (item_count + columns - 1) / columns;
        let base_x = i32::from(origin_x) - ((columns - 1) * 112) / 2;
        let base_y = i32::from(origin_y) - ((row_count - 1) * 96) / 2;

        for (placement_index, (source_index, name, template)) in templates.into_iter().enumerate() {
            let placement_index = i32::try_from(placement_index).unwrap_or(i32::MAX);
            let mut x = base_x + (placement_index % columns) * 112;
            let mut y = base_y + (placement_index / columns) * 96;
            if source_index == focus_index {
                x = i32::from(origin_x) + focus_dx;
                y = i32::from(origin_y) + focus_dy;
            } else if (x - i32::from(origin_x)).abs() < 150 && (y - i32::from(origin_y)).abs() < 90
            {
                y += 224;
            }
            let x = x.clamp(0, i32::from(u16::MAX)) as u16;
            let y = y.clamp(0, i32::from(u16::MAX)) as u16;
            let spawn_id = format!(
                "npc-spawn/debug-resource-showcase/{}/{source_index:03}",
                match interaction {
                    EntityInteraction::Dig => "dig",
                    EntityInteraction::Gather => "gather",
                    EntityInteraction::Item => "peel",
                    _ => unreachable!("validated resource interaction"),
                }
            );
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                if interaction == EntityInteraction::Item {
                    EntityKind::Enemy
                } else {
                    template.entity_kind
                },
                &template.chr_file,
                0,
                if interaction == EntityInteraction::Item {
                    template.interaction
                } else {
                    interaction
                },
                if interaction == EntityInteraction::Item {
                    template.source_action
                } else {
                    match interaction {
                        EntityInteraction::Dig => 4,
                        EntityInteraction::Gather => 5,
                        _ => unreachable!("validated resource interaction"),
                    }
                },
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            Arc::make_mut(&mut npc.template).name = name;
            npc.active_ai = false;
            if interaction == EntityInteraction::Item {
                npc.hp = 0;
                npc.state = EntityState::Dead;
                npc.relive_timer = 3_600;
            }
            map.push_npc(npc);
        }

        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        let views = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with("npc-spawn/debug-resource-showcase/")
            })
            .map(npc_view)
            .collect::<Vec<_>>();
        for npc in &views {
            map.broadcast(S2cMsg::NpcSpawned { npc: npc.clone() });
        }
        Ok(views)
    }

    /// Remove only resource showcase rows without restoring the map's ordinary
    /// population. This lets a continuously running Assistant exhaust its
    /// higher-priority resource work and proceed to a subsequently arranged
    /// combat target without deleting the player's pet or summon.
    pub(crate) fn clear_debug_resource_showcase(
        &mut self,
        map_id: &str,
    ) -> Result<MapNpcResetOutcome> {
        let map = self
            .maps
            .get(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug resource map: {map_id}"))?;
        let removed_ids = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with("npc-spawn/debug-resource-showcase/")
            })
            .map(|npc| npc.id.clone())
            .collect::<HashSet<_>>();

        self.pending_npc_hits
            .retain(|pending| !removed_ids.contains(&pending.hit.npc_id));
        for player in self.online.values_mut() {
            crate::player_targets::clear_removed_npc_targets(player, &removed_ids);
        }

        let map = self
            .maps
            .get_mut(map_id)
            .expect("debug resource map was validated");
        map.retain_npcs(|npc| !removed_ids.contains(&npc.id));
        map.npc_routes
            .retain(|actor_id, _| !removed_ids.contains(actor_id));
        for owned in &mut map.npcs {
            if removed_ids.contains(&owned.owned_target_id) {
                owned.owned_target_id.clear();
                owned.target_player.clear();
                owned.target_kind = NpcTargetKind::Player;
                owned.active_ai = false;
            }
        }
        for id in &removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id: id.clone() });
        }

        Ok(MapNpcResetOutcome {
            maps: vec![map_id.to_string()],
            removed: removed_ids.len(),
            spawned: 0,
        })
    }

    /// Replace unrelated enemy rows with a compact deterministic set of real
    /// source monster instances. Fixed task/dialogue NPCs remain untouched.
    /// This is reachable only from the debug-simulation HTTP router.
    pub(crate) fn replace_debug_combat_showcase(
        &mut self,
        map_id: &str,
        name: &str,
        origin_x: u16,
        origin_y: u16,
        count: usize,
        reset: bool,
    ) -> Result<Vec<NpcView>> {
        anyhow::ensure!(
            (1..=128).contains(&count),
            "debug combat count out of range"
        );
        let template_id = template_id_for_name(name);
        let template = self
            .data
            .npc_templates
            .get(&template_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing combat template {template_id}"))?;
        anyhow::ensure!(
            template.entity_kind == EntityKind::Enemy,
            "debug combat actor is not an enemy: {template_id}"
        );
        const COLUMNS: i32 = 8;
        const X_SPACING: i32 = 112;
        const Y_SPACING: i32 = 72;
        let row_count = (i32::try_from(count).unwrap_or(i32::MAX) + COLUMNS - 1) / COLUMNS;
        let base_x = i32::from(origin_x) - ((COLUMNS - 1) * X_SPACING) / 2;
        let base_y = i32::from(origin_y) - ((row_count - 1) * Y_SPACING) / 2;
        let mut positions = Vec::with_capacity(count);
        let mut occupied = if reset {
            std::collections::BTreeSet::new()
        } else {
            self.maps
                .get(map_id)
                .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?
                .npcs
                .iter()
                .filter(|npc| npc.spawn_id.starts_with("npc-spawn/debug-combat-showcase/"))
                .map(|npc| (npc.x, npc.y))
                .collect()
        };
        for index in 0..count {
            let index_i32 = i32::try_from(index).unwrap_or(i32::MAX);
            let candidate_x =
                (base_x + (index_i32 % COLUMNS) * X_SPACING).clamp(0, i32::from(u16::MAX)) as u16;
            let candidate_y =
                (base_y + (index_i32 / COLUMNS) * Y_SPACING).clamp(0, i32::from(u16::MAX)) as u16;
            let nearest = self
                .data.passability
                .nearest_passable_point(map_id, candidate_x, candidate_y, false)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "debug combat position is not source-passable: {map_id}/{candidate_x}/{candidate_y}"
                    )
                })?;
            let mut selected = None;
            for radius in 0_i32..=24 {
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs().max(dy.abs()) != radius {
                            continue;
                        }
                        let x =
                            (i32::from(nearest.0) + dx * 64).clamp(0, i32::from(u16::MAX)) as u16;
                        let y =
                            (i32::from(nearest.1) + dy * 32).clamp(0, i32::from(u16::MAX)) as u16;
                        if !occupied.contains(&(x, y))
                            && self.data.passability.is_passable(map_id, x, y, false)
                        {
                            selected = Some((x, y));
                            break;
                        }
                    }
                    if selected.is_some() {
                        break;
                    }
                }
                if selected.is_some() {
                    break;
                }
            }
            let selected = selected.ok_or_else(|| {
                anyhow::anyhow!(
                    "debug combat position has no unique passable neighbour: {map_id}/{candidate_x}/{candidate_y}"
                )
            })?;
            occupied.insert(selected);
            positions.push(selected);
        }

        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?;
        let removed_ids = if reset {
            map.npcs
                .extract_if(.., |npc| npc.entity_kind == EntityKind::Enemy)
                .map(|npc| npc.id)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        for (index, (x, y)) in positions.into_iter().enumerate() {
            let spawn_id = format!("npc-spawn/debug-combat-showcase/{name}/{index:03}");
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                EntityKind::Enemy,
                &template.chr_file,
                (index % 8) as u8,
                template.interaction,
                template.source_action,
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            npc.active_ai = false;
            map.push_npc(npc);
        }

        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        let views = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with(&format!("npc-spawn/debug-combat-showcase/{name}/"))
            })
            .map(npc_view)
            .collect::<Vec<_>>();
        for npc in &views {
            map.broadcast(S2cMsg::NpcSpawned { npc: npc.clone() });
        }
        Ok(views)
    }

    /// Relocate one debug combat actor while preserving its source identity.
    ///
    /// This is only reachable through the debug-simulation router. Clearing
    /// an actor-owned route prevents an old NPC path from overwriting the new
    /// authoritative point before the assistant observes it.
    pub(crate) fn relocate_debug_combat_showcase(
        &mut self,
        map_id: &str,
        name: &str,
        index: usize,
        x: u16,
        y: u16,
    ) -> Result<NpcView> {
        let (x, y) = self
            .data
            .passability
            .nearest_passable_point(map_id, x, y, false)
            .ok_or_else(|| {
                anyhow::anyhow!("debug combat relocation is not source-passable: {map_id}/{x}/{y}")
            })?;
        let spawn_id = format!("npc-spawn/debug-combat-showcase/{name}/{index:03}");
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?;
        let npc = map
            .npcs
            .iter_mut()
            .find(|npc| npc.spawn_id == spawn_id)
            .ok_or_else(|| anyhow::anyhow!("missing debug combat actor: {spawn_id}"))?;
        npc.x = x;
        npc.y = y;
        npc.home_x = x;
        npc.home_y = y;
        npc.state = EntityState::Stand;
        let id = npc.id.clone();
        let view = npc_view(npc);
        map.npc_routes.remove(&id);
        map.broadcast(S2cMsg::NpcChanged { npc: view.clone() });
        Ok(view)
    }

    fn take_owned_summon(&mut self, owner_name: &str) -> Option<(String, NpcInstance)> {
        if let Some(map_id) = self.owned_summon_maps.remove(owner_name) {
            if let Some(map) = self.maps.get_mut(&map_id) {
                if let Some(summon) = map.take_owned_summon(owner_name) {
                    return Some((map_id, summon));
                }
            }
        }
        #[cfg(test)]
        for (map_id, map) in &mut self.maps {
            if map.npc_index.is_dirty(map.npcs.len()) {
                if let Some(summon) = map.take_owned_summon(owner_name) {
                    return Some((map_id.clone(), summon));
                }
            }
        }
        None
    }

    fn take_owned_pet(&mut self, owner_name: &str) -> Option<(String, NpcInstance)> {
        if let Some(map_id) = self.owned_pet_maps.remove(owner_name) {
            if let Some(map) = self.maps.get_mut(&map_id) {
                if let Some(pet) = map.take_owned_pet(owner_name) {
                    return Some((map_id, pet));
                }
            }
        }
        #[cfg(test)]
        for (map_id, map) in &mut self.maps {
            if map.npc_index.is_dirty(map.npcs.len()) {
                if let Some(pet) = map.take_owned_pet(owner_name) {
                    return Some((map_id.clone(), pet));
                }
            }
        }
        None
    }

    /// Rebuild the selected server's embedded `KsSpc::m_Pet` projection from
    /// durable equipment slot 9 after the owning player transaction commits.
    ///
    /// The source has no independent pet record: a living equipped item
    /// creates the one map entity, while unequip/death removes it. Runtime
    /// identity is stable by owner exactly like `NM_PET_*`; the private item
    /// instance remains the durable identity used to decide replacement.
    pub(crate) fn sync_owned_pet(&mut self, player: &PlayerState) -> bool {
        let equipped = player.inventory.equip[9]
            .as_ref()
            .filter(|item| item.kind == 8 && item.pet_life > 0);
        let runtime = equipped.and_then(|item| {
            let definition = self.data.items.definition(&item.name)?;
            let visual = self.data.pets.runtime_visual(&definition.id)?;
            let mut stats = crate::equipment::EffectiveItemStats::from_source(
                item,
                definition,
                self.data.items.pet_mount_rules(),
            );
            let faith_scale = item.pet_faith.saturating_add(50);
            for index in 0..=1 {
                stats.attack[index] = stats.attack[index].saturating_mul(faith_scale) / 100;
                stats.defend[index] = stats.defend[index].saturating_mul(faith_scale) / 100;
            }
            // GetPetValue copies the raw m_PetLevel; the faith > 150 discount
            // only lowers the item's equip requirement (KsItem.cpp:268-272).
            let level = item.pet_level.max(1);
            // Original 2004 Windows archive omitted `\Npc\动物\105站立.Img` (`no_draw=true`
            // for 高乐 / 极品高乐). Fall back to `/char/动物/110.chr` (humanoid mascot spirit)
            // so summoned 高乐 / 极品高乐 renders visibly beside the player instead of an
            // invisible nameplate-only entity.
            let chr_file = if visual.chr_file.eq_ignore_ascii_case("/char/动物/105.chr") {
                "/char/动物/110.chr".to_owned()
            } else {
                visual.chr_file.clone()
            };
            let template = NpcTemplate {
                template_id: format!("pet-template/{}/{}", definition.id, item.source_instance_id),
                npc_list_backed: false,
                entity_kind: EntityKind::Pet,
                chr_file,
                death_script: String::new(),
                interaction: EntityInteraction::Unspecified,
                source_action: 0,
                source_type: 0,
                source_class: u8::try_from(item.item_class).unwrap_or(0),
                source_wu_xing: item.wu_xing as u8,
                fixed_position: false,
                name: if item.pet_name.is_empty() {
                    definition.name.clone()
                } else {
                    item.pet_name.clone()
                },
                level,
                life_max: stats.life,
                accuracy: stats.accuracy,
                dodge: stats.dodge,
                phys_atk: stats.attack[0],
                phys_def: stats.defend[0],
                magic_atk: stats.attack[1],
                magic_def: stats.defend[1],
                fire_atk: stats.attack[2],
                fire_def: stats.defend[2],
                lightning_atk: stats.attack[3],
                lightning_def: stats.defend[3],
                ice_atk: stats.attack[4],
                ice_def: stats.defend[4],
                poison_atk: stats.attack[5],
                poison_def: stats.defend[5],
                element: item.wu_xing,
                speed: visual.speed,
                flying: visual.flying,
                attack_interval_secs: 1,
                magic_count: 0,
                magic_level: 1,
                magic_interval_secs: 0,
                magic_files: Vec::new(),
                behavior: visual.behavior,
                source_respawn_secs: 0,
                respawn_secs: 0,
                min_drop_count: 0,
                max_drop_count: 0,
                immune_slow: false,
                immune_fixup: false,
                immune_faint: false,
                exp_reward: 0,
                drop_table: String::new(),
            };
            Some((item.clone(), template))
        });
        let old = self.take_owned_pet(&player.name);
        let Some((item, template)) = runtime else {
            if let Some((map_id, pet)) = old {
                if let Some(map) = self.maps.get(&map_id) {
                    map.broadcast(S2cMsg::NpcDespawned { id: pet.id });
                }
                return true;
            }
            return false;
        };

        let same_instance = old.as_ref().is_some_and(|(_, pet)| {
            pet.template.template_id == template.template_id
                && pet.spawn_id == format!("pet/{}", player.name)
        });
        let same_map_instance = old
            .as_ref()
            .is_some_and(|(map_id, _)| same_instance && map_id == &player.map);
        let (x, y, direction, state, target) = if same_map_instance {
            let (_, pet) = old.as_ref().expect("same-map pet");
            (
                pet.x,
                pet.y,
                pet.direction,
                pet.state,
                pet.owned_target_id.clone(),
            )
        } else {
            (
                player.x.saturating_sub(64),
                player.y.saturating_sub(32),
                player.move_direction,
                EntityState::Stand,
                String::new(),
            )
        };
        if let Some((old_map, old_pet)) = old {
            if !same_instance || old_map != player.map {
                if let Some(map) = self.maps.get(&old_map) {
                    map.broadcast(S2cMsg::NpcDespawned { id: old_pet.id });
                }
            }
        }
        let Some(map) = self.maps.get_mut(&player.map) else {
            return false;
        };
        let chr_file = template.chr_file.clone();
        let mut pet = source_instance(
            template,
            &format!("pet/{}", player.name),
            EntityKind::Pet,
            &chr_file,
            direction,
            EntityInteraction::Unspecified,
            0,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        pet.owner_name = player.name.clone();
        pet.hp = item.pet_life.min(pet.template.life_max).max(0);
        pet.state = state;
        pet.owned_target_id = target;
        let view = npc_view(&pet);
        map.push_npc(pet);
        map.broadcast(if same_map_instance {
            S2cMsg::NpcChanged { npc: view }
        } else {
            S2cMsg::NpcSpawned { npc: view }
        });
        self.owned_pet_maps
            .insert(player.name.clone(), player.map.clone());
        true
    }

    pub(crate) fn remove_owned_pet(&mut self, owner_name: &str) -> bool {
        let Some((map_id, pet)) = self.take_owned_pet(owner_name) else {
            return false;
        };
        if let Some(map) = self.maps.get(&map_id) {
            map.broadcast(S2cMsg::NpcDespawned { id: pet.id });
        }
        true
    }

    /// Destroy the one connection-transient source summon. This is called
    /// only after the authenticated session token wins disconnect ownership.
    pub(crate) fn remove_owned_summon(&mut self, owner_name: &str) -> bool {
        let Some((map_id, summon)) = self.take_owned_summon(owner_name) else {
            return false;
        };
        if let Some(map) = self.maps.get(&map_id) {
            map.broadcast(S2cMsg::NpcDespawned { id: summon.id });
        }
        true
    }

    /// Mirror the local `RecvSpcDie` mutation after the owner's durable death
    /// commits. The source keeps the embedded summon slot and its life/state,
    /// but clears its current combat object so a queued or retained attack
    /// cannot outlive the owner.
    pub(crate) fn clear_owned_summon_target_on_owner_death(
        &mut self,
        owner_name: &str,
        map_id: &str,
    ) -> bool {
        let Some(map) = self.maps.get_mut(map_id) else {
            return false;
        };
        let Some(index) = map.npc_index.find_summon_mut(&map.npcs, owner_name) else {
            return false;
        };
        let summon = &mut map.npcs[index];
        let changed = !summon.owned_target_id.is_empty();
        summon.owned_target_id.clear();
        changed
    }

    /// Mirror `DelFromNpcList` after a character death has durably committed.
    ///
    /// The selected server removes the dead character's accumulated entry
    /// from every wounded, living map NPC. Merely leaving the map or
    /// disconnecting does not call this routine, so those stale entries stay
    /// in `m_SpcList` and can still retain the maximum-damage position while
    /// being ineligible for delivery at kill time.
    pub(crate) fn remove_player_contributions_on_death(
        &mut self,
        player_name: &str,
        map_id: &str,
    ) -> usize {
        let Some(map) = self.maps.get_mut(map_id) else {
            return 0;
        };
        let mut removed = 0;
        for npc in &mut map.npcs {
            if npc.state == EntityState::Dead || npc.hp == npc.template.life_max {
                continue;
            }
            let before = npc.contributions.len();
            npc.contributions
                .retain(|entry| entry.player_name != player_name);
            removed += before.saturating_sub(npc.contributions.len());
        }
        removed
    }

    /// Replace `KsSpc::m_Summon` after the enclosing source task has crossed
    /// its save boundary. A same-map replacement is one summon-new packet
    /// with the stable owner identity; it is not a delete/new pair.
    fn replace_owned_summon(&mut self, intent: crate::summons::SourceSummonIntent) {
        let Some(owner) = self.online.get(&intent.owner_name).cloned() else {
            return;
        };
        let destination_map = owner.map.clone();
        let (x, y, direction) = if destination_map == intent.map_id {
            (intent.x, intent.y, intent.direction)
        } else {
            // A future script may summon and then travel in one transaction.
            // The source slot follows its owner; do not publish an orphan on
            // the already-left invocation map.
            (
                owner.x.saturating_sub(32),
                owner.y.saturating_sub(16),
                owner.move_direction,
            )
        };

        while let Some((old_map, old)) = self.take_owned_summon(&intent.owner_name) {
            if old_map != destination_map {
                if let Some(map) = self.maps.get(&old_map) {
                    map.broadcast(S2cMsg::NpcDespawned { id: old.id });
                }
            }
        }

        let Some(map) = self.maps.get_mut(&destination_map) else {
            tracing::warn!(
                owner = %intent.owner_name,
                map = %destination_map,
                "source Summon requested an unloaded owner map"
            );
            return;
        };
        let spawn_id = format!("summon/{}", intent.owner_name);
        let chr_file = intent.template.chr_file.clone();
        let mut summon = source_instance(
            intent.template,
            &spawn_id,
            EntityKind::Summon,
            &chr_file,
            direction,
            EntityInteraction::Unspecified,
            0,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        let owner_name = intent.owner_name;
        summon.owner_name = owner_name.clone();
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.push_npc(summon);
        map.broadcast(event);
        self.owned_summon_maps.insert(owner_name, destination_map);
    }

    /// Move the living runtime slot with its owner after a committed map
    /// transition. The selected client retains coordinates across LeaveMap,
    /// then performs its exact >800/>600 FlyToSpc check on the new map.
    pub(crate) fn transition_owned_summon(
        &mut self,
        owner_name: &str,
        destination_map: &str,
        owner_x: u16,
        owner_y: u16,
        owner_direction: u8,
    ) {
        let Some((old_map, mut summon)) = self.take_owned_summon(owner_name) else {
            return;
        };
        if let Some(map) = self.maps.get(&old_map) {
            map.broadcast(S2cMsg::NpcDespawned {
                id: summon.id.clone(),
            });
        }
        // `NpcInstance::is_alive` also treats a nonzero map-NPC relive timer as
        // dead. The source summon slot is not a reliving map NPC: LeaveMap and
        // nearby introductions gate it on current life instead. Preserve a
        // living summon even if unrelated lifecycle state is nonzero.
        if summon.hp == 0 {
            return;
        }

        if summon.x.abs_diff(owner_x) > 800 || summon.y.abs_diff(owner_y) > 600 {
            if let Some((candidate_x, candidate_y)) = source_owned_warp_destination(
                destination_map,
                owner_x,
                owner_y,
                owner_direction,
                &self.data.passability,
            ) {
                summon.x = candidate_x;
                summon.y = candidate_y;
                summon.home_x = candidate_x;
                summon.home_y = candidate_y;
                summon.state = EntityState::Stand;
            }
        }

        let Some(map) = self.maps.get_mut(destination_map) else {
            return;
        };
        let owner_name = summon.owner_name.clone();
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.push_npc(summon);
        map.broadcast(event);
        if !owner_name.is_empty() {
            self.owned_summon_maps
                .insert(owner_name, destination_map.to_string());
        }
    }

    /// Publish task-script NPC additions/removals only after the owning
    /// player's durable command has committed.
    pub(crate) fn publish_task_world_actions(
        &mut self,
        actions: Vec<crate::task_ir::TaskWorldAction>,
    ) {
        let mut rng = rand::thread_rng();
        let mut changed_guilds = Vec::new();
        for action in actions {
            match action {
                crate::task_ir::TaskWorldAction::GuildCreate {
                    name,
                    master,
                    level,
                } => {
                    if self.guilds.guilds.contains_key(&name) {
                        tracing::warn!(guild = %name, "source CreateGroup publication found an existing guild");
                        continue;
                    }
                    let mut members = std::collections::HashMap::new();
                    members.insert(
                        master.clone(),
                        crate::guild::GuildMember {
                            name: master.clone(),
                            rank: "帮主".into(),
                            title: xlqy3_shared::tr!("掌门").into(),
                            level: 1,
                            online: true,
                            contribution: 0,
                            online_client: self
                                .online
                                .get(&master)
                                .map(|player| player.online_client.presented())
                                .unwrap_or_default(),
                        },
                    );
                    self.guilds.guilds.insert(
                        name.clone(),
                        crate::guild::Guild {
                            name: name.clone(),
                            master: master.clone(),
                            level: i32::from(level),
                            exp: 0,
                            fame: 0,
                            money: 0,
                            members,
                            member_order: vec![master.clone()],
                            notices: Vec::new(),
                        },
                    );
                    changed_guilds.push(name.clone());
                    let text = xlqy3_shared::tr!(fmt "恭喜帮派『{name}』成立了，帮主：{master}");
                    for map in self.maps.values() {
                        map.broadcast(S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: text.clone(),
                        });
                    }
                }
                crate::task_ir::TaskWorldAction::Spawn(intent) => {
                    // Remake overlay: these quest targets are fixed spawns, so
                    // the step's temporary copy is not added.
                    if self
                        .data
                        .source_map_npcs
                        .suppresses_script_spawn(&intent.npc_name)
                    {
                        continue;
                    }
                    self.spawn_source_script_npcs(&intent, &mut rng);
                }
                crate::task_ir::TaskWorldAction::ReplaceSummon(intent) => {
                    self.replace_owned_summon(intent);
                }
                crate::task_ir::TaskWorldAction::DeleteNpcs { map_id, npc_name } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    // Remake overlay and always-open activity spawns are
                    // permanent map monsters; a step's DeleteNpc only clears
                    // temporary script copies.
                    let deletable = |npc: &NpcInstance| {
                        npc.template.name == npc_name
                            && !matches!(
                                npc.provenance.origin,
                                NpcSpawnOrigin::QuestTargetOverlay
                                    | NpcSpawnOrigin::AlwaysOpenActivity
                            )
                    };
                    let removed: Vec<String> = map
                        .npcs
                        .iter()
                        .filter(|npc| deletable(npc))
                        .map(|npc| npc.id.clone())
                        .collect();
                    map.retain_npcs(|npc| !deletable(npc));
                    for id in removed {
                        map.broadcast(S2cMsg::NpcDespawned { id });
                    }
                }
                crate::task_ir::TaskWorldAction::NpcAttackPlayer {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.activate_script_npc_attack(&npc_name, &player);
                }
                crate::task_ir::TaskWorldAction::HideNpc {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.hide_near_script_npc(&npc_name, &player);
                }
                crate::task_ir::TaskWorldAction::RandomizeNearNpc {
                    map_id,
                    npc_name,
                    player_name,
                } => {
                    let Some(player) = self.online.get(&player_name) else {
                        continue;
                    };
                    let life_max =
                        crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                    let player = NpcPlayerSnapshot {
                        name: player.name.clone(),
                        map: player.map.clone(),
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.life,
                        life_max,
                        dead: player.dead,
                        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                            || crate::source_flags::active(player, crate::source_flags::HIDE),
                    };
                    let has_match = self
                        .maps
                        .get(&map_id)
                        .is_some_and(|map| map.near_script_npc_index(&npc_name, &player).is_some());
                    if !has_match {
                        continue;
                    }
                    let Some(position) = self
                        .data
                        .passability
                        .random_source_npc_position(&map_id, &mut rng)
                    else {
                        continue;
                    };
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    let Some(npc_id) = map.randomize_near_script_npc(&npc_name, &player, position)
                    else {
                        continue;
                    };
                    // `DeleteMapNpc::CheckSpcHurt` removes this NPC from every
                    // player's delayed hurt list before its new map broadcast.
                    self.pending_npc_hits
                        .retain(|pending| pending.hit.npc_id != npc_id);
                }
                crate::task_ir::TaskWorldAction::DropFloorItem {
                    map_id,
                    item,
                    x,
                    y,
                    owner,
                } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    let id = map.drop_item_with_rng(item, x, y, owner, &mut rng);
                    let item = map
                        .floor_items
                        .iter()
                        .rev()
                        .find(|item| item.id == id)
                        .map(floor_item_view)
                        .expect("new task-script floor item");
                    map.broadcast(S2cMsg::FloorItem {
                        item,
                        appeared: true,
                    });
                }
                crate::task_ir::TaskWorldAction::SetTeamExp { value } => {
                    self.source_team_exp_limit = value;
                }
                crate::task_ir::TaskWorldAction::ResetMapNpcs { query, reload } => {
                    if let Err(error) = self.reset_source_map_npcs(&query, reload) {
                        tracing::error!(
                            %query,
                            reload,
                            %error,
                            "selected task map-NPC reset failed before publication"
                        );
                    }
                }
                crate::task_ir::TaskWorldAction::SetMapPk { map_id, pk_mode } => {
                    let Some(map) = self.maps.get_mut(&map_id) else {
                        continue;
                    };
                    map.pk_mode = pk_mode;
                    // UpdateMapPkMode sends even when the value is unchanged.
                    map.broadcast(S2cMsg::MapPkMode { map_id, pk_mode });
                }
                crate::task_ir::TaskWorldAction::MapPlayerChanged { map_id, mut player } => {
                    let Some(map) = self.maps.get(&map_id) else {
                        continue;
                    };
                    self.data.complete_view(&mut player);
                    map.broadcast(S2cMsg::NpcChanged { npc: player });
                }
                crate::task_ir::TaskWorldAction::ActorEffect(presentation) => {
                    let Some(map) = self.maps.get(&presentation.map_id) else {
                        continue;
                    };
                    map.broadcast(presentation.message());
                }
                crate::task_ir::TaskWorldAction::MapPresentation(presentation) => {
                    let Some(map) = self.maps.get(&presentation.map_id) else {
                        continue;
                    };
                    map.broadcast(presentation.message());
                }
                crate::task_ir::TaskWorldAction::WorldMessage { text } => {
                    let message = S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text,
                    };
                    for map in self.maps.values() {
                        map.broadcast(message.clone());
                    }
                }
                crate::task_ir::TaskWorldAction::TaskTravelBarrier => {
                    tracing::error!(
                        "task travel publication barrier escaped the authenticated transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::GlobalItem(intent) => {
                    tracing::error!(
                        item = %intent.grant.name,
                        recipient_count = intent.recipients.len(),
                        "global item grant escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteRecall(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        interaction = %intent.interaction_id,
                        "remote recall escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteTeammateMutation(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        party = %intent.party_id,
                        "remote teammate mutation escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteTeammateAudits {
                    target_name,
                    audits,
                } => {
                    tracing::error!(
                        target = %target_name,
                        audit_count = audits.len(),
                        "remote teammate audit marker escaped the authenticated multi-player transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::RemoteClientTeamVariable(intent) => {
                    tracing::error!(
                        target = %intent.target_name,
                        party = %intent.party_id,
                        "remote client team variable escaped the authenticated owner transaction"
                    );
                }
                crate::task_ir::TaskWorldAction::AuditLog {
                    category,
                    actor,
                    text,
                } => {
                    tracing::info!(%category, %actor, %text, "source task audit log");
                }
            }
        }
        if !changed_guilds.is_empty() {
            self.snapshot_guilds_nonblocking();
            for guild_name in changed_guilds {
                self.publish_guild_info(&guild_name);
            }
        }
    }

    /// Apply selected-server `FreeNpc` / `LoadNpc` after the enclosing task
    /// transaction commits. Replacement construction is completed for every
    /// matching map before the first live entity is removed.
    pub(crate) fn reset_source_map_npcs(
        &mut self,
        query: &str,
        reload: bool,
    ) -> Result<MapNpcResetOutcome> {
        let mut rng = rand::thread_rng();
        self.reset_source_map_npcs_with_rng(query, reload, &mut rng)
    }

    fn reset_source_map_npcs_with_rng(
        &mut self,
        query: &str,
        reload: bool,
        rng: &mut impl Rng,
    ) -> Result<MapNpcResetOutcome> {
        let map_names = self
            .data
            .source_portals
            .matching_loaded_map_names(query)
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        if map_names.is_empty() {
            return Ok(MapNpcResetOutcome::default());
        }
        for map_name in &map_names {
            if !self.maps.contains_key(map_name) {
                bail!("matched source map '{}' is not loaded", map_name);
            }
        }

        let mut replacements = Vec::with_capacity(map_names.len());
        for map_name in &map_names {
            let instances = if reload {
                self.data.source_map_npcs.instantiate_map(
                    map_name,
                    &self.data.npc_templates,
                    &self.data.passability,
                    true,
                    rng,
                )?
            } else {
                Vec::new()
            };
            replacements.push((map_name.clone(), instances));
        }

        self.replace_source_map_npcs(replacements)
    }

    /// Restore one debug-mutated map to the deterministic converted-source
    /// population. Unlike selected-server `LoadNpc`, this does not rerandomize
    /// `MapList.txt` slots, so repeated browser suites start from the same
    /// authoritative world and cannot leak fixtures into the playable server.
    pub(crate) fn restore_debug_source_map(
        &mut self,
        map_name: &str,
    ) -> Result<MapNpcResetOutcome> {
        if !self.maps.contains_key(map_name) {
            bail!("debug source restore map '{}' is not loaded", map_name);
        }
        let mut rng = rand::thread_rng();
        let instances = self.data.source_map_npcs.instantiate_map(
            map_name,
            &self.data.npc_templates,
            &self.data.passability,
            false,
            &mut rng,
        )?;
        self.replace_source_map_npcs(vec![(map_name.to_string(), instances)])
    }

    fn replace_source_map_npcs(
        &mut self,
        replacements: Vec<(String, Vec<NpcInstance>)>,
    ) -> Result<MapNpcResetOutcome> {
        let map_names = replacements
            .iter()
            .map(|(map_name, _)| map_name.clone())
            .collect::<Vec<_>>();
        // Preflight every incarnation before mutating a map or broadcasting a
        // despawn, preserving the transaction boundary for multi-map resets.
        let generations = map_names
            .iter()
            .map(|map_name| {
                self.maps
                    .get(map_name)
                    .ok_or_else(|| anyhow::anyhow!("source map '{}' is not loaded", map_name))?
                    .source_npc_reset_generation
                    .checked_add(1)
                    .ok_or_else(|| {
                        anyhow::anyhow!("source NPC reset generation overflow in '{}'", map_name)
                    })
            })
            .collect::<Result<Vec<_>>>()?;

        let removed_by_map = map_names
            .iter()
            .map(|map_name| {
                self.maps[map_name]
                    .npcs
                    .iter()
                    .filter(|npc| npc.owner_name.is_empty())
                    .map(|npc| npc.id.clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let removed_ids = removed_by_map
            .iter()
            .flatten()
            .cloned()
            .collect::<HashSet<_>>();

        self.pending_npc_hits
            .retain(|pending| !removed_ids.contains(&pending.hit.npc_id));
        for player in self.online.values_mut() {
            crate::player_targets::clear_removed_npc_targets(player, &removed_ids);
        }

        let mut outcome = MapNpcResetOutcome {
            maps: map_names.clone(),
            removed: removed_ids.len(),
            spawned: 0,
        };
        for (((map_name, removed), (_, replacement)), generation) in map_names
            .into_iter()
            .zip(removed_by_map)
            .zip(replacements)
            .zip(generations)
        {
            let map = self
                .maps
                .get_mut(&map_name)
                .expect("matched maps were validated before reset");
            map.source_npc_reset_generation = generation;
            map.retain_npcs(|npc| !npc.owner_name.is_empty());
            map.npc_routes
                .retain(|actor_id, _| !removed_ids.contains(actor_id));
            for owned in &mut map.npcs {
                if removed_ids.contains(&owned.owned_target_id) {
                    owned.owned_target_id.clear();
                    owned.target_player.clear();
                    owned.target_kind = NpcTargetKind::Player;
                    owned.active_ai = false;
                }
            }

            for id in removed {
                map.broadcast(S2cMsg::NpcDespawned { id });
            }
            outcome.spawned = outcome.spawned.saturating_add(replacement.len());
            for mut npc in replacement {
                npc.id = format!(
                    "{}@map-reset-{generation:016x}",
                    runtime_entity_id(&npc.spawn_id)
                );
                let view = npc_view(&npc);
                map.push_npc(npc);
                map.broadcast(S2cMsg::NpcSpawned { npc: view });
            }
        }
        Ok(outcome)
    }

    /// Resolve and validate a client-issued entity command.
    ///
    /// Runtime IDs are scoped to the actor's current authoritative map. The
    /// lookup deliberately does not search other maps: a cross-map ID and a
    /// forged ID receive the same non-leaking rejection.
    pub fn validate_entity_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
        intent: EntityIntent,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let npc = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;

        let expected_kind = match intent {
            EntityIntent::Talk => EntityKind::FriendlyNpc,
            EntityIntent::Attack => EntityKind::Enemy,
            EntityIntent::Item => EntityKind::Enemy,
            EntityIntent::Dig | EntityIntent::Gather => EntityKind::TaskObject,
        };
        if npc.entity_kind != expected_kind {
            return Err(EntityTargetError::WrongKind);
        }

        let expected_interaction = match intent {
            EntityIntent::Talk => EntityInteraction::Talk,
            EntityIntent::Attack => {
                if !matches!(
                    npc.interaction,
                    EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
                ) {
                    return Err(EntityTargetError::WrongInteraction);
                }
                npc.interaction
            }
            EntityIntent::Item => {
                if !matches!(
                    npc.interaction,
                    EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
                ) {
                    return Err(EntityTargetError::WrongInteraction);
                }
                npc.interaction
            }
            EntityIntent::Dig => EntityInteraction::Dig,
            EntityIntent::Gather => EntityInteraction::Gather,
        };
        if npc.interaction != expected_interaction {
            return Err(EntityTargetError::WrongInteraction);
        }

        if intent == EntityIntent::Item {
            if npc.state != EntityState::Dead || npc.is_alive() {
                return Err(EntityTargetError::InvalidState);
            }
        } else if npc.state == EntityState::Dead
            || (intent == EntityIntent::Attack && !npc.is_alive())
        {
            return Err(EntityTargetError::InvalidState);
        }

        let dx = npc.x.abs_diff(player_x);
        let dy = npc.y.abs_diff(player_y);
        let in_range = match intent {
            EntityIntent::Talk => dx < NPC_TALK_RANGE_X && dy < NPC_TALK_RANGE_Y,
            EntityIntent::Attack
            | EntityIntent::Item
            | EntityIntent::Dig
            | EntityIntent::Gather => {
                dx <= SOURCE_ENTITY_ACTION_RANGE_X && dy <= SOURCE_ENTITY_ACTION_RANGE_Y
            }
        };
        if !in_range {
            return Err(EntityTargetError::OutOfRange);
        }

        Ok(npc)
    }

    /// Validate an NPC candidate for a released player skill.
    ///
    /// The selected `RecvNpcBeMagic` path uses a wider `400×300` caster
    /// rectangle than physical/item interactions. Destination geometry is
    /// checked separately because area and projectile movement codes choose
    /// different centres.
    pub fn validate_skill_enemy_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let npc = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if npc.entity_kind != EntityKind::Enemy {
            return Err(EntityTargetError::WrongKind);
        }
        if !matches!(
            npc.interaction,
            EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
        ) {
            return Err(EntityTargetError::WrongInteraction);
        }
        if npc.state == EntityState::Dead || !npc.is_alive() {
            return Err(EntityTargetError::InvalidState);
        }
        if !crate::skills::source_magic_target_in_range(player_x, player_y, npc.x, npc.y) {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(npc)
    }

    /// Resolve the point of an offensive single-target skill aimed at a living
    /// actor it cannot damage: a talk NPC (or a monster whose script left it
    /// non-hostile) or another player on the same map.
    ///
    /// `KmSpc::UseSkill` (blade2/src/KmSpc.cpp:287-338) keeps such an `m_Npc`
    /// for `FUNC_ATTACK`/`FUNC_LOWER` and casts; it returns only for a dead
    /// target (`m_State == NPC_DIE`). Items, task objects and resource nodes
    /// are dropped as targets there and stay rejected here. The same magic
    /// rectangle as a hostile target applies. Whether anything is damaged is
    /// `combat::can_damage`'s decision, never this validator's.
    pub fn validate_skill_harmless_target(
        &self,
        player_map: &str,
        caster_name: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<(u16, u16), EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        if let Some(npc) = map.find_npc(runtime_id) {
            if !matches!(npc.entity_kind, EntityKind::FriendlyNpc | EntityKind::Enemy) {
                return Err(EntityTargetError::WrongKind);
            }
            // Talk NPCs carry no life of their own; only `NPC_DIE` stops the
            // cast. A non-hostile monster still needs its life.
            if npc.state == EntityState::Dead
                || (npc.entity_kind == EntityKind::Enemy && !npc.is_alive())
            {
                return Err(EntityTargetError::InvalidState);
            }
            if !crate::skills::source_magic_target_in_range(player_x, player_y, npc.x, npc.y) {
                return Err(EntityTargetError::OutOfRange);
            }
            return Ok((npc.x, npc.y));
        }
        if runtime_id == player_entity_id(caster_name) {
            return Err(EntityTargetError::WrongKind);
        }
        self.validate_skill_player_target(player_map, player_x, player_y, runtime_id, false)
            .map(|target| (target.x, target.y))
    }

    /// Validate a source physical hit. `RecvNpcBeAttack` (GameMain.cpp:4339)
    /// checks only the 128x64 player/NPC rectangle before `GetAttackLife`;
    /// it performs no obstacle trace, so neither does this validator.
    pub fn validate_basic_attack_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        self.validate_entity_target(
            player_map,
            player_x,
            player_y,
            runtime_id,
            EntityIntent::Attack,
        )
    }

    /// Resolve a player runtime ID and apply the same source physical-hit
    /// rectangle and obstacle trace used for NPC melee attacks.
    pub fn validate_basic_player_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&PlayerState, EntityTargetError> {
        if !self.maps.contains_key(player_map) {
            return Err(EntityTargetError::UnknownMap);
        }
        let target = self
            .online
            .values()
            .find(|target| target.map == player_map && player_entity_id(&target.name) == runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if target.dead || target.life <= 0 {
            return Err(EntityTargetError::InvalidState);
        }
        if target.x.abs_diff(player_x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.y.abs_diff(player_y) > SOURCE_ENTITY_ACTION_RANGE_Y
        {
            return Err(EntityTargetError::OutOfRange);
        }
        // Source RecvSpcBeAttack checks only the 128x64 box, never obstacles.
        Ok(target)
    }

    /// Resolve a non-object skill target with the selected magic rectangle.
    ///
    /// Relationship/function policy is owned by the skill dispatcher; this
    /// helper only proves same-map identity, requested life state, and range.
    pub fn validate_skill_player_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
        allow_dead: bool,
    ) -> std::result::Result<&PlayerState, EntityTargetError> {
        if !self.maps.contains_key(player_map) {
            return Err(EntityTargetError::UnknownMap);
        }
        let target = self
            .online
            .values()
            .find(|target| target.map == player_map && player_entity_id(&target.name) == runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if !allow_dead && (target.dead || target.life <= 0) {
            return Err(EntityTargetError::InvalidState);
        }
        if allow_dead && !target.dead {
            return Err(EntityTargetError::InvalidState);
        }
        if !crate::skills::source_magic_target_in_range(player_x, player_y, target.x, target.y) {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(target)
    }

    /// Resolve a living transient summon through its owning character.
    ///
    /// `RecvSummonBeAttack`/`RecvSummonBeMagic` pass the summon owner as the
    /// victim to `IsCanPk`; the slot itself contributes only position, life,
    /// defence, and presentation identity.
    pub fn validate_summon_attack_target(
        &self,
        attacker: &PlayerState,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(&attacker.map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let target = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if target.entity_kind != EntityKind::Summon || target.owner_name.is_empty() {
            return Err(EntityTargetError::WrongKind);
        }
        if !target.is_alive() {
            return Err(EntityTargetError::InvalidState);
        }
        let owner = self
            .online
            .get(&target.owner_name)
            .filter(|owner| owner.map == attacker.map)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        let same_party = self.players_share_party(&attacker.name, &owner.name);
        if !crate::social::can_pk(
            owner,
            attacker,
            map.pk_mode,
            &self.data.pk_rules,
            same_party,
        ) {
            return Err(EntityTargetError::InvalidState);
        }
        if target.x.abs_diff(attacker.x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.y.abs_diff(attacker.y) > SOURCE_ENTITY_ACTION_RANGE_Y
        {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(target)
    }

    /// Add the selected client physical route trace to summon targeting.
    pub fn validate_basic_summon_target(
        &self,
        attacker: &PlayerState,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let target = self.validate_summon_attack_target(attacker, runtime_id)?;
        if !self.data.passability.is_segment_passable(
            &attacker.map,
            attacker.x,
            attacker.y,
            target.x,
            target.y,
            false,
        ) {
            return Err(EntityTargetError::BlockedPath);
        }
        Ok(target)
    }

    pub fn players_share_party(&self, first: &str, second: &str) -> bool {
        match (
            self.parties.find_by_member(first),
            self.parties.find_by_member(second),
        ) {
            (Some(first_party), Some(second_party)) => first_party.id() == second_party.id(),
            _ => false,
        }
    }

    /// Refresh the source party HP projection from the same derived-stat pass
    /// used by the owning player and nearby-player views.
    ///
    /// Party membership is runtime-only, but its cached member rows must not
    /// retain an equipment-only life maximum after a passive is upgraded, an
    /// enhancement expires, equipment changes, or death/revival rebuilds the
    /// base checkpoint.
    pub fn sync_party_player_projection(&mut self, player: &PlayerState) -> Option<S2cMsg> {
        let life_max = crate::effects::effective_player_stats(player, &self.data.skills).life_max;
        self.parties.sync_member(player, life_max)
    }

    /// Source map-entry/near-list snapshot. `SendMapMpc` introduces nearby
    /// players, then `SendSpcToTeam` introduces any more distant teammates on
    /// the same map. The latter are client actors, not members of the near
    /// broadcast list kept by `SessionVisibility`.
    pub fn visible_entities_at(
        &self,
        map_id: &str,
        x: u16,
        y: u16,
        exclude_player: &str,
    ) -> Vec<NpcView> {
        self.visible_entities_in(map_id, &self.client_view(map_id, x, y), exclude_player)
    }

    /// The view of a client whose player stands at `(x, y)` on `map_id`
    /// (画面缩放 edge clamp; see `world/client_view.rs`). Every server-side
    /// introduction and nearby-broadcast decision starts here.
    pub fn client_view(&self, map_id: &str, x: u16, y: u16) -> ClientView {
        ClientView::at(self.data.passability.world_size(map_id), x, y)
    }

    /// Source `SendMapItem` snapshot for the client at `(x, y)`.
    pub fn visible_floor_items_at(&self, map_id: &str, x: u16, y: u16) -> Vec<FloorItemView> {
        let view = self.client_view(map_id, x, y);
        self.maps
            .get(map_id)
            .map(|map| map.floor_item_views_in(&view))
            .unwrap_or_default()
    }

    pub fn visible_entities_in(
        &self,
        map_id: &str,
        view: &ClientView,
        exclude_player: &str,
    ) -> Vec<NpcView> {
        let mut entities = self
            .maps
            .get(map_id)
            .map(|map| map.visible_npcs_in(view))
            .unwrap_or_default();
        let party = self.parties.find_by_member(exclude_player);
        let mut players: Vec<NpcView> = self
            .online
            .values()
            .filter(|player| {
                player.name != exclude_player
                    && player.map == map_id
                    && (view.introduces(player.x, player.y)
                        || party
                            .is_some_and(|party| crate::party::XlqyPartyExt::contains(party, &player.name)))
            })
            .map(|player| player_view(player, &self.data))
            .collect();
        players.sort_by(|left, right| left.id.cmp(&right.id));
        entities.extend(players);
        entities
    }

    /// Source `SendMsgToSpcTeam`: one run/stop packet to each other online
    /// teammate on the actor's map. It does not synthesize a route for a
    /// manual player Run and never reaches another map or an unrelated player.
    pub(crate) fn publish_same_map_team_event(&self, actor: &PlayerState, event: &S2cMsg) {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return;
        };
        for member in party.members() {
            if member.id == actor.name
                || !self
                    .online
                    .get(&member.id)
                    .is_some_and(|peer| peer.map == actor.map)
            {
                continue;
            }
            self.mailboxes.messages.post(&member.id, event.clone());
        }
    }

    /// Source `SendSpcToTeam` after a join: introduce each distant same-map
    /// member to the joining actor, and the joining actor to that member.
    /// Nearby peers already received reciprocal `SendMapMpc` introductions.
    pub(crate) fn introduce_distant_same_map_teammates(&self, actor: &PlayerState) -> Vec<S2cMsg> {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return Vec::new();
        };
        let actor_view = player_view(actor, &self.data);
        let mut introductions = Vec::new();
        for member in party.members() {
            let Some(peer) = self.online.get(&member.id) else {
                continue;
            };
            if peer.name == actor.name || peer.map != actor.map {
                continue;
            }
            // Each side's near list already holds the other when it is in
            // that side's own (camera-clamped) view; views are asymmetric
            // at map edges, so decide each direction separately.
            if !self
                .client_view(&actor.map, actor.x, actor.y)
                .introduces(peer.x, peer.y)
            {
                introductions.push(S2cMsg::NpcSpawned {
                    npc: player_view(peer, &self.data),
                });
            }
            if self
                .client_view(&peer.map, peer.x, peer.y)
                .introduces(actor.x, actor.y)
            {
                continue;
            }
            self.mailboxes.messages.post(
                &peer.name,
                S2cMsg::NpcSpawned {
                    npc: actor_view.clone(),
                },
            );
        }
        introductions
    }

    /// `SendSpcLeaveMap` and the peer half of `SendSpcToTeam` on map entry.
    /// Nearby peers receive the map event; only distant same-map teammates
    /// need this private supplement.
    pub(crate) fn publish_distant_team_actor_event(&self, actor: &PlayerState, event: &S2cMsg) {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return;
        };
        for member in party.members() {
            let Some(peer) = self.online.get(&member.id) else {
                continue;
            };
            if peer.name == actor.name
                || peer.map != actor.map
                || self
                    .client_view(&peer.map, peer.x, peer.y)
                    .introduces(actor.x, actor.y)
            {
                continue;
            }
            self.mailboxes.messages.post(&peer.name, event.clone());
        }
    }
}

/// The world behind its owner (stage 3a-5): code takes the world with a
/// lease (`lease().await`), queued with the owner's jobs. The owner is
/// passive for now: it has no task and only grants leases.
pub type SharedWorld = engine_host::Owner<World, String>;

/// Put `world` behind its owner.
pub fn share(world: World) -> SharedWorld {
    engine_host::Owner::passive_with(world, "world", Some(World::deliver_map_events))
}

#[cfg(test)]
mod map_delivery_tests;

#[cfg(test)]
mod session_view_tests;

impl World {
    /// Deliver what the maps broadcast since the last world access (stage
    /// 3c): each event goes to every connected player whose copy is on that
    /// map, on its `map_events` lane; a map nobody is on drops its events.
    /// Runs after every job, tick and lease ([`share`]), so a session's map
    /// events no longer come from its own channel subscription. The session
    /// keeps only the events at or after its [`MapSubscription`].
    pub(crate) fn deliver_map_events(&mut self) {
        self.assistant_runtimes.flush_epoch();
        self.task_dialogues.flush_epoch();
        if self.tick_coalesces_map_events {
            return;
        }
        self.deliver_map_events_now();
    }

    pub(crate) fn deliver_map_events_now(&mut self) {
        let broadcast = MAP_EVENTS_BROADCAST.load(std::sync::atomic::Ordering::Relaxed);
        if broadcast == self.map_events_delivered {
            return;
        }
        self.map_events_delivered = broadcast;
        let mut on_map: HashMap<&str, Vec<&str>> = HashMap::new();
        if !self.online.is_empty() {
            for player in self.online.values() {
                if self.mailboxes.map_events.is_open(&player.name) {
                    on_map
                        .entry(player.map.as_str())
                        .or_default()
                        .push(player.name.as_str());
                }
            }
        }
        let mut closed_recipients: Vec<String> = Vec::new();
        for (map_id, map) in &self.maps {
            if !map
                .has_undelivered
                .load(std::sync::atomic::Ordering::Acquire)
            {
                continue;
            }
            let events = {
                let mut undelivered = map
                    .undelivered
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let taken = std::mem::take(&mut *undelivered);
                map.has_undelivered
                    .store(false, std::sync::atomic::Ordering::Release);
                taken
            };
            let Some(recipients) = on_map.get(map_id.as_str()) else {
                continue;
            };
            for (seq, event) in events {
                for name in recipients {
                    let delivered = self.mailboxes.map_events.post(
                        name,
                        MapEventDelivery {
                            map_id: map_id.clone(),
                            seq,
                            event: event.clone(),
                        },
                    );
                    if !delivered
                        && self.mailboxes.map_events.is_closed(name)
                        && !closed_recipients.iter().any(|c| c == *name)
                    {
                        closed_recipients.push((*name).to_string());
                    }
                }
            }
        }
        for closed in closed_recipients {
            self.mailboxes.map_events.close(&closed);
        }
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

pub fn npc_view(n: &NpcInstance) -> NpcView {
    NpcView {
        id: n.id.clone(),
        template_id: n.template.template_id.clone(),
        spawn_id: n.spawn_id.clone(),
        entity_kind: n.entity_kind,
        chr_file: n.chr_file.clone(),
        direction: n.direction,
        state: n.state,
        interaction: n.interaction,
        monster_grade: MonsterGrade::from_source_class(n.template.source_class),
        boss_kind: BossKind::from_chr_file(&n.chr_file),
        anchor_x: n.anchor_x,
        anchor_y: n.anchor_y,
        has_anchor: n.has_anchor,
        home_x: n.home_x,
        home_y: n.home_y,
        // Bare display name. `KmObj::DrawName` (blade2/src/KmObj.cpp:197-205)
        // composes `名[主人]` for summons and pets at draw time from the
        // separate `owner_name` below, so the client formats the label.
        name: n.template.name.clone(),
        x: n.x,
        y: n.y,
        level: n.template.level,
        hp: n.hp,
        hp_max: n.template.life_max,
        element: n.element,
        profession: 0,
        gender: 0,
        asc_class: AscClass::Mortal,
        menpai: String::new(),
        guild_name: String::new(),
        guild_title: String::new(),
        pk: 0,
        honor: 0,
        mounted: false,
        mount_id: 0,
        speed: n.template.speed,
        flying: n.template.flying,
        owner_name: n.owner_name.clone(),
        on_sale: false,
        sale_ad: String::new(),
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class: 0,
        weapon_class: 0,
        mount_appearance: None,
        hidden: false,
        active_title: String::new(),
        active_title_tier: 0,
    }
}

pub fn player_entity_id(name: &str) -> String {
    format!("entity/player/{name}")
}

/// Full nearby-player view corresponding to the Windows `TmNetMapMpc`
/// introduction packet. Active Run is intentionally normalized to stand;
/// observers only enter running state after a typed PlayerRun broadcast.
/// A unit-test world's data (the production declarations every unit-test
/// world starts with).
#[cfg(test)]
pub(crate) fn test_game_data() -> Arc<GameData> {
    let world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        Default::default(),
    );
    Arc::clone(&world.data)
}

/// A unit-test world's data holding `items` (with the production sprites
/// and mount renderer every unit-test world starts with).
#[cfg(test)]
pub(crate) fn test_data_with_items(items: ItemCatalogue) -> Arc<GameData> {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        Default::default(),
    );
    world.data_mut().items = items;
    Arc::clone(&world.data)
}

impl GameData {
    /// Add the mounted composite to a player view built without the mount
    /// renderer (task scripts build views from the skill catalogue alone).
    pub fn complete_view(&self, view: &mut NpcView) {
        if view.entity_kind != EntityKind::Player
            || !view.mounted
            || view.mount_appearance.is_some()
        {
            return;
        }
        view.mount_appearance = self.mount_render.as_deref().and_then(|mounts| {
            mounts.descriptor(
                xlqy3_shared::models::Profession::from_u8(view.profession),
                xlqy3_shared::models::Gender::from_u8(view.gender),
                view.mount_id,
                view.cloth_appearance,
                view.weapon_appearance,
            )
        });
    }
}

/// What other players see of `player`, with the world's skill catalogue and
/// mount renderer.
pub fn player_view(player: &PlayerState, data: &GameData) -> NpcView {
    player_view_with(player, &data.skills, data.mount_render.as_deref())
}

/// [`player_view`] with explicit catalogues: `mounts` draws the mounted
/// composite (none: no composite).
pub fn player_view_with(
    player: &PlayerState,
    catalogue: &crate::skills::SkillCatalogue,
    mounts: Option<&crate::mount_render::MountRenderer>,
) -> NpcView {
    let mounted = player.is_mounted();
    let stats = crate::effects::effective_player_stats(player, catalogue);
    NpcView {
        id: player_entity_id(&player.name),
        template_id: format!(
            "player-template/{}/{}",
            player.profession as u8, player.gender as u8,
        ),
        spawn_id: format!("player/{}", player.name),
        entity_kind: EntityKind::Player,
        chr_file: String::new(),
        direction: player.move_direction,
        state: if player.dead {
            EntityState::Dead
        } else if mounted {
            EntityState::MountedStand
        } else if player.entity_state == EntityState::Sit {
            EntityState::Sit
        } else if player.entity_state == EntityState::Magic {
            EntityState::Magic
        } else {
            EntityState::Stand
        },
        interaction: EntityInteraction::Unspecified,
        monster_grade: MonsterGrade::Unspecified,
        boss_kind: BossKind::NotBoss,
        anchor_x: 0,
        anchor_y: 0,
        has_anchor: false,
        home_x: player.x,
        home_y: player.y,
        name: player.name.clone(),
        x: player.x,
        y: player.y,
        level: player.level,
        hp: player.life,
        hp_max: stats.life_max,
        element: WuXing::None,
        profession: player.profession as u8,
        gender: player.gender as u8,
        asc_class: player.asc_class,
        menpai: player.menpai.clone(),
        guild_name: player.guild_name.clone(),
        guild_title: player.guild_title.clone(),
        pk: player.pk,
        honor: player.honor,
        mounted,
        mount_id: player.mount_id,
        speed: crate::movement::authoritative_speed(player),
        flying: false,
        owner_name: String::new(),
        on_sale: player.on_sale,
        sale_ad: player.sale_ad.clone(),
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
        cloth_class: player.cloth_class,
        weapon_class: player.weapon_class,
        // Source NM_SPC_CHANGE: observers switch to the mounted composite
        // (and its rider label offsets) live, as a full snapshot would.
        mount_appearance: mounted
            .then(|| {
                mounts?.descriptor(
                    player.profession,
                    player.gender,
                    player.mount_id,
                    player.cloth_appearance,
                    player.weapon_appearance,
                )
            })
            .flatten(),
        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
            || crate::source_flags::active(player, crate::source_flags::HIDE),
        active_title: player.active_title.clone(),
        active_title_tier: player.active_title_tier,
    }
}

pub fn template_id_for_name(name: &str) -> String {
    format!("npc-template/npc-list/{name}")
}

pub fn runtime_entity_id(spawn_id: &str) -> String {
    format!("entity/{spawn_id}")
}

pub fn floor_item_view(fi: &FloorItem) -> FloorItemView {
    FloorItemView {
        id: fi.id.clone(),
        name: fi.item.name.clone(),
        x: fi.x,
        y: fi.y,
        owner: fi.owner.clone(),
        item: fi.item.clone(),
    }
}

// ── NPC template loader ───────────────────────────────────────────────────────

/// Load the canonical NPC template catalogue.
///
/// New source exports contain both `templates.json` and several JSON indexes,
/// population manifests, and compatibility per-map arrays.  Only the canonical
/// catalogue defines template identity; merging the compatibility arrays can
/// combine an older test override with its source template under the same ID.
pub fn load_npc_templates(data_dir: &Path) -> Result<HashMap<String, NpcTemplate>> {
    let dir = data_dir.join("monsters");
    let mut map = HashMap::new();
    if !dir.exists() {
        tracing::warn!("data/monsters/ not found — starting with empty NPC table");
        return Ok(map);
    }
    let canonical_path = dir.join("templates.json");
    let paths = if canonical_path.exists() {
        vec![canonical_path]
    } else {
        // Backward compatibility for the original converter, which emitted
        // only one template array per map.
        std::fs::read_dir(&dir)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension().and_then(|e| e.to_str()) == Some("json")
                    && !matches!(
                        path.file_name().and_then(|f| f.to_str()).unwrap_or(""),
                        "catalogue.json"
                            | "by_map.json"
                            | "friendly_npcs.json"
                            | "monsters.json"
                            | "population_by_map.json"
                            | "populations.json"
                    )
            })
            .collect()
    };
    for path in paths {
        let fname = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
        let raw = std::fs::read_to_string(&path)?;
        let templates: Vec<NpcTemplate> = match serde_json::from_str(&raw) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("Skipping {:?}: {}", fname, e);
                continue;
            }
        };
        for mut t in templates {
            if t.template_id.is_empty() {
                t.template_id = template_id_for_name(&t.name);
            }
            if t.entity_kind == EntityKind::Unspecified {
                t.entity_kind = EntityKind::Enemy;
            }
            // GameMain.cpp:12388/12391 read 攻击时间/法术间隔 with default 2;
            // 12407-12412 raise both to the source minimum of 2.
            t.attack_interval_secs = t.attack_interval_secs.max(2);
            t.magic_interval_secs = t.magic_interval_secs.max(2);
            source_floor_respawn_secs(&mut t);
            if let Some(existing) = map.get(&t.template_id) {
                if existing != &t {
                    bail!(
                        "conflicting NPC template identity '{}' in {:?}",
                        t.template_id,
                        path
                    );
                }
                continue;
            }
            map.insert(t.template_id.clone(), t);
        }
    }
    tracing::info!("Loaded {} NPC templates from data/monsters/", map.len());
    Ok(map)
}

/// `GetNpcData` raises every map monster's `复活时间` to at least 60 s and a
/// boss's to `类别 × 3600` s (GameMain.cpp:12401-12406), including monsters
/// absent from the NPC table (their read default is 0). Task/script monsters
/// (`类型 = 1`) reuse `respawn_secs` as their temporary lifetime and keep it.
pub(crate) fn source_floor_respawn_secs(template: &mut NpcTemplate) {
    if template.entity_kind != EntityKind::Enemy || template.source_type == 1 {
        return;
    }
    template.respawn_secs = template
        .respawn_secs
        .max(60)
        .max(u32::from(template.source_class).saturating_mul(3_600));
}

/// Lifetime of a script-spawned (`m_Type = 1`) NPC: its `复活时间` with the
/// `GetNpcData` floors (GameMain.cpp:12401-12406).
pub(crate) fn source_script_npc_lifetime_secs(template: &NpcTemplate) -> u32 {
    template
        .respawn_secs
        .max(60)
        .max(u32::from(template.source_class).saturating_mul(3_600))
}

/// Spawn raw struct used when reading by_map.json.
#[derive(Debug, Clone, serde::Deserialize)]
struct SpawnEntry {
    template_id: String,
    spawn_id: String,
    entity_kind: EntityKind,
    chr_file: String,
    direction: u8,
    interaction: EntityInteraction,
    source_action: u8,
    anchor_x: u16,
    anchor_y: u16,
    has_anchor: bool,
    home_x: u16,
    home_y: u16,
    source_file: String,
    source_section: u32,
    name: String,
    x: u16,
    y: u16,
    map_name: String,
}

/// Deterministic runtime slot produced from a source `MapList.txt` count.
#[derive(Debug, Clone, serde::Deserialize)]
struct PopulationSpawnEntry {
    template_id: String,
    spawn_id: String,
    name: String,
    x: u16,
    y: u16,
    direction: u8,
    anchor_x: u16,
    anchor_y: u16,
    has_anchor: bool,
    source_file: String,
    source_row: u32,
    source_slot: u32,
}

/// Reusable definitions behind the selected server's `LoadMapNpc`.
///
/// Live NPC instances deliberately do not serve as prototypes: task scripts,
/// combat, and AI mutate them. Reload reconstructs clean MapList slots and
/// fixed `.npc` rows from these immutable converted source definitions.
#[derive(Debug, Clone, Default)]
pub(crate) struct SourceMapNpcCatalogue {
    fixed: HashMap<String, Vec<SpawnEntry>>,
    populations: HashMap<String, Vec<PopulationSpawnEntry>>,
    /// Remake overlay: script-only quest kill targets as fixed spawns.
    quest_targets: quest_target_spawns::QuestTargetSpawns,
}

impl SourceMapNpcCatalogue {
    pub(crate) fn load(data_dir: &Path) -> Result<Self> {
        let monsters_dir = data_dir.join("monsters");
        let by_map_path = monsters_dir.join("by_map.json");
        if !by_map_path.exists() {
            tracing::warn!("by_map.json not found — no maps spawned");
            return Ok(Self::default());
        }
        let fixed: HashMap<String, Vec<SpawnEntry>> =
            serde_json::from_str(&std::fs::read_to_string(&by_map_path)?)?;
        let population_path = monsters_dir.join("population_by_map.json");
        let populations: HashMap<String, Vec<PopulationSpawnEntry>> = if population_path.exists() {
            serde_json::from_str(&std::fs::read_to_string(&population_path)?)?
        } else {
            tracing::warn!("population_by_map.json not found — loading fixed placements only");
            HashMap::new()
        };

        let mut spawn_ids: HashSet<String> = HashSet::new();
        for entries in fixed.values() {
            for entry in entries {
                if entry.template_id.is_empty() || entry.spawn_id.is_empty() {
                    bail!(
                        "spawn '{}' is missing a stable template_id or spawn_id",
                        entry.name
                    );
                }
                if !spawn_ids.insert(entry.spawn_id.clone()) {
                    bail!("duplicate NPC spawn identity '{}'", entry.spawn_id);
                }
            }
        }
        for entries in populations.values() {
            for entry in entries {
                if entry.template_id.is_empty() || entry.spawn_id.is_empty() {
                    bail!(
                        "population spawn '{}' is missing a stable template_id or spawn_id",
                        entry.name
                    );
                }
                if !spawn_ids.insert(entry.spawn_id.clone()) {
                    bail!("duplicate NPC spawn identity '{}'", entry.spawn_id);
                }
            }
        }

        let quest_targets = quest_target_spawns::QuestTargetSpawns::load(data_dir)?;
        for (map_name, entries) in &quest_targets.by_map {
            if !fixed.contains_key(map_name) && !populations.contains_key(map_name) {
                bail!(
                    "quest-target overlay names unknown source map '{}'",
                    map_name
                );
            }
            for entry in entries {
                if !spawn_ids.insert(entry.spawn_id.clone()) {
                    bail!("duplicate NPC spawn identity '{}'", entry.spawn_id);
                }
            }
        }

        Ok(Self {
            fixed,
            populations,
            quest_targets,
        })
    }

    /// Whether task scripts must not add temporary copies of `name`: the
    /// remake overlay keeps fixed, respawning copies instead.
    pub(crate) fn suppresses_script_spawn(&self, name: &str) -> bool {
        self.quest_targets.suppresses_script_spawn(name)
    }

    pub(crate) fn quest_target_count(&self) -> usize {
        self.quest_targets.count()
    }

    fn map_names(&self) -> HashSet<&str> {
        self.fixed
            .keys()
            .chain(self.populations.keys())
            .map(String::as_str)
            .collect()
    }

    fn fixed_count(&self) -> usize {
        self.fixed.values().map(Vec::len).sum()
    }

    fn population_count(&self) -> usize {
        self.populations.values().map(Vec::len).sum()
    }

    pub(crate) fn instantiate_map(
        &self,
        map_name: &str,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        passability: &PassabilityMap,
        rerandomize_populations: bool,
        rng: &mut impl Rng,
    ) -> Result<Vec<NpcInstance>> {
        let population_entries = self
            .populations
            .get(map_name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let fixed_entries = self
            .fixed
            .get(map_name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut instances =
            Vec::with_capacity(population_entries.len().saturating_add(fixed_entries.len()));

        // `LoadMapNpc` appends every MapList population before it reads
        // sequential fixed `.npc` sections.
        for entry in population_entries {
            let template = templates.get(&entry.template_id).cloned().ok_or_else(|| {
                anyhow::anyhow!(
                    "no template '{}' for population spawn '{}' in '{}'",
                    entry.template_id,
                    entry.spawn_id,
                    map_name
                )
            })?;
            if template.name != entry.name {
                bail!(
                    "population spawn '{}' names template '{}' as '{}' but source name is '{}'",
                    entry.spawn_id,
                    entry.template_id,
                    template.name,
                    entry.name
                );
            }
            let position = if rerandomize_populations {
                passability
                    .random_source_npc_position(map_name, rng)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "no source-passable population position in map '{}'",
                            map_name
                        )
                    })?
            } else {
                crate::passability::SourceNpcPosition {
                    x: entry.x,
                    y: entry.y,
                    direction: entry.direction,
                }
            };
            let entity_kind = template.entity_kind;
            let chr_file = template.chr_file.clone();
            let interaction = template.interaction;
            let source_action = template.source_action;
            instances.push(source_instance(
                template,
                &entry.spawn_id,
                entity_kind,
                &chr_file,
                position.direction,
                interaction,
                source_action,
                entry.anchor_x,
                entry.anchor_y,
                entry.has_anchor,
                position.x,
                position.y,
                NpcSpawnProvenance {
                    origin: NpcSpawnOrigin::MapList,
                    source_file: entry.source_file.clone(),
                    source_index: entry.source_row,
                    source_slot: entry.source_slot,
                },
            ));
        }

        for entry in fixed_entries {
            if entry.map_name != map_name {
                bail!(
                    "spawn '{}' declares map '{}' inside map '{}'",
                    entry.spawn_id,
                    entry.map_name,
                    map_name
                );
            }
            let template = templates.get(&entry.template_id).cloned().ok_or_else(|| {
                anyhow::anyhow!(
                    "no template '{}' for fixed spawn '{}' in '{}'",
                    entry.template_id,
                    entry.spawn_id,
                    map_name
                )
            })?;
            if template.name != entry.name {
                bail!(
                    "spawn '{}' names template '{}' as '{}' but source name is '{}'",
                    entry.spawn_id,
                    entry.template_id,
                    template.name,
                    entry.name
                );
            }
            if (entry.home_x, entry.home_y) != (entry.x, entry.y) {
                bail!(
                    "fixed spawn '{}' has inconsistent home position",
                    entry.spawn_id
                );
            }
            instances.push(source_instance(
                template,
                &entry.spawn_id,
                entry.entity_kind,
                &entry.chr_file,
                entry.direction,
                entry.interaction,
                entry.source_action,
                entry.anchor_x,
                entry.anchor_y,
                entry.has_anchor,
                entry.x,
                entry.y,
                NpcSpawnProvenance {
                    origin: NpcSpawnOrigin::Fixed,
                    source_file: entry.source_file.clone(),
                    source_index: entry.source_section,
                    source_slot: 0,
                },
            ));
        }

        // Remake overlay rows follow the source tables. Each instance gets a
        // private template copy: fixed home position and the declared short
        // respawn; stats, drops and death scripts stay the source template's.
        for entry in self
            .quest_targets
            .by_map
            .get(map_name)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let source = templates
                .get(&template_id_for_name(&entry.name))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "no template for quest-target spawn '{}' in '{}'",
                        entry.spawn_id,
                        map_name
                    )
                })?;
            if source.name != entry.name || source.entity_kind != EntityKind::Enemy {
                bail!(
                    "quest-target spawn '{}' must name an enemy template, found '{}' ({:?})",
                    entry.spawn_id,
                    source.name,
                    source.entity_kind
                );
            }
            if !passability.is_passable(map_name, entry.x, entry.y, false) {
                bail!(
                    "quest-target spawn '{}' at ({},{}) is not passable",
                    entry.spawn_id,
                    entry.x,
                    entry.y
                );
            }
            let mut template = source.clone();
            {
                let template = Arc::make_mut(&mut template);
                template.source_type = 0;
                template.fixed_position = true;
                template.respawn_secs = self.quest_targets.respawn_secs;
            }
            let entity_kind = template.entity_kind;
            let chr_file = template.chr_file.clone();
            let interaction = template.interaction;
            let source_action = template.source_action;
            instances.push(source_instance(
                template,
                &entry.spawn_id,
                entity_kind,
                &chr_file,
                0,
                interaction,
                source_action,
                0,
                0,
                false,
                entry.x,
                entry.y,
                NpcSpawnProvenance {
                    origin: NpcSpawnOrigin::QuestTargetOverlay,
                    source_file: entry.source_script.clone(),
                    source_index: 0,
                    source_slot: 0,
                },
            ));
        }

        Ok(instances)
    }
}

pub(crate) fn source_instance(
    template: impl Into<Arc<NpcTemplate>>,
    spawn_id: &str,
    entity_kind: EntityKind,
    chr_file: &str,
    direction: u8,
    interaction: EntityInteraction,
    source_action: u8,
    anchor_x: u16,
    anchor_y: u16,
    has_anchor: bool,
    x: u16,
    y: u16,
    provenance: NpcSpawnProvenance,
) -> NpcInstance {
    let template = template.into();
    let element = if template.npc_list_backed && template.source_wu_xing == 0 {
        let source_element = rand::thread_rng().gen_range(0_u8..=5);
        WuXing::from_u8(source_element + 1)
    } else {
        template.element
    };
    NpcInstance {
        id: runtime_entity_id(spawn_id),
        spawn_id: spawn_id.to_string(),
        owner_name: String::new(),
        entity_kind,
        chr_file: chr_file.to_string(),
        direction,
        state: EntityState::Stand,
        interaction,
        source_action,
        anchor_x,
        anchor_y,
        has_anchor,
        home_x: x,
        home_y: y,
        provenance,
        element,
        hp: template.life_max,
        x,
        y,
        relive_timer: 0,
        temporary_lifetime_secs: if template.source_type == 1 {
            template.respawn_secs
        } else {
            0
        },
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        kill_settlement_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        template,
    }
}

/// Idle duration (seconds) after which a populated public map with zero online
/// players and no active boss respawn timers is evicted from memory.
pub(crate) const PUBLIC_MAP_IDLE_EVICT_SECS: u64 = 300;

impl World {
    /// Ensure a public map's authoritative NPC population is loaded in memory.
    /// Returns `true` if this call populated the map, `false` if it was already
    /// populated, is a private dungeon instance, or does not exist.
    pub fn ensure_map_populated(&mut self, map_id: &str) -> bool {
        if map_id.contains('@') {
            return false;
        }
        let needs_populate = self
            .maps
            .get(map_id)
            .is_some_and(|map| !map.populated);
        if !needs_populate {
            if let Some(map) = self.maps.get_mut(map_id) {
                map.empty_since = None;
            }
            return false;
        }
        let mut rng = rand::thread_rng();
        match self.data.source_map_npcs.instantiate_map(
            map_id,
            &self.data.npc_templates,
            &self.data.passability,
            false,
            &mut rng,
        ) {
            Ok(mut instances) => {
                Self::apply_v3_map_difficulty_scaling(map_id, &mut instances);
                let count = instances.len();
                if let Some(map) = self.maps.get_mut(map_id) {
                    map.set_npcs(instances);
                    map.populated = true;
                    map.empty_since = None;
                }
                self.sync_v3_world_bosses_on_map(map_id);
                self.sync_v3_extra_wild_pets_on_map(map_id);
                // `map.set_npcs(instances)` replaces `map.npcs`; re-sync owned pets of any
                // online player already registered on this map (e.g. the triggering login).
                let players_on_map: Vec<PlayerState> = self
                    .online
                    .values()
                    .filter(|p| p.map == map_id)
                    .cloned()
                    .collect();
                for p in &players_on_map {
                    self.sync_owned_pet(p);
                }
                tracing::info!(map = %map_id, npcs = count, "Lazily populated public map");
                true
            }
            Err(err) => {
                tracing::error!(map = %map_id, error = %err, "Failed to lazily populate public map");
                false
            }
        }
    }

    /// Authoritatively scale all hostile map monsters according to `data/v3/map_policy.json`
    /// so every East2 / Central1..5 / Abyss tier enforces sharp progression gaps.
    pub(crate) fn apply_v3_map_difficulty_scaling(map_id: &str, instances: &mut [NpcInstance]) {
        let cfg = crate::v3_config::current();
        let policy = cfg.policy_for_map(map_id);
        if !policy.scale_monsters || policy.normal_monster_hp <= 0 || policy.normal_monster_atk <= 0
        {
            return;
        }
        for npc in instances.iter_mut() {
            if npc.entity_kind != EntityKind::Enemy
                || npc.template.life_max <= 10
                || npc.id.starts_with("v3_boss_")
                || npc.spawn_id.starts_with("v3_wild_pet_")
            {
                continue;
            }
            let scaled = xlqy3_shared::v3::combat_power::scale_monster_for_map(
                &policy,
                npc.template.source_class,
                &npc.template.name,
                npc.template.level,
                npc.template.life_max,
                npc.template.phys_atk,
                npc.template.magic_atk,
                npc.template.phys_def,
                npc.template.magic_def,
                npc.template.accuracy,
                npc.template.dodge,
                npc.template.exp_reward,
            );
            let tpl = std::sync::Arc::make_mut(&mut npc.template);
            tpl.level = scaled.level;
            tpl.life_max = scaled.life_max;
            tpl.phys_atk = scaled.phys_atk;
            tpl.magic_atk = scaled.magic_atk;
            tpl.phys_def = scaled.phys_def;
            tpl.magic_def = scaled.magic_def;
            tpl.accuracy = scaled.accuracy;
            tpl.dodge = scaled.dodge;
            tpl.exp_reward = scaled.exp_reward;
            npc.hp = scaled.life_max;
        }
    }

    /// Materialize alive XLQY 3.0 World Bosses (from the v3 world-bosses config) as
    /// real combat-targetable `NpcInstance` actors on their populated map so
    /// players can walk to the broadcast `[地图名 (x, y)]` and fight them live.
    pub fn sync_v3_world_bosses_on_map(&mut self, map_id: &str) {
        let alive_bosses: Vec<_> = self
            .v3
            .bosses
            .values()
            .filter(|b| b.alive && b.map_name == map_id)
            .cloned()
            .collect();
        if alive_bosses.is_empty() {
            return;
        }
        let Some(map) = self.maps.get_mut(map_id) else {
            return;
        };
        if !map.populated {
            return;
        }
        let Some(donor) = map
            .npcs
            .iter()
            .find(|n| n.entity_kind == EntityKind::Enemy && n.hp > 0 && !n.id.starts_with("v3_boss_"))
            .cloned()
        else {
            return;
        };
        for boss in alive_bosses {
            let entity_id = format!("v3_boss_{}", boss.boss_id);
            if map.npcs.iter().any(|n| n.id == entity_id && n.hp > 0) {
                continue;
            }
            map.npcs.retain(|n| n.id != entity_id);
            let mut npc = donor.clone();
            npc.id = entity_id.clone();
            npc.spawn_id = entity_id;
            npc.x = boss.coord[0] as u16;
            npc.y = boss.coord[1] as u16;
            npc.home_x = boss.coord[0] as u16;
            npc.home_y = boss.coord[1] as u16;
            npc.anchor_x = boss.coord[0] as u16;
            npc.anchor_y = boss.coord[1] as u16;
            npc.relive_timer = 0;
            npc.state = EntityState::Stand;
            let tpl = std::sync::Arc::make_mut(&mut npc.template);
            tpl.name = boss.name.clone();
            tpl.source_class = if boss.is_rare { 3 } else { 2 };
            let boss_hp = if boss.is_rare { 1200 } else { 800 };
            tpl.life_max = boss_hp;
            npc.hp = boss_hp;
            map.push_npc(npc);
            tracing::info!(
                map = %map_id,
                boss = %boss.name,
                x = boss.coord[0],
                y = boss.coord[1],
                "Materialized XLQY 3.0 live World Boss entity"
            );
        }
    }

    /// Materialize config-driven restored classic wild pets (`data/v3/pets_gacha.json`
    /// `extra_wild_pet_spawns`) onto populated public maps so all 29 classic XLQY2
    /// non-map-listed basic animals can be spotted and captured with `捕捉宠物`.
    pub fn sync_v3_extra_wild_pets_on_map(&mut self, map_id: &str) {
        let cfg = crate::v3_config::current();
        if !cfg.pets_gacha.allow_wild_basic_capture {
            return;
        }
        let matching: Vec<_> = cfg
            .pets_gacha
            .extra_wild_pet_spawns
            .iter()
            .filter(|s| s.map_name == map_id && s.count > 0)
            .cloned()
            .collect();
        if matching.is_empty() {
            return;
        }
        let donor = {
            let Some(map) = self.maps.get(map_id) else {
                return;
            };
            if !map.populated {
                return;
            }
            let Some(donor) = map
                .npcs
                .iter()
                .find(|n| {
                    n.entity_kind == EntityKind::Enemy
                        && n.hp > 0
                        && !n.id.starts_with("v3_boss_")
                        && !n.id.starts_with("v3_wild_pet_")
                })
                .cloned()
            else {
                return;
            };
            donor
        };

        let mut spawned_count = 0usize;
        for entry in matching {
            let Some(visual) = self.data.pets.runtime_visual_by_name(&entry.pet_name) else {
                continue;
            };
            let item_def = self.data.items.definition(&entry.pet_name);
            let mut seed: u64 = 0x517C_C1B7_2722_0A95;
            for b in map_id.bytes().chain(entry.pet_name.bytes()) {
                seed = seed.wrapping_mul(0x1000_0000_01B3) ^ u64::from(b);
            }
            use rand::SeedableRng as _;
            let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
            let mut to_push = Vec::with_capacity(entry.count);
            for copy_idx in 0..entry.count {
                let entity_id = format!("v3_wild_pet_{}_{}_{}", map_id, entry.pet_name, copy_idx);
                if self
                    .maps
                    .get(map_id)
                    .is_some_and(|m| m.npcs.iter().any(|n| n.id == entity_id))
                {
                    continue;
                }
                let (x, y, dir) = self
                    .data
                    .passability
                    .random_source_npc_position(map_id, &mut rng)
                    .map(|p| (p.x, p.y, p.direction))
                    .unwrap_or((donor.x, donor.y, donor.direction));
                let mut npc = donor.clone();
                npc.id = entity_id.clone();
                npc.spawn_id = entity_id;
                npc.entity_kind = EntityKind::Enemy;
                npc.x = x;
                npc.y = y;
                npc.home_x = x;
                npc.home_y = y;
                npc.anchor_x = x;
                npc.anchor_y = y;
                npc.direction = dir;
                npc.relive_timer = 0;
                npc.state = EntityState::Stand;
                npc.active_ai = false;

                let tpl = std::sync::Arc::make_mut(&mut npc.template);
                tpl.template_id = format!("v3-wild-pet/{}", entry.pet_name);
                tpl.entity_kind = EntityKind::Enemy;
                tpl.name = entry.pet_name.clone();
                tpl.chr_file = visual.chr_file.clone();
                tpl.level = entry.level.min(u16::from(u8::MAX)) as u8;
                tpl.source_class = 0;
                tpl.speed = visual.speed.max(2);
                tpl.flying = visual.flying;
                tpl.behavior = 1;
                tpl.respawn_secs = entry.respawn_secs.min(u64::from(u32::MAX)) as u32;
                tpl.source_respawn_secs = tpl.respawn_secs;
                tpl.death_script.clear();
                if let Some(def) = item_def {
                    let hp = (def.stats.life.max(60) * 3).max(120);
                    tpl.life_max = hp;
                    tpl.phys_atk = def.stats.attack[0].max(20);
                    tpl.magic_atk = def.stats.attack[1].max(10);
                    tpl.phys_def = def.stats.defend[0].max(30);
                    tpl.magic_def = def.stats.defend[1].max(30);
                    tpl.accuracy = def.stats.accuracy.max(15);
                    tpl.dodge = def.stats.dodge.max(10);
                } else {
                    tpl.life_max = 180;
                }
                npc.hp = tpl.life_max;
                to_push.push(npc);
            }
            if !to_push.is_empty() {
                spawned_count += to_push.len();
                if let Some(map) = self.maps.get_mut(map_id) {
                    for npc in to_push {
                        map.push_npc(npc);
                    }
                }
            }
        }
        if spawned_count > 0 {
            tracing::info!(
                map = %map_id,
                wild_pets = spawned_count,
                "Materialized XLQY 3.0 restored classic wild pets"
            );
        }
    }

    /// Evict populated public maps that have had zero online players for at
    /// least [`PUBLIC_MAP_IDLE_EVICT_SECS`] and have no active boss respawn
    /// timers. Returns the number of evicted maps.
    pub(crate) fn evict_idle_public_maps(&mut self, now: Instant) -> usize {
        let occupied: HashSet<String> = self
            .online
            .values()
            .map(|player| player.map.clone())
            .collect();
        let mut evicted = 0usize;
        for (map_id, map) in &mut self.maps {
            if map_id.contains('@') || !map.populated {
                continue;
            }
            if occupied.contains(map_id) {
                map.empty_since = None;
                continue;
            }
            let has_active_boss_timer = map.npcs.iter().any(|npc| {
                BossKind::from_chr_file(&npc.template.chr_file) != BossKind::NotBoss
                    && npc.relive_timer > 0
            });
            if has_active_boss_timer {
                map.empty_since = None;
                continue;
            }
            let since = *map.empty_since.get_or_insert(now);
            if now.duration_since(since).as_secs() < PUBLIC_MAP_IDLE_EVICT_SECS {
                continue;
            }
            let evicted_npcs = map.npcs.len();
            map.clear_npcs();
            map.npc_routes.clear();
            map.npc_routes.shrink_to_fit();
            map.kill_settlement_wait_secs.clear();
            map.kill_settlement_wait_secs.shrink_to_fit();
            map.floor_items.clear();
            map.floor_items.shrink_to_fit();
            map.populated = false;
            map.empty_since = None;
            evicted += 1;
            tracing::info!(map = %map_id, evicted_npcs, "Evicted idle public map");
        }
        evicted
    }
}

/// Read fixed `.npc` placements and deterministic `MapList.txt` population
/// blueprints, registering lightweight empty [`MapInstance`] shells for every
/// source map. Each public map's NPCs are instantiated on demand when the first
/// player enters it ([`World::ensure_map_populated`]) and evicted when idle.
pub fn load_maps_lazy(world: &mut World, data_dir: &Path) -> Result<()> {
    let catalogue = SourceMapNpcCatalogue::load(data_dir)?;
    let map_names = catalogue
        .map_names()
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    for map_name in map_names {
        let map = world
            .maps
            .entry(map_name.clone())
            .or_insert_with(|| MapInstance::new(map_name));
        map.populated = false;
        map.empty_since = None;
    }

    for map in world.maps.values_mut() {
        map.pk_mode = world.data.source_portals.pk_mode(&map.name);
    }
    if world.data.source_portals.map_count() > 0
        && world.data.source_portals.map_count() != world.maps.len()
    {
        bail!(
            "source map-rule catalogue has {} maps but authoritative world registered {}",
            world.data.source_portals.map_count(),
            world.maps.len()
        );
    }
    let fixed_count = catalogue.fixed_count();
    let population_count = catalogue.population_count();
    let quest_target_count = catalogue.quest_target_count();
    tracing::info!(
        "Registered {} lazy public maps ({} fixed, {} MapList, {} quest-target overlay blueprints)",
        world.maps.len(),
        fixed_count,
        population_count,
        quest_target_count
    );
    world.data_mut().source_map_npcs = catalogue;
    Ok(())
}

/// Read fixed `.npc` placements and deterministic `MapList.txt` population
/// slots, then eagerly populate authoritative state for every source map.
///
/// Used by unit tests that inspect map NPCs without simulating player entry;
/// production startup uses [`load_maps_lazy`].
#[cfg(test)]
pub fn load_and_spawn_all_maps(world: &mut World, data_dir: &Path) -> Result<()> {
    load_maps_lazy(world, data_dir)?;
    let map_names: Vec<String> = world.maps.keys().cloned().collect();
    for map_name in map_names {
        world.ensure_map_populated(&map_name);
    }
    let map_count = world
        .maps
        .values()
        .filter(|map| !map.npcs.is_empty())
        .count();
    let total_npcs: usize = world.maps.values().map(|map| map.npcs.len()).sum();
    tracing::info!(
        "Spawned {} authoritative entities across {} maps",
        total_npcs,
        map_count
    );
    Ok(())
}

#[cfg(test)]
mod tests;

// ── World tick loop ───────────────────────────────────────────────────────────

pub async fn tick_once(world: &SharedWorld) -> Option<i32> {
    let (reset_source_rewards, source_global_experience) =
        decision_tick_in(&mut *world.lease().await);

    if reset_source_rewards {
        // Death scripts and task scripts retain this gate until their owning
        // character save commits. Waiting here prevents the global 24-hour
        // clear from being resurrected by a failed-script state rollback.
        crate::script_gate::when_free(world, |world| {
            world.source_death_scripts.clear_task_rewards();
        })
        .await;
    }
    source_global_experience
}

/// The 1 Hz decision pass on the world itself: what the source runs once
/// per second. Returns whether the daily task-reward clear is due (it waits
/// for the script gate, see [`tick_once`]) and the minute script's
/// `AddExpToAll` value, if any.
pub(crate) fn decision_tick_in(w: &mut World) -> (bool, Option<i32>) {
    // Team slots held for a reconnect (60 s) that ran out.
    team_projection::expire_team_grace(w);
    w.source_reward_timer_ticks = (w.source_reward_timer_ticks + 1) % 86_400;
    let run_source_minute_script = w.source_reward_timer_ticks % 60 == 0;
    let reset_source_rewards = w.source_reward_timer_ticks == 0;

    // `DelSpcHurt` runs before the next `ProcessActNpc` pass. Attacks queued
    // with source delay 1 therefore resolve on this boundary, before target
    // loss and the next attack decision.
    let mut retained_hits = Vec::new();
    let mut due_hits = Vec::new();
    for mut pending in std::mem::take(&mut w.pending_npc_hits) {
        pending.remaining_ticks = pending.remaining_ticks.saturating_sub(1);
        if pending.remaining_ticks == 0 {
            due_hits.push(pending.hit);
        } else {
            retained_hits.push(pending);
        }
    }
    w.pending_npc_hits = retained_hits;
    // Source `SpcOnTimer` runs `DelSpcHurt` once a second for each player.
    w.resolve_due_pvp_hurts(&mut rand::thread_rng());
    let skills = w.data.skills.clone();
    let mut impact_rng = rand::thread_rng();
    for hit in &due_hits {
        if let Some(map) = w.maps.get(&hit.map_id) {
            npc_magic_presentation::broadcast_retired(map, &skills, hit);
        }
    }
    for hit in due_hits {
        match hit.target_kind {
            NpcTargetKind::Player | NpcTargetKind::Pet => {
                let target = hit.target_player.clone();
                w.mailboxes.npc_hits.post(&target, hit);
            }
            NpcTargetKind::Summon => {
                if let Some(map) = w.maps.get_mut(&hit.map_id) {
                    map.apply_owned_entity_hit(&hit, &skills, &mut impact_rng);
                }
            }
        }
    }

    let players: HashMap<String, NpcPlayerSnapshot> = w
        .online
        .values()
        .map(|player| {
            let stats = crate::effects::effective_player_stats(player, &w.data.skills);
            (
                player.name.clone(),
                NpcPlayerSnapshot {
                    name: player.name.clone(),
                    map: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: player.move_direction,
                    basic_attack_target: source_combat_object(player),
                    life: player.life,
                    life_max: stats.life_max,
                    dead: player.dead,
                    hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                        || crate::source_flags::active(player, crate::source_flags::HIDE),
                },
            )
        })
        .collect();
    let due_players = w.advance_npc_detection_players();
    // Selected clients report their one-second aggro in connection order.
    let client_aggro_players: Vec<NpcPlayerSnapshot> = w
        .npc_detection_order
        .iter()
        .filter_map(|name| players.get(name).cloned())
        .collect();
    w.npc_map_ticks = (w.npc_map_ticks + 1) % 10;
    let process_map_npcs = w.npc_map_ticks == 0;
    w.npc_random_run_ticks =
        (w.npc_random_run_ticks + 1) % npc_wander::SOURCE_NPC_RANDOM_RUN_SECONDS;
    let random_run = w.npc_random_run && w.npc_random_run_ticks == 0;
    let find_players = w.npc_find_players;
    let mut new_hits = Vec::new();
    let mut summon_attacks = Vec::new();
    let mut reset_npc_ids = HashSet::new();
    let mut allowed_summon_pvp_pairs = HashSet::new();
    for owner in w.online.values() {
        let Some(map) = w.maps.get(&owner.map) else {
            continue;
        };
        for target in w
            .online
            .values()
            .filter(|target| target.map == owner.map && target.name != owner.name)
        {
            let same_party = w.players_share_party(&owner.name, &target.name);
            if crate::social::can_pk(target, owner, map.pk_mode, &w.data.pk_rules, same_party) {
                allowed_summon_pvp_pairs.insert((owner.name.clone(), target.name.clone()));
            }
        }
    }
    let mut maps = std::mem::take(&mut w.maps);
    let mut rng = rand::thread_rng();

    let active_maps: HashSet<&str> = players.values().map(|p| p.map.as_str()).collect();
    for (map_name, map) in maps.iter_mut() {
        map.motion_time_ms = w.simulation_clock.unix_time_ms();
        map.motion_clock = w.simulation_clock.now();
        let map_has_players = active_maps.contains(map_name.as_str());
        if !map_has_players
            && map.floor_items.is_empty()
            && map.npc_routes.is_empty()
            && map.kill_settlement_wait_secs.is_empty()
            && !map.npcs.iter().any(|n| {
                n.hp < n.template.life_max
                    || n.state == EntityState::Dead
                    || !n.target_player.is_empty()
                    || n.template.source_type == 1
                    || n.kill_settlement_pending
                    || n.effects.timers.iter().any(|&t| t > 0)
            })
        {
            continue;
        }
        map.tick_realtime(1);

        // `ProcessActNpcAI` validates an existing target every timer pass.
        map.maintain_npc_targets(&players);
        if process_map_npcs {
            map.process_source_floor_lifecycle(10);
            reset_npc_ids.extend(map.process_source_npc_lifecycle(
                10,
                &w.data.passability,
                &mut rng,
            ));
            map.process_idle_npcs();
        }
        if find_players {
            for player in due_players.iter().filter(|player| player.map == *map_name) {
                map.acquire_active_npcs_for_player(player);
            }
        }
        if random_run {
            for player in client_aggro_players
                .iter()
                .filter(|player| player.map == *map_name)
            {
                map.source_npc_random_run(player.x, player.y, &w.data.passability, &mut rng);
            }
        }
        map.acquire_npcs_by_client_aggro(&client_aggro_players);
        // The active-AI pass follows player scans in the source timer. This
        // matters at Y=200: acquisition succeeds, then the inclusive loss
        // boundary immediately stops it.
        map.maintain_npc_targets(&players);
        summon_attacks.extend(map.process_owned_summon_ai(
            &players,
            &allowed_summon_pvp_pairs,
            &w.data.passability,
            &mut rng,
        ));
        let started = map.process_active_npcs(&players, &w.data.passability, &mut rng);
        npc_magic_presentation::broadcast_released(map, &w.data.skills, &started);
        new_hits.extend(started);
    }
    w.maps = maps;
    let dungeon_now = w.simulation_clock.now();
    crate::dungeon::tick(w, dungeon_now);
    crate::pet_mount::trials::tick(w, dungeon_now);
    for attack in summon_attacks {
        match attack.target_kind {
            EntityKind::Player => {
                if let Some(hit) = crate::combat::prepare_owned_summon_pvp_hit(&w, &attack) {
                    w.mailboxes
                        .combat
                        .post(&attack.target_player, CombatSessionEvent::PlayerHit(hit));
                }
            }
            EntityKind::Summon => {
                crate::combat::apply_owned_summon_target_hit(w, &attack);
            }
            EntityKind::Enemy => {
                let owner = attack.owner_name.clone();
                w.mailboxes
                    .combat
                    .post(&owner, CombatSessionEvent::OwnedSummonAttack(attack));
            }
            _ => {}
        }
    }
    w.pending_npc_hits
        .retain(|pending| !reset_npc_ids.contains(&pending.hit.npc_id));
    w.pending_npc_hits
        .extend(new_hits.into_iter().map(|hit| PendingNpcHit {
            remaining_ticks: 1,
            hit,
        }));
    // Belt-and-suspenders: ensure any map currently occupied by an online
    // player is populated, then evict public maps that have been empty past
    // the idle threshold.
    let occupied_maps: Vec<String> = w
        .online
        .values()
        .map(|player| player.map.clone())
        .collect();
    for map_id in occupied_maps {
        w.ensure_map_populated(&map_id);
    }
    w.evict_idle_public_maps(Instant::now());
    if run_source_minute_script {
        let source_local_datetime =
            crate::inventory::source_local_datetime_at(w.simulation_clock.unix_time_ms());
        // Selected minute-script `Main` order (ChuXie, QiXingDong, the
        // town procedures, GongCheng, MiGong, SLHJ/HuaYu2/NewShen, the
        // knowledge contest, WuDuChongWang/WuYi, 全服经验; PvP BiWu/Geren
        // are not ported), each gated by the event calendar and the GM
        // start/stop overrides (`operations`).
        let source_global_experience = w.run_source_minute_events(source_local_datetime);
        (reset_source_rewards, source_global_experience)
    } else {
        (reset_source_rewards, None)
    }
}

fn source_time_between(
    time: chrono::NaiveTime,
    start_hour: u32,
    start_minute: u32,
    end_hour: u32,
    end_minute: u32,
) -> bool {
    let start = chrono::NaiveTime::from_hms_opt(start_hour, start_minute, 0)
        .expect("valid selected source start time");
    let end = chrono::NaiveTime::from_hms_opt(end_hour, end_minute, 0)
        .expect("valid selected source end time");
    (start..=end).contains(&time)
}

/// The selected minute script's single deployed `AddExpToAll(100)` branch.
/// `CheckTime` includes both endpoints; the caller enforces the 60-second
/// process-uptime cadence.
pub(crate) fn source_global_experience_at(time: chrono::NaiveTime) -> Option<i32> {
    let start = chrono::NaiveTime::from_hms_opt(20, 0, 0).expect("valid source time");
    let end = chrono::NaiveTime::from_hms_opt(22, 0, 0).expect("valid source time");
    (start..=end).contains(&time).then_some(100)
}

#[cfg(test)]
pub(crate) async fn tick_npc_movement(world: &SharedWorld) {
    tick_npc_movement_in(&mut *world.lease().await);
}

/// One frame of NPC route movement on the world itself.
pub(crate) fn tick_npc_movement_in(w: &mut World) {
    let now_ms = w.simulation_clock.unix_time_ms();
    let now = w.simulation_clock.now();
    let mut owners_by_map: HashMap<String, HashSet<String>> = HashMap::new();
    for player in w.online.values() {
        owners_by_map
            .entry(player.map.clone())
            .or_default()
            .insert(player.name.clone());
    }
    let no_owners = HashSet::new();
    let mut maps = std::mem::take(&mut w.maps);
    for (name, map) in &mut maps {
        map.advance_npc_routes(
            now,
            now_ms,
            &w.data.passability,
            owners_by_map.get(name).unwrap_or(&no_owners),
        );
    }
    w.maps = maps;
}

/// The source server's 25 Hz world frame. Like its frame loop, which never
/// replayed lost frames, the system clock catches up at most two frames
/// after a stall and drops the rest (stage 3a, §4.10 of
/// docs/design/engine-framework.md); a longer catch-up ran up to 25 passes
/// back to back and stretched the stall it was recovering from.
pub(crate) const SOURCE_WORLD_PACING: engine_clock::pacing::Pacing =
    engine_clock::pacing::Pacing::new(
        std::time::Duration::from_millis(40),
        std::time::Duration::from_millis(80),
    );

/// Storage work the world tick hands to its helper task: the tick runs on
/// the world owner and never waits for storage (stage 3a-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TickStorage {
    /// Source QueryTop1000: reload the level ranks (hourly).
    RefreshRanks,
    /// Commit the minute script's `AddExpToAll` value to every player.
    GlobalExperience(i32),
}

/// Aborts a task when dropped, so the world tick's tasks end with it.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The source server's frame loop, run by the world owner (stage 3a-5):
/// NPC movement every 40 ms frame and the 1 Hz decision pass once a second
/// ([`world_frame`]); the storage work they ask for runs on a helper task.
/// Runs until aborted (at shutdown, after every session has saved), which
/// also stops the owner's task and the helper; leases keep working.
/// A pass the world tick runs through its storage helper; resolves to how
/// many characters took part.
pub type TickPass = std::pin::Pin<Box<dyn std::future::Future<Output = Result<usize>> + Send>>;

/// What the world tick asks of the rest of the game, given by whoever starts
/// it (`crate::session::tick_hooks`), so the world names no session code.
#[derive(Clone, Copy)]
pub struct TickHooks {
    /// The minute script's `AddExpToAll(value)` for every owned character.
    pub global_experience: fn(SharedWorld, String, i32) -> TickPass,
}

pub async fn tick_loop(world: SharedWorld, storage_url: String, hooks: TickHooks) {
    let (clock, debug_simulation) = {
        let mut world = world.lease().await;
        world.tick_coalesces_map_events = !world.debug_simulation;
        (world.simulation_clock.clone(), world.debug_simulation)
    };
    // Source QueryTop1000 runs at start-up and every 3600 s.
    crate::ranking::refresh_level_ranks(&world, &storage_url).await;
    let (storage, requests) = tokio::sync::mpsc::unbounded_channel();
    let _helper = AbortOnDrop(tokio::spawn(tick_storage(
        world.clone(),
        storage_url,
        hooks,
        requests,
    )));
    let tick = engine_host::Tick {
        clock,
        pacing: SOURCE_WORLD_PACING,
        // The controlled debug clock replays every frame of an advance; the
        // system clock drops a backlog instead (engine_clock::pacing).
        replay: debug_simulation,
        run: Box::new(world_frame(storage)),
    };
    let Ok(owner) = world.start(Some(tick)) else {
        tracing::error!("the world owner already runs a task; the world tick did not start");
        return;
    };
    let _stats = AbortOnDrop(tokio::spawn(log_owner_stats(world.clone())));
    drop(world);
    let mut owner = AbortOnDrop(owner);
    let _ = (&mut owner.0).await;
}

/// How often the world owner's counts and peaks are logged.
const OWNER_STATS_PERIOD: std::time::Duration = std::time::Duration::from_secs(60);

/// Log the world owner's counts and its longest hold and wait once a
/// period: how long a frame, job or lease holds the world and how long the
/// others wait for it, which sizes stage 3b (one owner per map).
async fn log_owner_stats(world: SharedWorld) {
    let mut every = tokio::time::interval(OWNER_STATS_PERIOD);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    every.tick().await;
    world.stats().take_peaks();
    let (mut ticks, mut jobs, mut leases) = (0, 0, 0);
    loop {
        every.tick().await;
        let stats = world.stats();
        let peaks = stats.take_peaks();
        let (now_ticks, now_jobs, now_leases) = (stats.ticks(), stats.jobs(), stats.leases());
        let (maps, online, npcs, floor_items, instances, npc_routes) =
            if let Some(guard) = world.try_lease() {
                let npcs: usize = guard.maps.values().map(|m| m.npcs.len()).sum();
                let floor_items: usize = guard.maps.values().map(|m| m.floor_items.len()).sum();
                let npc_routes: usize = guard.maps.values().map(|m| m.npc_routes.len()).sum();
                (
                    guard.maps.len(),
                    guard.online.len(),
                    npcs,
                    floor_items,
                    guard.dungeons.instances.len(),
                    npc_routes,
                )
            } else {
                (0, 0, 0, 0, 0, 0)
            };
        tracing::info!(
            ticks = now_ticks - ticks,
            jobs = now_jobs - jobs,
            leases = now_leases - leases,
            peak_hold_us = peaks.hold.as_micros() as u64,
            peak_wait_us = peaks.wait.as_micros() as u64,
            maps,
            online,
            npcs,
            floor_items,
            instances,
            npc_routes,
            "world owner stats for the last period"
        );
        (ticks, jobs, leases) = (now_ticks, now_jobs, now_leases);
    }
}

/// One frame of the world tick: NPC movement, then the decision pass when
/// a second has passed since the last one.
fn world_frame(
    storage: tokio::sync::mpsc::UnboundedSender<TickStorage>,
) -> impl FnMut(&mut World, &mut engine_host::Ctx<World, String>, engine_host::Frame) + Send {
    // The 1 Hz decision pass is due by clock time, so frames dropped after
    // a stall do not delay it: on schedule it still falls on every 25th
    // frame, and a replayed debug advance runs it exactly as often.
    let mut next_decision: Option<Instant> = None;
    let mut rank_refresh_passes = 0_u32;
    move |world, ctx, frame| {
        tick_npc_movement_in(world);
        world.deliver_map_events_now();
        let decision_due = next_decision.is_none_or(|due| frame.due >= due);
        if decision_due {
            next_decision = Some(frame.due + std::time::Duration::from_secs(1));
            rank_refresh_passes = (rank_refresh_passes + 1) % 3_600;
            if rank_refresh_passes == 0 {
                request_tick_storage(world, &storage, TickStorage::RefreshRanks);
            }
            let (reset_source_rewards, global_experience) = decision_tick_in(world);
            for announcement in world.tick_v3_world() {
                let msg = S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: announcement,
                };
                for map in world.maps.values() {
                    map.broadcast(msg.clone());
                }
            }
            if reset_source_rewards {
                clear_task_rewards_when_free(world, ctx);
            }
            if let Some(value) = global_experience {
                request_tick_storage(world, &storage, TickStorage::GlobalExperience(value));
            }
        }
        if world.debug_simulation {
            // Acknowledged once movement, the ordinary 1 Hz AI pass, and any
            // resulting transaction are done. Direct debug tick_once calls
            // cannot advance this marker or manufacture natural timer evidence.
            world
                .debug_world_tick_phase
                .frame_ran(frame.next, next_decision, decision_due);
        }
    }
}

/// Hand `request` to the tick's storage helper; in debug simulation the
/// frames are acknowledged once it is done.
fn request_tick_storage(
    world: &mut World,
    storage: &tokio::sync::mpsc::UnboundedSender<TickStorage>,
    request: TickStorage,
) {
    if storage.send(request).is_ok() && world.debug_simulation {
        world.debug_world_tick_phase.work_started();
    }
}

/// The daily task-reward clear. Death scripts and task scripts hold the
/// script gate until their character's save commits; the clear waits for
/// the gate so a failed script's rollback cannot bring the rewards back.
fn clear_task_rewards_when_free(world: &mut World, ctx: &mut engine_host::Ctx<World, String>) {
    let key = crate::script_gate::KEY.to_owned();
    if !ctx.is_gated(&key) {
        world.source_death_scripts.clear_task_rewards();
        return;
    }
    if world.debug_simulation {
        world.debug_world_tick_phase.work_started();
    }
    ctx.after(key, |world, _| {
        world.source_death_scripts.clear_task_rewards();
        if world.debug_simulation {
            world.debug_world_tick_phase.work_finished();
        }
    });
}

/// The world tick's storage work, in the order the frames asked for it.
async fn tick_storage(
    world: SharedWorld,
    storage_url: String,
    hooks: TickHooks,
    mut requests: tokio::sync::mpsc::UnboundedReceiver<TickStorage>,
) {
    while let Some(request) = requests.recv().await {
        match request {
            TickStorage::RefreshRanks => {
                crate::ranking::refresh_level_ranks(&world, &storage_url).await;
            }
            TickStorage::GlobalExperience(value) => {
                match (hooks.global_experience)(world.clone(), storage_url.clone(), value).await {
                    Ok(recipients) => {
                        tracing::info!(
                            value,
                            recipients,
                            "Committed source AddExpToAll minute-script pass"
                        );
                    }
                    Err(error) => {
                        tracing::warn!(
                            value,
                            %error,
                            "Source AddExpToAll minute-script pass rolled back"
                        );
                    }
                }
            }
        }
        let mut world = world.lease().await;
        if world.debug_simulation {
            world.debug_world_tick_phase.work_finished();
        }
    }
}
