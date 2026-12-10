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

pub(crate) mod assistant_exchange;
mod client_view;
mod combat_rules;
pub(crate) mod companion_control;
#[cfg(test)]
mod edge_visibility_tests;
mod floor_projection;
mod forced_attack;
pub(crate) mod mailboxes;
mod near_notice;
#[cfg(test)]
mod near_refresh_traffic_tests;
pub(crate) mod npc_magic_presentation;
mod npc_navigation;
mod npc_wander;
mod pickup_showcase;
pub(crate) mod pvp_skill;
pub(crate) mod quest_target_spawns;
pub(crate) mod recent_takeovers;
pub(crate) mod social_notices;
mod source_activity_minute;
pub(crate) mod team_projection;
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

pub(crate) async fn player_lifecycle_snapshot_for_event(
    world: &SharedWorld,
    event: &S2cMsg,
    viewer_name: &str,
) -> Option<PlayerLifecycleSnapshot> {
    player_lifecycle_snapshot_for_event_in(&mut *world.lease().await, event, viewer_name)
}

/// [`player_lifecycle_snapshot_for_event`] on the world itself (inside a world job).
pub(crate) fn player_lifecycle_snapshot_for_event_in(
    world: &mut crate::world::World,
    event: &S2cMsg,
    viewer_name: &str,
) -> Option<PlayerLifecycleSnapshot> {
    let name = player_lifecycle_event_id(event)?.strip_prefix("entity/player/")?;
    let player = world.online.get(name)?;
    Some(PlayerLifecycleSnapshot {
        map_id: player.location.map.clone(),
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
    pub(crate) async fn filter_map_event_with_world(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        world: &SharedWorld,
    ) -> Option<S2cMsg> {
        if player_lifecycle_event_id(&event).is_none() {
            return self.filter_map_event(event, player_map, player_x, player_y);
        }
        let authoritative =
            player_lifecycle_snapshot_for_event(world, &event, &self.viewer_name).await;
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
    pub floor_items: Vec<FloorItem>,
    /// Test observers of the map's events ([`Self::observe`]).
    #[cfg(test)]
    pub events: broadcast::Sender<S2cMsg>,
    npc_routes: HashMap<String, npc_navigation::NpcMotion>,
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
            &player.location.map,
            ClientView::at(None, player.location.x, player.location.y),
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
    if player.attack.combat_object.is_empty() {
        player.attack.basic_attack_target.clone()
    } else {
        player.attack.combat_object.clone()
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
            floor_items: vec![],
            #[cfg(test)]
            events: tx,
            npc_routes: HashMap::new(),
            next_npc_motion_id: 0,
            source_npc_reset_generation: 0,
            motion_time_ms: 0,
            last_npc_movement_pass_ms: 0,
            motion_clock: Instant::now(),
            kill_settlement_wait_secs: HashMap::new(),
            next_event_seq: std::sync::atomic::AtomicU64::new(0),
            undelivered: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Broadcast `msg` to the map: the world delivers it to every connected
    /// player on the map after this access (stage 3c, see
    /// [`World::deliver_map_events`]).
    pub fn broadcast(&self, msg: S2cMsg) {
        let seq = self
            .next_event_seq
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        #[cfg(test)]
        let _ = self.events.send(msg.clone());
        self.undelivered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((seq, msg));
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

    pub fn find_npc_mut(&mut self, id: &str) -> Option<&mut NpcInstance> {
        self.npcs.iter_mut().find(|n| n.id == id)
    }

    pub fn find_npc(&self, id: &str) -> Option<&NpcInstance> {
        self.npcs.iter().find(|n| n.id == id)
    }

    /// Reset an owned actor before a debug-only combat fixture assigns its new
    /// target. This removes any previous follow/combat route so fixture
    /// geometry is independent of the pet's position before the command.
    pub(crate) fn reset_debug_owned_actor_position(&mut self, id: &str, x: u16, y: u16) -> bool {
        let Some(index) = self.npcs.iter().position(|npc| {
            npc.id == id
                && !npc.owner_name.is_empty()
                && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
        }) else {
            return false;
        };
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
        let Some(index) = self.npcs.iter().position(|npc| npc.id == id) else {
            return false;
        };
        let removed = self.npcs.remove(index);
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
                    let removed = self.npcs.remove(index);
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
        let pet = self.npcs.iter().find(|entity| {
            entity.owner_name == owner_name
                && entity.entity_kind == EntityKind::Pet
                && entity.state == EntityState::Stand
                && entity.hp > 0
                && entity.hp < entity.template.life_max
        })?;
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
        let Some(pet) = self.npcs.iter_mut().find(|entity| {
            entity.owner_name == owner_name
                && entity.entity_kind == EntityKind::Pet
                && entity.hp > 0
                && entity.hp == before
        }) else {
            return false;
        };
        pet.hp = after.clamp(0, pet.template.life_max.max(0));
        let view = npc_view(pet);
        self.broadcast(S2cMsg::NpcChanged { npc: view });
        true
    }

    pub(crate) fn recover_standing_owned_entities(&mut self, owner_name: &str) -> Vec<NpcView> {
        let mut changed = Vec::new();
        for entity in &mut self.npcs {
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
        if player.location.map == map_name && !player.actor.dead && !player.motion.move_running {
            occupancy.mark(player.location.x, player.location.y);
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
        gender: player.profile.gender,
        partner: player.relations.partner.clone(),
        master: player.relations.master.clone(),
        prentice: player.relations.prentice.clone(),
        map: player.location.map.clone(),
        x: player.location.x,
        y: player.location.y,
        level: player.progress.level,
        dead: player.actor.dead,
        favor: player.relations.favor,
        asc_class: player.profile.asc_class,
        fame: player.standing.fame,
        honor: player.standing.honor,
        on_sale: player.vending.on_sale,
        punished: crate::source_flags::active(player, crate::source_flags::PUNISH),
        teammate_query: SourceTeammateQuerySnapshot {
            flower: player.profile.flower.clone(),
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
                .quests
                .task_vars
                .iter()
                .map(|(name, value)| (name.clone(), *value))
                .collect(),
            task_logs: player.quests.task_state.source_logs.clone(),
            kill_counts: player.quests.task_state.source_kill_counts.clone(),
            friend_favors: player
                .quests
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
                .quests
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
    pub combat_reward_rx: mpsc::UnboundedReceiver<CombatSessionEvent>,
    pub remote_recall_rx: mpsc::UnboundedReceiver<RemoteRecallSessionEvent>,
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
    pub pending_trade_invites: HashMap<String, String>,
    pub direct_trades: HashMap<String, crate::direct_trade::DirectTradeSession>,
    pub direct_trade_by_player: HashMap<String, String>,
    /// Process-local server-owned assistant execution state. Durable user
    /// configuration remains in `PlayerState::assistant_profile` and is
    /// snapshotted independently through the storage layer.
    pub(crate) assistant_runtimes: HashMap<String, crate::assistant::Runtime>,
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
    pub task_dialogues: HashMap<String, crate::task_ir::TaskDialogueSession>,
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
            pending_trade_invites: HashMap::new(),
            direct_trades: HashMap::new(),
            direct_trade_by_player: HashMap::new(),
            assistant_runtimes: HashMap::new(),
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
            task_dialogues: HashMap::new(),
            client_script_variables: HashMap::new(),
            guilds: GuildRegistry::new(),
            guild_revision: 0,
            snapshot_sink: None,
            storage_writer: engine_persist::writer::Writer::start("xlqy-storage")
                .expect("start the storage writer thread"),
            key_holders: HashMap::new(),
            storage_revisions: HashMap::new(),
            map_events_delivered: 0,
            session_views: HashMap::new(),
            reward_claims: Default::default(),
            reward_ledger_recent: Default::default(),
            event_overrides: HashMap::new(),
            next_gm_grant: 0,
            ambassador_dialogues: HashMap::new(),
            next_ambassador_interaction: 0,
            afk: Default::default(),
            movement_timer_epoch: Instant::now(),
        }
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
        let guild_name = player.relations.guild_name.clone();
        let member_exists = self
            .guilds
            .guilds
            .get(&guild_name)
            .is_some_and(|guild| guild.members.contains_key(&player.name));
        if !member_exists {
            return;
        }
        let client = if online {
            player.conn.online_client.presented()
        } else {
            xlqy3_shared::models::ClientKind::Unspecified
        };
        let changed = self.guilds.set_member_presence(
            &player.relations.guild_name,
            &player.name,
            player.progress.level,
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
            sink.snapshot_player(account.to_string(), revision_hint, &persisted);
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

        if channel == WORLD && actor.progress.level < 20 {
            return SourceChatRoute::Unavailable(xlqy3_shared::tr!("20级以下不能使用公聊频道"));
        }
        if channel == MAP && actor.progress.level < 10 {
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
                        .is_some_and(|player| player.location.map == actor.location.map)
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
                        player.location.map == actor.location.map
                            && player.location.x.abs_diff(actor.location.x)
                                < SOURCE_PLAYER_BROADCAST_WIDTH
                            && player.location.y.abs_diff(actor.location.y)
                                < SOURCE_PLAYER_BROADCAST_HEIGHT
                    })
                })
                .cloned()
                .collect::<Vec<_>>(),
            TEAM => {
                let Some(party) = self.parties.find_by_member(&actor.name) else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("您还没有组队"));
                };
                party
                    .members
                    .iter()
                    .map(|member| member.name.clone())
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
                    .relations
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
            .entry(player.location.map.clone())
            .or_default()
            .push(new_name.to_string());
        self.source_player_maps
            .insert(new_name.to_string(), player.location.map.clone());

        self.mailboxes.rekey(old_name, new_name);
        rekey_name_entry(&mut self.assistant_runtimes, old_name, new_name);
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
        rekey_name_entry(&mut self.task_dialogues, old_name, new_name);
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
        for map in self.maps.values_mut() {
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
        self.publish_friend_status(old_name);
        self.publish_friend_status(new_name);

        if let Some(map) = self.maps.get(&player.location.map) {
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
                    .map(|player| (name.clone(), player.location.map.clone()))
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
            if player.location.map != map_id {
                bail!(
                    "map player '{name}' changed from '{}' to '{}'",
                    map_id,
                    player.location.map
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
            if !player
                .relations
                .friends
                .iter()
                .any(|friend| friend == changed_name)
            {
                continue;
            }
            let friends = player
                .relations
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
                        map: target.map_or_else(String::new, |target| target.location.map.clone()),
                        online_client: target
                            .map(|target| target.conn.online_client.presented())
                            .unwrap_or_default(),
                        favor: player
                            .quests
                            .task_state
                            .source_values
                            .get("好友列表")
                            .and_then(|values| values.get(name))
                            .copied()
                            .unwrap_or(0),
                        other_favor: player
                            .quests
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
            let online_time_secs = self.online[&name].clocks.online_time_secs;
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
                    map: player.location.map.clone(),
                    x: player.location.x,
                    y: player.location.y,
                    direction: player.location.move_direction,
                    basic_attack_target: source_combat_object(player),
                    life: player.pools.life,
                    life_max,
                    dead: player.actor.dead,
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
                map.npcs.push(NpcInstance {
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
            map.npcs.push(npc);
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
        map.npcs.retain(|npc| npc.spawn_id != spawn_id);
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
        map.npcs.push(npc);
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
        self.try_data_mut()
            .ok_or_else(|| {
                anyhow::anyhow!("game data is shared; cannot install a debug dialogue alias")
            })?
            .task_ir
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?
            .install_debug_client_script_alias(&source_script_id, &alias_script_id)?;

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
        map.npcs.push(npc);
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
            map.npcs.push(npc);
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
        map.npcs.retain(|npc| !removed_ids.contains(&npc.id));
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
            map.npcs.push(npc);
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
        for (map_id, map) in &mut self.maps {
            if let Some(index) = map.npcs.iter().position(|npc| {
                npc.entity_kind == EntityKind::Summon && npc.owner_name == owner_name
            }) {
                return Some((map_id.clone(), map.npcs.remove(index)));
            }
        }
        None
    }

    fn take_owned_pet(&mut self, owner_name: &str) -> Option<(String, NpcInstance)> {
        for (map_id, map) in &mut self.maps {
            if let Some(index) = map
                .npcs
                .iter()
                .position(|npc| npc.entity_kind == EntityKind::Pet && npc.owner_name == owner_name)
            {
                return Some((map_id.clone(), map.npcs.remove(index)));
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
            let template = NpcTemplate {
                template_id: format!("pet-template/{}/{}", definition.id, item.source_instance_id),
                npc_list_backed: false,
                entity_kind: EntityKind::Pet,
                chr_file: visual.chr_file.clone(),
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
            .is_some_and(|(map_id, _)| same_instance && map_id == &player.location.map);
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
                player.location.x.saturating_sub(64),
                player.location.y.saturating_sub(32),
                player.location.move_direction,
                EntityState::Stand,
                String::new(),
            )
        };
        if let Some((old_map, old_pet)) = old {
            if !same_instance || old_map != player.location.map {
                if let Some(map) = self.maps.get(&old_map) {
                    map.broadcast(S2cMsg::NpcDespawned { id: old_pet.id });
                }
            }
        }
        let Some(map) = self.maps.get_mut(&player.location.map) else {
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
        map.npcs.push(pet);
        map.broadcast(if same_map_instance {
            S2cMsg::NpcChanged { npc: view }
        } else {
            S2cMsg::NpcSpawned { npc: view }
        });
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
        let Some(summon) = self.maps.get_mut(map_id).and_then(|map| {
            map.npcs
                .iter_mut()
                .find(|npc| npc.entity_kind == EntityKind::Summon && npc.owner_name == owner_name)
        }) else {
            return false;
        };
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
        let destination_map = owner.location.map.clone();
        let (x, y, direction) = if destination_map == intent.map_id {
            (intent.x, intent.y, intent.direction)
        } else {
            // A future script may summon and then travel in one transaction.
            // The source slot follows its owner; do not publish an orphan on
            // the already-left invocation map.
            (
                owner.location.x.saturating_sub(32),
                owner.location.y.saturating_sub(16),
                owner.location.move_direction,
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
        summon.owner_name = intent.owner_name;
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.npcs.push(summon);
        map.broadcast(event);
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
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.npcs.push(summon);
        map.broadcast(event);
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
                                .map(|player| player.conn.online_client.presented())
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
                    map.npcs.retain(|npc| !deletable(npc));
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
                        map: player.location.map.clone(),
                        x: player.location.x,
                        y: player.location.y,
                        direction: player.location.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.pools.life,
                        life_max,
                        dead: player.actor.dead,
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
                        map: player.location.map.clone(),
                        x: player.location.x,
                        y: player.location.y,
                        direction: player.location.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.pools.life,
                        life_max,
                        dead: player.actor.dead,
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
                        map: player.location.map.clone(),
                        x: player.location.x,
                        y: player.location.y,
                        direction: player.location.move_direction,
                        basic_attack_target: source_combat_object(player),
                        life: player.pools.life,
                        life_max,
                        dead: player.actor.dead,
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
            map.npcs.retain(|npc| !npc.owner_name.is_empty());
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
                map.npcs.push(npc);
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
            .map(|target| (target.location.x, target.location.y))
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
            .find(|target| {
                target.location.map == player_map && player_entity_id(&target.name) == runtime_id
            })
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if target.actor.dead || target.pools.life <= 0 {
            return Err(EntityTargetError::InvalidState);
        }
        if target.location.x.abs_diff(player_x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.location.y.abs_diff(player_y) > SOURCE_ENTITY_ACTION_RANGE_Y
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
            .find(|target| {
                target.location.map == player_map && player_entity_id(&target.name) == runtime_id
            })
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if !allow_dead && (target.actor.dead || target.pools.life <= 0) {
            return Err(EntityTargetError::InvalidState);
        }
        if allow_dead && !target.actor.dead {
            return Err(EntityTargetError::InvalidState);
        }
        if !crate::skills::source_magic_target_in_range(
            player_x,
            player_y,
            target.location.x,
            target.location.y,
        ) {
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
            .get(&attacker.location.map)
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
            .filter(|owner| owner.location.map == attacker.location.map)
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
        if target.x.abs_diff(attacker.location.x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.y.abs_diff(attacker.location.y) > SOURCE_ENTITY_ACTION_RANGE_Y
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
            &attacker.location.map,
            attacker.location.x,
            attacker.location.y,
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
            (Some(first_party), Some(second_party)) => first_party.id == second_party.id,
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
                    && player.location.map == map_id
                    && (view.introduces(player.location.x, player.location.y)
                        || party.is_some_and(|party| party.contains(&player.name)))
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
        for member in &party.members {
            if member.name == actor.name
                || !self
                    .online
                    .get(&member.name)
                    .is_some_and(|peer| peer.location.map == actor.location.map)
            {
                continue;
            }
            self.mailboxes.messages.post(&member.name, event.clone());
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
        for member in &party.members {
            let Some(peer) = self.online.get(&member.name) else {
                continue;
            };
            if peer.name == actor.name || peer.location.map != actor.location.map {
                continue;
            }
            // Each side's near list already holds the other when it is in
            // that side's own (camera-clamped) view; views are asymmetric
            // at map edges, so decide each direction separately.
            if !self
                .client_view(&actor.location.map, actor.location.x, actor.location.y)
                .introduces(peer.location.x, peer.location.y)
            {
                introductions.push(S2cMsg::NpcSpawned {
                    npc: player_view(peer, &self.data),
                });
            }
            if self
                .client_view(&peer.location.map, peer.location.x, peer.location.y)
                .introduces(actor.location.x, actor.location.y)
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
        for member in &party.members {
            let Some(peer) = self.online.get(&member.name) else {
                continue;
            };
            if peer.name == actor.name
                || peer.location.map != actor.location.map
                || self
                    .client_view(&peer.location.map, peer.location.x, peer.location.y)
                    .introduces(actor.location.x, actor.location.y)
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
        let broadcast = MAP_EVENTS_BROADCAST.load(std::sync::atomic::Ordering::Relaxed);
        if broadcast == self.map_events_delivered {
            return;
        }
        self.map_events_delivered = broadcast;
        let mut on_map: HashMap<&str, Vec<&str>> = HashMap::new();
        for player in self.online.values() {
            if self.mailboxes.map_events.is_open(&player.name) {
                on_map
                    .entry(player.location.map.as_str())
                    .or_default()
                    .push(player.name.as_str());
            }
        }
        for (map_id, map) in &self.maps {
            let events = std::mem::take(
                &mut *map
                    .undelivered
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let Some(recipients) = on_map.get(map_id.as_str()) else {
                continue;
            };
            for (seq, event) in events {
                for name in recipients {
                    self.mailboxes.map_events.post(
                        name,
                        MapEventDelivery {
                            map_id: map_id.clone(),
                            seq,
                            event: event.clone(),
                        },
                    );
                }
            }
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
            player.profile.profession as u8, player.profile.gender as u8,
        ),
        spawn_id: format!("player/{}", player.name),
        entity_kind: EntityKind::Player,
        chr_file: String::new(),
        direction: player.location.move_direction,
        state: if player.actor.dead {
            EntityState::Dead
        } else if mounted {
            EntityState::MountedStand
        } else if player.actor.entity_state == EntityState::Sit {
            EntityState::Sit
        } else if player.actor.entity_state == EntityState::Magic {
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
        home_x: player.location.x,
        home_y: player.location.y,
        name: player.name.clone(),
        x: player.location.x,
        y: player.location.y,
        level: player.progress.level,
        hp: player.pools.life,
        hp_max: stats.life_max,
        element: WuXing::None,
        profession: player.profile.profession as u8,
        gender: player.profile.gender as u8,
        asc_class: player.profile.asc_class,
        menpai: player.profile.menpai.clone(),
        guild_name: player.relations.guild_name.clone(),
        guild_title: player.conn.guild_title.clone(),
        pk: player.standing.pk,
        honor: player.standing.honor,
        mounted,
        mount_id: player.derived.mount_id,
        speed: crate::movement::authoritative_speed(player),
        flying: false,
        owner_name: String::new(),
        on_sale: player.vending.on_sale,
        sale_ad: player.vending.sale_ad.clone(),
        cloth_appearance: player.profile.cloth_appearance,
        weapon_appearance: player.profile.weapon_appearance,
        cloth_class: player.derived.cloth_class,
        weapon_class: player.derived.weapon_class,
        // Source NM_SPC_CHANGE: observers switch to the mounted composite
        // (and its rider label offsets) live, as a full snapshot would.
        mount_appearance: mounted
            .then(|| {
                mounts?.descriptor(
                    player.profile.profession,
                    player.profile.gender,
                    player.derived.mount_id,
                    player.profile.cloth_appearance,
                    player.profile.weapon_appearance,
                )
            })
            .flatten(),
        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
            || crate::source_flags::active(player, crate::source_flags::HIDE),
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

/// Read fixed `.npc` placements and deterministic `MapList.txt` population
/// slots, then populate authoritative state for every source map.
///
/// Call this once at startup after `load_npc_templates`.
pub fn load_and_spawn_all_maps(world: &mut World, data_dir: &Path) -> Result<()> {
    let catalogue = SourceMapNpcCatalogue::load(data_dir)?;
    let map_names = catalogue
        .map_names()
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let mut rng = rand::thread_rng();
    for map_name in map_names {
        let instances = catalogue.instantiate_map(
            &map_name,
            &world.data.npc_templates,
            &world.data.passability,
            false,
            &mut rng,
        )?;
        world
            .maps
            .entry(map_name.clone())
            .or_insert_with(|| MapInstance::new(map_name))
            .npcs
            .extend(instances);
    }

    let map_count = world
        .maps
        .values()
        .filter(|map| !map.npcs.is_empty())
        .count();
    let fixed_count = catalogue.fixed_count();
    let population_count = catalogue.population_count();
    let quest_target_count = catalogue.quest_target_count();
    tracing::info!(
        "Spawned {} authoritative entities across {} maps ({} fixed, {} MapList, {} quest-target overlay)",
        fixed_count + population_count + quest_target_count,
        map_count,
        fixed_count,
        population_count,
        quest_target_count
    );

    for map in world.maps.values_mut() {
        map.pk_mode = world.data.source_portals.pk_mode(&map.name);
    }
    if world.data.source_portals.map_count() > 0
        && world.data.source_portals.map_count() != world.maps.len()
    {
        bail!(
            "source map-rule catalogue has {} maps but authoritative world spawned {}",
            world.data.source_portals.map_count(),
            world.maps.len()
        );
    }
    world.data_mut().source_map_npcs = catalogue;
    Ok(())
}

#[cfg(test)]
mod tests {
    mod blocked_origin;
    mod debug_combat_showcase;
    mod debug_preview_position;
    mod debug_resource_showcase;
    mod hangzhou_relocation;
    mod hangzhou_talk_approach;
    mod npc_motion;
    mod npc_wander;
    mod owned_selection;
    mod path_occupancy;
    mod pickup_showcase;
    mod pickup_unreachable;
    use super::*;
    use chrono::TimeZone;
    use rand::SeedableRng;
    use xlqy3_shared::models::TeamMember;
    use xlqy3_shared::wu_xing::WuXing;

    fn template(name: &str) -> NpcTemplate {
        NpcTemplate {
            template_id: template_id_for_name(name),
            npc_list_backed: false,
            entity_kind: EntityKind::Enemy,
            chr_file: "/char/test.chr".to_string(),
            death_script: String::new(),
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            source_type: 0,
            source_class: 0,
            source_wu_xing: 0,
            fixed_position: false,
            name: name.to_string(),
            level: 3,
            life_max: 100,
            accuracy: 10,
            dodge: 10,
            phys_atk: 10,
            phys_def: 5,
            magic_atk: 0,
            magic_def: 0,
            fire_atk: 0,
            fire_def: 0,
            lightning_atk: 0,
            lightning_def: 0,
            ice_atk: 0,
            ice_def: 0,
            poison_atk: 0,
            poison_def: 0,
            element: WuXing::None,
            speed: 2,
            flying: false,
            attack_interval_secs: 2,
            magic_count: 0,
            magic_level: 0,
            magic_interval_secs: 2,
            magic_files: Vec::new(),
            behavior: 1,
            source_respawn_secs: 30,
            respawn_secs: 30,
            min_drop_count: 1,
            max_drop_count: 1,
            immune_slow: false,
            immune_fixup: false,
            immune_faint: false,
            exp_reward: 10,
            drop_table: String::new(),
        }
    }

    fn instance(name: &str, spawn_id: &str) -> NpcInstance {
        NpcInstance {
            id: runtime_entity_id(spawn_id),
            spawn_id: spawn_id.to_string(),
            entity_kind: EntityKind::Enemy,
            chr_file: "/char/test.chr".to_string(),
            direction: 3,
            state: EntityState::Stand,
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            anchor_x: 160,
            anchor_y: 180,
            has_anchor: true,
            home_x: 10,
            home_y: 20,
            provenance: NpcSpawnProvenance::default(),
            template: Arc::new(template(name)),
            element: WuXing::None,
            hp: 100,
            x: 10,
            y: 20,
            relive_timer: 0,
            temporary_lifetime_secs: 0,
            ai_timer: 0,
            death_effect_cleanup_pending: false,
            kill_settlement_pending: false,
            effects: Default::default(),
            target_player: String::new(),
            owner_name: String::new(),
            target_kind: NpcTargetKind::Player,
            owned_target_id: String::new(),
            active_ai: false,
            contributions: Vec::new(),
        }
    }

    #[test]
    fn placement_only_npcs_keep_the_source_talk_action() {
        // Arrange: LoadMapNpc never reads 行为 from .npc files
        // (GameMain.cpp:2673-2674), so NPCs absent from NpcList.txt stay
        // ACT_TALK (杭州城 大壮, the 迷宫小妖 maze guides, 仙霞岭 妖狐).
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let templates = load_npc_templates(&data_dir).expect("load templates");

        // Assert
        let placement_only = templates
            .values()
            .filter(|template| !template.npc_list_backed)
            .collect::<Vec<_>>();
        assert!(placement_only.len() > 900);
        for template in placement_only {
            assert_eq!(
                (
                    template.entity_kind,
                    template.interaction,
                    template.source_action
                ),
                (EntityKind::FriendlyNpc, EntityInteraction::Talk, 0),
                "{}",
                template.template_id
            );
        }
    }

    #[test]
    fn repeated_runtime_slots_share_one_source_template_allocation() {
        // Arrange
        let source = template("共享模板怪");
        let template_id = source.template_id.clone();
        let mut world = World::new(
            HashMap::from([(template_id.clone(), source)]),
            crate::skills::SkillCatalogue::default(),
            PassabilityMap::new(),
            MountCatalogue::default(),
        );

        // Act
        world.spawn_map("内存回归图", &[(template_id, 2, 64, 64)]);

        // Assert
        let slots = &world.maps["内存回归图"].npcs;
        assert_eq!(slots.len(), 2);
        assert!(Arc::ptr_eq(&slots[0].template, &slots[1].template));
        assert_eq!(Arc::strong_count(&slots[0].template), 3);
    }

    #[test]
    fn replacing_debug_actor_retires_companion_target_before_id_reuse() {
        // Arrange
        let target_id = runtime_entity_id("npc-spawn/debug-preview/actor");
        let mut map = MapInstance::new("调试目标图".into());
        let mut pet = instance("雪刃虎", "pet/测试者");
        pet.entity_kind = EntityKind::Pet;
        pet.owner_name = "测试者".into();
        pet.state = EntityState::Attack;
        pet.owned_target_id.clone_from(&target_id);
        map.npcs.push(pet);

        // Act
        map.retire_debug_actor_target(&target_id);

        // Assert
        assert!(map.npcs[0].owned_target_id.is_empty());
        assert_eq!(map.npcs[0].state, EntityState::Stand);
    }

    fn validation_world() -> World {
        let mounts =
            MountCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
                .expect("source mounts");
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            mounts,
        )
    }

    fn connected_chat_player(
        world: &mut World,
        name: &str,
        map: &str,
        x: u16,
        y: u16,
    ) -> PlayerState {
        let mut player = PlayerState {
            name: name.to_string(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map.to_string(),
                x: x,
                y: y,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 20,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.pools.life = 100;
        player.derived.life_max = 100;
        world.online.insert(name.to_string(), player.clone());
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        world.mailboxes.messages.attach(name.to_string(), sender);
        player
    }

    /// `GameMain.cpp:10072` reads the guild member row's 称号 into `Spc->m_Title`
    /// and `SetSpcTitle` (`GameMain.cpp:10203`) broadcasts it to the map, where
    /// `KmMpc::DrawMenpai` paints `帮派名[称号]` above the actor.
    ///
    /// The original keeps the guild name in a field *named* `m_Menpai`
    /// (`GameMain.cpp:3513` uses it as the guild-list key). We deliberately split
    /// 门派 from 帮派, so the actor label must carry the guild fields — reusing
    /// `NpcView.menpai` would publish the sect name instead.
    #[test]
    fn player_view_publishes_the_guild_name_and_title_separately_from_the_sect() {
        // Arrange
        let mut player = PlayerState {
            name: "帮众甲".into(),
            profile: xlqy3_shared::models::PlayerProfile {
                menpai: "儒家".into(),
                ..Default::default()
            },
            relations: xlqy3_shared::models::PlayerRelations {
                guild_name: "临安盟".into(),
                ..Default::default()
            },
            conn: xlqy3_shared::models::ConnectionState {
                guild_title: "护法".into(),
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.derived.life_max = 100;
        let catalogue = crate::skills::SkillCatalogue::default();

        // Act
        let view = player_view_with(&player, &catalogue, None);

        // Assert
        assert_eq!(view.guild_name, "临安盟");
        assert_eq!(view.guild_title, "护法");
        assert_eq!(view.menpai, "儒家", "门派 must not be overwritten by 帮派");
    }

    /// `KmMpc::DrawMenpai` returns before painting when `m_Menpai[0] == 0`, so a
    /// player with no guild publishes no label at all — an empty title alone
    /// still renders as `帮派名[]` for a guilded player.
    #[test]
    fn a_player_without_a_guild_publishes_no_label_fields() {
        // Arrange
        let mut player = PlayerState {
            name: "散人".into(),
            profile: xlqy3_shared::models::PlayerProfile {
                menpai: "道家".into(),
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.derived.life_max = 100;
        let catalogue = crate::skills::SkillCatalogue::default();

        // Act
        let view = player_view_with(&player, &catalogue, None);

        // Assert
        assert!(view.guild_name.is_empty());
        assert!(view.guild_title.is_empty());
    }

    fn chat_recipients(route: SourceChatRoute) -> Vec<String> {
        match route {
            SourceChatRoute::Recipients(recipients) => recipients,
            SourceChatRoute::Unavailable(reason) => {
                panic!("expected source chat recipients, got {reason}")
            }
        }
    }

    #[test]
    fn source_chat_route_matches_world_map_near_team_guild_and_private_topology() {
        let mut world = validation_world();
        let mut actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);
        let near = connected_chat_player(&mut world, "近处", "杭州城", 2_279, 1_959);
        connected_chat_player(&mut world, "横边界", "杭州城", 2_280, 1_000);
        connected_chat_player(&mut world, "纵边界", "杭州城", 1_000, 1_960);
        let mut remote = connected_chat_player(&mut world, "异地图", "洛阳城", 1_000, 1_000);

        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 0, "")),
            vec!["异地图", "横边界", "纵边界", "近处"],
        );
        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 1, "")),
            vec!["横边界", "纵边界", "近处"],
        );
        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 2, "")),
            vec!["近处"],
        );

        world.parties.create(&actor).expect("create source party");
        world
            .parties
            .accept_invite(&actor.name, &near)
            .expect("join source party");
        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 3, "")),
            vec!["近处"],
        );

        actor.standing.fame = 30;
        actor.wallet.gold = 100;
        world
            .guilds
            .create("青云会", &mut actor)
            .expect("create source guild");
        // Arrange the source join prerequisite through the normal donation API;
        // a fresh guild has no treasury, so join cannot establish chat topology.
        world
            .guilds
            .donate(&mut actor, 100)
            .expect("fund source guild recruitment");
        world
            .guilds
            .join("青云会", &mut remote)
            .expect("join source guild");
        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 4, "")),
            vec!["异地图"],
        );
        assert_eq!(
            chat_recipients(world.source_chat_route(&actor, 5, "异地图")),
            vec!["异地图"],
        );
        assert!(chat_recipients(world.source_chat_route(&actor, 5, &actor.name)).is_empty());
    }

    #[test]
    fn source_chat_route_rejects_unavailable_and_invalid_channels_with_source_feedback() {
        let mut world = validation_world();
        let mut actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);

        actor.progress.level = 19;
        assert_eq!(
            world.source_chat_route(&actor, 0, ""),
            SourceChatRoute::Unavailable("20级以下不能使用公聊频道"),
        );
        actor.progress.level = 9;
        assert_eq!(
            world.source_chat_route(&actor, 1, ""),
            SourceChatRoute::Unavailable("10级以下不能使用区域频道"),
        );
        actor.progress.level = 20;
        assert_eq!(
            world.source_chat_route(&actor, 3, ""),
            SourceChatRoute::Unavailable("您还没有组队"),
        );
        assert_eq!(
            world.source_chat_route(&actor, 4, ""),
            SourceChatRoute::Unavailable("您还没有帮派"),
        );
        assert_eq!(
            world.source_chat_route(&actor, 5, ""),
            SourceChatRoute::Unavailable("没有私聊对象"),
        );
        assert_eq!(
            world.source_chat_route(&actor, 5, "离线者"),
            SourceChatRoute::Unavailable("私聊对象不在线"),
        );
        assert_eq!(
            world.source_chat_route(&actor, 6, ""),
            SourceChatRoute::Unavailable("聊天频道无效"),
        );

        let (command_tx, _command_rx) = tokio::sync::mpsc::unbounded_channel();
        world.owners.parked.insert(
            "托管者".into(),
            engine_session::online::Parked {
                account: "managed-account".into(),
                state: ManagedCharacterHandle {
                    actor_token: "managed-token".into(),
                    claim_token: None,
                    command_tx,
                    detached_until: None,
                },
            },
        );
        assert_eq!(
            world.source_chat_route(&actor, 5, "托管者"),
            SourceChatRoute::Unavailable("私聊对象在离线托管"),
        );
    }

    #[test]
    fn source_chat_route_excludes_recipients_who_blocked_the_sender() {
        // Arrange
        let mut world = validation_world();
        let actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);
        connected_chat_player(&mut world, "接收者", "杭州城", 1_010, 1_010);
        world
            .online
            .get_mut("接收者")
            .expect("connected recipient")
            .relations
            .blocked
            .push(actor.name.clone());

        // Act
        let world_chat = chat_recipients(world.source_chat_route(&actor, 0, ""));
        let private_chat = chat_recipients(world.source_chat_route(&actor, 5, "接收者"));

        // Assert
        assert!(world_chat.is_empty());
        assert!(private_chat.is_empty());
    }

    #[test]
    fn friend_status_publication_tracks_online_map_and_disconnect() {
        let mut world = validation_world();
        let mut observer = PlayerState::default();
        observer.name = "好友观察者".into();
        observer.location.map = "测试地图".into();
        observer.relations.friends = vec!["状态目标".into()];
        let mut target = PlayerState::default();
        target.name = "状态目标".into();
        target.location.map = "杭州城".into();
        world.online.insert(observer.name.clone(), observer.clone());
        world.online.insert(target.name.clone(), target.clone());
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(observer.name.clone(), sender);
        let (target_sender, _target_receiver) = tokio::sync::mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(target.name.clone(), target_sender);

        assert_eq!(world.publish_friend_status(&target.name), 1);
        let S2cMsg::FriendList { friends } = receiver.try_recv().expect("online friend refresh")
        else {
            panic!("friend presence must use the typed private-session channel");
        };
        assert!(friends.iter().any(|friend| {
            friend.name == target.name && friend.online && friend.map == "杭州城"
        }));

        world.online.get_mut(&target.name).unwrap().location.map = "洛阳城".into();
        assert_eq!(world.publish_friend_status(&target.name), 1);
        let S2cMsg::FriendList { friends } = receiver.try_recv().expect("friend map refresh")
        else {
            panic!("friend presence must use the typed private-session channel");
        };
        assert!(friends.iter().any(|friend| {
            friend.name == target.name && friend.online && friend.map == "洛阳城"
        }));

        // The durable/in-memory player copy intentionally survives a dropped
        // connection. Only the accepted-session map defines online presence.
        world.mailboxes.messages.close(&target.name);
        assert_eq!(world.publish_friend_status(&target.name), 1);
        let S2cMsg::FriendList { friends } = receiver.try_recv().expect("offline friend refresh")
        else {
            panic!("friend presence must use the typed private-session channel");
        };
        assert!(friends.iter().any(|friend| {
            friend.name == target.name && !friend.online && friend.map.is_empty()
        }));
    }

    #[test]
    fn friend_status_projects_the_client_the_friend_is_online_with() {
        // Arrange
        let mut world = validation_world();
        let mut observer = PlayerState::default();
        observer.name = "好友观察者".into();
        observer.relations.friends = vec!["网页好友".into()];
        let mut target = PlayerState::default();
        target.name = "网页好友".into();
        target.conn.online_client = xlqy3_shared::models::ClientKind::Web;
        world.online.insert(observer.name.clone(), observer.clone());
        world.online.insert(target.name.clone(), target.clone());
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(observer.name.clone(), sender);
        let (target_sender, _target_receiver) = tokio::sync::mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(target.name.clone(), target_sender);

        // Act
        world.publish_friend_status(&target.name);

        // Assert
        let S2cMsg::FriendList { friends } = receiver.try_recv().expect("friend refresh") else {
            panic!("friend presence must use the typed private-session channel");
        };
        let friend = friends
            .iter()
            .find(|friend| friend.name == target.name)
            .unwrap();
        assert_eq!(friend.online_client, xlqy3_shared::models::ClientKind::Web);
        assert_eq!(friend.online_client.presence_label(), "网页端在线");
    }

    #[test]
    fn committed_player_rename_rekeys_every_process_identity_projection() {
        let mut world = validation_world();
        let mut actor = PlayerState {
            name: "旧名".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            standing: xlqy3_shared::models::PlayerStanding {
                fame: 30,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world
            .guilds
            .create("测试帮", &mut actor)
            .expect("actor guild");
        world.parties.create(&actor).expect("actor party");

        let mut npc = instance("身份引用怪", "npc-spawn/identity-reference");
        npc.owner_name = actor.name.clone();
        npc.target_player = actor.name.clone();
        npc.contributions
            .push(xlqy3_shared::models::NpcContribution {
                player_name: actor.name.clone(),
                damage: 9,
            });
        let mut map = MapInstance::new(actor.location.map.clone());
        map.npcs.push(npc);
        map.floor_items.push(FloorItem {
            id: "floor/identity".into(),
            item: ItemSlot {
                name: "铜钱".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
            x: actor.location.x,
            y: actor.location.y,
            owner: actor.name.clone(),
            protect_ticks: 30,
            life_ticks: 60,
        });
        let mut map_events = map.events.subscribe();
        world.maps.insert(actor.location.map.clone(), map);
        world.online.insert(actor.name.clone(), actor.clone());

        let connection_id = world.register_source_connection();
        assert!(world.associate_source_connection(&connection_id, &actor.name));
        world.register_npc_detection_player(&actor.name, 17);
        world.owners.linked.insert(
            actor.name.clone(),
            engine_session::online::Linked {
                account: "actor-account".into(),
                token: "actor-token".into(),
                link: ActiveCharacterSession {
                    screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                    dialogue_selection: 3,
                    takeover: Default::default(),
                    locale: Default::default(),
                },
            },
        );
        world
            .client_script_variables
            .insert(actor.name.clone(), HashMap::from([("临时变量".into(), 4)]));
        let (managed_tx, _managed_rx) = mpsc::unbounded_channel();
        world.owners.parked.insert(
            actor.name.clone(),
            engine_session::online::Parked {
                account: "actor-account".into(),
                state: ManagedCharacterHandle {
                    actor_token: "managed-token".into(),
                    claim_token: None,
                    command_tx: managed_tx,
                    detached_until: None,
                },
            },
        );

        let (npc_hit_tx, npc_hit_rx) = mpsc::unbounded_channel();
        world
            .mailboxes
            .npc_hits
            .attach(actor.name.clone(), npc_hit_tx);
        world
            .mailboxes
            .npc_hits
            .leave_receiver(actor.name.clone(), npc_hit_rx);
        let (combat_tx, combat_rx) = mpsc::unbounded_channel();
        world.mailboxes.combat.attach(actor.name.clone(), combat_tx);
        world
            .mailboxes
            .combat
            .leave_receiver(actor.name.clone(), combat_rx);
        let (recall_tx, recall_rx) = mpsc::unbounded_channel();
        world
            .mailboxes
            .remote_recall
            .attach(actor.name.clone(), recall_tx);
        world
            .mailboxes
            .remote_recall
            .leave_receiver(actor.name.clone(), recall_rx);
        let (session_tx, mut session_rx) = mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(actor.name.clone(), session_tx);
        world.pending_npc_hits.push(PendingNpcHit {
            remaining_ticks: 1,
            hit: NpcAggroHit {
                map_id: actor.location.map.clone(),
                npc_id: "entity/npc/identity".into(),
                npc_name: "身份引用怪".into(),
                target_player: actor.name.clone(),
                target_kind: NpcTargetKind::Player,
                target_entity_id: player_entity_id(&actor.name),
                attack_kind: NpcAttackKind::Physical,
                ability: String::new(),
                target_origin_x: actor.location.x,
                target_origin_y: actor.location.y,
            },
        });

        let before = world.source_connection_snapshot();
        assert_eq!(before.players[0].name, "旧名");
        assert_eq!(before.map_players["测试地图"][0].name, "旧名");

        let old_entity_id = player_entity_id(&actor.name);
        actor.name = "新名".into();
        world.publish_player_identity_rename("旧名", "新名", &actor);

        let after = world.source_connection_snapshot();
        assert_eq!(after.players[0].name, "新名");
        assert_eq!(after.player_list.players[0].name, "新名");
        assert_eq!(after.map_players["测试地图"][0].name, "新名");
        assert_eq!(world.source_connection_players[&connection_id], "新名");
        assert_eq!(world.npc_detection_order, ["新名"]);
        assert!(world.npc_detection_ticks.contains_key("新名"));
        assert!(!world.npc_detection_ticks.contains_key("旧名"));
        assert!(world.owners.linked.contains_key("新名"));
        assert!(world.owners.parked.contains_key("新名"));
        assert_eq!(world.client_script_variables["新名"]["临时变量"], 4);
        for (has_old, has_new) in [
            (
                world.mailboxes.npc_hits.is_open("旧名"),
                world.mailboxes.npc_hits.is_open("新名"),
            ),
            (
                world.mailboxes.npc_hits.has_receiver("旧名"),
                world.mailboxes.npc_hits.has_receiver("新名"),
            ),
            (
                world.mailboxes.combat.is_open("旧名"),
                world.mailboxes.combat.is_open("新名"),
            ),
            (
                world.mailboxes.combat.has_receiver("旧名"),
                world.mailboxes.combat.has_receiver("新名"),
            ),
            (
                world.mailboxes.remote_recall.is_open("旧名"),
                world.mailboxes.remote_recall.is_open("新名"),
            ),
            (
                world.mailboxes.remote_recall.has_receiver("旧名"),
                world.mailboxes.remote_recall.has_receiver("新名"),
            ),
        ] {
            assert_eq!((has_old, has_new), (false, true));
        }
        assert_eq!(world.pending_npc_hits[0].hit.target_player, "新名");
        assert_eq!(
            world.pending_npc_hits[0].hit.target_entity_id,
            player_entity_id("新名"),
        );
        let map = &world.maps["测试地图"];
        assert_eq!(map.npcs[0].owner_name, "新名");
        assert_eq!(map.npcs[0].target_player, "新名");
        assert_eq!(map.npcs[0].contributions[0].player_name, "新名");
        assert_eq!(map.floor_items[0].owner, "新名");
        assert_eq!(world.guilds.guilds["测试帮"].master, "新名");
        assert!(world.guilds.guilds["测试帮"].members.contains_key("新名"));
        let party = world.parties.find_by_member("新名").expect("renamed party");
        assert_eq!(party.leader, "新名");
        assert_eq!(party.round_robin_owner, "新名");
        assert!(world.online.contains_key("新名"));
        assert!(!world.online.contains_key("旧名"));

        assert!(matches!(
            map_events.try_recv().expect("old identity despawn"),
            S2cMsg::NpcDespawned { id } if id == old_entity_id
        ));
        assert!(matches!(
            map_events.try_recv().expect("new identity spawn"),
            S2cMsg::NpcSpawned { npc } if npc.name == "新名"
                && npc.id == player_entity_id("新名")
        ));
        assert!(matches!(
            session_rx.try_recv().expect("private renamed party update"),
            S2cMsg::TeamUpdate {
                leader, members, ..
            }
                if leader == "新名" && members[0].name == "新名"
        ));
        assert!(
            map_events.try_recv().is_err(),
            "party rename must not leak a roster packet onto the map"
        );
    }

    #[test]
    fn marriage_proposals_rekey_and_clear_with_process_player_identity() {
        let mut world = validation_world();
        world
            .pending_marriage_proposals
            .insert("目标".into(), "求婚者".into());
        world
            .pending_marriage_proposals
            .insert("另一目标".into(), "目标".into());

        let mut player = PlayerState {
            name: "目标".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player.clone());
        world.publish_player_identity_rename("目标", "新目标", {
            player.name = "新目标".into();
            &player
        });

        assert_eq!(
            world.pending_marriage_proposals.get("新目标"),
            Some(&"求婚者".to_string())
        );
        assert_eq!(
            world.pending_marriage_proposals.get("另一目标"),
            Some(&"新目标".to_string())
        );
        world.clear_marriage_proposals_for("新目标");
        assert!(world.pending_marriage_proposals.is_empty());
    }

    fn selected_summon_intent(
        owner: &str,
        skill_path: &str,
        skill_level: i32,
        owner_level: u8,
        map: &str,
        x: u16,
        y: u16,
        direction: u8,
    ) -> crate::summons::SourceSummonIntent {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::summons::SourceSummonCatalogue::load(&data)
            .expect("selected summons")
            .resolve_intent(
                owner,
                owner_level,
                map,
                x,
                y,
                direction,
                skill_path,
                skill_level,
            )
            .expect("selected summon intent")
    }

    fn selected_summon_instance(owner: &str, x: u16, y: u16, direction: u8) -> NpcInstance {
        let intent = selected_summon_intent(
            owner,
            "\\Skill\\物品\\春灵幽梦.txt",
            5,
            55,
            "测试地图",
            x.saturating_add(32),
            y.saturating_add(16),
            direction,
        );
        let chr_file = intent.template.chr_file.clone();
        let mut summon = source_instance(
            intent.template,
            &format!("summon/{owner}"),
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
        summon.owner_name = owner.to_string();
        summon
    }

    #[test]
    fn source_summon_replaces_one_stable_transient_slot_and_is_late_join_visible() {
        let mut world = validation_world();
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        world.online.insert(
            "召唤者".into(),
            PlayerState {
                name: "召唤者".into(),
                progress: xlqy3_shared::models::PlayerProgress {
                    level: 82,
                    ..Default::default()
                },
                location: xlqy3_shared::models::PlayerLocation {
                    map: "测试地图".into(),
                    x: 1_000,
                    y: 1_000,
                    move_direction: 6,
                    ..Default::default()
                },
                ..PlayerState::default()
            },
        );
        let mut events = world.maps["测试地图"].observe();
        let winter = selected_summon_intent(
            "召唤者",
            "\\Skill\\物品\\冬灵霜华.txt",
            10,
            82,
            "测试地图",
            1_000,
            1_000,
            6,
        );
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(
            winter,
        )]);

        let first = match events.try_recv().expect("summon-new event") {
            S2cMsg::NpcSpawned { npc } => npc,
            other => panic!("unexpected summon event: {other:?}"),
        };
        assert_eq!(first.entity_kind, EntityKind::Summon);
        assert_eq!(first.name, "冬灵霜华");
        assert_eq!(first.owner_name, "召唤者");
        assert_eq!(first.level, 82);
        assert_eq!((first.hp, first.hp_max), (4_509, 4_509));
        assert_eq!((first.x, first.y, first.direction), (968, 984, 6));
        assert_eq!(first.chr_file, "/char/召唤/007.chr");
        assert_eq!(
            world.maps["测试地图"]
                .visible_npcs_in(&crate::world::ClientView::player_centred(1_000, 1_000)),
            vec![first.clone()],
        );

        let summer = selected_summon_intent(
            "召唤者",
            "\\Skill\\物品\\夏灵花雨.txt",
            3,
            82,
            "测试地图",
            1_000,
            1_000,
            2,
        );
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(
            summer,
        )]);
        let replacement = match events.try_recv().expect("replacement summon-new event") {
            S2cMsg::NpcSpawned { npc } => npc,
            other => panic!("unexpected replacement event: {other:?}"),
        };
        assert_eq!(replacement.id, first.id);
        assert_eq!(replacement.chr_file, "/char/召唤/008.chr");
        assert_eq!(replacement.name, "夏灵花雨");
        assert_eq!(replacement.owner_name, "召唤者");
        assert_eq!(world.maps["测试地图"].npcs.len(), 1);
        assert!(
            events.try_recv().is_err(),
            "same-map replacement has no despawn"
        );

        assert!(world.remove_owned_summon("召唤者"));
        assert!(world.maps["测试地图"].npcs.is_empty());
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id }) if id == first.id
        ));
        assert!(!world.remove_owned_summon("召唤者"));
    }

    #[test]
    fn owned_summon_has_no_expiry_and_skips_map_npc_heal_respawn_before_map_leave() {
        let mut world = validation_world();
        world
            .data_mut()
            .passability
            .insert_test_map("目的地图", 64, 64, vec![0; 64 * 64]);
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        world
            .maps
            .insert("目的地图".into(), MapInstance::new("目的地图".into()));
        world.online.insert(
            "召唤者".into(),
            PlayerState {
                name: "召唤者".into(),
                progress: xlqy3_shared::models::PlayerProgress {
                    level: 55,
                    ..Default::default()
                },
                location: xlqy3_shared::models::PlayerLocation {
                    map: "测试地图".into(),
                    x: 1_000,
                    y: 1_000,
                    ..Default::default()
                },
                ..PlayerState::default()
            },
        );
        let intent = selected_summon_intent(
            "召唤者",
            "\\Skill\\物品\\春灵幽梦.txt",
            5,
            55,
            "测试地图",
            1_000,
            1_000,
            0,
        );
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(
            intent,
        )]);
        {
            let summon = &mut world.maps.get_mut("测试地图").unwrap().npcs[0];
            assert_eq!(
                summon.temporary_lifetime_secs, 0,
                "source Summon does not initialize a lifetime field",
            );
            summon.hp = 1;
            summon.state = EntityState::Run;
            summon.relive_timer = 1;
        }
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let mut resets = Vec::new();
        // One hour of ordinary ten-second map lifecycle passes cannot expire,
        // heal, stand, or respawn the connection-owned slot.
        for _ in 0..360 {
            let map = world.maps.get_mut("测试地图").unwrap();
            resets.extend(map.process_source_npc_lifecycle(10, &world.data.passability, &mut rng));
            map.process_idle_npcs();
        }
        assert!(resets.is_empty());
        let summon = &world.maps["测试地图"].npcs[0];
        assert_eq!(
            (summon.hp, summon.state, summon.relive_timer),
            (1, EntityState::Run, 1)
        );

        let mut old_events = world.maps["测试地图"].observe();
        let mut new_events = world.maps["目的地图"].observe();
        world.transition_owned_summon("召唤者", "目的地图", 2_000, 1_600, 3);
        assert!(world.maps["测试地图"].npcs.is_empty());
        let moved = &world.maps["目的地图"].npcs[0];
        // Direction 3 uses (-64,+23), then FlyToSpc snaps to 64x32 centres.
        assert_eq!((moved.x, moved.y, moved.direction), (1_952, 1_616, 0));
        assert_eq!(moved.hp, 1);
        assert!(matches!(
            old_events.try_recv(),
            Ok(S2cMsg::NpcDespawned { .. })
        ));
        assert!(matches!(
            new_events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc }) if npc.id == moved.id
        ));

        world.maps.get_mut("目的地图").unwrap().npcs[0].state = EntityState::Dead;
        world.maps.get_mut("目的地图").unwrap().npcs[0].hp = 0;
        world.transition_owned_summon("召唤者", "测试地图", 1_000, 1_000, 0);
        assert!(world.maps["目的地图"].npcs.is_empty());
        assert!(world.maps["测试地图"].npcs.is_empty());
    }

    #[test]
    fn owned_summon_map_transition_uses_local_fallback_when_source_landing_is_blocked() {
        // Arrange: the exact direction-zero FlyToSpc landing is a wall, while
        // the cell immediately above it remains passable.
        let mut world = validation_world();
        let mut destination_cells = vec![0; 64 * 64];
        let source_landing_x = 1_056_usize / 64;
        let source_landing_y = 1_008_usize / 32;
        destination_cells[source_landing_y * 64 + source_landing_x] = crate::passability::MAP_OBST;
        world
            .data_mut()
            .passability
            .insert_test_map("目的地图", 64, 64, destination_cells);
        world
            .maps
            .insert("来源地图".into(), MapInstance::new("来源地图".into()));
        world
            .maps
            .insert("目的地图".into(), MapInstance::new("目的地图".into()));
        let mut summon = selected_summon_instance("召唤者", 3_000, 3_000, 6);
        summon.hp = 123;
        let summon_id = summon.id.clone();
        world.maps.get_mut("来源地图").unwrap().npcs.push(summon);
        let mut destination_events = world.maps["目的地图"].observe();

        // Act.
        world.transition_owned_summon("召唤者", "目的地图", 1_000, 1_000, 0);

        // Assert: the living slot follows its owner, keeps its runtime life,
        // and is introduced at the nearest local passable cell.
        assert!(world.maps["来源地图"].npcs.is_empty());
        let moved = &world.maps["目的地图"].npcs[0];
        assert_eq!(moved.id, summon_id);
        assert_eq!((moved.x, moved.y), (1_056, 976));
        assert_eq!(moved.hp, 123);
        assert!(matches!(
            destination_events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc })
                if npc.id == summon_id && (npc.x, npc.y) == (1_056, 976)
        ));
    }

    #[test]
    fn sitting_recovery_heals_only_living_standing_owned_slots() {
        let mut map = MapInstance::new("测试地图".into());
        let mut summon = selected_summon_instance("召唤者", 1_000, 1_000, 0);
        let summon_max = summon.template.life_max;
        summon.hp = summon_max - 2;
        let summon_id = summon.id.clone();

        let mut pet = instance("宠物", "npc-spawn/test/owned-pet");
        pet.entity_kind = EntityKind::Pet;
        pet.owner_name = "召唤者".into();
        pet.hp = 50;
        let pet_id = pet.id.clone();

        let mut running = selected_summon_instance("召唤者", 1_064, 1_032, 0);
        running.id.push_str("/running");
        running.hp = 1;
        running.state = EntityState::Run;

        let mut dead = instance("死亡宠物", "npc-spawn/test/dead-owned-pet");
        dead.entity_kind = EntityKind::Pet;
        dead.owner_name = "召唤者".into();
        dead.hp = 0;
        dead.state = EntityState::Dead;

        map.npcs.extend([summon, pet, running, dead]);
        let mut events = map.observe();
        assert_eq!(map.standing_pet_recovery("召唤者"), Some((50, 56)));
        let changed = map.recover_standing_owned_entities("召唤者");

        assert_eq!(
            changed
                .iter()
                .map(|npc| npc.id.as_str())
                .collect::<Vec<_>>(),
            vec![summon_id.as_str()],
        );
        assert_eq!(map.find_npc(&summon_id).unwrap().hp, summon_max);
        assert_eq!(map.find_npc(&pet_id).unwrap().hp, 50);
        assert_eq!(map.npcs[2].hp, 1);
        assert_eq!(map.npcs[3].hp, 0);
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcChanged { npc }) if npc.id == summon_id && npc.hp == summon_max
        ));
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn owned_summon_ai_warps_follows_and_keeps_walls_authoritative() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        let owner = NpcPlayerSnapshot {
            name: "召唤者".into(),
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            direction: 3,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(owner.name.clone(), owner.clone())]);
        let mut map = MapInstance::new("测试地图".into());
        let mut summon = selected_summon_instance("召唤者", 1_801, 1_000, 6);
        summon.owned_target_id = "npc/retained-through-warp".into();
        map.npcs.push(summon);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());

        let summon = &map.npcs[0];
        assert_eq!((summon.x, summon.y), (928, 1_008));
        assert_eq!(summon.direction, 6, "FlyToSpc does not turn the summon");
        assert_eq!(
            summon.owned_target_id, "npc/retained-through-warp",
            "the far-warp branch returns before target cleanup"
        );

        // Arrange: block only the source-selected landing cell while leaving
        // the immediately adjacent cells traversable.
        let mut cells = vec![0; 64 * 64];
        let blocked_x = 928_usize / 64;
        let blocked_y = 1_008_usize / 32;
        cells[blocked_y * 64 + blocked_x] = crate::passability::MAP_OBST;
        passability.insert_test_map("测试地图", 64, 64, cells);
        map.npcs[0].x = 1_801;
        map.npcs[0].y = 1_000;

        // Act: advance the same far-follow decision with the blocked source
        // cell.
        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());

        // Assert: preserve the source landing preference, but fall back to the
        // nearest deterministic passable cell instead of stranding the owned
        // entity at stale coordinates.
        assert_eq!(
            (map.npcs[0].x, map.npcs[0].y),
            (928, 976),
            "a blocked source landing uses the nearest local passable cell"
        );

        // Arrange: no passable cell exists within the bounded fallback area.
        passability.insert_test_map(
            "测试地图",
            64,
            64,
            vec![crate::passability::MAP_OBST; 64 * 64],
        );
        map.npcs[0].x = 1_801;
        map.npcs[0].y = 1_000;

        // Act.
        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());

        // Assert: collision remains authoritative when no local fallback is
        // available.
        assert_eq!((map.npcs[0].x, map.npcs[0].y), (1_801, 1_000));

        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        map.npcs[0].x = 1_401;
        map.npcs[0].y = 1_000;
        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());
        assert_eq!(
            map.npcs[0].x, 1_401,
            "AI starts Run without advancing the frame clock"
        );
        map.advance_npc_routes(
            map.motion_clock + std::time::Duration::from_millis(40),
            map.motion_time_ms + 40,
            &passability,
            &HashSet::from(["召唤者".to_string()]),
        );
        assert!(
            map.npcs[0].x < 1_401,
            "strict >400 starts owner follow on the next source frame"
        );
        assert!(map.npcs[0].owned_target_id.is_empty());
        assert_eq!(map.npcs[0].state, EntityState::Run);
    }

    #[test]
    fn owned_summon_survives_owner_death_drops_target_and_resumes_after_revival() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        let mut target = instance("死亡前目标", "npc-spawn/summon/owner-death-target");
        target.x = 1_040;
        target.y = 1_000;
        let target_id = target.id.clone();
        let owner = NpcPlayerSnapshot {
            name: "召唤者".into(),
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            direction: 0,
            basic_attack_target: target_id.clone(),
            life: 0,
            life_max: 100,
            dead: true,
            hidden: false,
        };
        let mut players = HashMap::from([(owner.name.clone(), owner)]);
        let mut summon = selected_summon_instance("召唤者", 1_000, 1_000, 0);
        let summon_id = summon.id.clone();
        let summon_life = summon.hp;
        summon.state = EntityState::Attack;
        summon.owned_target_id.clone_from(&target_id);
        let mut map = MapInstance::new("测试地图".into());
        map.npcs.extend([target, summon]);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());
        let summon = map.find_npc(&summon_id).expect("surviving summon slot");
        assert_eq!(summon.hp, summon_life);
        assert_eq!(summon.state, EntityState::Stand);
        assert!(summon.owned_target_id.is_empty());

        let owner = players.get_mut("召唤者").expect("dead summon owner");
        owner.dead = false;
        owner.life = owner.life_max;
        let attacks =
            map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
        assert_eq!(
            attacks,
            vec![OwnedSummonAttack {
                owner_name: "召唤者".into(),
                map_id: "测试地图".into(),
                summon_id: summon_id.clone(),
                target_id: target_id.clone(),
                target_kind: EntityKind::Enemy,
                target_player: String::new(),
            }]
        );
        let summon = map.find_npc(&summon_id).expect("revived-owner summon");
        assert_eq!(summon.hp, summon_life);
        assert_eq!(summon.state, EntityState::Attack);
        assert_eq!(summon.owned_target_id, target_id);
    }

    #[test]
    fn owned_summon_player_assist_uses_the_owner_pk_gate_and_actor_identity() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        let target_id = player_entity_id("切磋目标");
        let owner = NpcPlayerSnapshot {
            name: "召唤者".into(),
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            direction: 0,
            basic_attack_target: target_id.clone(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let target = NpcPlayerSnapshot {
            name: "切磋目标".into(),
            map: "测试地图".into(),
            x: 1_040,
            y: 1_000,
            direction: 4,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(owner.name.clone(), owner), (target.name.clone(), target)]);
        let mut map = MapInstance::new("测试地图".into());
        map.npcs
            .push(selected_summon_instance("召唤者", 1_000, 1_000, 0));
        let summon_id = map.npcs[0].id.clone();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());
        assert_eq!(map.npcs[0].owned_target_id, target_id);
        assert_eq!(map.npcs[0].state, EntityState::Stand);

        let allowed = HashSet::from([("召唤者".to_string(), "切磋目标".to_string())]);
        assert_eq!(
            map.process_owned_summon_ai(&players, &allowed, &passability, &mut rng),
            vec![OwnedSummonAttack {
                owner_name: "召唤者".into(),
                map_id: "测试地图".into(),
                summon_id: summon_id.clone(),
                target_id: target_id.clone(),
                target_kind: EntityKind::Player,
                target_player: "切磋目标".into(),
            }]
        );
        assert_eq!(map.npcs[0].state, EntityState::Attack);
        assert_eq!(map.npcs[0].owned_target_id, target_id);
    }

    #[tokio::test]
    async fn world_tick_routes_summon_pvp_to_the_victim_owner_session() {
        let mut world = validation_world();
        let mut owner = PlayerState::default();
        owner.name = "召唤者".into();
        owner.location.map = "测试地图".into();
        owner.location.x = 1_000;
        owner.location.y = 1_000;
        owner.pools.life = 100;
        owner.derived.life_max = 100;
        owner.progress.level = 35;
        owner.standing.pk = crate::social::PK_MODE_DUEL;
        owner.attack.basic_attack_target = player_entity_id("切磋目标");
        let mut target = PlayerState::default();
        target.name = "切磋目标".into();
        target.location.map = owner.location.map.clone();
        target.location.x = 1_040;
        target.location.y = 1_000;
        target.pools.life = 100;
        target.derived.life_max = 100;
        target.progress.level = 35;
        target.standing.pk = crate::social::PK_MODE_DUEL;
        let summon = selected_summon_instance(&owner.name, 1_000, 1_000, 0);
        let summon_id = summon.id.clone();
        let mut map = MapInstance::new(owner.location.map.clone());
        map.npcs.push(summon);
        world.maps.insert(map.name.clone(), map);
        world.online.insert(owner.name.clone(), owner.clone());
        world.online.insert(target.name.clone(), target.clone());
        let (sender, mut receiver) = mpsc::unbounded_channel();
        world.mailboxes.combat.attach(target.name.clone(), sender);
        let world = crate::world::share(world);

        tick_once(&world).await;

        let event = receiver
            .try_recv()
            .expect("summon PvP reaches the victim session");
        assert!(matches!(
            event,
            CombatSessionEvent::PlayerHit(PvpHit {
                target_player,
                attacker_name,
                attacker_entity_id,
                ..
            }) if target_player == target.name
                && attacker_name == owner.name
                && attacker_entity_id == summon_id
        ));
    }

    #[test]
    fn owned_summon_ai_owner_assist_overrides_retaliation_then_drops_distant_targets() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
        let mut retaliating = instance("反击目标", "npc-spawn/summon/retaliating");
        retaliating.x = 1_040;
        retaliating.y = 1_000;
        retaliating.target_player = "召唤者".into();
        retaliating.target_kind = NpcTargetKind::Player;
        retaliating.active_ai = true;
        let retaliating_id = retaliating.id.clone();

        let mut assisted = instance("协助目标", "npc-spawn/summon/assisted");
        assisted.x = 1_060;
        assisted.y = 1_000;
        let assisted_id = assisted.id.clone();
        let owner = NpcPlayerSnapshot {
            name: "召唤者".into(),
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            direction: 0,
            basic_attack_target: assisted_id.clone(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(owner.name.clone(), owner.clone())]);
        let mut map = MapInstance::new("测试地图".into());
        map.npcs.push(retaliating);
        map.npcs.push(assisted);
        map.npcs
            .push(selected_summon_instance("召唤者", 1_000, 1_000, 0));
        let summon_index = 2;
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        let attacks =
            map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
        assert_eq!(
            attacks,
            vec![OwnedSummonAttack {
                owner_name: "召唤者".into(),
                map_id: "测试地图".into(),
                summon_id: map.npcs[summon_index].id.clone(),
                target_id: assisted_id.clone(),
                target_kind: EntityKind::Enemy,
                target_player: String::new(),
            }]
        );
        assert_eq!(map.npcs[summon_index].owned_target_id, assisted_id);
        assert_eq!(map.npcs[summon_index].state, EntityState::Attack);

        map.npcs[1].state = EntityState::Dead;
        map.npcs[1].hp = 0;
        let attacks =
            map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
        assert_eq!(attacks.len(), 1);
        assert_eq!(attacks[0].target_id, retaliating_id);
        assert_eq!(map.npcs[summon_index].owned_target_id, retaliating_id);
        assert_eq!(map.npcs[summon_index].state, EntityState::Attack);

        map.npcs[0].x = 1_401;
        assert!(map
            .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
            .is_empty());
        assert!(map.npcs[summon_index].owned_target_id.is_empty());
        assert_eq!(map.npcs[summon_index].state, EntityState::Stand);
    }

    #[tokio::test]
    async fn active_npc_targets_and_kills_the_owned_summon_slot() {
        let mut world = validation_world();
        let owner = PlayerState {
            name: "召唤者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_500,
                y: 1_000,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let owner_snapshot = NpcPlayerSnapshot {
            name: owner.name.clone(),
            map: owner.location.map.clone(),
            x: owner.location.x,
            y: owner.location.y,
            direction: 0,
            basic_attack_target: String::new(),
            life: owner.pools.life,
            life_max: owner.derived.life_max,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(owner.name.clone(), owner_snapshot)]);
        let mut enemy = instance("追击怪", "npc-spawn/summon/retaliation");
        enemy.x = 1_000;
        enemy.y = 1_000;
        enemy.target_player = owner.name.clone();
        enemy.target_kind = NpcTargetKind::Summon;
        enemy.active_ai = true;
        enemy.template_mut().attack_interval_secs = 2;
        let enemy_id = enemy.id.clone();
        let mut summon = selected_summon_instance(&owner.name, 1_040, 1_000, 0);
        summon.hp = 1;
        let summon_id = summon.id.clone();
        let mut map = MapInstance::new("测试地图".into());
        map.npcs.extend([enemy, summon]);
        let mut events = map.observe();

        map.maintain_npc_targets(&players);
        assert_eq!(
            map.npcs[0].target_player, owner.name,
            "loss distance is measured to the summon, not its distant owner"
        );
        let mut rng = rand::rngs::mock::StepRng::new(99, 0);
        let hits = map.process_active_npcs(&players, &world.data.passability, &mut rng);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].target_kind, NpcTargetKind::Summon);
        assert_eq!(hits[0].target_entity_id, summon_id);
        assert_eq!(hits[0].target_player, owner.name);

        world.online.insert(owner.name.clone(), owner.clone());
        world.maps.insert("测试地图".into(), map);
        world.pending_npc_hits.push(PendingNpcHit {
            remaining_ticks: 1,
            hit: hits[0].clone(),
        });
        let shared = crate::world::share(world);
        tick_once(&shared).await;

        let world = shared.lease().await;
        let map = &world.maps["测试地图"];
        let summon = map.find_npc(&summon_id).expect("killed summon slot");
        assert_eq!(summon.hp, 0);
        assert_eq!(summon.state, EntityState::Dead);
        assert!(summon.owned_target_id.is_empty());
        let enemy = map.find_npc(&enemy_id).expect("retaliating enemy");
        assert!(enemy.target_player.is_empty());
        assert_eq!(enemy.target_kind, NpcTargetKind::Player);
        assert!(!enemy.active_ai);
        assert_eq!(
            serde_json::to_value(&world.online[&owner.name]).unwrap(),
            serde_json::to_value(&owner).unwrap(),
            "summon damage is transient and cannot mutate the durable owner"
        );
        drop(world);

        let events: Vec<S2cMsg> = std::iter::from_fn(|| events.try_recv().ok()).collect();
        assert!(events.iter().any(|event| matches!(
            event,
            S2cMsg::ActionResult {
                result: ActionResultKind::Accepted,
                actor_id,
                target_id,
                ..
            } if actor_id == &enemy_id && target_id == &summon_id
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            S2cMsg::ActionResult {
                result: ActionResultKind::Killed,
                actor_id,
                target_id,
                target_life: 0,
                ..
            } if actor_id == &enemy_id && target_id == &summon_id
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            S2cMsg::NpcChanged { npc }
                if npc.id == summon_id
                    && npc.hp == 0
                    && npc.state == EntityState::Dead
        )));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, S2cMsg::NpcDied { id, .. } if id == &summon_id)),
            "source summon death is a slot-state update, not an ordinary monster death"
        );
    }

    #[test]
    fn delayed_owned_entity_hit_obeys_the_source_displacement_rectangle() {
        let mut map = MapInstance::new("测试地图".into());
        let enemy = instance("追击怪", "npc-spawn/summon/displacement");
        let enemy_id = enemy.id.clone();
        let mut summon = selected_summon_instance("召唤者", 1_040, 1_000, 0);
        summon.hp = 10;
        let summon_id = summon.id.clone();
        map.npcs.extend([enemy, summon]);
        let hit = NpcAggroHit {
            map_id: "测试地图".into(),
            npc_id: enemy_id,
            npc_name: "追击怪".into(),
            target_player: "召唤者".into(),
            target_kind: NpcTargetKind::Summon,
            target_entity_id: summon_id.clone(),
            attack_kind: NpcAttackKind::Physical,
            ability: "普通攻击".into(),
            target_origin_x: 1_040,
            target_origin_y: 1_000,
        };
        map.find_npc_mut(&summon_id).unwrap().x = 1_105;
        let mut events = map.observe();
        let mut rng = rand::rngs::mock::StepRng::new(99, 0);

        assert!(!map.apply_owned_entity_hit(
            &hit,
            &crate::skills::SkillCatalogue::default(),
            &mut rng,
        ));
        assert_eq!(map.find_npc(&summon_id).unwrap().hp, 10);
        assert!(matches!(
            events.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Empty)
        ));
    }

    #[test]
    fn source_connection_snapshot_keeps_accept_order_and_prelogin_count() {
        use xlqy3_shared::models::Gender;

        let mut world = validation_world();
        for (name, gender, partner, map, x, y) in [
            ("后注册", Gender::Female, "先注册", "远方", 30, 40),
            ("先注册", Gender::Male, "后注册", "起点", 10, 20),
        ] {
            world.online.insert(
                name.into(),
                PlayerState {
                    name: name.into(),
                    profile: xlqy3_shared::models::PlayerProfile {
                        gender: gender,
                        ..Default::default()
                    },
                    relations: xlqy3_shared::models::PlayerRelations {
                        partner: partner.into(),
                        ..Default::default()
                    },
                    location: xlqy3_shared::models::PlayerLocation {
                        map: map.into(),
                        x: x,
                        y: y,
                        ..Default::default()
                    },
                    ..PlayerState::default()
                },
            );
        }
        world.register_npc_detection_player("先注册", 0);
        world.register_npc_detection_player("后注册", 0);

        let snapshot = world.source_connection_snapshot();

        assert_eq!(snapshot.connection_count, 2);
        assert_eq!(
            snapshot
                .players
                .iter()
                .map(|player| player.name.as_str())
                .collect::<Vec<_>>(),
            ["先注册", "后注册"],
        );
        assert_eq!(
            snapshot.players[1],
            SourceOnlinePlayerSnapshot {
                name: "后注册".into(),
                gender: Gender::Female,
                partner: "先注册".into(),
                master: String::new(),
                prentice: String::new(),
                map: "远方".into(),
                x: 30,
                y: 40,
                level: 1,
                dead: false,
                favor: 0,
                asc_class: xlqy3_shared::models::AscClass::Mortal,
                fame: 0,
                honor: 0,
                on_sale: false,
                punished: false,
                teammate_query: SourceTeammateQuerySnapshot::default(),
            },
        );

        let first = world.register_source_connection();
        let _prelogin = world.register_source_connection();
        let third = world.register_source_connection();
        world.online.insert(
            "托管角色".into(),
            PlayerState {
                name: "托管角色".into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: "远方".into(),
                    x: 50,
                    y: 60,
                    ..Default::default()
                },
                ..PlayerState::default()
            },
        );
        world.register_npc_detection_player("托管角色", 0);
        assert!(world.associate_source_connection(&first, "后注册"));
        assert!(world.associate_source_connection(&third, "先注册"));
        let snapshot = world.source_connection_snapshot();
        assert_eq!(snapshot.connection_count, 3);
        assert_eq!(
            snapshot
                .players
                .iter()
                .map(|player| player.name.as_str())
                .collect::<Vec<_>>(),
            ["后注册", "先注册"],
        );
        assert_eq!(
            snapshot
                .player_list
                .players
                .iter()
                .map(|player| player.name.as_str())
                .collect::<Vec<_>>(),
            ["先注册", "后注册", "托管角色"],
            "the process player list retains characters that have no connection",
        );
    }

    #[test]
    fn global_item_owner_snapshot_excludes_prelogin_managed_and_ownerless_players() {
        let mut world = validation_world();
        for name in ["先接入", "后接入", "托管角色", "调试投影"] {
            world.online.insert(
                name.into(),
                PlayerState {
                    name: name.into(),
                    ..PlayerState::default()
                },
            );
            world.register_npc_detection_player(name, 0);
        }
        let first = world.register_source_connection();
        let _prelogin = world.register_source_connection();
        let third = world.register_source_connection();
        assert!(world.associate_source_connection(&first, "后接入"));
        assert!(world.associate_source_connection(&third, "先接入"));

        for (name, account) in [("先接入", "account-a"), ("后接入", "account-b")] {
            world.owners.linked.insert(
                name.into(),
                engine_session::online::Linked {
                    account: account.into(),
                    token: format!("token-{name}"),
                    link: ActiveCharacterSession {
                        screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                        dialogue_selection: 0,
                        takeover: Default::default(),
                        locale: Default::default(),
                    },
                },
            );
            let (sender, _receiver) = mpsc::unbounded_channel();
            world.mailboxes.remote_recall.attach(name.into(), sender);
        }

        let owners = world
            .source_connected_player_owners()
            .expect("connected global item owners");
        assert_eq!(
            owners
                .iter()
                .map(|owner| (owner.name.as_str(), owner.account.as_str()))
                .collect::<Vec<_>>(),
            [("后接入", "account-b"), ("先接入", "account-a")],
        );
    }

    #[test]
    fn map_item_owner_snapshot_includes_managed_and_reentry_moves_to_the_tail() {
        let mut world = validation_world();
        for name in ["先入图", "后入图", "托管宾客", "调试投影"] {
            world.online.insert(
                name.into(),
                PlayerState {
                    name: name.into(),
                    location: xlqy3_shared::models::PlayerLocation {
                        map: "婚礼地图".into(),
                        ..Default::default()
                    },
                    ..PlayerState::default()
                },
            );
            world.register_npc_detection_player(name, 0);
        }
        for (name, account) in [("先入图", "account-a"), ("后入图", "account-b")] {
            world.owners.linked.insert(
                name.into(),
                engine_session::online::Linked {
                    account: account.into(),
                    token: format!("token-{name}"),
                    link: ActiveCharacterSession {
                        screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                        dialogue_selection: 0,
                        takeover: Default::default(),
                        locale: Default::default(),
                    },
                },
            );
        }
        let (managed_command, _managed_commands) = mpsc::unbounded_channel();
        world.owners.parked.insert(
            "托管宾客".into(),
            engine_session::online::Parked {
                account: "account-managed".into(),
                state: ManagedCharacterHandle {
                    actor_token: "managed-token".into(),
                    claim_token: None,
                    command_tx: managed_command,
                    detached_until: None,
                },
            },
        );
        for name in ["先入图", "后入图", "托管宾客"] {
            let (sender, _receiver) = mpsc::unbounded_channel();
            world.mailboxes.remote_recall.attach(name.into(), sender);
        }

        let owners = world
            .source_map_player_owners("婚礼地图")
            .expect("initial map owners");
        assert_eq!(
            owners
                .iter()
                .map(|owner| (owner.name.as_str(), owner.connected))
                .collect::<Vec<_>>(),
            [("先入图", true), ("后入图", true), ("托管宾客", false)],
        );

        world.online.get_mut("先入图").unwrap().location.map = "离场地图".into();
        assert_eq!(
            world
                .source_map_player_owners("婚礼地图")
                .expect("owner left map")
                .iter()
                .map(|owner| owner.name.as_str())
                .collect::<Vec<_>>(),
            ["后入图", "托管宾客"],
        );
        world.online.get_mut("先入图").unwrap().location.map = "婚礼地图".into();
        assert_eq!(
            world
                .source_map_player_owners("婚礼地图")
                .expect("owner reentered map")
                .iter()
                .map(|owner| owner.name.as_str())
                .collect::<Vec<_>>(),
            ["后入图", "托管宾客", "先入图"],
        );
    }

    fn source_talk_npc(name: &str, spawn_id: &str, x: u16, y: u16) -> NpcInstance {
        let mut npc = instance(name, spawn_id);
        npc.entity_kind = EntityKind::FriendlyNpc;
        npc.interaction = EntityInteraction::Talk;
        npc.source_action = 0;
        npc.template_mut().entity_kind = EntityKind::FriendlyNpc;
        npc.template_mut().interaction = EntityInteraction::Talk;
        npc.template_mut().source_action = 0;
        npc.x = x;
        npc.y = y;
        npc.home_x = x;
        npc.home_y = y;
        npc
    }

    #[test]
    fn source_script_npc_attack_selects_in_map_order_and_restores_talk_behavior() {
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        map.npcs.push(source_talk_npc(
            "挑战守卫",
            "npc-spawn/test/script-attack-first",
            1_201,
            1_000,
        ));
        map.npcs.push(source_talk_npc(
            "挑战守卫",
            "npc-spawn/test/script-attack-second",
            1_100,
            1_000,
        ));
        map.npcs.push(source_talk_npc(
            "隐身守卫",
            "npc-spawn/test/script-attack-hidden",
            1_100,
            1_000,
        ));
        map.npcs.push(source_talk_npc(
            "占用守卫",
            "npc-spawn/test/script-attack-owned",
            1_100,
            1_000,
        ));
        map.npcs[3].target_player = "其他玩家".into();
        let first_id = map.npcs[0].id.clone();
        world.maps.insert("测试地图".into(), map);
        let mut player = PlayerState {
            name: "挑战者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player.clone());
        let mut events = world.maps["测试地图"].observe();

        let attack = |npc_name: &str| crate::task_ir::TaskWorldAction::NpcAttackPlayer {
            map_id: "测试地图".into(),
            npc_name: npc_name.into(),
            player_name: "挑战者".into(),
        };
        world.publish_task_world_actions(vec![attack("挑战守卫")]);
        let map = &world.maps["测试地图"];
        assert_eq!(map.npcs[0].source_action, 2);
        assert_eq!(map.npcs[0].entity_kind, EntityKind::Enemy);
        assert_eq!(map.npcs[0].interaction, EntityInteraction::ActiveAttack);
        assert!(map.npcs[0].target_player.is_empty());
        assert_eq!(map.npcs[1].source_action, 0);
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcChanged { npc }) if npc.id == first_id
        ));

        // The source server uses an inclusive 200×200 acceptance square.
        world.maps.get_mut("测试地图").unwrap().npcs[0].x = 1_200;
        world.publish_task_world_actions(vec![attack("挑战守卫")]);
        assert_eq!(world.maps["测试地图"].npcs[0].target_player, "挑战者");

        // Losing the target reloads the original action/profile semantics.
        world
            .maps
            .get_mut("测试地图")
            .unwrap()
            .maintain_npc_targets(&HashMap::new());
        let npc = &world.maps["测试地图"].npcs[0];
        assert!(npc.target_player.is_empty());
        assert_eq!(npc.source_action, 0);
        assert_eq!(npc.entity_kind, EntityKind::FriendlyNpc);
        assert_eq!(npc.interaction, EntityInteraction::Talk);

        player.clocks.source_flags[crate::source_flags::HIDE] = 60;
        world.online.insert(player.name.clone(), player.clone());
        world.publish_task_world_actions(vec![attack("隐身守卫")]);
        let hidden = &world.maps["测试地图"].npcs[2];
        assert_eq!(hidden.source_action, 2);
        assert!(hidden.target_player.is_empty());

        player.clocks.source_flags[crate::source_flags::HIDE] = 0;
        world.online.insert(player.name.clone(), player);
        world.maps.get_mut("测试地图").unwrap().npcs[3].target_player = "其他玩家".into();
        world.publish_task_world_actions(vec![attack("占用守卫")]);
        assert_eq!(world.maps["测试地图"].npcs[3].target_player, "其他玩家");
    }

    #[test]
    fn script_npc_attack_on_a_talk_npc_publishes_a_renderable_hostile_entity() {
        // Arrange: the 八仙 quest's 钟兴 is a production talk NPC template.
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let zhong_xing = load_npc_templates(&data)
            .expect("production NPC templates")
            .into_values()
            .find(|template| {
                template.name == "钟兴" && template.entity_kind == EntityKind::FriendlyNpc
            })
            .expect("production 钟兴 talk template");
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        let mut npc = source_talk_npc("钟兴", "npc-spawn/test/zhong-xing", 1_100, 1_000);
        npc.chr_file.clone_from(&zhong_xing.chr_file);
        npc.template = Arc::new(zhong_xing);
        map.npcs.push(npc);
        world.maps.insert("测试地图".into(), map);
        let player = PlayerState {
            name: "挑战者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player);
        let mut events = world.maps["测试地图"].observe();

        // Act
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::NpcAttackPlayer {
            map_id: "测试地图".into(),
            npc_name: "钟兴".into(),
            player_name: "挑战者".into(),
        }]);

        // Assert
        let Ok(S2cMsg::NpcChanged { npc }) = events.try_recv() else {
            panic!("NpcAttack must publish the converted 钟兴");
        };
        assert_eq!(npc.entity_kind, EntityKind::Enemy);
        assert!(
            crate::snapshot::production_entity_visual_resolves(
                &data,
                npc.entity_kind,
                &npc.chr_file
            ),
            "hostile 钟兴 ({}) has no visual registry entry",
            npc.chr_file
        );
    }

    #[test]
    fn script_npc_attack_leaves_the_converted_talk_npc_damageable() {
        // Arrange: production 钟兴 is a Talk-interaction talk template; the
        // 八仙 duel's NpcAttack must not leave that Talk behind, or can_damage
        // (Talk/Item/Dig/Gather refuse damage) would make the duel unwinnable.
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let zhong_xing = load_npc_templates(&data)
            .expect("production NPC templates")
            .into_values()
            .find(|template| {
                template.name == "钟兴" && template.entity_kind == EntityKind::FriendlyNpc
            })
            .expect("production 钟兴 talk template");
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        let mut npc = source_talk_npc("钟兴", "npc-spawn/test/zhong-xing", 1_100, 1_000);
        npc.chr_file.clone_from(&zhong_xing.chr_file);
        npc.template = Arc::new(zhong_xing);
        map.npcs.push(npc);
        world.maps.insert("测试地图".into(), map);
        let player = PlayerState {
            name: "挑战者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player.clone());
        let before = crate::combat::can_damage(
            &player,
            crate::combat::SkillDamageTarget::Npc(&world.maps["测试地图"].npcs[0]),
        );

        // Act
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::NpcAttackPlayer {
            map_id: "测试地图".into(),
            npc_name: "钟兴".into(),
            player_name: "挑战者".into(),
        }]);

        // Assert
        let npc = &world.maps["测试地图"].npcs[0];
        assert!(!before, "a talking 钟兴 takes no damage");
        assert_eq!(npc.interaction, EntityInteraction::ActiveAttack);
        assert!(crate::combat::can_damage(
            &player,
            crate::combat::SkillDamageTarget::Npc(npc)
        ));
    }

    #[test]
    fn source_hide_npc_uses_strict_near_order_and_starts_respawn_without_rewards() {
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        let boundary = source_talk_npc("恩惠盒子", "npc-spawn/test/hide-boundary", 1_256, 1_000);
        let mut first_inside =
            source_talk_npc("恩惠盒子", "npc-spawn/test/hide-first-inside", 1_255, 1_127);
        first_inside.hp = 77;
        first_inside.template_mut().life_max = 100;
        first_inside
            .contributions
            .push(xlqy3_shared::models::NpcContribution {
                player_name: "贡献者".into(),
                damage: 23,
            });
        let second_inside = source_talk_npc(
            "恩惠盒子",
            "npc-spawn/test/hide-second-inside",
            1_100,
            1_000,
        );
        map.npcs.extend([boundary, first_inside, second_inside]);
        world.maps.insert("测试地图".into(), map);
        let player = PlayerState {
            name: "寻宝者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player);
        let mut events = world.maps["测试地图"].observe();
        let action = crate::task_ir::TaskWorldAction::HideNpc {
            map_id: "测试地图".into(),
            npc_name: "恩惠盒子".into(),
            player_name: "寻宝者".into(),
        };

        world.publish_task_world_actions(vec![action.clone()]);
        let map = &world.maps["测试地图"];
        assert_eq!(map.npcs[0].state, EntityState::Stand);
        assert_eq!(map.npcs[1].state, EntityState::Dead);
        assert_eq!(map.npcs[1].relive_timer, 30);
        assert_eq!(map.npcs[1].hp, 77);
        assert_eq!(map.npcs[1].contributions[0].damage, 23);
        assert_eq!(map.npcs[2].state, EntityState::Stand);
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDied { id, drops, .. })
                if id == map.npcs[1].id && drops.is_empty()
        ));

        // The already-dead first match is skipped on the next source call.
        world.publish_task_world_actions(vec![action]);
        assert_eq!(world.maps["测试地图"].npcs[2].state, EntityState::Dead);
    }

    #[test]
    fn source_random_npc_pos_relocates_first_live_near_match_and_clears_scheduling() {
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        let boundary =
            source_talk_npc("天目山农田", "npc-spawn/test/random-boundary", 1_256, 1_000);
        let mut dead = source_talk_npc("天目山农田", "npc-spawn/test/random-dead", 1_100, 1_000);
        dead.state = EntityState::Dead;
        dead.hp = 0;
        let mut selected =
            source_talk_npc("天目山农田", "npc-spawn/test/random-first", 1_255, 1_127);
        selected.template_mut().life_max = 100;
        selected.hp = 7;
        selected.state = EntityState::Attack;
        selected.home_x = 777;
        selected.home_y = 555;
        selected.ai_timer = 17;
        selected.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
        selected.target_player = "旧目标".into();
        selected.target_kind = NpcTargetKind::Pet;
        selected.active_ai = true;
        selected
            .contributions
            .push(xlqy3_shared::models::NpcContribution {
                player_name: "贡献者".into(),
                damage: 23,
            });
        let second = source_talk_npc("天目山农田", "npc-spawn/test/random-second", 1_100, 1_000);
        let selected_id = selected.id.clone();
        let retained_id = second.id.clone();
        map.npcs.extend([boundary, dead, selected, second]);
        world.maps.insert("测试地图".into(), map);
        let player = PlayerState {
            name: "农夫".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(player.name.clone(), player);
        let mut events = world.maps["测试地图"].observe();
        let pending = |npc_id: &str| PendingNpcHit {
            remaining_ticks: 1,
            hit: NpcAggroHit {
                map_id: "测试地图".into(),
                npc_id: npc_id.into(),
                npc_name: "天目山农田".into(),
                target_player: "农夫".into(),
                target_kind: NpcTargetKind::Player,
                target_entity_id: player_entity_id("农夫"),
                attack_kind: NpcAttackKind::Physical,
                ability: String::new(),
                target_origin_x: 1_000,
                target_origin_y: 1_000,
            },
        };
        world.pending_npc_hits = vec![pending(&selected_id), pending(&retained_id)];

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::RandomizeNearNpc {
            map_id: "测试地图".into(),
            npc_name: "天目山农田".into(),
            player_name: "农夫".into(),
        }]);

        let map = &mut world.maps.get_mut("测试地图").unwrap();
        assert_eq!(map.npcs[0].x, 1_256, "strict dx=256 is excluded");
        assert_eq!(map.npcs[1].state, EntityState::Dead);
        assert_eq!((map.npcs[3].x, map.npcs[3].y), (1_100, 1_000));
        let selected = &map.npcs[2];
        assert_eq!(selected.id, selected_id);
        assert_eq!(selected.x % crate::passability::CELL_WIDTH, 32);
        assert_eq!(selected.y % crate::passability::CELL_HEIGHT, 16);
        assert!(world
            .data
            .passability
            .is_passable("测试地图", selected.x, selected.y, false));
        assert!(!world
            .data
            .passability
            .source_city_contains("测试地图", selected.x, selected.y));
        assert!(selected.direction < 8);
        assert_eq!((selected.home_x, selected.home_y), (selected.x, selected.y));
        assert_eq!(selected.state, EntityState::Stand);
        assert_eq!(selected.hp, 100);
        assert_eq!(selected.ai_timer, 17);
        assert_eq!(
            selected.effects.timers[crate::effects::TIMER_LOWER_ATTACK],
            40
        );
        assert_eq!(selected.target_player, "旧目标");
        assert_eq!(selected.target_kind, NpcTargetKind::Pet);
        assert!(!selected.active_ai);
        assert_eq!(selected.contributions[0].damage, 23);
        assert_eq!(world.pending_npc_hits.len(), 1);
        assert_eq!(world.pending_npc_hits[0].hit.npc_id, retained_id);
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id }) if id == selected_id
        ));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc }) if npc.id == selected_id
                && npc.x == selected.x && npc.y == selected.y
        ));
        assert!(events.try_recv().is_err());

        // The source keeps m_SpcName but removes this NPC from m_ActNpcList.
        // A missing target therefore cannot clear it or tick its effects.
        map.maintain_npc_targets(&HashMap::new());
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        assert!(map
            .process_active_npcs(&HashMap::new(), &world.data.passability, &mut rng)
            .is_empty());
        assert_eq!(map.npcs[2].target_player, "旧目标");
        assert_eq!(
            map.npcs[2].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
            40
        );
    }

    #[test]
    fn task_script_floor_drop_publishes_the_complete_owned_source_item() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut world = validation_world();
        world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        let mut events = world.maps["测试地图"].observe();
        let mut item = world
            .data
            .items
            .new_slot("骨片", 1)
            .expect("source material");
        item.wu_xing = WuXing::Water;
        item.identified = true;

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::DropFloorItem {
            map_id: "测试地图".into(),
            item: item.clone(),
            x: 1_023,
            y: 997,
            owner: "开包者".into(),
        }]);

        let floor = &world.maps["测试地图"].floor_items[0];
        assert_eq!(floor.id.len(), 10);
        assert!(floor
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));
        assert_eq!(floor.item, item);
        assert_eq!((floor.x, floor.y), (1_023, 997));
        assert_eq!(floor.owner, "开包者");
        assert_eq!((floor.protect_ticks, floor.life_ticks), (30, 90));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::FloorItem {
                item: ref view,
                appeared: true,
            }) if view.id == floor.id
                && view.item == item
                && view.owner == "开包者"
                && (view.x, view.y) == (1_023, 997)
        ));
    }

    #[test]
    fn task_actor_effect_publishes_the_typed_map_presentation_once() {
        let mut world = validation_world();
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        let mut events = world.maps["测试地图"].observe();
        let presentation = crate::task_ir::TaskActorEffectPresentation {
            cast_id: "923".into(),
            actor_name: "施法者".into(),
            skill_id: "效果/升级/001".into(),
            map_id: "测试地图".into(),
            x: 1_024,
            y: 1_056,
            direction: 7,
        };

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ActorEffect(
            presentation.clone(),
        )]);

        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::SkillPresentation {
                kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
                ref cast_id,
                ref geometry_seed,
                ref actor_id,
                ref target_id,
                ref skill_id,
                level: 1,
                actor_x: 1_024,
                actor_y: 1_056,
                target_x: 1_024,
                target_y: 1_056,
                direction: 7,
                ref map_id,
                ..
            }) if cast_id == "923"
                && geometry_seed == "923"
                && actor_id == &player_entity_id("施法者")
                && target_id.is_empty()
                && skill_id == "效果/升级/001"
                && map_id == "测试地图"
        ));
        assert!(events.try_recv().is_err());
        let mut late_joiner = world.maps["测试地图"].observe();
        assert!(
            late_joiner.try_recv().is_err(),
            "transient actor effects must not replay to a later map subscriber"
        );

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ActorEffect(
            crate::task_ir::TaskActorEffectPresentation {
                map_id: "不存在".into(),
                ..presentation
            },
        )]);
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn task_map_presentation_fans_out_once_without_late_join_replay() {
        let mut world = validation_world();
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        let mut first = world.maps["测试地图"].observe();
        let mut second = world.maps["测试地图"].observe();
        let presentation = crate::task_ir::TaskMapPresentation {
            event_id: "task-map-presentation/77".into(),
            map_id: "测试地图".into(),
            kind: xlqy3_shared::models::MapPresentationKind::WeatherLayer,
            definition_id: "效果/天气/010".into(),
        };

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::MapPresentation(
            presentation.clone(),
        )]);
        for events in [&mut first, &mut second] {
            assert!(matches!(
                events.try_recv(),
                Ok(S2cMsg::MapPresentation {
                    ref event_id,
                    ref map_id,
                    kind: xlqy3_shared::models::MapPresentationKind::WeatherLayer,
                    ref definition_id,
                }) if event_id == "task-map-presentation/77"
                    && map_id == "测试地图"
                    && definition_id == "效果/天气/010"
            ));
            assert!(events.try_recv().is_err());
        }

        let mut late_joiner = world.maps["测试地图"].observe();
        assert!(
            late_joiner.try_recv().is_err(),
            "task map presentations must not replay to a later subscriber"
        );
        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::MapPresentation(
            crate::task_ir::TaskMapPresentation {
                map_id: "不存在".into(),
                ..presentation
            },
        )]);
        assert!(first.try_recv().is_err());
    }

    #[test]
    fn task_script_team_exp_setting_is_process_volatile_and_silent() {
        let mut world = validation_world();
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        let mut events = world.maps["测试地图"].observe();
        assert_eq!(world.source_team_exp_limit, 0);

        world.publish_task_world_actions(vec![
            crate::task_ir::TaskWorldAction::SetTeamExp { value: 6 },
            crate::task_ir::TaskWorldAction::SetTeamExp { value: 2 },
            crate::task_ir::TaskWorldAction::SetTeamExp { value: 1 },
        ]);

        assert_eq!(world.source_team_exp_limit, 1);
        assert!(
            events.try_recv().is_err(),
            "SetTeamExp itself has no selected client packet"
        );
    }

    #[test]
    fn task_script_map_pk_publication_updates_only_the_target_and_always_broadcasts() {
        let mut world = validation_world();
        let mut target = MapInstance::new("小比武场".into());
        target.pk_mode = 1;
        let other = MapInstance::new("比武场".into());
        world.maps.insert(target.name.clone(), target);
        world.maps.insert(other.name.clone(), other);
        let mut target_events = world.maps["小比武场"].observe();
        let mut other_events = world.maps["比武场"].observe();

        let action = crate::task_ir::TaskWorldAction::SetMapPk {
            map_id: "小比武场".into(),
            pk_mode: 4,
        };
        world.publish_task_world_actions(vec![action.clone(), action]);

        assert_eq!(world.maps["小比武场"].pk_mode, 4);
        assert_eq!(world.maps["比武场"].pk_mode, 1);
        for _ in 0..2 {
            assert!(matches!(
                target_events.try_recv(),
                Ok(S2cMsg::MapPkMode {
                    ref map_id,
                    pk_mode: 4,
                }) if map_id == "小比武场"
            ));
        }
        assert!(other_events.try_recv().is_err());

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::SetMapPk {
            map_id: "不存在".into(),
            pk_mode: 0,
        }]);
        assert_eq!(world.maps["小比武场"].pk_mode, 4);
    }

    #[test]
    fn source_script_spawns_use_source_positions_and_delete_on_death_lifecycle() {
        let mut world = validation_world();
        let spawned_template = template("九尾狐祖");
        world.data_mut().npc_templates.insert(
            spawned_template.template_id.clone(),
            spawned_template.clone().into(),
        );
        world
            .maps
            .insert("测试地图".into(), MapInstance::new("测试地图".into()));
        let mut events = world.maps["测试地图"].observe();
        let mut rng = rand::rngs::SmallRng::seed_from_u64(81);

        world.spawn_source_script_npcs(
            &crate::death_scripts::SourceSpawnIntent {
                npc_name: "九尾狐祖".into(),
                count: 2,
                location: crate::death_scripts::SourceSpawnLocation::AroundPlayer {
                    map_id: "测试地图".into(),
                    x: 1_000,
                    y: 1_000,
                },
            },
            &mut rng,
        );
        world.spawn_source_script_npcs(
            &crate::death_scripts::SourceSpawnIntent {
                npc_name: "九尾狐祖".into(),
                count: 1,
                location: crate::death_scripts::SourceSpawnLocation::RandomMap {
                    map_id: "测试地图".into(),
                },
            },
            &mut rng,
        );
        world.spawn_source_script_npcs(
            &crate::death_scripts::SourceSpawnIntent {
                npc_name: "九尾狐祖".into(),
                count: 1,
                location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                    map_id: "测试地图".into(),
                    x: 1_234,
                    y: 567,
                },
            },
            &mut rng,
        );

        let map = &world.maps["测试地图"];
        assert_eq!(map.npcs.len(), 4);
        assert!(map.npcs.iter().all(|npc| {
            npc.template.source_type == 1
                && npc.temporary_lifetime_secs >= 60
                && npc.temporary_lifetime_secs == source_script_npc_lifetime_secs(&npc.template)
                && npc.state == EntityState::Stand
                && npc.id == runtime_entity_id(&npc.spawn_id)
                && world
                    .data
                    .passability
                    .is_passable("测试地图", npc.x, npc.y, false)
        }));
        let identities: HashSet<&str> = map.npcs.iter().map(|npc| npc.id.as_str()).collect();
        assert_eq!(identities.len(), 4);
        assert!(map.npcs.iter().any(|npc| (npc.x, npc.y) == (1_234, 567)));
        assert_eq!(
            std::iter::from_fn(|| events.try_recv().ok())
                .filter(|event| matches!(event, S2cMsg::NpcSpawned { .. }))
                .count(),
            4
        );

        world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::DeleteNpcs {
            map_id: "测试地图".into(),
            npc_name: "九尾狐祖".into(),
        }]);
        assert!(world.maps["测试地图"].npcs.is_empty());
        assert_eq!(
            std::iter::from_fn(|| events.try_recv().ok())
                .filter(|event| matches!(event, S2cMsg::NpcDespawned { .. }))
                .count(),
            4
        );
    }

    #[test]
    fn duplicate_display_names_have_distinct_stable_entity_identities() {
        let first = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
        let second = instance("花蝴蝶", "npc-spawn/华东/杭州城/002");

        assert_eq!(first.template.template_id, second.template.template_id);
        assert_ne!(first.spawn_id, second.spawn_id);
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn contribution_ledger_accumulates_in_first_hit_order_including_zero_damage() {
        // Arrange
        let mut npc = instance("山贼", "npc-spawn/test/contribution-ledger");

        // Act
        npc.record_contribution("先手", 12);
        npc.record_contribution("后手", 7);
        npc.record_contribution("先手", 5);
        npc.record_contribution("无伤", 0);

        // Assert
        // `AddToSpcList` (KsNpc.cpp:59) also lists a zero-damage debuffer,
        // who therefore shares kill EXP and the team count.
        assert_eq!(
            npc.contributions
                .iter()
                .map(|entry| (entry.player_name.as_str(), entry.damage))
                .collect::<Vec<_>>(),
            vec![("先手", 17), ("后手", 7), ("无伤", 0)],
        );

        // `NpcBeKilled` consumes and clears this list at the death boundary;
        // respawn is not its ownership boundary in the Windows server.
    }

    #[test]
    fn source_retaliation_uses_strict_highest_damage_and_first_hit_ties() {
        let mut npc = instance("山贼", "npc-spawn/test/hate");

        assert!(npc.select_player_target_after_attack("先手"));
        npc.record_contribution("先手", 10);
        npc.record_contribution("后手", 9);
        assert!(!npc.select_player_target_after_attack("后手"));
        assert_eq!(npc.target_player, "先手");

        npc.record_contribution("后手", 2);
        assert!(npc.select_player_target_after_attack("后手"));
        assert_eq!(npc.target_player, "后手");

        npc.record_contribution("先手", 1);
        assert!(npc.select_player_target_after_attack("先手"));
        assert_eq!(npc.target_player, "先手", "first contributor wins a tie");

        npc.target_kind = NpcTargetKind::Pet;
        assert!(!npc.select_player_target_after_attack("先手"));
        assert_eq!(npc.target_kind, NpcTargetKind::Pet);
    }

    #[test]
    fn floor_item_source_protection_and_lifetime_are_independent() {
        let mut map = MapInstance::new("测试地图".into());
        let item = |name: &str| ItemSlot {
            name: name.into(),
            quantity: 1,
            ..ItemSlot::default()
        };
        map.drop_item(item("狼皮"), 1_000, 1_000, "伤害最高者".into());
        let protected_id = map.floor_items[0].id.clone();
        assert_eq!(protected_id.len(), 10);
        assert!(protected_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));

        assert_eq!(
            map.pickup_item(&protected_id, 1_000, 1_000, "路人", None)
                .err(),
            Some("pickup-not-owner")
        );
        map.tick_realtime(29);
        assert_eq!(map.floor_items[0].protect_ticks, 30);
        map.process_source_floor_lifecycle(20);
        assert_eq!(map.floor_items[0].owner, "伤害最高者");
        map.process_source_floor_lifecycle(10);
        assert!(map.floor_items[0].owner.is_empty());
        assert_eq!(map.floor_items[0].life_ticks, 60);
        assert!(map
            .pickup_item(&protected_id, 1_000, 1_000, "路人", None)
            .is_ok());

        map.drop_item(item("狼牙"), 1_000, 1_000, "party/source-id".into());
        let party_id = map.floor_items[0].id.clone();
        assert!(map
            .pickup_item(&party_id, 1_000, 1_000, "队员", Some("party/source-id"),)
            .is_ok());

        let mut events = map.observe();
        map.drop_item(item("灵草"), 1_000, 1_000, String::new());
        map.process_source_floor_lifecycle(80);
        assert_eq!(map.floor_items.len(), 1);
        map.process_source_floor_lifecycle(10);
        assert!(map.floor_items.is_empty());
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::FloorItem {
                appeared: false,
                item: FloorItemView { ref name, .. },
            }) if name == "灵草"
        ));
    }

    #[test]
    fn floor_pickup_and_visibility_use_the_source_anisotropic_boundaries() {
        let mut map = MapInstance::new("测试地图".into());
        let item = |name: &str| ItemSlot {
            name: name.into(),
            quantity: 1,
            ..ItemSlot::default()
        };

        let x_boundary = map.drop_item(item("横向"), 1_200, 1_000, String::new());
        assert!(map
            .pickup_item(&x_boundary, 1_000, 1_000, "玩家", None)
            .is_ok());
        let y_boundary = map.drop_item(item("纵向"), 1_000, 1_100, String::new());
        assert!(map
            .pickup_item(&y_boundary, 1_000, 1_000, "玩家", None)
            .is_ok());
        let truncated_shell = map.drop_item(item("截断边界"), 1_200, 1_010, String::new());
        assert!(map
            .pickup_item(&truncated_shell, 1_000, 1_000, "玩家", None)
            .is_ok());
        let rejected_201 = map.drop_item(item("二百零一"), 1_201, 1_000, String::new());
        assert_eq!(
            map.pickup_item(&rejected_201, 1_000, 1_000, "玩家", None)
                .err(),
            Some("pickup-out-of-range")
        );
        let beyond_y = map.drop_item(item("纵向外"), 1_000, 1_101, String::new());
        assert!(map
            .pickup_item(&beyond_y, 1_000, 1_000, "玩家", None)
            .is_err());

        map.drop_item(item("可见"), 2_023, 1_767, String::new());
        map.drop_item(item("横向边界外"), 2_024, 1_000, String::new());
        map.drop_item(item("纵向边界外"), 1_000, 1_768, String::new());
        let visible =
            map.floor_item_views_in(&crate::world::ClientView::player_centred(1_000, 1_000));
        assert_eq!(
            visible
                .iter()
                .map(|floor| floor.name.as_str())
                .collect::<Vec<_>>(),
            ["二百零一", "纵向外", "可见"]
        );
    }

    #[tokio::test]
    async fn floor_lifecycle_advances_only_on_the_global_ten_second_pass() {
        let mut source_world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        map.drop_item(
            ItemSlot {
                name: "灵草".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
            1_000,
            1_000,
            "伤害最高者".into(),
        );
        let mut events = map.observe();
        source_world.maps.insert(map.name.clone(), map);
        let world = crate::world::share(source_world);

        for _ in 0..9 {
            tick_once(&world).await;
        }
        {
            let world = world.lease().await;
            let floor = &world.maps["测试地图"].floor_items[0];
            assert_eq!((floor.protect_ticks, floor.life_ticks), (30, 90));
            assert_eq!(floor.owner, "伤害最高者");
        }

        tick_once(&world).await;
        {
            let world = world.lease().await;
            let floor = &world.maps["测试地图"].floor_items[0];
            assert_eq!((floor.protect_ticks, floor.life_ticks), (20, 80));
        }
        for _ in 0..20 {
            tick_once(&world).await;
        }
        {
            let world = world.lease().await;
            let floor = &world.maps["测试地图"].floor_items[0];
            assert!(floor.owner.is_empty());
            assert_eq!((floor.protect_ticks, floor.life_ticks), (0, 60));
        }
        for _ in 0..60 {
            tick_once(&world).await;
        }
        assert!(world.lease().await.maps["测试地图"].floor_items.is_empty());
        // The ninety ticks cross minute-script passes, whose timed-event
        // broadcasts (world messages, depending on the local time the test
        // runs at) share the map channel; only floor events matter here.
        let mut floor_events = Vec::new();
        loop {
            match events.try_recv() {
                Ok(event @ S2cMsg::FloorItem { .. }) => floor_events.push(event),
                Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
        assert!(matches!(
            floor_events.first(),
            Some(S2cMsg::FloorItem {
                appeared: false,
                item: FloorItemView { name, .. },
            }) if name == "灵草"
        ));
    }

    #[test]
    fn entity_commands_require_runtime_identity_and_current_map() {
        let mut world = validation_world();
        let mut talker = instance("东施", "npc-spawn/华东/杭州城/001");
        talker.entity_kind = EntityKind::FriendlyNpc;
        talker.interaction = EntityInteraction::Talk;
        talker.source_action = 0;
        talker.x = 1_199;
        talker.y = 1_099;
        talker.hp = 0;
        let talker_id = talker.id.clone();

        let mut remote = instance("远处居民", "npc-spawn/华东/太湖/001");
        remote.entity_kind = EntityKind::FriendlyNpc;
        remote.interaction = EntityInteraction::Talk;
        remote.source_action = 0;
        remote.x = 1_000;
        remote.y = 1_000;
        let remote_id = remote.id.clone();

        let mut hangzhou = MapInstance::new("杭州城".to_string());
        hangzhou.npcs.push(talker);
        let mut taihu = MapInstance::new("太湖".to_string());
        taihu.npcs.push(remote);
        world.maps.insert(hangzhou.name.clone(), hangzhou);
        world.maps.insert(taihu.name.clone(), taihu);

        assert_eq!(
            world
                .validate_entity_target("杭州城", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
                .map(|npc| npc.template.name.as_str()),
            Ok("东施")
        );
        assert_eq!(
            world
                .validate_entity_target("杭州城", 1_000, 1_000, "东施", EntityIntent::Talk,)
                .unwrap_err(),
            EntityTargetError::UnknownOrCrossMapEntity
        );
        assert_eq!(
            world
                .validate_entity_target("杭州城", 1_000, 1_000, &remote_id, EntityIntent::Talk,)
                .unwrap_err(),
            EntityTargetError::UnknownOrCrossMapEntity
        );
        assert_eq!(
            world
                .validate_entity_target("不存在", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
                .unwrap_err(),
            EntityTargetError::UnknownMap
        );
    }

    #[test]
    fn entity_commands_enforce_source_kind_state_and_rectangular_ranges() {
        let mut world = validation_world();
        let mut talker = instance("居民", "npc-spawn/test/talker");
        talker.entity_kind = EntityKind::FriendlyNpc;
        talker.interaction = EntityInteraction::Talk;
        talker.source_action = 0;
        talker.x = 1_199;
        talker.y = 1_099;
        talker.hp = 0;
        let talker_id = talker.id.clone();

        let mut enemy = instance("山贼", "npc-spawn/test/enemy");
        enemy.x = 1_128;
        enemy.y = 1_064;
        let enemy_id = enemy.id.clone();

        let mut task_object = instance("矿石", "npc-spawn/test/task-object");
        task_object.entity_kind = EntityKind::TaskObject;
        task_object.interaction = EntityInteraction::Dig;
        task_object.source_action = 4;
        task_object.x = 1_128;
        task_object.y = 1_064;
        task_object.hp = 0;
        let task_object_id = task_object.id.clone();

        let mut map = MapInstance::new("测试地图".to_string());
        map.npcs.extend([talker, enemy, task_object]);
        world.maps.insert(map.name.clone(), map);

        assert!(world
            .validate_entity_target("测试地图", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
            .is_ok());
        assert_eq!(
            world
                .validate_entity_target("测试地图", 999, 1_000, &talker_id, EntityIntent::Talk,)
                .unwrap_err(),
            EntityTargetError::OutOfRange
        );
        assert_eq!(
            world
                .validate_entity_target("测试地图", 1_000, 999, &talker_id, EntityIntent::Talk,)
                .unwrap_err(),
            EntityTargetError::OutOfRange
        );
        assert!(world
            .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Attack,)
            .is_ok());
        assert_eq!(
            world
                .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Item,)
                .unwrap_err(),
            EntityTargetError::InvalidState
        );
        assert_eq!(
            world
                .validate_entity_target("测试地图", 999, 1_000, &enemy_id, EntityIntent::Attack,)
                .unwrap_err(),
            EntityTargetError::OutOfRange
        );
        assert_eq!(
            world
                .validate_entity_target("测试地图", 1_000, 999, &enemy_id, EntityIntent::Attack,)
                .unwrap_err(),
            EntityTargetError::OutOfRange
        );
        assert_eq!(
            world
                .validate_entity_target("测试地图", 1_000, 1_000, &talker_id, EntityIntent::Attack,)
                .unwrap_err(),
            EntityTargetError::WrongKind
        );
        assert_eq!(
            world
                .validate_entity_target(
                    "测试地图",
                    1_000,
                    1_000,
                    &task_object_id,
                    EntityIntent::Item,
                )
                .unwrap_err(),
            EntityTargetError::WrongKind
        );
        assert!(world
            .validate_entity_target("测试地图", 1_000, 1_000, &task_object_id, EntityIntent::Dig,)
            .is_ok());

        let map = world.maps.get_mut("测试地图").unwrap();
        let enemy = map.find_npc_mut(&enemy_id).unwrap();
        enemy.state = EntityState::Dead;
        enemy.hp = 0;
        enemy.relive_timer = 30;
        assert_eq!(
            world
                .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Attack,)
                .unwrap_err(),
            EntityTargetError::InvalidState
        );
        assert!(world
            .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Item,)
            .is_ok());
    }

    #[test]
    fn physical_attack_ignores_an_obstacle_inside_the_source_hit_rectangle() {
        // Arrange
        let mut world = validation_world();
        let mut values = vec![0; 64 * 64];
        // Player (1000,1000) is in cell (15,31), target (1128,1000) is in
        // cell (17,31), and this wall occupies the crossed middle cell.
        values[31 * 64 + 16] = crate::passability::MAP_OBST;
        world
            .data_mut()
            .passability
            .insert_test_map("阻挡地图", 64, 64, values);
        let mut enemy = instance("墙后山贼", "npc-spawn/test/blocked-enemy");
        enemy.x = 1_128;
        enemy.y = 1_000;
        let enemy_id = enemy.id.clone();
        let mut map = MapInstance::new("阻挡地图".into());
        map.npcs.push(enemy);
        world.maps.insert(map.name.clone(), map);

        // Act
        let result = world.validate_basic_attack_target("阻挡地图", 1_000, 1_000, &enemy_id);

        // Assert
        assert!(result.is_ok(), "RecvNpcBeAttack checks only the 128x64 box");
    }

    #[test]
    fn physical_player_attack_ignores_obstacles_like_recv_spc_be_attack() {
        let mut world = validation_world();
        let mut values = vec![0; 64 * 64];
        values[31 * 64 + 16] = crate::passability::MAP_OBST;
        world
            .data_mut()
            .passability
            .insert_test_map("阻挡比武地图", 64, 64, values);
        world.maps.insert(
            "阻挡比武地图".into(),
            MapInstance::new("阻挡比武地图".into()),
        );
        let mut target = PlayerState::default();
        target.name = "墙后对手".into();
        target.location.map = "阻挡比武地图".into();
        target.location.x = 1_128;
        target.location.y = 1_000;
        target.pools.life = 100;
        target.derived.life_max = 100;
        let target_id = player_entity_id(&target.name);
        world.online.insert(target.name.clone(), target);

        // Source RecvSpcBeAttack checks only the 128x64 box.
        assert!(world
            .validate_basic_player_target("阻挡比武地图", 1_000, 1_000, &target_id)
            .is_ok());
    }

    #[test]
    fn snapshot_exposes_template_spawn_and_runtime_identity() {
        let npc = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
        let view = npc_view(&npc);

        assert_eq!(view.template_id, "npc-template/npc-list/花蝴蝶");
        assert_eq!(view.spawn_id, "npc-spawn/华东/杭州城/001");
        assert_eq!(view.id, "entity/npc-spawn/华东/杭州城/001");
        assert_eq!(view.entity_kind, EntityKind::Enemy);
        assert_eq!(view.chr_file, "/char/test.chr");
        assert_eq!(view.direction, 3);
        assert_eq!(view.state, EntityState::Stand);
        assert_eq!(view.interaction, EntityInteraction::PassiveAttack);
        assert_eq!((view.anchor_x, view.anchor_y), (160, 180));
        assert!(view.has_anchor);
        assert_eq!((view.home_x, view.home_y), (10, 20));
    }

    #[test]
    fn nearby_snapshot_includes_other_players_with_source_boundaries() {
        let mut world = validation_world();
        world
            .maps
            .insert("杭州城".into(), MapInstance::new("杭州城".into()));

        let mut observer = PlayerState::default();
        observer.name = "观察者".into();
        observer.location.map = "杭州城".into();
        observer.location.x = 10_000;
        observer.location.y = 8_000;
        world.online.insert(observer.name.clone(), observer.clone());

        let mut visible = PlayerState::default();
        visible.name = "同伴".into();
        visible.location.map = "杭州城".into();
        visible.location.x = observer.location.x + SOURCE_NPC_VIEW_WIDTH - 1;
        visible.location.y = observer.location.y + SOURCE_NPC_VIEW_HEIGHT - 1;
        visible.profile.profession = xlqy3_shared::models::Profession::Taoist;
        visible.profile.gender = xlqy3_shared::models::Gender::Female;
        visible.progress.level = 23;
        visible.derived.speed = 6;
        visible.pools.life = 321;
        visible.derived.life_max = 400;
        world.online.insert(visible.name.clone(), visible);

        let mut boundary = PlayerState::default();
        boundary.name = "边界外".into();
        boundary.location.map = "杭州城".into();
        boundary.location.x = observer.location.x + SOURCE_NPC_VIEW_WIDTH;
        boundary.location.y = observer.location.y;
        world.online.insert(boundary.name.clone(), boundary);

        let entities = world.visible_entities_at(
            "杭州城",
            observer.location.x,
            observer.location.y,
            &observer.name,
        );
        assert_eq!(entities.len(), 1);
        let player = &entities[0];
        assert_eq!(player.id, player_entity_id("同伴"));
        assert_eq!(player.entity_kind, EntityKind::Player);
        assert_eq!(player.name, "同伴");
        assert_eq!(player.profession, 2);
        assert_eq!(player.gender, 1);
        assert_eq!(player.level, 23);
        assert_eq!(player.speed, 6);
        assert_eq!((player.hp, player.hp_max), (321, 400));
        assert_eq!(player.state, EntityState::Stand);

        let mut sitting = world.online["同伴"].clone();
        sitting.actor.entity_state = EntityState::Sit;
        assert_eq!(player_view(&sitting, &world.data).state, EntityState::Sit);
    }

    #[test]
    fn session_snapshot_introduces_distant_same_map_teammates_but_not_other_players() {
        // Arrange: source SendSpcToTeam supplements SendMapMpc after map entry.
        let mut world = validation_world();
        world
            .maps
            .insert("杭州城".into(), MapInstance::new("杭州城".into()));
        let observer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(observer.name.clone(), observer.clone());
        world.parties.create(&observer).expect("source party");
        for (name, map, teammate) in [
            ("同图队友", "杭州城", true),
            ("异图队友", "太湖", true),
            ("同图非队友", "杭州城", false),
        ] {
            let peer = PlayerState {
                name: name.into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: map.into(),
                    x: 5_000,
                    y: 100,
                    ..Default::default()
                },
                ..PlayerState::default()
            };
            if teammate {
                world
                    .parties
                    .accept_invite(&observer.name, &peer)
                    .expect("existing teammate");
            }
            world.online.insert(name.into(), peer);
        }

        // Act
        let entities = world.visible_entities_at("杭州城", 100, 100, &observer.name);
        let visibility = SessionVisibility::new(&observer.name, "杭州城", 100, 100, &entities);

        // Assert: the client knows the distant teammate, while the map-event
        // near list remains strict and cannot leak arbitrary broadcasts.
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].name, "同图队友");
        assert!(visibility.source_npc_visible("杭州城", &entities[0].id));
        assert!(visibility
            .clone()
            .filter_map_event(
                S2cMsg::NpcUpdate {
                    id: entities[0].id.clone(),
                    hp: 50,
                },
                "杭州城",
                100,
                100,
            )
            .is_none());
    }

    #[test]
    fn former_teammate_does_not_receive_future_distant_run_relay() {
        // Arrange: a prior source team introduction is an actor-lifecycle
        // fact, but the relay population is the *current* party roster.
        let mut world = validation_world();
        let actor = PlayerState {
            name: "队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let peer = PlayerState {
            name: "前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: actor.location.map.clone(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(actor.name.clone(), actor.clone());
        world.online.insert(peer.name.clone(), peer.clone());
        world.parties.create(&actor).expect("source party");
        world
            .parties
            .accept_invite(&actor.name, &peer)
            .expect("source teammate");
        world.parties.leave(&peer.name).expect("leave source team");
        let (sender, mut receiver) = mpsc::unbounded_channel();
        world.mailboxes.messages.attach(peer.name.clone(), sender);
        let run = S2cMsg::PlayerRun {
            id: player_entity_id(&actor.name),
            x: 100,
            y: 100,
            dest_x: 400,
            dest_y: 100,
            speed: 2,
        };

        // Act
        world.publish_same_map_team_event(&actor, &run);

        // Assert
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn nearby_and_party_views_project_the_same_source_passive_life_maximum() {
        let mut world = validation_world();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        world.data_mut().skills = crate::skills::SkillCatalogue::load(&data);
        world
            .maps
            .insert("杭州城".into(), MapInstance::new("杭州城".into()));

        let mut player = PlayerState {
            name: "本命道友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 400,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 400,
                dander_max: 400,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                profession: xlqy3_shared::models::Profession::Taoist,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.skills.push(xlqy3_shared::models::SkillEntry {
            skill_id: "道家/符术/016".into(),
            name: "本命真源".into(),
            level: 0,
            exp: 0,
            cooldown_ticks: 0,
        });

        let base = player_view(&player, &world.data);
        assert_eq!(base.hp_max, 400);
        world
            .parties
            .create_with_life_max(&player, base.hp_max)
            .expect("create source party");
        world.online.insert(player.name.clone(), player.clone());

        player.skills[0].level = 1;
        world.online.insert(player.name.clone(), player.clone());
        let nearby = world.visible_entities_at("杭州城", 1_000, 1_000, "观察者");
        assert_eq!(nearby.len(), 1);
        assert_eq!(nearby[0].hp_max, 600);
        assert_eq!(
            player.derived.life_max, 400,
            "public projection must not overwrite the equipment/base checkpoint",
        );

        let team = world
            .sync_party_player_projection(&player)
            .expect("refresh source party row");
        assert!(matches!(
            team,
            S2cMsg::TeamUpdate { ref members, .. }
                if members.len() == 1
                    && members[0].name == player.name
                    && members[0].life_max == 600
        ));
        assert!(
            world.sync_party_player_projection(&player).is_none(),
            "an unchanged derived projection must not rebroadcast the party row",
        );
    }

    #[test]
    fn nearby_player_lifecycle_is_visible_only_after_introduction() {
        let mut player = PlayerState::default();
        player.name = "同伴".into();
        player.location.map = "杭州城".into();
        player.location.x = 1_000;
        player.location.y = 1_000;
        let view = player_view_with(&player, &crate::skills::SkillCatalogue::default(), None);
        let id = view.id.clone();
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[view]);

        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::PlayerRun {
                    id: id.clone(),
                    x: 1_000,
                    y: 1_000,
                    dest_x: 1_128,
                    dest_y: 1_032,
                    speed: 4,
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::PlayerRun { .. })
        ));
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::PlayerStand {
                    id: id.clone(),
                    x: 1_128,
                    y: 1_032,
                    direction: 7,
                    appearance_action: 0,
                    contact_name: String::new(),
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::PlayerStand { .. })
        ));
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::PlayerSit { id: id.clone() },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::PlayerSit { .. })
        ));
        assert!(visibility
            .filter_map_event(
                S2cMsg::PlayerRun {
                    id: player_entity_id("未知"),
                    x: 0,
                    y: 0,
                    dest_x: 1,
                    dest_y: 1,
                    speed: 4,
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                S2cMsg::PlayerRun {
                    id: player_entity_id("观察者"),
                    x: 0,
                    y: 0,
                    dest_x: 1,
                    dest_y: 1,
                    speed: 4,
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                S2cMsg::PlayerRun {
                    id: id.clone(),
                    x: 1_000 + SOURCE_PLAYER_BROADCAST_WIDTH,
                    y: 1_000,
                    dest_x: 2_400,
                    dest_y: 1_000,
                    speed: 4,
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                S2cMsg::PlayerStand {
                    id,
                    x: 1_000,
                    y: 1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT,
                    direction: 0,
                    appearance_action: 0,
                    contact_name: String::new(),
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
    }

    fn action_result(actor_id: &str, target_id: &str) -> S2cMsg {
        S2cMsg::ActionResult {
            kind: ActionKind::BasicAttack,
            result: ActionResultKind::Hit,
            actor_id: actor_id.into(),
            target_id: target_id.into(),
            ability: "普通攻击".into(),
            actor_x: 1_000,
            actor_y: 1_000,
            target_x: 1_064,
            target_y: 1_032,
            direction: 3,
            damage: 10,
            target_life: 90,
            target_life_max: 100,
            critical: false,
            item_name: String::new(),
            quantity: 0,
            map_id: "杭州城".into(),
            reason: String::new(),
            skill_id: String::new(),
            client_action_id: 0,
        }
    }

    fn skill_presentation(actor_id: &str, target_id: &str) -> S2cMsg {
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::Released,
            cast_id: "18446744073709551615".into(),
            geometry_seed: "9007199254740993".into(),
            actor_id: actor_id.into(),
            target_id: target_id.into(),
            skill_id: "儒家/火系/014".into(),
            level: 1,
            actor_x: 1_000,
            actor_y: 1_000,
            target_x: 1_064,
            target_y: 1_032,
            direction: 3,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            map_id: "杭州城".into(),
            timer_carry: 0,
            duration_ms: 0,
        }
    }

    fn actor_effect_presentation(actor_id: &str, x: u16, y: u16) -> S2cMsg {
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            cast_id: "task-effect:actor:1".into(),
            geometry_seed: "task-effect:actor:1".into(),
            actor_id: actor_id.into(),
            target_id: String::new(),
            skill_id: "效果/烟花/001".into(),
            level: 1,
            actor_x: x,
            actor_y: y,
            target_x: x,
            target_y: y,
            direction: 3,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            map_id: "杭州城".into(),
            timer_carry: 0,
            duration_ms: 0,
        }
    }

    #[test]
    fn action_results_are_visible_only_for_known_actors_or_the_local_target() {
        let nearby = player_entity_id("同伴");
        let viewer = player_entity_id("观察者");
        let mut nearby_player = PlayerState::default();
        nearby_player.name = "同伴".into();
        nearby_player.location.map = "杭州城".into();
        nearby_player.location.x = 1_000;
        nearby_player.location.y = 1_000;
        let mut visibility = SessionVisibility::new(
            "观察者",
            "杭州城",
            1_000,
            1_000,
            &[player_view_with(
                &nearby_player,
                &crate::skills::SkillCatalogue::default(),
                None,
            )],
        );

        assert!(visibility
            .filter_map_event(
                action_result(&nearby, "entity/npc/target"),
                "杭州城",
                1_000,
                1_000,
            )
            .is_some());
        assert!(visibility
            .filter_map_event(
                action_result("entity/npc/unintroduced", &viewer),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        let mut accepted = action_result("entity/npc/unintroduced", &viewer);
        if let S2cMsg::ActionResult { result, .. } = &mut accepted {
            *result = ActionResultKind::Accepted;
        }
        assert!(visibility
            .filter_map_event(accepted, "杭州城", 1_000, 1_000)
            .is_some());
        assert!(visibility
            .filter_map_event(
                action_result("entity/npc/unintroduced", "entity/npc/target",),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                action_result(&viewer, "entity/npc/target"),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());

        let mut self_death = action_result(&viewer, &viewer);
        if let S2cMsg::ActionResult { kind, result, .. } = &mut self_death {
            *kind = ActionKind::Death;
            *result = ActionResultKind::Killed;
        }
        assert!(visibility
            .filter_map_event(self_death, "杭州城", 1_000, 1_000)
            .is_none());
    }

    #[test]
    fn skill_presentations_are_visible_only_for_known_actors_or_the_local_target() {
        let nearby = player_entity_id("同伴");
        let viewer = player_entity_id("观察者");
        let mut nearby_player = PlayerState::default();
        nearby_player.name = "同伴".into();
        nearby_player.location.map = "杭州城".into();
        nearby_player.location.x = 1_000;
        nearby_player.location.y = 1_000;
        let mut visibility = SessionVisibility::new(
            "观察者",
            "杭州城",
            1_000,
            1_000,
            &[player_view_with(
                &nearby_player,
                &crate::skills::SkillCatalogue::default(),
                None,
            )],
        );

        assert!(visibility
            .filter_map_event(
                skill_presentation(&nearby, "entity/npc/target"),
                "杭州城",
                1_000,
                1_000,
            )
            .is_some());
        assert!(visibility
            .filter_map_event(
                skill_presentation("entity/player/远方", "entity/npc/target"),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                skill_presentation("entity/player/施术者", &viewer),
                "杭州城",
                1_000,
                1_000,
            )
            .is_some());
        assert!(visibility
            .filter_map_event(
                skill_presentation(&viewer, "entity/npc/target"),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
    }

    #[test]
    fn actor_effects_require_the_known_owner_and_strict_source_send_rectangle() {
        let nearby = player_entity_id("同伴");
        let viewer = player_entity_id("观察者");
        let mut nearby_player = PlayerState::default();
        nearby_player.name = "同伴".into();
        nearby_player.location.map = "杭州城".into();
        nearby_player.location.x = 1_000;
        nearby_player.location.y = 1_000;
        let mut visibility = SessionVisibility::new(
            "观察者",
            "杭州城",
            1_000,
            1_000,
            &[player_view_with(
                &nearby_player,
                &crate::skills::SkillCatalogue::default(),
                None,
            )],
        );

        assert!(visibility
            .filter_map_event(
                actor_effect_presentation(
                    &nearby,
                    1_000 + SOURCE_PLAYER_BROADCAST_WIDTH - 1,
                    1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT - 1,
                ),
                "杭州城",
                1_000,
                1_000,
            )
            .is_some());
        assert!(visibility
            .filter_map_event(
                actor_effect_presentation(&nearby, 1_000 + SOURCE_PLAYER_BROADCAST_WIDTH, 1_000,),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                actor_effect_presentation(&nearby, 1_000, 1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT,),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                actor_effect_presentation("entity/player/未知", 1_000, 1_000),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                actor_effect_presentation(&viewer, 1_000, 1_000),
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
    }

    #[test]
    fn dead_player_views_are_never_rendered_as_mounted_stand() {
        let mut player = PlayerState::default();
        player.name = "倒下的少侠".into();
        player.pools.life = 0;
        player.actor.dead = true;
        player.mount_active = true;
        player.derived.mount_id = 1;
        player.inventory.equip[8] = Some(xlqy3_shared::models::ItemSlot {
            name: "浮云".into(),
            quantity: 1,
            enchant: 0,
            bound: false,
            ..xlqy3_shared::models::ItemSlot::default()
        });

        let view = player_view_with(&player, &crate::skills::SkillCatalogue::default(), None);
        assert_eq!(view.state, EntityState::Dead);
        assert!(!view.mounted);
    }

    #[test]
    fn client_player_snapshot_follows_the_retained_visibility_lifecycle() {
        let mut teammate = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 1_100,
                y: 1_100,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 41,
                ..Default::default()
            },
            profile: xlqy3_shared::models::PlayerProfile {
                gender: xlqy3_shared::models::Gender::Female,
                profession: xlqy3_shared::models::Profession::Scholar,
                asc_class: xlqy3_shared::models::AscClass::Second,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let catalogue = crate::skills::SkillCatalogue::default();
        let initial = player_view_with(&teammate, &catalogue, None);
        let id = initial.id.clone();
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[initial]);
        let mut viewer = PlayerState::default();
        viewer.quests.task_state.source_values.insert(
            "好友列表".into(),
            std::collections::BTreeMap::from([("队友".into(), 137)]),
        );

        let mut snapshot = SourceConnectionSnapshot::default();
        snapshot.attach_client_visibility(&visibility, &viewer);
        assert_eq!(
            snapshot.client_players,
            Some(vec![SourceClientPlayerSnapshot {
                name: "队友".into(),
                gender: 1,
                level: 41,
                profession: 1,
                asc_class: 2,
            }])
        );
        assert_eq!(
            snapshot.client_friends,
            Some(vec![SourceClientFriendSnapshot {
                name: "队友".into(),
                favor: 137,
                other_favor: 137,
            }])
        );

        teammate.progress.level = 42;
        teammate.profile.profession = xlqy3_shared::models::Profession::Taoist;
        teammate.profile.asc_class = xlqy3_shared::models::AscClass::Third;
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcChanged {
                    npc: player_view_with(&teammate, &catalogue, None)
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcChanged { .. })
        ));
        snapshot.attach_client_visibility(&visibility, &viewer);
        assert_eq!(
            snapshot.client_players,
            Some(vec![SourceClientPlayerSnapshot {
                name: "队友".into(),
                gender: 1,
                level: 42,
                profession: 2,
                asc_class: 3,
            }])
        );

        assert!(matches!(
            visibility.filter_map_event(S2cMsg::NpcDespawned { id }, "杭州城", 1_000, 1_000,),
            Some(S2cMsg::NpcDespawned { .. })
        ));
        snapshot.attach_client_visibility(&visibility, &viewer);
        assert_eq!(snapshot.client_players, Some(Vec::new()));
    }

    #[test]
    fn near_refresh_keeps_the_widest_zoomed_view_inside_the_introduction_box() {
        // Arrange: the 50% client view half extents plus the source margin.
        let margin_x = SOURCE_NPC_VIEW_WIDTH / 2 - 400;
        let margin_y = SOURCE_NPC_VIEW_HEIGHT / 2 - 300;
        let (origin_x, origin_y) = (5_000_u16, 5_000_u16);
        let visibility = SessionVisibility::new("观察者", "杭州城", origin_x, origin_y, &[]);

        // Act: the farthest a player gets from the origin without a refresh.
        let far_x = (origin_x..origin_x + 1_024)
            .take_while(|x| !visibility.needs_refresh("杭州城", *x, origin_y))
            .last()
            .unwrap();
        let far_y = (origin_y..origin_y + 768)
            .take_while(|y| !visibility.needs_refresh("杭州城", origin_x, *y))
            .last()
            .unwrap();

        // Assert: the zoomed view edge (+margin) is still introduced there,
        // and at 100% the source threshold margin is unchanged or larger.
        assert_eq!(WIDEST_CLIENT_VIEW_HALF_X, 800);
        assert_eq!(WIDEST_CLIENT_VIEW_HALF_Y, 600);
        assert!(far_x - origin_x + WIDEST_CLIENT_VIEW_HALF_X + margin_x <= SOURCE_NPC_VIEW_WIDTH);
        assert!(far_y - origin_y + WIDEST_CLIENT_VIEW_HALF_Y + margin_y <= SOURCE_NPC_VIEW_HEIGHT);
        assert_eq!((far_x - origin_x, far_y - origin_y), (112, 84));
    }

    #[test]
    fn session_visibility_uses_source_refresh_and_view_boundaries() {
        let mut npc = instance("花蝴蝶", "npc-spawn/test/visible");
        npc.x = 1_000;
        npc.y = 1_000;
        let view = npc_view(&npc);
        let visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[view]);

        assert!(!visibility.needs_refresh("杭州城", 1_112, 1_000));
        assert!(visibility.needs_refresh("杭州城", 1_113, 1_000));
        assert!(!visibility.needs_refresh("杭州城", 1_000, 1_084));
        assert!(visibility.needs_refresh("杭州城", 1_000, 1_085));
        assert!(visibility.needs_refresh("太湖", 1_000, 1_000));

        let view = ClientView::player_centred(1_000, 1_000);
        assert!(!view.introduces(2_024, 1_000));
        assert!(!view.introduces(2_023, 1_768));
        assert!(view.introduces(2_023, 1_767));
    }

    #[test]
    fn session_visibility_converts_map_wide_events_to_convergent_deltas() {
        let mut npc = instance("花蝴蝶", "npc-spawn/test/visible");
        npc.x = 1_000;
        npc.y = 1_000;
        let initial = npc_view(&npc);
        let id = initial.id.clone();
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[initial]);

        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcUpdate {
                    id: id.clone(),
                    hp: 50
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcUpdate { hp: 50, .. })
        ));
        assert!(visibility
            .filter_map_event(
                S2cMsg::NpcUpdate {
                    id: "not-visible".into(),
                    hp: 50
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());

        npc.x = 2_024;
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcChanged { npc: npc_view(&npc) },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcDespawned { id: ref removed }) if removed == &id
        ));

        npc.x = 2_023;
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcChanged {
                    npc: npc_view(&npc)
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcSpawned { .. })
        ));
        npc.direction = 7;
        npc.state = EntityState::Run;
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcChanged { npc: npc_view(&npc) },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcChanged { npc }) if
                npc.direction == 7 && npc.state == EntityState::Run
        ));
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::NpcDespawned { id: id.clone() },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::NpcDespawned { .. })
        ));
        assert!(visibility
            .filter_map_event(S2cMsg::NpcDespawned { id }, "杭州城", 1_000, 1_000,)
            .is_none());
    }

    #[test]
    fn team_introduction_survives_roster_leave_without_a_nearby_refresh() {
        // Arrange: source RecvMapMpc upserts a distant teammate.
        let leader = PlayerState {
            name: "队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let teammate = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: leader.location.map.clone(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility =
            SessionVisibility::new(&leader.name, &leader.location.map, 100, 100, &[]);

        visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });

        // Act: source RecvTeamDel only removes the roster row; it does not
        // immediately delete the previously introduced map actor.
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());

        // Assert
        assert!(visibility.source_npc_visible(&leader.location.map, &view.id));
        assert!(visibility.visible_players.contains_key(&teammate.name));
    }

    #[test]
    fn current_distant_teammate_survives_a_same_map_nearby_refresh() {
        // Arrange: source DeleteMapObject preserves far MPC actors still in
        // the client's TeamList.
        let teammate = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
        visibility.observe_private_event(&S2cMsg::TeamUpdate {
            leader: "观察者".into(),
            members: vec![TeamMember {
                name: teammate.name.clone(),
                level: teammate.progress.level,
                profession: teammate.profile.profession,
                life: teammate.pools.life,
                life_max: teammate.derived.life_max,
                online_client: Default::default(),
                gender: teammate.profile.gender,
            }],
            exp_mode: 0,
            item_mode: 0,
            inspection: None,
        });
        visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });

        // Act
        let replacement = visibility.replace("杭州城", 100, 100, &[]);

        // Assert
        assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. }
            if npcs.len() == 1 && npcs[0].id == view.id));
        assert!(visibility.source_npc_visible("杭州城", &view.id));
    }

    #[test]
    fn former_distant_teammate_is_removed_on_the_next_nearby_refresh() {
        // Arrange: RecvTeamDel alone leaves the actor in the client map, but
        // `更新附近` invokes DeleteMapObject, which prunes far non-TeamList MPCs.
        let teammate = PlayerState {
            name: "前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
        visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());

        // Act
        let replacement = visibility.replace("杭州城", 100, 100, &[]);

        // Assert
        assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. } if npcs.is_empty()));
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[test]
    fn former_teammate_at_source_far_boundary_survives_nearby_refresh() {
        // Arrange: client IsFarAway uses strict > 1024 and > 768, while
        // server SendMapMpc introduces only strictly inside that rectangle.
        let teammate = PlayerState {
            name: "边界前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 1_124,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
        visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());

        // Act
        let replacement = visibility.replace("杭州城", 100, 100, &[]);

        // Assert
        assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. }
            if npcs.len() == 1 && npcs[0].id == view.id));
    }

    #[test]
    fn private_actual_map_leave_removes_a_distant_team_introduction() {
        // Arrange
        let teammate = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);

        // Act: source `RecvSpcLeaveMap` really removes the actor.
        visibility.observe_private_event(&S2cMsg::NpcDespawned {
            id: view.id.clone(),
        });

        // Assert
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
        assert!(!visibility.visible_players.contains_key(&teammate.name));
    }

    #[tokio::test]
    async fn late_map_departure_cannot_erase_new_far_team_actor() {
        // Arrange: a same-map teleport sends old near departure on the map
        // channel and new far introduction on the private team channel.
        let near = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut far = near.clone();
        far.location.x = 5_000;
        let skills = crate::skills::SkillCatalogue::default();
        let near_view = player_view_with(&near, &skills, None);
        let far_view = player_view_with(&far, &skills, None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[near_view]);
        visibility.observe_private_event(&S2cMsg::TeamUpdate {
            leader: "观察者".into(),
            members: vec![TeamMember {
                name: far.name.clone(),
                level: far.progress.level,
                profession: far.profile.profession,
                life: far.pools.life,
                life_max: far.derived.life_max,
                online_client: Default::default(),
                gender: far.profile.gender,
            }],
            exp_mode: 0,
            item_mode: 0,
            inspection: None,
        });
        let mut world_state = validation_world();
        world_state.online.insert(far.name.clone(), far.clone());
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let introduced = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned {
                npc: far_view.clone(),
            },
        )
        .await;
        assert!(matches!(introduced.as_slice(), [S2cMsg::NpcSpawned { .. }]));
        // A later ordinary position update crosses the near boundary again
        // before the old map departure drains.
        world
            .lease()
            .await
            .online
            .get_mut(&far.name)
            .unwrap()
            .location
            .x = 240;

        // Act: cross-channel delivery reverses publication order.
        let late_departure = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: far_view.id.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;

        // Assert: the old near membership is retired, not the new far actor.
        assert!(late_departure.is_none());
        assert!(visibility.source_npc_visible("杭州城", &far_view.id));
        assert_eq!(visibility.visible_players[&far.name].x, far.location.x);
        assert!(visibility.visible_ids.knows(&far_view.id));
    }

    #[tokio::test]
    async fn late_private_departure_cannot_erase_new_near_team_actor() {
        // Arrange: the old far departure is private; the new near spawn is on
        // the map channel and may be selected first by the session loop.
        let far = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut near = far.clone();
        near.location.x = 200;
        let skills = crate::skills::SkillCatalogue::default();
        let far_view = player_view_with(&far, &skills, None);
        let near_view = player_view_with(&near, &skills, None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[far_view]);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut world_state = validation_world();
        world_state
            .online
            .insert(viewer.name.clone(), viewer.clone());
        world_state.online.insert(near.name.clone(), near.clone());
        world_state.parties.create(&viewer).expect("source party");
        world_state
            .parties
            .accept_invite(&viewer.name, &near)
            .expect("source teammate");
        let world = crate::world::share(world_state);
        let new_spawn = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcSpawned {
                    npc: near_view.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;
        assert!(matches!(new_spawn, Some(S2cMsg::NpcChanged { .. })));
        // A later ordinary position update crosses back to far before the
        // old private departure drains.
        world
            .lease()
            .await
            .online
            .get_mut(&near.name)
            .unwrap()
            .location
            .x = 5_000;

        // Act
        let late_departure = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcDespawned {
                id: near_view.id.clone(),
            },
        )
        .await;

        // Assert
        assert!(late_departure.is_empty());
        assert!(visibility.source_npc_visible("杭州城", &near_view.id));
        assert_eq!(visibility.visible_players[&near.name].x, near.location.x);
    }

    #[tokio::test]
    async fn two_rapid_same_map_teleports_cannot_erase_final_near_team_actor() {
        // Arrange: both map packets can drain before either private packet.
        // Source emits near departure / far introduction, then far departure /
        // near introduction on one ordered link; our two queues do not.
        let observer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let near = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: observer.location.map.clone(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut far = near.clone();
        far.location.x = 5_000;
        let skills = crate::skills::SkillCatalogue::default();
        let near_view = player_view_with(&near, &skills, None);
        let far_view = player_view_with(&far, &skills, None);
        let mut world_state = validation_world();
        world_state
            .online
            .insert(observer.name.clone(), observer.clone());
        world_state.online.insert(near.name.clone(), near.clone());
        world_state.parties.create(&observer).expect("source party");
        world_state
            .parties
            .accept_invite(&observer.name, &near)
            .expect("source teammate");
        let world = crate::world::share(world_state);
        let mut viewer = observer.clone();
        let mut visibility = SessionVisibility::new(
            &observer.name,
            &observer.location.map,
            observer.location.x,
            observer.location.y,
            &[near_view.clone()],
        );

        // Act: final authority is near, but both old map events are selected
        // ahead of the two private source-team supplements.
        let _ = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: near_view.id.clone(),
                },
                &observer.location.map,
                observer.location.x,
                observer.location.y,
                &world,
            )
            .await;
        let next_near_introduction = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcSpawned {
                    npc: near_view.clone(),
                },
                &observer.location.map,
                observer.location.x,
                observer.location.y,
                &world,
            )
            .await;
        assert!(matches!(
            next_near_introduction,
            Some(S2cMsg::NpcChanged { .. })
        ));
        let _ = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: far_view },
        )
        .await;
        let old_far_departure = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcDespawned {
                id: near_view.id.clone(),
            },
        )
        .await;

        // Assert: a queued departure may not delete the final live actor.
        assert!(old_far_departure.is_empty());
        assert!(visibility.source_npc_visible(&observer.location.map, &near_view.id));
        assert_eq!(visibility.visible_players[&near.name].x, near.location.x);
    }

    #[tokio::test]
    async fn early_map_departure_retains_team_actor_until_far_private_introduction() {
        // Arrange: a same-map near-to-far teleport publishes map departure
        // before the far source-team introduction. The map queue may drain
        // first, while the authoritative player is already far away.
        let observer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let near = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: observer.location.map.clone(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut far = near.clone();
        far.location.x = 5_000;
        let skills = crate::skills::SkillCatalogue::default();
        let near_view = player_view_with(&near, &skills, None);
        let far_view = player_view_with(&far, &skills, None);
        let mut world_state = validation_world();
        world_state
            .online
            .insert(observer.name.clone(), observer.clone());
        world_state.online.insert(far.name.clone(), far.clone());
        world_state.parties.create(&observer).expect("source party");
        world_state
            .parties
            .accept_invite(&observer.name, &far)
            .expect("source teammate");
        let world = crate::world::share(world_state);
        let mut viewer = observer.clone();
        let mut visibility = SessionVisibility::new(
            &observer.name,
            &observer.location.map,
            observer.location.x,
            observer.location.y,
            &[near_view.clone()],
        );

        // Act: the old map departure arrives before the private far spawn.
        let old_departure = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: near_view.id.clone(),
                },
                &observer.location.map,
                observer.location.x,
                observer.location.y,
                &world,
            )
            .await;
        let retained_before_private =
            visibility.source_npc_visible(&observer.location.map, &near_view.id);
        let introduction = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: far_view },
        )
        .await;

        // Assert: the far actor remains continuously addressable and its
        // eventual source-team introduction carries the current position.
        assert!(old_departure.is_none());
        assert!(retained_before_private);
        assert!(
            matches!(introduction.as_slice(), [S2cMsg::NpcSpawned { npc }] if npc.x == far.location.x)
        );
        assert!(visibility.source_npc_visible(&observer.location.map, &near_view.id));
        assert_eq!(visibility.visible_players[&far.name].x, far.location.x);
        assert!(!visibility.visible_ids.knows(&near_view.id));
    }

    #[tokio::test]
    async fn former_teammate_far_departure_is_not_hidden_by_old_map_marker() {
        // Arrange: an old private introduction may leave a one-shot map
        // marker behind when the corresponding map departure drained first.
        // Once the roster ends, a later near-to-far leave has no private
        // supplement and must actually delete the actor.
        let near = PlayerState {
            name: "前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut far = near.clone();
        far.location.x = 5_000;
        let view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        visibility
            .pending_old_map_departures
            .insert(view.id.clone());
        let mut world_state = validation_world();
        world_state.online.insert(far.name.clone(), far);
        let world = crate::world::share(world_state);

        // Act
        let departure = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: view.id.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;

        // Assert
        assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn real_cross_map_departure_is_not_suppressed_by_authoritative_map_filter() {
        // Arrange: even with a pending old-map departure marker, a subsequent
        // real cross-map leave must still remove the presented actor.
        let old = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        let mut far = old.clone();
        far.location.x = 5_000;
        let far_view = player_view_with(&far, &crate::skills::SkillCatalogue::default(), None);
        let mut world_state = validation_world();
        world_state.online.insert(far.name.clone(), far.clone());
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: far_view },
        )
        .await;
        world
            .lease()
            .await
            .online
            .get_mut(&old.name)
            .unwrap()
            .location
            .map = "太湖".into();

        // Act
        let departure = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: view.id.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;

        // Assert
        assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn offline_player_departure_is_not_suppressed_by_authoritative_map_filter() {
        // Arrange: no live projection exists after a true logout.
        let old = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        let world = crate::world::share(validation_world());

        // Act
        let departure = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcDespawned {
                    id: view.id.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;

        // Assert
        assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn real_cross_map_private_departure_removes_far_team_actor() {
        // Arrange: the newer map spawn creates a pending private-departure
        // marker, then the authoritative player really leaves this map.
        let old = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        let mut near = old.clone();
        near.location.x = 200;
        let near_view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
        let mut world_state = validation_world();
        world_state.online.insert(near.name.clone(), near);
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        visibility
            .filter_map_event_with_world(
                S2cMsg::NpcSpawned { npc: near_view },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;
        world
            .lease()
            .await
            .online
            .get_mut(&old.name)
            .unwrap()
            .location
            .map = "太湖".into();

        // Act
        let departure = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcDespawned {
                id: view.id.clone(),
            },
        )
        .await;

        // Assert
        assert!(matches!(
            departure.as_slice(),
            [S2cMsg::NpcDespawned { .. }]
        ));
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn stale_join_introduction_uses_current_same_map_player_position() {
        // Arrange: a team intro was queued before the actor changed position.
        let stale = PlayerState {
            name: "队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut current = stale.clone();
        current.location.x = 5_300;
        let stale_view = player_view_with(&stale, &crate::skills::SkillCatalogue::default(), None);
        let mut world_state = validation_world();
        world_state
            .online
            .insert(current.name.clone(), current.clone());
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);

        // Act
        let delivered = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: stale_view },
        )
        .await;

        // Assert
        assert!(
            matches!(delivered.as_slice(), [S2cMsg::NpcSpawned { npc }] if npc.x == current.location.x)
        );
        assert_eq!(
            visibility.visible_players[&current.name].x,
            current.location.x
        );
    }

    #[tokio::test]
    async fn stale_former_team_intro_cannot_undo_a_nearby_refresh_prune() {
        // Arrange: source roster leave retains the far actor until the next
        // DeleteMapObject-style refresh removes it.
        let former = PlayerState {
            name: "前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&former, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());
        visibility.replace("杭州城", 100, 100, &[]);
        let mut world_state = validation_world();
        world_state
            .online
            .insert(former.name.clone(), former.clone());
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act: an older private introduction is selected after the refresh.
        let delivered = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: view.clone() },
        )
        .await;

        // Assert
        assert!(delivered.is_empty());
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn new_roster_join_allows_introduction_after_former_team_prune() {
        // Arrange
        let teammate = PlayerState {
            name: "重入队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());
        visibility.replace("杭州城", 100, 100, &[]);
        visibility.observe_private_event(&S2cMsg::TeamUpdate {
            leader: "观察者".into(),
            members: vec![TeamMember {
                name: teammate.name.clone(),
                level: teammate.progress.level,
                profession: teammate.profile.profession,
                life: teammate.pools.life,
                life_max: teammate.derived.life_max,
                online_client: Default::default(),
                gender: teammate.profile.gender,
            }],
            exp_mode: 0,
            item_mode: 0,
            inspection: None,
        });
        let mut world_state = validation_world();
        world_state
            .online
            .insert(teammate.name.clone(), teammate.clone());
        let world = crate::world::share(world_state);
        let mut viewer = PlayerState {
            name: "观察者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let delivered = crate::session::prepare_private_session_messages_with_visibility(
            &mut viewer,
            &world,
            &mut visibility,
            S2cMsg::NpcSpawned { npc: view.clone() },
        )
        .await;

        // Assert
        assert!(matches!(delivered.as_slice(), [S2cMsg::NpcSpawned { .. }]));
        assert!(visibility.source_npc_visible("杭州城", &view.id));
    }

    #[tokio::test]
    async fn delayed_first_near_map_introduction_is_not_lost_after_actor_runs_far() {
        // Arrange: no team/private supplement is guaranteed for a player who
        // was near when admitted and only ran away before map delivery.
        let near = PlayerState {
            name: "路人".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 200,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut far = near.clone();
        far.location.x = 5_000;
        let near_view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
        let mut world_state = validation_world();
        world_state.online.insert(far.name.clone(), far);
        let world = crate::world::share(world_state);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);

        // Act
        let introduction = visibility
            .filter_map_event_with_world(
                S2cMsg::NpcSpawned {
                    npc: near_view.clone(),
                },
                "杭州城",
                100,
                100,
                &world,
            )
            .await;

        // Assert: retaining the first introduction preserves source order;
        // later Run/Changed/refresh packets may then move or remove it.
        assert!(matches!(introduction, Some(S2cMsg::NpcSpawned { npc }) if npc.x == near_view.x));
        assert!(visibility.source_npc_visible("杭州城", &near_view.id));
    }

    #[test]
    fn team_introduction_is_cleared_when_the_viewer_enters_another_map() {
        // Arrange
        let teammate = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view]);

        // Act
        let replacement = visibility.replace("太湖", 100, 100, &[]);

        // Assert
        assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. } if npcs.is_empty()));
        assert!(!visibility.source_npc_visible("太湖", &player_entity_id("远队友")));
    }

    #[test]
    fn same_map_enter_resets_stale_introductions_but_nearby_refresh_does_not() {
        // Arrange: unlike UpdateNearList, source RecvSpcEnterMap explicitly
        // frees the current map actor list even when its map name is unchanged.
        let teammate = PlayerState {
            name: "前队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 5_000,
                y: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
        visibility.observe_private_event(&crate::party::Party::dissolved_msg());

        // Act
        visibility.reset_with_items(
            "杭州城",
            crate::world::ClientView::player_centred(100, 100),
            &[],
            &[],
        );

        // Assert
        assert!(!visibility.source_npc_visible("杭州城", &view.id));
        assert!(!visibility.visible_players.contains_key(&teammate.name));
    }

    #[test]
    fn session_visibility_tracks_only_nearby_floor_item_deltas() {
        let item = |id: &str, x: u16, y: u16| FloorItemView {
            id: id.into(),
            name: "狼皮".into(),
            x,
            y,
            owner: String::new(),
            item: ItemSlot {
                name: "狼皮".into(),
                quantity: 1,
                bound: true,
                ..ItemSlot::default()
            },
        };
        let initial = item("initial", 1_000, 1_000);
        let mut visibility = SessionVisibility::new_with_items(
            "观察者",
            "杭州城",
            crate::world::ClientView::player_centred(1_000, 1_000),
            &[],
            std::slice::from_ref(&initial),
        );

        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::FloorItem {
                    item: initial.clone(),
                    appeared: false,
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::FloorItem {
                appeared: false,
                ..
            })
        ));
        assert!(visibility
            .filter_map_event(
                S2cMsg::FloorItem {
                    item: initial,
                    appeared: false,
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());
        assert!(visibility
            .filter_map_event(
                S2cMsg::FloorItem {
                    item: item("outside", 2_024, 1_000),
                    appeared: true,
                },
                "杭州城",
                1_000,
                1_000,
            )
            .is_none());

        let boundary = item("boundary", 2_023, 1_767);
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::FloorItem {
                    item: boundary.clone(),
                    appeared: true,
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::FloorItem {
                appeared: true,
                item: FloorItemView { ref id, .. },
            }) if id == "boundary"
        ));
        assert!(matches!(
            visibility.filter_map_event(
                S2cMsg::FloorItem {
                    item: boundary,
                    appeared: false,
                },
                "杭州城",
                1_000,
                1_000,
            ),
            Some(S2cMsg::FloorItem {
                appeared: false,
                ..
            })
        ));
    }

    #[test]
    fn replacing_visibility_is_atomic_and_resets_the_refresh_origin() {
        let mut npc = instance("蓝蝴蝶", "npc-spawn/test/replacement");
        npc.x = 2_000;
        npc.y = 3_000;
        let replacement = npc_view(&npc);
        let replacement_id = replacement.id.clone();
        let item = FloorItemView {
            id: "drop/replacement".into(),
            name: "狼皮".into(),
            x: 2_000,
            y: 3_000,
            owner: String::new(),
            item: ItemSlot {
                name: "狼皮".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
        };
        let mut visibility = SessionVisibility::new("观察者", "杭州城", 0, 0, &[]);

        let message = visibility.replace_with_items(
            "杭州城",
            crate::world::ClientView::player_centred(2_000, 3_000),
            &[replacement],
            std::slice::from_ref(&item),
        );
        assert!(matches!(
            message,
            S2cMsg::NpcVisibility {
                ref map_id,
                origin_x: 2_000,
                origin_y: 3_000,
                ref npcs,
                ref items,
                ..
            } if map_id == "杭州城"
                && npcs.len() == 1
                && items.len() == 1
                && items[0].id == "drop/replacement"
        ));
        assert!(!visibility.needs_refresh(
            "杭州城",
            2_000 + SOURCE_NEAR_REFRESH_X,
            3_000 + SOURCE_NEAR_REFRESH_Y
        ));
        assert!(visibility
            .filter_map_event(
                S2cMsg::NpcUpdate {
                    id: replacement_id,
                    hp: 75,
                },
                "杭州城",
                2_000,
                3_000,
            )
            .is_some());
        assert!(visibility
            .filter_map_event(
                S2cMsg::FloorItem {
                    item,
                    appeared: false,
                },
                "杭州城",
                2_000,
                3_000,
            )
            .is_some());
    }

    #[test]
    fn replacing_visibility_keeps_locally_rejected_floor_item_hidden() {
        // Arrange
        let item = FloorItemView {
            id: "drop/rejected".into(),
            name: "狼皮".into(),
            x: 1_000,
            y: 1_000,
            owner: String::new(),
            item: ItemSlot {
                name: "狼皮".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
        };
        let mut visibility = SessionVisibility::new_with_items(
            "观察者",
            "杭州城",
            crate::world::ClientView::player_centred(1_000, 1_000),
            &[],
            std::slice::from_ref(&item),
        );
        let removed = visibility.suppress_floor_item("杭州城", &item.id);

        // Act
        let replacement = visibility.replace_with_items(
            "杭州城",
            crate::world::ClientView::player_centred(1_000, 1_000),
            &[],
            std::slice::from_ref(&item),
        );

        // Assert
        assert!(matches!(
            removed,
            Some(S2cMsg::FloorItem {
                appeared: false,
                ..
            })
        ));
        assert!(matches!(
            replacement,
            S2cMsg::NpcVisibility { ref items, .. } if items.is_empty()
        ));
        assert!(visibility.source_floor_items("杭州城").is_empty());
    }

    #[test]
    fn map_transform_and_removal_publish_complete_entity_deltas() {
        let mut map = MapInstance::new("杭州城".into());
        let npc = instance("花蝴蝶", "npc-spawn/test/dynamic");
        let id = npc.id.clone();
        map.npcs.push(npc);
        let mut events = map.observe();

        assert!(map.change_npc(&id, 640, 320, 6, EntityState::Attack));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcChanged { npc })
                if npc.id == id
                    && (npc.x, npc.y) == (640, 320)
                    && npc.direction == 6
                    && npc.state == EntityState::Attack
        ));

        assert!(map.despawn_npc(&id));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id: removed }) if removed == id
        ));
        assert!(map.npcs.is_empty());
        assert!(!map.change_npc(&id, 0, 0, 0, EntityState::Stand));
        assert!(!map.despawn_npc(&id));
    }

    #[test]
    fn source_noncombat_entities_are_visible_without_combat_life() {
        let mut map = MapInstance::new("杭州城".to_string());
        let mut npc = instance("东施", "npc-spawn/华东/杭州城/002");
        npc.entity_kind = EntityKind::FriendlyNpc;
        npc.template_mut().entity_kind = EntityKind::FriendlyNpc;
        npc.hp = 0;
        npc.template_mut().life_max = 0;
        map.npcs.push(npc);

        assert_eq!(map.alive_npcs().len(), 1);
        let original_position = (map.npcs[0].x, map.npcs[0].y);
        let passability = PassabilityMap::new();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        assert!(map
            .process_source_npc_lifecycle(10, &passability, &mut rng)
            .is_empty());
        assert_eq!((map.npcs[0].x, map.npcs[0].y), original_position);
        assert_eq!(map.npcs[0].state, EntityState::Stand);
    }

    #[test]
    fn source_visibility_snapshot_uses_strict_1024_by_768_rectangle() {
        let mut map = MapInstance::new("杭州城".to_string());
        let mut inside = instance("东施", "npc-spawn/inside");
        inside.x = 2_023;
        inside.y = 2_767;
        inside.hp = 0;
        inside.state = EntityState::Dead;
        map.npcs.push(inside);

        let mut x_boundary = instance("西施", "npc-spawn/x-boundary");
        x_boundary.x = 2_024;
        x_boundary.y = 2_000;
        map.npcs.push(x_boundary);

        let mut y_boundary = instance("南施", "npc-spawn/y-boundary");
        y_boundary.x = 2_000;
        y_boundary.y = 2_768;
        map.npcs.push(y_boundary);

        let visible = map.visible_npcs_in(&crate::world::ClientView::player_centred(1_000, 2_000));

        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].spawn_id, "npc-spawn/inside");
        assert_eq!(visible[0].state, EntityState::Dead);
    }

    #[test]
    fn source_detection_filters_kind_action_safe_map_and_hidden_player() {
        let mut map = MapInstance::new("杭州城".to_string());
        let mut aggressive = instance("山鸡", "npc-spawn/华东/杭州城/003");
        aggressive.source_action = 2;
        aggressive.x = 100;
        aggressive.y = 100;
        map.npcs.push(aggressive);

        let mut passive = instance("野兔", "npc-spawn/华东/杭州城/004");
        passive.source_action = 1;
        passive.x = 100;
        passive.y = 100;
        map.npcs.push(passive);

        let mut friendly = instance("东施", "npc-spawn/华东/杭州城/005");
        friendly.entity_kind = EntityKind::FriendlyNpc;
        friendly.source_action = 2;
        friendly.x = 100;
        friendly.y = 100;
        map.npcs.push(friendly);

        let mut player = NpcPlayerSnapshot {
            name: "少侠".into(),
            map: "杭州城".into(),
            x: 100,
            y: 100,
            direction: 0,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: true,
        };
        assert!(map.acquire_active_npcs_for_player(&player).is_empty());
        player.hidden = false;
        map.pk_mode = 0;
        assert!(map.acquire_active_npcs_for_player(&player).is_empty());
        map.pk_mode = 1;

        let acquired = map.acquire_active_npcs_for_player(&player);

        assert_eq!(acquired, vec![map.npcs[0].id.clone()]);
        assert_eq!(map.npcs[0].target_player, "少侠");
        assert!(map.npcs[1].target_player.is_empty());
        assert!(map.npcs[2].target_player.is_empty());
    }

    #[tokio::test]
    async fn source_detection_waits_ten_ticks_and_first_player_not_nearest_wins() {
        let mut world = validation_world();
        let mut map = MapInstance::new("杭州城".into());
        let mut aggressive = instance("山鸡", "npc-spawn/aggro/001");
        aggressive.source_action = 2;
        aggressive.x = 1_000;
        aggressive.y = 1_000;
        aggressive.template_mut().phys_atk = 30;
        map.npcs.push(aggressive);
        world.maps.insert("杭州城".into(), map);

        let mut first = PlayerState::default();
        first.name = "先到者".into();
        first.location.map = "杭州城".into();
        first.location.x = 1_290;
        first.location.y = 1_000;
        first.pools.life = 5;
        let mut nearest = first.clone();
        nearest.name = "最近者".into();
        // Outside the one-second client aggro ellipse (200), still nearer
        // than the first player inside the ten-second 300×200 scan.
        nearest.location.x = 1_250;
        world.online.insert(first.name.clone(), first);
        world.online.insert(nearest.name.clone(), nearest);
        world.register_npc_detection_player("先到者", 0);
        world.register_npc_detection_player("最近者", 0);
        let world = crate::world::share(world);

        for _ in 0..9 {
            tick_once(&world).await;
        }
        assert!(world.lease().await.maps["杭州城"].npcs[0]
            .target_player
            .is_empty());

        tick_once(&world).await;

        let world = world.lease().await;
        assert_eq!(world.maps["杭州城"].npcs[0].target_player, "先到者",);
        assert_eq!(world.online["先到者"].pools.life, 5);
        assert_eq!(world.online["最近者"].pools.life, 5);
    }

    #[tokio::test]
    async fn source_detection_ignores_walls_and_party_membership() {
        let mut world = validation_world();
        let mut cells = vec![0; 8 * 8];
        cells[8 + 2] = crate::passability::MAP_OBST;
        world
            .data_mut()
            .passability
            .insert_test_map("测试地图", 8, 8, cells);

        let mut map = MapInstance::new("测试地图".into());
        let mut enemy = instance("山鸡", "npc-spawn/detection/wall-party");
        enemy.source_action = 2;
        enemy.x = 96;
        enemy.y = 48;
        map.npcs.push(enemy);
        world.maps.insert("测试地图".into(), map);

        let mut leader = PlayerState::default();
        leader.name = "隔墙队长".into();
        leader.location.map = "测试地图".into();
        leader.location.x = 224;
        leader.location.y = 48;
        let mut member = leader.clone();
        member.name = "近处队员".into();
        member.location.x = 97;
        assert!(!world.data.passability.is_segment_passable(
            "测试地图",
            96,
            48,
            leader.location.x,
            leader.location.y,
            false,
        ));
        world.parties.create(&leader).expect("create source party");
        world
            .parties
            .accept_invite(&leader.name, &member)
            .expect("join source party");
        assert!(world.players_share_party(&leader.name, &member.name));
        world.online.insert(leader.name.clone(), leader);
        world.online.insert(member.name.clone(), member);
        world.register_npc_detection_player("隔墙队长", 0);
        world.register_npc_detection_player("近处队员", 0);
        let world = crate::world::share(world);

        for _ in 0..10 {
            tick_once(&world).await;
        }

        assert_eq!(
            world.lease().await.maps["测试地图"].npcs[0].target_player,
            "隔墙队长",
        );
    }

    #[test]
    fn source_idle_heal_target_loss_and_rectangular_boundaries_match() {
        let mut map = MapInstance::new("杭州城".into());
        let mut npc = instance("山鸡", "npc-spawn/idle/001");
        npc.source_action = 2;
        npc.x = 1_000;
        npc.y = 1_000;
        npc.hp = 1;
        npc.state = EntityState::Attack;
        npc.record_contribution("先手", 5);
        let original_position = (npc.x, npc.y);
        map.npcs.push(npc);

        map.process_idle_npcs();
        assert_eq!(map.npcs[0].hp, 34);
        assert_eq!(map.npcs[0].state, EntityState::Stand);
        assert_eq!((map.npcs[0].x, map.npcs[0].y), original_position);
        map.process_idle_npcs();
        map.process_idle_npcs();
        assert_eq!(map.npcs[0].hp, 100);
        assert!(map.npcs[0].contributions.is_empty());

        let edge = NpcPlayerSnapshot {
            name: "边界玩家".into(),
            map: "杭州城".into(),
            x: 1_300,
            y: 1_200,
            direction: 0,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let acquired = map.acquire_active_npcs_for_player(&edge);
        assert_eq!(acquired.len(), 1, "detection includes dx=300, dy=200");
        let players = HashMap::from([(edge.name.clone(), edge)]);
        map.maintain_npc_targets(&players);
        assert!(
            map.npcs[0].target_player.is_empty(),
            "active AI immediately loses a target at dy=200"
        );

        map.npcs[0].target_player = "隐身后".into();
        map.npcs[0].active_ai = true;
        let hidden_after_acquisition = NpcPlayerSnapshot {
            name: "隐身后".into(),
            map: "杭州城".into(),
            x: 1_399,
            y: 1_199,
            direction: 0,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: true,
        };
        map.maintain_npc_targets(&HashMap::from([(
            hidden_after_acquisition.name.clone(),
            hidden_after_acquisition,
        )]));
        assert_eq!(map.npcs[0].target_player, "隐身后");
    }

    #[test]
    fn active_npc_physical_and_magic_cadence_matches_source_timer_order() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 8, 8, vec![0; 8 * 8]);
        let target = NpcPlayerSnapshot {
            name: "少侠".into(),
            map: "测试地图".into(),
            x: 130,
            y: 48,
            direction: 0,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(target.name.clone(), target)]);
        let mut map = MapInstance::new("测试地图".into());
        let mut npc = instance("山鸡", "npc-spawn/ai/cadence");
        npc.x = 96;
        npc.y = 48;
        npc.target_player = "少侠".into();
        npc.active_ai = true;
        npc.template_mut().attack_interval_secs = 2;
        map.npcs.push(npc);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        let first = map.process_active_npcs(&players, &passability, &mut rng);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].attack_kind, NpcAttackKind::Physical);
        assert_eq!(map.npcs[0].state, EntityState::Attack);
        assert!(map
            .process_active_npcs(&players, &passability, &mut rng)
            .is_empty());
        let third = map.process_active_npcs(&players, &passability, &mut rng);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].attack_kind, NpcAttackKind::Physical);

        map.npcs[0].ai_timer = 0;
        map.npcs[0].template_mut().magic_count = 1;
        map.npcs[0].template_mut().magic_interval_secs = 2;
        map.npcs[0].template_mut().magic_files = vec!["\\Skill\\怪物\\百念雷动.txt".into()];
        let magic = map.process_active_npcs(&players, &passability, &mut rng);
        assert_eq!(magic.len(), 1);
        assert_eq!(magic[0].attack_kind, NpcAttackKind::Magic);
        assert_eq!(magic[0].ability, "\\Skill\\怪物\\百念雷动.txt");
        assert_eq!(map.npcs[0].state, EntityState::Magic);
    }

    #[test]
    fn active_npc_effect_duration_decrements_once_per_one_second_ai_pass() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 8, 8, vec![0; 8 * 8]);
        let target = NpcPlayerSnapshot {
            name: "少侠".into(),
            map: "测试地图".into(),
            x: 130,
            y: 48,
            direction: 0,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        };
        let players = HashMap::from([(target.name.clone(), target)]);
        let mut map = MapInstance::new("测试地图".into());
        let mut npc = instance("山鸡", "npc-spawn/ai/effect-clock");
        npc.x = 96;
        npc.y = 48;
        npc.target_player = "少侠".into();
        npc.active_ai = true;
        npc.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
        map.npcs.push(npc);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        map.process_active_npcs(&players, &passability, &mut rng);

        assert_eq!(
            map.npcs[0].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
            39,
        );
    }

    #[test]
    fn only_a_dead_npc_removed_from_the_active_list_clears_effects() {
        let mut map = MapInstance::new("测试地图".into());
        let mut active = instance("主动怪", "npc-spawn/death/active");
        active.hp = 0;
        active.state = EntityState::Dead;
        active.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
        active.death_effect_cleanup_pending = true;
        let mut idle = instance("待机怪", "npc-spawn/death/idle");
        idle.hp = 0;
        idle.state = EntityState::Dead;
        idle.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
        map.npcs.extend([active, idle]);

        map.tick_realtime(1);

        assert_eq!(map.npcs[0].effects, Default::default());
        assert_eq!(
            map.npcs[1].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
            40,
        );
    }

    #[test]
    fn enemy_pet_and_summon_navigation_share_source_wall_and_flight_rules() {
        fn blocked_barrier(value: u16) -> PassabilityMap {
            let mut cells = vec![0; 7 * 5];
            for row in 0..5 {
                cells[row * 7 + 3] = value;
            }
            let mut passability = PassabilityMap::new();
            passability.insert_test_map("测试地图", 7, 5, cells);
            passability
        }

        let destination_x = 5 * crate::passability::CELL_WIDTH + crate::passability::CELL_WIDTH / 2;
        let y = 2 * crate::passability::CELL_HEIGHT + crate::passability::CELL_HEIGHT / 2;
        let start_x = crate::passability::CELL_WIDTH + crate::passability::CELL_WIDTH / 2;

        for entity_kind in [EntityKind::Enemy, EntityKind::Pet, EntityKind::Summon] {
            for barrier in [crate::passability::MAP_OBST, crate::passability::LOW_OBST] {
                let passability = blocked_barrier(barrier);
                let mut actor = NpcNavigationState {
                    entity_kind,
                    x: start_x,
                    y,
                    direction: 0,
                    state: EntityState::Stand,
                    speed: 4,
                    flying: false,
                };
                for _ in 0..10 {
                    advance_npc_navigation(&mut actor, "测试地图", destination_x, y, &passability);
                    assert!(passability.is_passable("测试地图", actor.x, actor.y, false));
                    assert!(actor.x < 3 * crate::passability::CELL_WIDTH);
                }
            }

            let low_obstacle = blocked_barrier(crate::passability::LOW_OBST);
            let mut flying = NpcNavigationState {
                entity_kind,
                x: start_x,
                y,
                direction: 0,
                state: EntityState::Stand,
                speed: 4,
                flying: true,
            };
            for _ in 0..3 {
                advance_npc_navigation(&mut flying, "测试地图", destination_x, y, &low_obstacle);
            }
            assert_eq!((flying.x, flying.y), (destination_x, y));

            let wall = blocked_barrier(crate::passability::MAP_OBST);
            let mut flying_at_wall = NpcNavigationState {
                x: start_x,
                ..flying
            };
            advance_npc_navigation(&mut flying_at_wall, "测试地图", destination_x, y, &wall);
            assert!(flying_at_wall.x < 3 * crate::passability::CELL_WIDTH);
        }
    }

    #[tokio::test]
    async fn npc_attack_is_delivered_on_the_following_world_tick() {
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".into());
        let mut npc = instance("山鸡", "npc-spawn/ai/delayed-hit");
        npc.x = 96;
        npc.y = 48;
        npc.target_player = "少侠".into();
        npc.active_ai = true;
        npc.template_mut().attack_interval_secs = 2;
        map.npcs.push(npc);
        world.maps.insert("测试地图".into(), map);

        let mut player = PlayerState::default();
        player.name = "少侠".into();
        player.location.map = "测试地图".into();
        player.location.x = 130;
        player.location.y = 48;
        player.pools.life = 100;
        player.derived.life_max = 100;
        world.online.insert(player.name.clone(), player);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        world.mailboxes.npc_hits.attach("少侠".into(), sender);
        let world = crate::world::share(world);

        tick_once(&world).await;
        assert!(receiver.try_recv().is_err());
        tick_once(&world).await;
        let hit = receiver.try_recv().expect("source delayed NPC hit");
        assert_eq!(hit.target_player, "少侠");
        assert_eq!(hit.attack_kind, NpcAttackKind::Physical);
        assert_eq!((hit.target_origin_x, hit.target_origin_y), (130, 48));
    }

    #[test]
    fn respawn_preserves_runtime_and_spawn_identity() {
        let mut map = MapInstance::new("杭州城".to_string());
        let mut npc = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
        npc.template_mut().fixed_position = true;
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = 10;
        let id = npc.id.clone();
        let spawn_id = npc.spawn_id.clone();
        map.npcs.push(npc);

        let passability = PassabilityMap::new();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        let respawned = map.process_source_npc_lifecycle(10, &passability, &mut rng);

        assert_eq!(respawned, vec![id.clone()]);
        assert_eq!(map.npcs[0].id, id);
        assert_eq!(map.npcs[0].spawn_id, spawn_id);
        assert_eq!(map.npcs[0].hp, map.npcs[0].template.life_max);
        assert_eq!(map.npcs[0].state, EntityState::Stand);
    }

    #[test]
    fn fixed_respawn_publishes_delete_then_spawn_at_source_home() {
        let mut map = MapInstance::new("测试地图".to_string());
        let mut events = map.observe();
        let mut npc = instance("山贼", "npc-spawn/test/fixed-respawn");
        npc.template_mut().fixed_position = true;
        npc.home_x = 224;
        npc.home_y = 144;
        npc.x = 480;
        npc.y = 336;
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = 10;
        let id = npc.id.clone();
        map.npcs.push(npc);
        let passability = PassabilityMap::new();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        let reset = map.process_source_npc_lifecycle(10, &passability, &mut rng);

        assert_eq!(reset, vec![id.clone()]);
        assert_eq!((map.npcs[0].x, map.npcs[0].y), (224, 144));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id: event_id }) if event_id == id
        ));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc }) if npc.id == id && npc.state == EntityState::Stand
        ));
    }

    #[test]
    fn temporary_npcs_expire_and_high_source_actions_bypass_lifecycle() {
        let mut map = MapInstance::new("测试地图".to_string());
        let mut temporary = instance("任务怪", "npc-spawn/test/temporary");
        temporary.template_mut().source_type = 1;
        temporary.temporary_lifetime_secs = 20;
        let temporary_id = temporary.id.clone();
        let mut bypassed = instance("脚本怪", "npc-spawn/test/script-owned");
        bypassed.source_action = 4;
        bypassed.hp = 0;
        bypassed.state = EntityState::Dead;
        bypassed.relive_timer = 10;
        let bypassed_id = bypassed.id.clone();
        map.npcs.extend([temporary, bypassed]);
        let passability = PassabilityMap::new();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);

        assert!(map
            .process_source_npc_lifecycle(10, &passability, &mut rng)
            .is_empty());
        assert_eq!(
            map.find_npc(&temporary_id).unwrap().temporary_lifetime_secs,
            10
        );
        let removed = map.process_source_npc_lifecycle(10, &passability, &mut rng);

        assert_eq!(removed, vec![temporary_id]);
        let bypassed = map
            .find_npc(&bypassed_id)
            .expect("script-owned NPC retained");
        assert_eq!(bypassed.relive_timer, 10);
        assert_eq!(bypassed.state, EntityState::Dead);
    }

    #[test]
    fn random_respawn_uses_a_valid_non_city_source_cell() {
        let mut passability = PassabilityMap::new();
        passability.insert_test_map_with_city(
            "测试地图",
            16,
            32,
            vec![0; 16 * 32],
            [[320, 128], [128, 320], [320, 512], [512, 320]],
        );
        let mut map = MapInstance::new("测试地图".to_string());
        let mut npc = instance("山鸡", "npc-spawn/test/random-respawn");
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = 10;
        map.npcs.push(npc);
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x584c_5159);

        map.process_source_npc_lifecycle(10, &passability, &mut rng);

        let npc = &map.npcs[0];
        assert!(npc.is_alive());
        assert!(passability.is_passable("测试地图", npc.x, npc.y, false));
        assert!(!passability.source_city_contains("测试地图", npc.x, npc.y));
        assert_eq!(npc.x % crate::passability::CELL_WIDTH, 32);
        assert_eq!(npc.y % crate::passability::CELL_HEIGHT, 16);
        assert!(npc.direction < 8);
    }

    #[tokio::test]
    async fn npc_relive_timer_advances_only_on_the_tenth_world_tick() {
        let mut world = validation_world();
        let mut map = MapInstance::new("测试地图".to_string());
        let mut npc = instance("山贼", "npc-spawn/test/quantized-respawn");
        npc.template_mut().fixed_position = true;
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = 10;
        let id = npc.id.clone();
        map.npcs.push(npc);
        world.maps.insert("测试地图".into(), map);
        let world = crate::world::share(world);

        for _ in 0..9 {
            tick_once(&world).await;
        }
        {
            let locked = world.lease().await;
            let npc = locked.maps["测试地图"].find_npc(&id).unwrap();
            assert_eq!(npc.relive_timer, 10);
            assert_eq!(npc.state, EntityState::Dead);
        }

        tick_once(&world).await;
        let locked = world.lease().await;
        let npc = locked.maps["测试地图"].find_npc(&id).unwrap();
        assert_eq!(npc.relive_timer, 0);
        assert_eq!(npc.state, EntityState::Stand);
        assert_eq!(npc.hp, npc.template.life_max);
    }

    #[test]
    fn converted_source_catalogue_loads_without_identity_collisions() {
        // Arrange: preserve the original .npc/MapList corpus separately from
        // the actor recovered from Task/主线任务/玲珑宝盒之怪.txt:2.
        const RECOVERED_CHEST: &str = "npc-spawn/source-task-actor/奇石洞/玲珑宝盒/001";
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let fixed: HashMap<String, Vec<SpawnEntry>> = serde_json::from_str(
            &std::fs::read_to_string(data_dir.join("monsters").join("by_map.json"))
                .expect("read source spawns"),
        )
        .expect("decode source spawns");
        let populations: HashMap<String, Vec<PopulationSpawnEntry>> = serde_json::from_str(
            &std::fs::read_to_string(data_dir.join("monsters").join("population_by_map.json"))
                .expect("read population spawns"),
        )
        .expect("decode population spawns");
        let fixed_by_id: HashMap<&str, &SpawnEntry> = fixed
            .values()
            .flatten()
            .map(|entry| (entry.spawn_id.as_str(), entry))
            .collect();
        let population_by_id: HashMap<&str, &PopulationSpawnEntry> = populations
            .values()
            .flatten()
            .map(|entry| (entry.spawn_id.as_str(), entry))
            .collect();
        let source_spawn_ids: HashSet<&str> = fixed_by_id
            .keys()
            .chain(population_by_id.keys())
            .copied()
            .collect();
        let fixed_count: usize = fixed.values().map(Vec::len).sum();
        let static_fixed: Vec<&SpawnEntry> = fixed
            .values()
            .flatten()
            .filter(|entry| entry.source_file.ends_with(".npc"))
            .collect();
        let recovered: Vec<&SpawnEntry> = fixed
            .values()
            .flatten()
            .filter(|entry| !entry.source_file.ends_with(".npc"))
            .collect();
        let population_count: usize = populations.values().map(Vec::len).sum();
        let source_map_names: HashSet<&str> = fixed
            .keys()
            .chain(populations.keys())
            .map(String::as_str)
            .collect();
        let source_template_ids: HashSet<&str> = static_fixed
            .iter()
            .map(|entry| entry.template_id.as_str())
            .chain(
                populations
                    .values()
                    .flatten()
                    .map(|entry| entry.template_id.as_str()),
            )
            .collect();
        let templates = load_npc_templates(&data_dir).expect("load templates");
        let passability = PassabilityMap::load(&data_dir);
        let mounts = MountCatalogue::load(&data_dir).expect("load mounts");
        let skills = crate::skills::SkillCatalogue::load(&data_dir);
        let mut world = World::new(templates, skills, passability, mounts);

        // Act
        load_and_spawn_all_maps(&mut world, &data_dir).expect("spawn source maps");

        // Assert: recovered task actors must have explicit provenance rather
        // than being folded into changed historical corpus totals.
        assert_eq!(static_fixed.len(), 1_962);
        assert_eq!(recovered.len(), 1);
        let chest = recovered[0];
        assert_eq!(chest.spawn_id, RECOVERED_CHEST);
        assert_eq!(chest.name, "玲珑宝盒");
        assert_eq!(chest.template_id, "npc-template/npc-list/玲珑宝盒");
        assert_eq!(chest.source_file, "Task/主线任务/玲珑宝盒之怪.txt");
        assert_eq!(chest.source_section, 2);
        assert_eq!(chest.map_name, "奇石洞");
        assert_eq!((chest.x, chest.y), (1_184, 17_872));
        assert_eq!(chest.entity_kind, EntityKind::FriendlyNpc);
        assert_eq!(chest.interaction, EntityInteraction::Talk);
        assert_eq!(chest.source_action, 0);
        assert!(!chest.has_anchor);
        assert!(!source_template_ids.contains(chest.template_id.as_str()));
        assert_eq!(world.data.source_map_npcs.fixed_count(), fixed_count);
        assert_eq!(world.data.source_map_npcs.population_count(), 64_899);
        assert_eq!(world.data.source_map_npcs.map_names().len(), 92);

        assert_eq!(
            world
                .data
                .npc_templates
                .values()
                .filter(|template| template.flying)
                .count(),
            39,
        );

        // The remake quest-target overlay (quest_target_spawns.json) is not
        // part of the converted source corpus; it is checked separately.
        let (overlay_npcs, npcs): (Vec<&NpcInstance>, Vec<&NpcInstance>) = world
            .maps
            .values()
            .flat_map(|map| &map.npcs)
            .partition(|npc| npc.provenance.origin == NpcSpawnOrigin::QuestTargetOverlay);
        assert_eq!(
            overlay_npcs.len(),
            world.data.source_map_npcs.quest_target_count()
        );
        assert_eq!(overlay_npcs.len(), 62);
        let spawn_ids: HashSet<&str> = npcs.iter().map(|npc| npc.spawn_id.as_str()).collect();
        let runtime_ids: HashSet<&str> = npcs.iter().map(|npc| npc.id.as_str()).collect();
        let static_npcs: Vec<&NpcInstance> = npcs
            .iter()
            .copied()
            .filter(|npc| npc.spawn_id != RECOVERED_CHEST)
            .collect();

        assert_eq!(fixed_count, static_fixed.len() + recovered.len());
        assert_eq!(population_count, 64_899);
        assert_eq!(source_map_names.len(), 92);
        assert_eq!(source_template_ids.len(), 1_554);
        assert_eq!(source_spawn_ids.len(), fixed_count + population_count);
        assert_eq!(world.maps.len(), source_map_names.len());
        assert_eq!(npcs.len(), fixed_count + population_count);
        assert_eq!(spawn_ids.len(), npcs.len());
        assert_eq!(runtime_ids.len(), npcs.len());
        assert_eq!(static_npcs.len(), static_fixed.len() + population_count);
        let recovered_npc = world.maps["奇石洞"]
            .npcs
            .iter()
            .find(|npc| npc.spawn_id == RECOVERED_CHEST)
            .expect("source-recovered task actor is present in its source map");
        assert_eq!(recovered_npc.entity_kind, EntityKind::FriendlyNpc);
        assert_eq!(recovered_npc.interaction, EntityInteraction::Talk);
        assert_eq!(recovered_npc.source_action, 0);
        assert!(!recovered_npc.has_anchor);
        let hangzhou = world.maps.get("杭州城").expect("Hangzhou source map");
        assert_eq!(hangzhou.npcs.len(), 3_248);
        assert_eq!(
            hangzhou.npcs.first().map(|npc| npc.spawn_id.as_str()),
            Some("npc-spawn/population/杭州城/蓝蝴蝶/0001")
        );
        assert!(hangzhou.npcs.first().unwrap().template.flying);
        assert_eq!(
            hangzhou.npcs.get(2_796).map(|npc| npc.spawn_id.as_str()),
            Some("npc-spawn/华东/杭州城/001")
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.entity_kind == EntityKind::Enemy)
                .count(),
            // 19 placement-only NPCs (大壮, 妖狐, 迷宫小妖) are ACT_TALK.
            58_948
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.entity_kind == EntityKind::FriendlyNpc)
                .count(),
            // + the five client-only 洞庭湖 NPCs (map1.big 洞庭湖.npc 5-9).
            1_407
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.entity_kind == EntityKind::TaskObject)
                .count(),
            6_506
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 0)
                .count(),
            1_407
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 1)
                .count(),
            16_965
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 2)
                .count(),
            41_983
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 3)
                .count(),
            2_106
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 4)
                .count(),
            2_380
        );
        assert_eq!(
            static_npcs
                .iter()
                .filter(|npc| npc.source_action == 5)
                .count(),
            2_020
        );
        assert_eq!(
            static_npcs.iter().filter(|npc| npc.has_anchor).count(),
            66_861
        );
        assert!(npcs.iter().all(|npc| {
            npc.id == runtime_entity_id(&npc.spawn_id)
                && !npc.template.template_id.is_empty()
                && !npc.chr_file.is_empty()
                && npc.state == EntityState::Stand
                && npc.element != WuXing::Unspecified
                && (npc.home_x, npc.home_y) == (npc.x, npc.y)
        }));
        for npc in npcs {
            if let Some(source) = fixed_by_id.get(npc.spawn_id.as_str()) {
                assert_eq!(npc.provenance.origin, NpcSpawnOrigin::Fixed);
                assert_eq!(npc.provenance.source_file, source.source_file);
                assert_eq!(npc.provenance.source_index, source.source_section);
                assert_eq!(npc.provenance.source_slot, 0);
                assert_eq!(npc.template.template_id, source.template_id);
                assert_eq!(npc.chr_file, source.chr_file);
                assert_eq!(npc.direction, source.direction);
                assert_eq!(npc.interaction, source.interaction);
                assert_eq!(npc.source_action, source.source_action);
                assert_eq!(
                    (npc.anchor_x, npc.anchor_y),
                    (source.anchor_x, source.anchor_y)
                );
                assert_eq!((npc.home_x, npc.home_y), (source.home_x, source.home_y));
            } else {
                let source = population_by_id
                    .get(npc.spawn_id.as_str())
                    .expect("runtime spawn retains its source population slot");
                assert_eq!(npc.provenance.origin, NpcSpawnOrigin::MapList);
                assert_eq!(npc.provenance.source_file, source.source_file);
                assert_eq!(npc.provenance.source_index, source.source_row);
                assert_eq!(npc.provenance.source_slot, source.source_slot);
                assert_eq!(npc.template.template_id, source.template_id);
                assert_eq!(npc.direction, source.direction);
                assert_eq!(
                    (npc.anchor_x, npc.anchor_y),
                    (source.anchor_x, source.anchor_y)
                );
                assert_eq!((npc.home_x, npc.home_y), (source.x, source.y));
                assert_eq!(npc.entity_kind, npc.template.entity_kind);
                assert_eq!(npc.interaction, npc.template.interaction);
                assert_eq!(npc.source_action, npc.template.source_action);
            }
            assert_eq!(
                npc.template.behavior,
                if npc.entity_kind != EntityKind::Enemy {
                    0
                } else if npc.template.source_class > 0 {
                    2
                } else {
                    1
                }
            );
        }
    }

    #[test]
    fn source_map_replacement_retires_runtime_id_even_when_spawn_and_name_repeat() {
        // Arrange: the source placement and displayed name are unchanged by a
        // complete map reload, but each loaded KsNpc is a new entity.
        let map_name = "测试地图";
        let spawn_id = "npc-spawn/test/reloaded-monster";
        let mut world = validation_world();
        let mut map = MapInstance::new(map_name.into());
        let initial = instance("山贼", spawn_id);
        let initial_id = initial.id.clone();
        map.npcs.push(initial);
        let mut events = map.observe();
        world.maps.insert(map_name.into(), map);

        // Act: replace the whole source population twice at the same slot.
        let mut ids = vec![initial_id];
        let mut outcomes = Vec::new();
        for _ in 0..2 {
            let outcome = world
                .replace_source_map_npcs(vec![(map_name.into(), vec![instance("山贼", spawn_id)])])
                .expect("source map replacement");
            outcomes.push(outcome);
            ids.push(world.maps[map_name].npcs[0].id.clone());
        }

        // Assert: old command IDs must not resolve to a different incarnation.
        assert!(outcomes
            .iter()
            .all(|outcome| (outcome.removed, outcome.spawned) == (1, 1)));
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 3);
        let current = &world.maps[map_name].npcs[0];
        assert_eq!(current.spawn_id, spawn_id);
        assert_eq!(current.template.name, "山贼");
        for old_id in &ids[..2] {
            assert_eq!(
                world
                    .validate_entity_target(map_name, 10, 20, old_id, EntityIntent::Attack)
                    .unwrap_err(),
                EntityTargetError::UnknownOrCrossMapEntity
            );
        }
        assert_eq!(
            world
                .validate_entity_target(map_name, 10, 20, &ids[2], EntityIntent::Attack)
                .expect("current source incarnation")
                .id,
            ids[2]
        );
        for pair in ids.windows(2) {
            assert!(matches!(
                events.try_recv(),
                Ok(S2cMsg::NpcDespawned { id }) if id == pair[0]
            ));
            assert!(matches!(
                events.try_recv(),
                Ok(S2cMsg::NpcSpawned { npc })
                    if npc.id == pair[1] && npc.spawn_id == spawn_id && npc.name == "山贼"
            ));
        }
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn map_npc_reset_is_transactional_preserves_owned_entities_and_orders_visibility() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let map_name = "花雨洞二层";
        let mut world = validation_world();
        world.data_mut().source_portals =
            SourcePortalCatalogue::load(&data_dir).expect("source map-file catalogue");
        world
            .data_mut()
            .passability
            .insert_test_map(map_name, 64, 64, vec![0; 64 * 64]);

        let mut population_template = template("随机怪");
        population_template.npc_list_backed = true;
        let population_template_id = population_template.template_id.clone();
        let mut fixed_template = template("固定怪");
        fixed_template.fixed_position = true;
        let fixed_template_id = fixed_template.template_id.clone();
        world
            .data_mut()
            .npc_templates
            .insert(population_template_id.clone(), population_template.into());
        world
            .data_mut()
            .npc_templates
            .insert(fixed_template_id.clone(), fixed_template.into());

        let population = PopulationSpawnEntry {
            template_id: population_template_id.clone(),
            spawn_id: "npc-spawn/population/花雨洞二层/随机怪/0001".into(),
            name: "随机怪".into(),
            x: 608,
            y: 848,
            direction: 2,
            anchor_x: 43,
            anchor_y: 62,
            has_anchor: true,
            source_file: "Data/MapList.txt".into(),
            source_row: 1,
            source_slot: 1,
        };
        let fixed = SpawnEntry {
            template_id: fixed_template_id,
            spawn_id: "npc-spawn/华东/花雨洞二层/001".into(),
            entity_kind: EntityKind::Enemy,
            chr_file: "/char/test.chr".into(),
            direction: 7,
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            anchor_x: 159,
            anchor_y: 153,
            has_anchor: true,
            home_x: 1_288,
            home_y: 803,
            source_file: "华东/花雨洞二层.npc".into(),
            source_section: 1,
            name: "固定怪".into(),
            x: 1_288,
            y: 803,
            map_name: map_name.into(),
        };
        world.data_mut().source_map_npcs = SourceMapNpcCatalogue {
            populations: HashMap::from([(map_name.into(), vec![population])]),
            fixed: HashMap::from([(map_name.into(), vec![fixed])]),
            quest_targets: Default::default(),
        };

        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let mut initial = world
            .data
            .source_map_npcs
            .instantiate_map(
                map_name,
                &world.data.npc_templates,
                &world.data.passability,
                false,
                &mut rng,
            )
            .expect("initial source instances");
        let old_population_id = initial[0].id.clone();
        let old_fixed_id = initial[1].id.clone();
        let mut dynamic = instance("脚本怪", "npc-spawn/runtime/event");
        dynamic.provenance.origin = NpcSpawnOrigin::Runtime;
        let dynamic_id = dynamic.id.clone();
        initial.push(dynamic);
        let mut owned = selected_summon_instance("主人", 900, 900, 3);
        owned.owned_target_id.clone_from(&old_population_id);
        let owned_id = owned.id.clone();
        initial.push(owned);

        let mut map = MapInstance::new(map_name.into());
        map.npcs = initial;
        map.drop_item_with_rng(
            ItemSlot {
                name: "保留地面物".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
            1_000,
            1_000,
            String::new(),
            &mut rng,
        );
        let floor_id = map.floor_items[0].id.clone();
        let mut events = map.observe();
        world.maps.insert(map_name.into(), map);

        let mut player = PlayerState {
            name: "主人".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map_name.into(),
                ..Default::default()
            },
            attack: xlqy3_shared::models::AttackRuntime {
                basic_attack_target: old_population_id.clone(),
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.attack.basic_attack_phase = 1;
        world.online.insert(player.name.clone(), player);
        let pending = |npc_id: &str| PendingNpcHit {
            remaining_ticks: 1,
            hit: NpcAggroHit {
                map_id: map_name.into(),
                npc_id: npc_id.into(),
                npc_name: "测试攻击者".into(),
                target_player: "主人".into(),
                target_kind: NpcTargetKind::Player,
                target_entity_id: player_entity_id("主人"),
                attack_kind: NpcAttackKind::Physical,
                ability: String::new(),
                target_origin_x: 900,
                target_origin_y: 900,
            },
        };
        world.pending_npc_hits = vec![pending(&old_population_id), pending(&owned_id)];

        // A bad retained definition fails before the live map changes or
        // publishes its first despawn.
        world
            .data_mut()
            .source_map_npcs
            .populations
            .get_mut(map_name)
            .unwrap()[0]
            .template_id = "npc-template/missing".into();
        let before_ids = world.maps[map_name]
            .npcs
            .iter()
            .map(|npc| npc.id.clone())
            .collect::<Vec<_>>();
        let error = world
            .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
            .expect_err("missing replacement template");
        assert!(error.to_string().contains("no template"));
        assert_eq!(
            world.maps[map_name]
                .npcs
                .iter()
                .map(|npc| npc.id.clone())
                .collect::<Vec<_>>(),
            before_ids
        );
        assert!(events.try_recv().is_err());
        world
            .data_mut()
            .source_map_npcs
            .populations
            .get_mut(map_name)
            .unwrap()[0]
            .template_id = population_template_id;

        let outcome = world
            .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
            .expect("selected source reload");
        assert_eq!(
            outcome,
            MapNpcResetOutcome {
                maps: vec![map_name.into()],
                removed: 3,
                spawned: 2,
            }
        );
        let map = &world.maps[map_name];
        assert_eq!(map.npcs.len(), 3);
        assert_eq!(map.npcs[0].id, owned_id);
        assert!(map.npcs[0].owned_target_id.is_empty());
        assert_eq!(map.npcs[1].provenance.origin, NpcSpawnOrigin::MapList);
        assert_eq!(map.npcs[2].provenance.origin, NpcSpawnOrigin::Fixed);
        assert_eq!(
            (map.npcs[2].x, map.npcs[2].y, map.npcs[2].direction),
            (1_288, 803, 7)
        );
        assert_eq!(map.floor_items[0].id, floor_id);
        assert!(world.online["主人"].attack.basic_attack_target.is_empty());
        assert_eq!(world.online["主人"].attack.basic_attack_phase, 0);
        assert_eq!(world.pending_npc_hits.len(), 1);
        assert_eq!(world.pending_npc_hits[0].hit.npc_id, owned_id);

        for expected in [&old_population_id, &old_fixed_id, &dynamic_id] {
            assert!(matches!(
                events.try_recv(),
                Ok(S2cMsg::NpcDespawned { id }) if id == *expected
            ));
        }
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc })
                if npc.spawn_id.starts_with("npc-spawn/population/")
        ));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc })
                if npc.spawn_id == "npc-spawn/华东/花雨洞二层/001"
        ));
        assert!(events.try_recv().is_err());

        let outcome = world
            .reset_source_map_npcs_with_rng(map_name, false, &mut rng)
            .expect("selected source free");
        assert_eq!((outcome.removed, outcome.spawned), (2, 0));
        assert_eq!(world.maps[map_name].npcs.len(), 1);
        assert_eq!(world.maps[map_name].npcs[0].id, owned_id);
        assert_eq!(world.maps[map_name].floor_items[0].id, floor_id);
    }

    #[test]
    fn selected_maximum_map_reset_burst_does_not_lag_subscribers() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let map_name = "七星洞二层";
        let mut world = validation_world();
        world.data_mut().source_portals =
            SourcePortalCatalogue::load(&data_dir).expect("source map-file catalogue");
        world
            .data_mut()
            .passability
            .insert_test_map(map_name, 64, 64, vec![0; 64 * 64]);
        let source_template = template("批量怪");
        let template_id = source_template.template_id.clone();
        world
            .data_mut()
            .npc_templates
            .insert(template_id.clone(), source_template.into());
        let entries = (1..=340)
            .map(|slot| PopulationSpawnEntry {
                template_id: template_id.clone(),
                spawn_id: format!("npc-spawn/population/{map_name}/批量怪/{slot:04}"),
                name: "批量怪".into(),
                x: 608,
                y: 848,
                direction: 2,
                anchor_x: 43,
                anchor_y: 62,
                has_anchor: true,
                source_file: "Data/MapList.txt".into(),
                source_row: 1,
                source_slot: slot,
            })
            .collect::<Vec<_>>();
        world.data_mut().source_map_npcs = SourceMapNpcCatalogue {
            populations: HashMap::from([(map_name.into(), entries)]),
            fixed: HashMap::new(),
            quest_targets: Default::default(),
        };
        let mut rng = rand::rngs::StdRng::seed_from_u64(11);
        let initial = world
            .data
            .source_map_npcs
            .instantiate_map(
                map_name,
                &world.data.npc_templates,
                &world.data.passability,
                false,
                &mut rng,
            )
            .expect("initial population");
        let mut map = MapInstance::new(map_name.into());
        map.npcs = initial;
        let mut events = map.observe();
        world.maps.insert(map_name.into(), map);

        let outcome = world
            .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
            .expect("maximum selected reset");
        assert_eq!((outcome.removed, outcome.spawned), (340, 340));
        for index in 0..680 {
            let event = events.try_recv().expect("complete reset burst");
            assert_eq!(matches!(event, S2cMsg::NpcDespawned { .. }), index < 340);
        }
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn source_reward_log_clears_on_the_global_uptime_day_tick() {
        let mut source_world = validation_world();
        source_world.source_reward_timer_ticks = 86_399;
        assert!(source_world.source_death_scripts.record_task_reward(
            "测试者",
            "奖励脚本",
            10,
            0,
            0,
            0,
        ));
        let world = crate::world::share(source_world);

        tick_once(&world).await;

        let world = world.lease().await;
        assert_eq!(world.source_reward_timer_ticks, 0);
        assert_eq!(world.source_death_scripts.task_reward_count(), 0);
    }

    #[test]
    fn selected_minute_script_global_experience_window_is_inclusive_once() {
        let time = |hour, minute, second| {
            chrono::NaiveTime::from_hms_opt(hour, minute, second).expect("valid fixture time")
        };
        assert_eq!(source_global_experience_at(time(19, 59, 59)), None);
        assert_eq!(source_global_experience_at(time(20, 0, 0)), Some(100));
        assert_eq!(source_global_experience_at(time(21, 59, 59)), Some(100));
        assert_eq!(source_global_experience_at(time(22, 0, 0)), Some(100));
        assert_eq!(source_global_experience_at(time(22, 0, 1)), None);
    }

    fn monster_siege_world() -> World {
        let mut world = validation_world();
        world
            .data_mut()
            .passability
            .insert_test_map("杭州城", 700, 900, vec![0; 700 * 900]);
        world
            .maps
            .insert("杭州城".into(), MapInstance::new("杭州城".into()));
        for name in ["鬼兵头目", "鬼兵精锐"] {
            let source = template(name);
            world
                .data_mut()
                .npc_templates
                .insert(source.template_id.clone(), source.into());
        }
        for name in ["幽冥鬼王分身", "鬼王援兵"] {
            let mut source = template(name);
            source.entity_kind = EntityKind::FriendlyNpc;
            source.interaction = EntityInteraction::Talk;
            source.source_action = 0;
            world
                .data_mut()
                .npc_templates
                .insert(source.template_id.clone(), source.into());
        }
        world
    }

    fn source_sunday(hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
        chrono::Local
            .with_ymd_and_hms(2026, 9, 6, hour, minute, second)
            .single()
            .expect("unambiguous source Sunday fixture")
    }

    #[test]
    fn monster_siege_first_sunday_wave_spawns_the_exact_four_gate_population_once() {
        // Arrange
        let mut world = monster_siege_world();
        let mut events = world.maps["杭州城"].observe();

        // Act
        world.run_source_monster_siege_minute(source_sunday(9, 1, 0));

        // Assert
        let map = &world.maps["杭州城"];
        assert_eq!(world.source_monster_siege_state, 1);
        assert_eq!(
            map.npcs
                .iter()
                .filter(|npc| npc.template.name == "鬼兵头目")
                .count(),
            4
        );
        assert_eq!(
            map.npcs
                .iter()
                .filter(|npc| npc.template.name == "鬼兵精锐")
                .count(),
            36
        );
        assert!(map.npcs.iter().all(|npc| npc.template.source_type == 1));
        assert!(map
            .npcs
            .iter()
            .any(|npc| { npc.template.name == "鬼兵头目" && (npc.x, npc.y) == (20035, 5087) }));
        let mut messages = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let S2cMsg::Chat { text, .. } = event {
                messages.push(text);
            }
        }
        assert_eq!(messages.len(), 5);
        assert_eq!(messages[0], "『怪物攻城』活动开始！");
        assert_eq!(
            &messages[1..],
            &[
                "杭州城北门出现大批鬼王精锐！请将士们奋勇抗敌！",
                "杭州城南门出现大批鬼王精锐！请将士们奋勇抗敌！",
                "杭州城西门出现大批鬼王精锐！请将士们奋勇抗敌！",
                "杭州城东门出现大批鬼王精锐！请将士们奋勇抗敌！",
            ]
        );
    }

    #[test]
    fn monster_siege_second_wave_waits_while_a_first_wave_guard_is_alive() {
        // Arrange
        let mut world = monster_siege_world();
        world.source_monster_siege_state = 1;
        world.maps.get_mut("杭州城").unwrap().npcs.push(instance(
            "鬼兵头目",
            "npc-spawn/source-script/remaining-head",
        ));

        // Act
        world.run_source_monster_siege_minute(source_sunday(9, 6, 0));

        // Assert
        assert_eq!(world.source_monster_siege_state, 1);
        assert_eq!(world.maps["杭州城"].npcs.len(), 1);
        assert!(world.maps["杭州城"].npcs.iter().all(|npc| {
            !matches!(npc.template.name.as_str(), "幽冥鬼王分身" | "鬼王援兵")
        }));
    }

    #[test]
    fn monster_siege_cleared_first_wave_spawns_proxies_and_repeats_four_gate_guards() {
        // Arrange
        let mut world = monster_siege_world();
        world.source_monster_siege_state = 1;

        // Act
        world.run_source_monster_siege_minute(source_sunday(9, 6, 0));

        // Assert
        let map = &world.maps["杭州城"];
        assert_eq!(world.source_monster_siege_state, 2);
        for (name, expected) in [
            ("幽冥鬼王分身", 10),
            ("鬼王援兵", 130),
            ("鬼兵头目", 4),
            ("鬼兵精锐", 36),
        ] {
            assert_eq!(
                map.npcs
                    .iter()
                    .filter(|npc| npc.template.name == name)
                    .count(),
                expected,
                "selected source count for {name}"
            );
        }
        assert!(map
            .npcs
            .iter()
            .filter(|npc| matches!(npc.template.name.as_str(), "幽冥鬼王分身" | "鬼王援兵"))
            .all(|npc| {
                npc.entity_kind == EntityKind::FriendlyNpc
                    && npc.interaction == EntityInteraction::Talk
            }));
    }

    #[test]
    fn monster_siege_does_not_run_on_saturday() {
        // Arrange
        let mut world = monster_siege_world();
        let saturday = chrono::Local
            .with_ymd_and_hms(2026, 9, 5, 9, 1, 0)
            .single()
            .expect("unambiguous source Saturday fixture");

        // Act
        world.run_source_monster_siege_minute(saturday);

        // Assert
        assert_eq!(world.source_monster_siege_state, 0);
        assert!(world.maps["杭州城"].npcs.is_empty());
    }
}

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
                    map: player.location.map.clone(),
                    x: player.location.x,
                    y: player.location.y,
                    direction: player.location.move_direction,
                    basic_attack_target: source_combat_object(player),
                    life: player.pools.life,
                    life_max: stats.life_max,
                    dead: player.actor.dead,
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
        let Some(map) = w.maps.get(&owner.location.map) else {
            continue;
        };
        for target in w
            .online
            .values()
            .filter(|target| target.location.map == owner.location.map && target.name != owner.name)
        {
            let same_party = w.players_share_party(&owner.name, &target.name);
            if crate::social::can_pk(target, owner, map.pk_mode, &w.data.pk_rules, same_party) {
                allowed_summon_pvp_pairs.insert((owner.name.clone(), target.name.clone()));
            }
        }
    }
    let mut maps = std::mem::take(&mut w.maps);
    let mut rng = rand::thread_rng();

    for (map_name, map) in maps.iter_mut() {
        map.motion_time_ms = w.simulation_clock.unix_time_ms();
        map.motion_clock = w.simulation_clock.now();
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
            .entry(player.location.map.clone())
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
        let world = world.lease().await;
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
        tracing::info!(
            ticks = now_ticks - ticks,
            jobs = now_jobs - jobs,
            leases = now_leases - leases,
            peak_hold_us = peaks.hold.as_micros() as u64,
            peak_wait_us = peaks.wait.as_micros() as u64,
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
        let decision_due = next_decision.is_none_or(|due| frame.due >= due);
        if decision_due {
            next_decision = Some(frame.due + std::time::Duration::from_secs(1));
            rank_refresh_passes = (rank_refresh_passes + 1) % 3_600;
            if rank_refresh_passes == 0 {
                request_tick_storage(world, &storage, TickStorage::RefreshRanks);
            }
            let (reset_source_rewards, global_experience) = decision_tick_in(world);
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
