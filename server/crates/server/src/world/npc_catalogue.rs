//! The converted source definitions every map spawns its NPCs from.

use super::*;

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
pub(super) struct SpawnEntry {
    pub(super) template_id: String,
    pub(super) spawn_id: String,
    pub(super) entity_kind: EntityKind,
    pub(super) chr_file: String,
    pub(super) direction: u8,
    pub(super) interaction: EntityInteraction,
    pub(super) source_action: u8,
    pub(super) anchor_x: u16,
    pub(super) anchor_y: u16,
    pub(super) has_anchor: bool,
    pub(super) home_x: u16,
    pub(super) home_y: u16,
    pub(super) source_file: String,
    pub(super) source_section: u32,
    pub(super) name: String,
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) map_name: String,
}

/// Deterministic runtime slot produced from a source `MapList.txt` count.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct PopulationSpawnEntry {
    pub(super) template_id: String,
    pub(super) spawn_id: String,
    pub(super) name: String,
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) direction: u8,
    pub(super) anchor_x: u16,
    pub(super) anchor_y: u16,
    pub(super) has_anchor: bool,
    pub(super) source_file: String,
    pub(super) source_row: u32,
    pub(super) source_slot: u32,
}

/// Reusable definitions behind the selected server's `LoadMapNpc`.
///
/// Live NPC instances deliberately do not serve as prototypes: task scripts,
/// combat, and AI mutate them. Reload reconstructs clean MapList slots and
/// fixed `.npc` rows from these immutable converted source definitions.
#[derive(Debug, Clone, Default)]
pub(crate) struct SourceMapNpcCatalogue {
    pub(super) fixed: HashMap<String, Vec<SpawnEntry>>,
    pub(super) populations: HashMap<String, Vec<PopulationSpawnEntry>>,
    /// Remake overlay: script-only quest kill targets as fixed spawns.
    pub(super) quest_targets: quest_target_spawns::QuestTargetSpawns,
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

    pub(super) fn map_names(&self) -> HashSet<&str> {
        self.fixed
            .keys()
            .chain(self.populations.keys())
            .map(String::as_str)
            .collect()
    }

    pub(super) fn fixed_count(&self) -> usize {
        self.fixed.values().map(Vec::len).sum()
    }

    pub(super) fn population_count(&self) -> usize {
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
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        template,
    }
}
