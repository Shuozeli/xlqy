//! What one session has been shown: the nearby list and its deltas.

use super::*;

/// Per-connection copy of the original server's nearby-entity list.
///
/// The complete list is rebuilt after the player moves beyond the source
/// half-window threshold. Between rebuilds, map events are converted into
/// enter/change/leave deltas relative to this session only.
#[derive(Debug, Clone)]
pub struct SessionVisibility {
    pub(super) viewer_name: String,
    pub(super) viewer_id: String,
    pub(super) map_id: String,
    /// The client's view at the last complete near-list refresh. Its map
    /// size also clamps every later per-event view on this map.
    pub(super) origin: ClientView,
    /// Actors introduced to the client: everything its clamped (画面缩放)
    /// camera can show. Wire filtering uses this set.
    pub(super) visible_ids: engine_sync::Known<String>,
    /// The source `m_NpcList` subset of `visible_ids`: actors the original
    /// player-centred `SendMapNpc` box introduced. The assistant scans only
    /// these, exactly as before the zoomed view widened the wire set.
    pub(super) source_ids: engine_sync::Known<String>,
    /// Player actors introduced by source team packets. A roster removal
    /// stops future team relays but does not delete an already introduced
    /// actor; only a real map leave (or our own map change) does that.
    pub(super) team_introduced_players: HashMap<String, NpcView>,
    pub(super) current_team_member_ids: HashSet<String>,
    /// A former teammate removed by source DeleteMapObject must not be
    /// reintroduced by an older private join packet selected afterward.
    pub(super) pruned_former_team_player_ids: HashSet<String>,
    /// A queued private far introduction can precede its older map spawn.
    /// Use the authoritative actor for that next map projection instead of
    /// rolling the private introduction back to stale coordinates.
    pub(super) pending_old_map_departures: HashSet<String>,
    /// Exact client-side `GpMap->m_MpcList` projection. Unlike a fresh range
    /// query, this is retained until the session processes the matching
    /// introduce/change/delete event.
    pub(super) visible_players: HashMap<String, NpcView>,
    /// Client RecvMapItem uses AddTail: admission order is pickup priority.
    pub(super) visible_floor_items: Vec<FloorItemView>,
    /// Floor items the source player-centred box admitted (assistant pickup).
    pub(super) source_floor_ids: HashSet<String>,
    /// AutoPickItem deletes its client node while the server near-list still
    /// remembers the ID. Ordinary nearby refreshes must not introduce it again.
    pub(super) locally_rejected_floor_ids: HashSet<String>,
}

/// Current server-owned player projection for reconciling the map broadcast
/// channel with the reliable private team channel. It never goes on the wire.
#[derive(Clone)]
pub(crate) struct PlayerLifecycleSnapshot {
    pub(super) map_id: String,
    pub(super) id: String,
    pub(super) x: u16,
    pub(super) y: u16,
    /// What the client is shown, where the caller asked for it.
    pub(super) npc: Option<NpcView>,
    pub(super) same_party_as_viewer: bool,
}

pub(super) fn player_lifecycle_event_id(event: &S2cMsg) -> Option<&str> {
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

/// The player a lifecycle event is about, as the world has them now;
/// `with_npc` when the caller may have to show them.
pub(crate) fn player_lifecycle_snapshot_for_event_in(
    world: &mut crate::world::World,
    event: &S2cMsg,
    viewer_name: &str,
    with_npc: bool,
) -> Option<PlayerLifecycleSnapshot> {
    let id = player_lifecycle_event_id(event)?;
    let name = id.strip_prefix("entity/player/")?;
    let player = world.online.get(name)?;
    Some(PlayerLifecycleSnapshot {
        map_id: player.map.clone(),
        id: id.to_owned(),
        x: player.x,
        y: player.y,
        npc: with_npc.then(|| player_view(player, &world.data)),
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

    /// The ids [`Self::source_npc_visible`] holds for on the map `map_id`; some
    /// may come twice, and their actors may be gone.
    pub(crate) fn source_npc_ids(&self, map_id: &str) -> impl Iterator<Item = &str> {
        let here = self.map_id == map_id;
        self.source_ids
            .iter()
            .chain(self.team_introduced_players.keys())
            .filter(move |_| here)
            .map(String::as_str)
    }

    /// Whether the client itself has this actor (it may be drawn).
    #[cfg(test)]
    pub(crate) fn wire_visible(&self, map_id: &str, id: &str) -> bool {
        self.map_id == map_id
            && (self.visible_ids.knows(id) || self.team_introduced_players.contains_key(id))
    }

    pub(super) fn insert_visible(&mut self, id: &str, view: &ClientView, x: u16, y: u16) {
        self.visible_ids.introduce(id.to_owned());
        if view.source_introduces(x, y) {
            self.source_ids.introduce(id.to_owned());
        }
    }

    pub(super) fn remove_visible(&mut self, id: &str) -> bool {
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
                    .filter(|current| current.map_id == self.map_id && current.id == npc.id)?;
                if !view.introduces(current.x, current.y)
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
                let npc = current.npc.clone()?;
                Some(S2cMsg::NpcSpawned { npc })
            }
            S2cMsg::NpcDespawned { id } if id.starts_with("entity/player/") => {
                let still_source_visible = authoritative.is_some_and(|current| {
                    current.map_id == self.map_id
                        && current.id == id
                        && (view.introduces(current.x, current.y) || current.same_party_as_viewer)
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
            &event,
            player_map,
            player_x,
            player_y,
            &mut *world.lease().await,
        )
        .map(Cow::into_owned)
    }

    /// The part of a map event this session's client is told, borrowed when
    /// it is told the event as it is; the world settles where a player the
    /// event is about is now.
    pub(crate) fn filter_map_event_in<'e>(
        &mut self,
        event: &'e S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        world: &mut World,
    ) -> Option<Cow<'e, S2cMsg>> {
        let Some(id) = player_lifecycle_event_id(event) else {
            return self.told_of(event, player_map, player_x, player_y);
        };
        let shows_current = self.pending_old_map_departures.contains(id);
        let authoritative =
            player_lifecycle_snapshot_for_event_in(world, event, &self.viewer_name, shows_current);
        self.filter_map_player_lifecycle(
            event,
            player_map,
            player_x,
            player_y,
            authoritative.as_ref(),
        )
    }

    pub(super) fn filter_map_player_lifecycle<'e>(
        &mut self,
        event: &'e S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        authoritative: Option<&PlayerLifecycleSnapshot>,
    ) -> Option<Cow<'e, S2cMsg>> {
        match event {
            S2cMsg::NpcSpawned { npc } if npc.entity_kind == EntityKind::Player => {
                let current = authoritative
                    .filter(|current| current.map_id == player_map && current.id == npc.id)?;
                // Preserve a first source introduction even if the actor ran
                // before this observer drained the map queue. Once the actor
                // has a newer private introduction, its one-shot marker
                // prevents an old map spawn from rolling it back.
                let was_near_actor = self.visible_ids.knows(&npc.id);
                let introduced = if self.pending_old_map_departures.remove(&npc.id) {
                    let npc = current.npc.clone()?;
                    let current = S2cMsg::NpcSpawned { npc };
                    self.told_of(&current, player_map, player_x, player_y)
                        .map(|told| Cow::Owned(told.into_owned()))
                } else {
                    self.told_of(event, player_map, player_x, player_y)
                };
                match introduced.as_deref() {
                    // Its preceding stale departure was suppressed, so this
                    // is an update to the still-present client actor.
                    Some(S2cMsg::NpcSpawned { npc }) if was_near_actor => {
                        Some(Cow::Owned(S2cMsg::NpcChanged { npc: npc.clone() }))
                    }
                    _ => introduced,
                }
            }
            S2cMsg::NpcChanged { npc } if npc.entity_kind == EntityKind::Player => {
                let current = authoritative
                    .filter(|current| current.map_id == player_map && current.id == npc.id)?;
                if self.pending_old_map_departures.remove(&npc.id) {
                    let npc = current.npc.clone()?;
                    let current = S2cMsg::NpcChanged { npc };
                    self.told_of(&current, player_map, player_x, player_y)
                        .map(|told| Cow::Owned(told.into_owned()))
                } else {
                    self.told_of(event, player_map, player_x, player_y)
                }
            }
            S2cMsg::NpcDespawned { id } if id.starts_with("entity/player/") => {
                self.pending_old_map_departures.remove(id);
                let view = self.view_at(player_x, player_y);
                let still_source_visible = authoritative.is_some_and(|current| {
                    current.map_id == player_map
                        && &current.id == id
                        && (view.introduces(current.x, current.y) || current.same_party_as_viewer)
                });
                if still_source_visible {
                    // The corresponding new introduction has not yet been
                    // selected. Retain the client's current actor until it
                    // arrives instead of making the assistant view disappear.
                    if let Some(current) = authoritative.filter(|current| {
                        view.introduces(current.x, current.y)
                            && self.team_introduced_players.contains_key(id)
                    }) {
                        self.insert_visible(id, &view, current.x, current.y);
                    }
                    None
                } else {
                    // A true map exit or logout must also remove an actor
                    // previously introduced through the private team link.
                    // That far actor is not in the nearby `visible_ids` set.
                    let was_near = self.remove_visible(id);
                    let was_team = self.team_introduced_players.remove(id).is_some();
                    if was_near || was_team {
                        self.visible_players.retain(|_, npc| &npc.id != id);
                        Some(Cow::Borrowed(event))
                    } else {
                        None
                    }
                }
            }
            _ => self.told_of(event, player_map, player_x, player_y),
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
    #[cfg(test)]
    pub fn filter_map_event(
        &mut self,
        event: S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
    ) -> Option<S2cMsg> {
        self.told_of(&event, player_map, player_x, player_y)
            .map(Cow::into_owned)
    }

    /// What this session's client is told of a map-wide broadcast: nothing,
    /// the event itself, or what the event means for this client.
    pub(super) fn told_of<'e>(
        &mut self,
        event: &'e S2cMsg,
        player_map: &str,
        player_x: u16,
        player_y: u16,
    ) -> Option<Cow<'e, S2cMsg>> {
        if self.map_id != player_map {
            return None;
        }
        let view = self.view_at(player_x, player_y);

        match event {
            S2cMsg::ActorMotionPlan { plan } => (plan.map_id == player_map
                && plan.actor_id != self.viewer_id
                && self.visible_ids.knows(&plan.actor_id))
            .then_some(Cow::Borrowed(event)),
            S2cMsg::ActorRunReaffirmed { reaffirmed } => (reaffirmed.map_id == player_map
                && reaffirmed.actor_id != self.viewer_id
                && self.visible_ids.knows(&reaffirmed.actor_id))
            .then_some(Cow::Borrowed(event)),
            S2cMsg::ActorMotionStopped {
                map_id, actor_id, ..
            } => (map_id == player_map
                && actor_id != &self.viewer_id
                && self.visible_ids.knows(actor_id))
            .then_some(Cow::Borrowed(event)),
            S2cMsg::NpcUpdate { id, .. } | S2cMsg::NpcDied { id, .. } => {
                self.visible_ids.knows(id).then_some(Cow::Borrowed(event))
            }
            S2cMsg::NpcSpawned { npc } => {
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
                        Some(Cow::Owned(S2cMsg::NpcChanged { npc: npc.clone() }))
                    } else {
                        Some(Cow::Borrowed(event))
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
                        Some(Cow::Borrowed(event))
                    }
                    (true, false) => {
                        self.remove_visible(&npc.id);
                        if self.team_introduced_players.contains_key(&npc.id) {
                            self.team_introduced_players
                                .insert(npc.id.clone(), npc.clone());
                            self.visible_players.insert(npc.name.clone(), npc.clone());
                            Some(Cow::Borrowed(event))
                        } else {
                            self.visible_players.remove(&npc.name);
                            Some(Cow::Owned(S2cMsg::NpcDespawned { id: npc.id.clone() }))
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
                            Some(Cow::Borrowed(event))
                        } else {
                            Some(Cow::Owned(S2cMsg::NpcSpawned { npc: npc.clone() }))
                        }
                    }
                    (false, false) => None,
                }
            }
            S2cMsg::NpcDespawned { id } => {
                let removed = self.remove_visible(id);
                if removed {
                    self.team_introduced_players.remove(id);
                    self.visible_players.retain(|_, player| &player.id != id);
                }
                removed.then_some(Cow::Borrowed(event))
            }
            S2cMsg::PlayerRun { id, x, y, .. } | S2cMsg::PlayerStand { id, x, y, .. } => (id
                != &self.viewer_id
                && self.visible_ids.knows(id)
                && view.broadcast_reaches(*x, *y))
            .then_some(Cow::Borrowed(event)),
            S2cMsg::PlayerSit { id } => (id != &self.viewer_id && self.visible_ids.knows(id))
                .then_some(Cow::Borrowed(event)),
            S2cMsg::ActionResult {
                kind,
                result,
                actor_id,
                target_id,
                ..
            } => {
                if target_id == &self.viewer_id
                    && matches!(kind, ActionKind::BasicAttack | ActionKind::Skill)
                    && *result != ActionResultKind::Accepted
                {
                    None
                } else if actor_id == &self.viewer_id {
                    None
                } else {
                    (target_id == &self.viewer_id || self.visible_ids.knows(actor_id))
                        .then_some(Cow::Borrowed(event))
                }
            }
            S2cMsg::SkillPresentation {
                kind,
                actor_id,
                target_id,
                actor_x,
                actor_y,
                ..
            } => {
                if actor_id == &self.viewer_id {
                    None
                } else if *kind == xlqy3_shared::models::SkillPresentationKind::ActorEffect {
                    (self.visible_ids.knows(actor_id) && view.broadcast_reaches(*actor_x, *actor_y))
                        .then_some(Cow::Borrowed(event))
                } else {
                    (target_id == &self.viewer_id || self.visible_ids.knows(actor_id))
                        .then_some(Cow::Borrowed(event))
                }
            }
            S2cMsg::PlayerHit { target, .. } => {
                (target != &self.viewer_name).then_some(Cow::Borrowed(event))
            }
            S2cMsg::FloorItem {
                item,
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
                    Some(Cow::Borrowed(event))
                } else {
                    None
                }
            }
            S2cMsg::FloorItem {
                item,
                appeared: false,
            } => self.forget_floor_item(player_map, &item.id).map(Cow::Owned),
            S2cMsg::NpcVisibility { map_id, .. } if map_id != player_map => None,
            _ => Some(Cow::Borrowed(event)),
        }
    }

    pub(super) fn source_client_players(&self) -> Vec<SourceClientPlayerSnapshot> {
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
