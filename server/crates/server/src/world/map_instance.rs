//! One live map: its NPCs, floor items, index and event queue.

use super::companion_fight::{next_attacker, within_fight_leash, Attacker};
use super::*;

// ── Map instance ──────────────────────────────────────────────────────────────

pub struct MapInstance {
    /// Authoritative map key. Public maps use the source name; private
    /// dungeon copies use `<base>@<kind>:<id>` (see `xlqy3_shared::map_key`).
    pub name: String,
    /// Source `KsMap::m_PkMode`. Missing `[Pk]` configuration defaults to 1;
    /// event scripts can temporarily set arena modes 0, 3, or 4.
    pub pk_mode: u8,
    pub npcs: Vec<NpcInstance>,
    pub(super) npc_index: npc_index::NpcIndex,
    pub floor_items: Vec<FloorItem>,
    /// Test observers of the map's events ([`Self::observe`]).
    #[cfg(test)]
    pub events: broadcast::Sender<S2cMsg>,
    pub(super) npc_routes: HashMap<String, npc_navigation::NpcMotion>,
    /// Routes this map's monsters and companions want; the world asks the
    /// workers for them after each pass.
    pub(super) route_wishes: Vec<npc_navigation::RouteWish>,
    /// Tests of slow answers; otherwise a unit test's wishes are answered
    /// at once.
    #[cfg(test)]
    pub(super) hold_route_wishes: bool,
    /// Whether this map's authoritative NPC population is currently loaded in
    /// memory. Public maps loaded via [`load_maps_lazy`] start unpopulated
    /// (`false`) and are populated on first player entry via
    /// [`World::ensure_map_populated`], then evicted back to `false` after
    /// [`PUBLIC_MAP_IDLE_EVICT_SECS`] with no players.
    pub(crate) populated: bool,
    /// Wall-clock instant when a populated public map was first observed with
    /// zero online players, used for idle eviction.
    pub(crate) empty_since: Option<Instant>,
    /// Close-follow memory of the owned pets and summons on this map
    /// ([`owned_follow`]), keyed by actor id.
    pub(super) owned_follow: HashMap<String, owned_follow::OwnedFollow>,
    /// No player is on the map and its last full one-second pass left
    /// nothing for the next one to do (see [`Self::settled_without_players`]).
    pub(super) quiet_without_players: bool,
    pub(super) next_npc_motion_id: u64,
    /// `LoadMapNpc` constructs new KsNpc objects with fresh `m_Name` values.
    /// Keep the source placement id stable, but never recycle a command id
    /// after a complete map population replacement.
    pub(super) source_npc_reset_generation: u64,
    pub(super) motion_time_ms: u64,
    /// Distinct from `motion_time_ms`, which the one-second AI pass also sets.
    /// A debug snapshot may only certify an NPC position after the 40 ms
    /// movement pass has actually finished for that logical time.
    pub(super) last_npc_movement_pass_ms: u64,
    pub(super) motion_clock: Instant,
    /// The sequence number of the next event this map broadcasts.
    pub(super) next_event_seq: Cell<u64>,
    /// Events broadcast since the world last delivered them (stage 3c, see
    /// [`World::deliver_map_events`]).
    pub(super) undelivered: RefCell<Vec<(u64, S2cMsg)>>,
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
            route_wishes: Vec::new(),
            #[cfg(test)]
            hold_route_wishes: false,
            populated: true,
            empty_since: None,
            owned_follow: HashMap::new(),
            quiet_without_players: false,
            next_npc_motion_id: 0,
            source_npc_reset_generation: 0,
            motion_time_ms: 0,
            last_npc_movement_pass_ms: 0,
            motion_clock: Instant::now(),
            next_event_seq: Cell::new(0),
            undelivered: RefCell::default(),
        }
    }

    /// Broadcast `msg` to the map: the world delivers it to every connected
    /// player on the map after this access (stage 3c, see
    /// [`World::deliver_map_events`]).
    pub fn broadcast(&self, msg: S2cMsg) {
        let seq = self.next_event_seq.replace(self.next_event_seq.get() + 1);
        #[cfg(test)]
        let _ = self.events.send(msg.clone());
        // Emptied at least once per world frame, so it needs no limit.
        self.undelivered.borrow_mut().push((seq, msg));
        MAP_EVENTS_BROADCAST.set(MAP_EVENTS_BROADCAST.get() + 1);
    }

    /// A session's subscription from now on (see [`MapSubscription`]).
    pub(crate) fn subscribe(&self) -> MapSubscription {
        MapSubscription {
            map_id: self.name.clone(),
            from_seq: self.next_event_seq.get(),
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
    pub(super) fn retire_debug_actor_target(&mut self, runtime_id: &str) {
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

    /// The actors with these `ids`, in the order of [`Self::npcs`].
    pub(crate) fn npcs_with_ids<'a>(
        &self,
        ids: impl Iterator<Item = &'a str>,
    ) -> Vec<&NpcInstance> {
        let slots = ids.filter_map(|id| self.npc_index.find_id(&self.npcs, id));
        let mut slots: Vec<usize> = slots.collect();
        slots.sort_unstable();
        slots.dedup();
        slots.into_iter().map(|slot| &self.npcs[slot]).collect()
    }

    /// Whether a pet or summon of `owner_name` is here and alive.
    pub(crate) fn has_living_companion_of(&self, owner_name: &str) -> bool {
        self.npc_index
            .any_companion(&self.npcs, owner_name, NpcInstance::is_alive)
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
            dropped_by_account: String::new(),
        });
        id
    }

    /// 3.0.8 red-player PvP death drop: 60s priority for the killer and tagged
    /// with the victim's account so same-IP accounts cannot pick it up.
    pub(crate) fn drop_pvp_item_with_rng<R: Rng>(
        &mut self,
        item: ItemSlot,
        x: u16,
        y: u16,
        owner: String,
        dropped_by_account: String,
        rng: &mut R,
    ) -> String {
        const SOURCE_ID_CHARS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let id: String = (0..10)
            .map(|_| SOURCE_ID_CHARS[rng.gen_range(0..SOURCE_ID_CHARS.len())] as char)
            .collect();
        self.floor_items.push(FloorItem {
            id: id.clone(),
            item,
            x,
            y,
            owner,
            protect_ticks: 60,
            life_ticks: 90,
            dropped_by_account,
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

    /// The one-second decision pass has nothing to do on this map while no
    /// player is on it: no NPC has active AI, a target or a pending death
    /// cleanup, none walks a route and no player's pet or summon is here.
    /// (Each step of the pass then only scans every NPC to find that out,
    /// which with ~67 000 NPCs on 92 maps held the world ~100 ms a second
    /// on a phone running the 单机版.)
    pub(super) fn settled_without_players(&self) -> bool {
        self.npc_routes.is_empty()
            && self.npcs.iter().all(|npc| {
                !npc.active_ai
                    && npc.target_player.is_empty()
                    && !npc.death_effect_cleanup_pending
                    && npc.owner_name.is_empty()
            })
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
    pub(super) fn process_source_floor_lifecycle(&mut self, secs: u32) {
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
    /// Type-1 task entities expire instead of respawning, and a dead world
    /// boss leaves: its own clock brings the next one. Persistent fixed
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
            let npc = &self.npcs[index];
            if npc.template.source_type == 1 || super::world_bosses::is_world_boss(npc) {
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

        for event in events {
            self.broadcast(event);
        }
        if !self.populated && !reset_ids.is_empty() {
            // Who rested on the unloaded map is up again (see `resting`).
            self.unload_population();
        }
        reset_ids
    }

    /// Source 10-second `ProcessMapNpc` idle pass. The server restores Stand
    /// and heals one third of max life only while they have no target. The
    /// contribution ledger clears when healing reaches full life. Idle wander
    /// (`NpcRandomRun`) is the separate 4 s pass in `npc_wander`; a target-free
    /// NPC still on its wander route keeps running here (the source server
    /// had already placed it at the destination).
    pub(super) fn process_idle_npcs(&mut self) {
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
    pub(super) fn maintain_npc_targets(&mut self, players: &HashMap<String, NpcPlayerSnapshot>) {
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
        let mut turned = Vec::new();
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
            let (from_x, from_y) = (npc.x, npc.y);
            let valid = |(x, y): (u16, u16)| {
                from_x.abs_diff(x) < SOURCE_NPC_TARGET_LOSS_X
                    && from_y.abs_diff(y) < SOURCE_NPC_TARGET_LOSS_Y
            };
            if !target_position.is_some_and(valid) {
                // Its companion fell or was called back: the fight goes on with
                // the owner, if he is near. Letting go would heal the monster.
                let owner = players.get(&npc.target_player).filter(|_| owner_valid);
                if npc.target_kind != NpcTargetKind::Player
                    && owner.is_some_and(|owner| valid((owner.x, owner.y)))
                {
                    npc.target_kind = NpcTargetKind::Player;
                    turned.push((npc.target_player.clone(), npc.id.clone()));
                    changed.push(npc_view(npc));
                    continue;
                }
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
        for (owner, monster) in turned {
            self.companions_notice(&owner, &monster);
        }
        for npc in changed {
            self.broadcast(S2cMsg::NpcChanged { npc });
        }
    }

    /// Apply the client `NpcAttack` command pair after the owning task save.
    /// The client selects the first same-display-name NPC in nearby-list order,
    /// converts a talk NPC to `ACT_INIT`, then the server independently accepts
    /// the player target only within 200×200 and when the player is not hidden.
    pub(super) fn activate_script_npc_attack(
        &mut self,
        npc_name: &str,
        player: &NpcPlayerSnapshot,
    ) {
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

    pub(super) fn near_script_npc_index(
        &self,
        npc_name: &str,
        player: &NpcPlayerSnapshot,
    ) -> Option<usize> {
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
    pub(super) fn hide_near_script_npc(&mut self, npc_name: &str, player: &NpcPlayerSnapshot) {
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
    pub(super) fn randomize_near_script_npc(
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
    pub(super) fn acquire_active_npcs_for_player(
        &mut self,
        player: &NpcPlayerSnapshot,
    ) -> Vec<String> {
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
    /// Fights with monsters are decided on the frames too
    /// ([`super::companion_fight`]); this one-second pass finds an idle
    /// companion something to do, and keeps the fights with other players.
    pub(super) fn process_owned_summon_ai(
        &mut self,
        players: &HashMap<String, NpcPlayerSnapshot>,
        allowed_pvp_pairs: &HashSet<(String, String)>,
        passability: &PassabilityMap,
        rng: &mut impl Rng,
    ) -> Vec<OwnedSummonAttack> {
        // Most maps hold no player's pet or summon: skip building the
        // target list (a copy of every monster) for them.
        if !self.npcs.iter().any(|npc| {
            matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                && !npc.owner_name.is_empty()
        }) {
            return Vec::new();
        }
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
            let now = self.motion_time_ms;
            let follow = self.owned_follow.get_mut(&summon.id);
            let ordered = self
                .npc_routes
                .get(&summon.id)
                .is_some_and(super::npc_navigation::NpcMotion::is_manual)
                || follow
                    .as_ref()
                    .is_some_and(|follow| follow.awaits_order(now));
            let mut fight = follow.map(|follow| &mut follow.fight);
            if !summon.owned_target_id.is_empty()
                && fight
                    .as_ref()
                    .is_some_and(|fight| fight.seen_to(&summon.owned_target_id, now))
            {
                continue;
            }
            // Attack/magic animation has completed before the next one-second
            // slice. `KmNpc::OnAttack` returns to Stand and calls ProcessAI.
            if matches!(summon.state, EntityState::Attack | EntityState::Magic) {
                summon.state = EntityState::Stand;
            }

            let owner_dx = summon.x.abs_diff(owner.x);
            let owner_dy = summon.y.abs_diff(owner.y);
            // It stays on its monster while the owner walks away.
            let fighting = !owner.dead
                && targets.iter().any(|target| {
                    target.id == summon.owned_target_id
                        && target.entity_kind == EntityKind::Enemy
                        && target.hp > 0
                        && target.state != EntityState::Dead
                        && within_fight_leash(
                            (owner.x, owner.y),
                            (summon.x, summon.y),
                            (target.x, target.y),
                        )
                });
            if !fighting && (owner_dx > SOURCE_OWNED_WARP_X || owner_dy > SOURCE_OWNED_WARP_Y) {
                if targets.iter().any(|target| {
                    target.id == summon.owned_target_id && target.entity_kind == EntityKind::Enemy
                }) {
                    summon.owned_target_id.clear();
                }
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
            } else if !fighting
                && (owner_dx > SOURCE_OWNED_FOLLOW_X || owner_dy > SOURCE_OWNED_FOLLOW_Y)
            {
                summon.owned_target_id.clear();
                let active_motion = self.npc_routes.get_mut(&summon.id);
                if let Some(route) = chase_npc_to_position(
                    summon,
                    &map_name,
                    owner.x,
                    owner.y,
                    rng.gen_range(-64_i32..=64),
                    rng.gen_range(-32_i32..=32),
                    active_motion,
                ) {
                    routes.push(route);
                }
            } else if owner.dead {
                if summon.state == EntityState::Run && !self.npc_routes.contains_key(&summon.id) {
                    summon.state = EntityState::Stand;
                }
            } else {
                let within_owner_leash = |target: &OwnedTargetSnapshot| {
                    owner.x.abs_diff(target.x) <= SOURCE_OWNED_FOLLOW_X
                        && owner.y.abs_diff(target.y) <= SOURCE_OWNED_FOLLOW_Y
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
                    // Neither breaks off an ordered retreat.
                    let attackers: Vec<Attacker<'_>> = targets
                        .iter()
                        .filter(|target| {
                            !ordered
                                && target.entity_kind == EntityKind::Enemy
                                && target.hp > 0
                                && target.state != EntityState::Dead
                                && target.target_player == owner.name
                        })
                        .map(|target| Attacker {
                            id: &target.id,
                            x: target.x,
                            y: target.y,
                            strikes: target.target_kind,
                        })
                        .collect();
                    if let Some(attacker) = next_attacker(
                        &attackers,
                        (owner.x, owner.y),
                        summon,
                        fight.as_deref(),
                        now,
                    ) {
                        summon.owned_target_id = attacker;
                    }
                    if let Some(target) = targets.iter().find(|target| {
                        !ordered
                            && target.id == owner.basic_attack_target
                            && !fight
                                .as_ref()
                                .is_some_and(|fight| fight.leaves_alone(&target.id, now))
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
                    // A monster may be fought anywhere inside the fighting
                    // leash, another player only near the owner.
                    let in_leash = if target.entity_kind == EntityKind::Enemy {
                        within_fight_leash(
                            (owner.x, owner.y),
                            (summon.x, summon.y),
                            (target.x, target.y),
                        )
                    } else {
                        within_owner_leash(target)
                    };
                    if !in_leash {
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
                            if let Some(fight) = &mut fight {
                                fight.struck(now);
                            }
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
                            rng.gen_range(-64_i32..=64),
                            rng.gen_range(-32_i32..=32),
                            active_motion,
                        ) {
                            routes.push(route);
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
        self.want_routes(routes, passability);
        attacks
    }

    /// One source one-second `ProcessActNpcAI` pass, with the Windows
    /// client's NPC-run handshake folded into server authority. The source
    /// client updates its destination once per second, refinds the route at a
    /// waypoint, and advances at `speed*2` X / `speed` Y every 40 ms.
    pub(super) fn process_active_npcs(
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
                        offset_x,
                        offset_y,
                        active_motion,
                    ) {
                        routes.push(route);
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
        self.want_routes(routes, passability);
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

        self.companions_notice(&plan.hit.target_player, &plan.attacker.id);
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
    pub(super) fn apply_owned_entity_hit(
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

        self.companions_notice(&hit.target_player, &attacker.id);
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
        let index = self
            .npc_index
            .find_pet_matching(&self.npcs, owner_name, |pet| {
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
            .find_pet_mut_matching(&self.npcs, owner_name, |pet| pet.hp > 0 && pet.hp == before)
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
