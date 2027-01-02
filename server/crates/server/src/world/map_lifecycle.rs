use super::*;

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
        *delivery.map_id == *self.map_id && delivery.seq >= self.from_seq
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
    /// An owner's first view (a session entering the game, the actor of a
    /// character it parks). It replaces whatever an earlier owner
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
    pub map_id: Arc<str>,
    pub seq: u64,
    pub event: Arc<MapEvent>,
}

/// A floor item removed tentatively while the owning player transaction is
/// committed. The source-list position is retained so rollback is exact.
#[derive(Debug, Clone)]
pub struct FloorItemReservation {
    pub item: FloorItem,
    pub index: usize,
}

impl World {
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
                    effects: Default::default(),
                    target_player: String::new(),
                    target_kind: NpcTargetKind::Player,
                    owned_target_id: String::new(),
                    active_ai: false,
                    contributions: Vec::new(),
                    pet_species: String::new(),
                    transmog_skin: String::new(),
                    template: tmpl.clone(),
                });
            }
        }
        tracing::info!("Map '{}': {} NPCs spawned", map_name, map.npcs.len());
    }

    /// Deliver what the maps broadcast since the last world access (stage
    /// 3c): each event goes to every connected player whose copy is on that
    /// map, on its `map_events` lane; a map nobody is on drops its events.
    /// Runs whenever the world closes ([`owner::Lease`]), so a session's map
    /// events no longer come from its own channel subscription. The session
    /// keeps only the events at or after its [`MapSubscription`].
    pub(crate) fn deliver_map_events(&mut self) {
        self.mailboxes.hang_up_stalled();
        self.assistant_runtimes.flush_epoch();
        self.task_dialogues.flush_epoch();
        if self.tick_coalesces_map_events {
            return;
        }
        self.deliver_map_events_now();
    }

    pub(crate) fn deliver_map_events_now(&mut self) {
        let broadcast = MAP_EVENTS_BROADCAST.get();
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
            let events = map.undelivered.take();
            if events.is_empty() {
                continue;
            }
            let Some(recipients) = on_map.get(map_id.as_str()) else {
                continue;
            };
            let map_id: Arc<str> = map_id.as_str().into();
            for (seq, event) in events {
                let event = Arc::new(MapEvent::new(event));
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

/// Idle duration (seconds) after which a populated public map with zero online
/// players is evicted from memory.
pub(crate) const PUBLIC_MAP_IDLE_EVICT_SECS: u64 = 300;

impl World {
    /// Authoritatively scale all hostile map monsters according to v3 `map_policy`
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
                &cfg.map_policy.monster_offence,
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
                [
                    npc.template.fire_atk,
                    npc.template.lightning_atk,
                    npc.template.ice_atk,
                    npc.template.poison_atk,
                ],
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
            [
                tpl.fire_atk,
                tpl.lightning_atk,
                tpl.ice_atk,
                tpl.poison_atk,
            ] = scaled.element_atk;
            tpl.exp_reward = scaled.exp_reward;
            npc.hp = scaled.life_max;
        }
    }

    /// Materialize config-driven restored classic wild pets (v3 `pets_gacha`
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
    /// least [`PUBLIC_MAP_IDLE_EVICT_SECS`]; their dead stay ([`resting`]).
    /// Returns the number of evicted maps.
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
            let since = *map.empty_since.get_or_insert(now);
            if now.duration_since(since).as_secs() < PUBLIC_MAP_IDLE_EVICT_SECS {
                continue;
            }
            let loaded = map.npcs.len();
            map.unload_population();
            let evicted_npcs = loaded - map.npcs.len();
            map.npc_routes.clear();
            map.npc_routes.shrink_to_fit();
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
