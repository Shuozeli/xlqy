//! Compilers for NPC templates, map spawns, and quest-target spawn overlays.

use crate::common::{InputLoader, StringPool};
use crate::enums::{parse_entity_interaction, parse_entity_kind, parse_wu_xing};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct NpcTemplateJson {
    #[serde(default)]
    template_id: String,
    #[serde(default)]
    npc_list_backed: bool,
    #[serde(default)]
    entity_kind: String,
    #[serde(default)]
    chr_file: String,
    #[serde(default)]
    death_script: String,
    #[serde(default)]
    interaction: String,
    #[serde(default)]
    source_action: u8,
    #[serde(default)]
    source_type: u8,
    #[serde(default)]
    source_class: u8,
    #[serde(default)]
    source_wu_xing: u8,
    #[serde(default)]
    fixed_position: bool,
    name: String,
    level: u8,
    life_max: i32,
    #[serde(default)]
    accuracy: i32,
    #[serde(default)]
    dodge: i32,
    phys_atk: i32,
    phys_def: i32,
    #[serde(default)]
    magic_atk: i32,
    #[serde(default)]
    magic_def: i32,
    #[serde(default)]
    fire_atk: i32,
    #[serde(default)]
    fire_def: i32,
    #[serde(default)]
    lightning_atk: i32,
    #[serde(default)]
    lightning_def: i32,
    #[serde(default)]
    ice_atk: i32,
    #[serde(default)]
    ice_def: i32,
    #[serde(default)]
    poison_atk: i32,
    #[serde(default)]
    poison_def: i32,
    element: String,
    #[serde(default)]
    speed: u8,
    #[serde(default)]
    flying: bool,
    #[serde(default)]
    attack_interval_secs: u32,
    #[serde(default)]
    magic_count: u8,
    #[serde(default)]
    magic_level: u8,
    #[serde(default)]
    magic_interval_secs: u32,
    #[serde(default)]
    magic_files: Vec<String>,
    behavior: u8,
    #[serde(default)]
    source_respawn_secs: u32,
    respawn_secs: u32,
    #[serde(default)]
    min_drop_count: u8,
    #[serde(default)]
    max_drop_count: u8,
    #[serde(default)]
    immune_slow: bool,
    #[serde(default)]
    immune_fixup: bool,
    #[serde(default)]
    immune_faint: bool,
    exp_reward: i64,
    drop_table: String,
}

#[derive(Debug, Deserialize)]
struct FixedSpawnJson {
    template_id: String,
    spawn_id: String,
    entity_kind: String,
    chr_file: String,
    direction: u8,
    interaction: String,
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

#[derive(Debug, Deserialize)]
struct PopulationSpawnJson {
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

pub fn compile_npc_catalogue<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
) -> Result<(flatbuffers::WIPOffset<fb::NpcCatalogueTable<'a>>, usize, usize, usize)> {
    let templates: Vec<NpcTemplateJson> = loader.read_json("monsters/templates.json")?;
    let fixed_map: BTreeMap<String, Vec<FixedSpawnJson>> =
        loader.read_json("monsters/by_map.json")?;
    let pop_map: BTreeMap<String, Vec<PopulationSpawnJson>> =
        loader.read_json("monsters/population_by_map.json")?;

    let mut template_offs = Vec::with_capacity(templates.len());
    for t in &templates {
        let template_id_idx = pool.intern(&t.template_id);
        let chr_file_idx = pool.intern(&t.chr_file);
        let death_script_idx = pool.intern(&t.death_script);
        let name_idx = pool.intern(&t.name);
        let drop_table_idx = pool.intern(&t.drop_table);
        let mf_indices: Vec<u32> = t.magic_files.iter().map(|s| pool.intern(s)).collect();
        let magic_file_indices = Some(b.create_vector(&mf_indices));
        let off = fb::NpcTemplateTable::create(
            b,
            &fb::NpcTemplateTableArgs {
                template_id_idx,
                npc_list_backed: t.npc_list_backed,
                entity_kind: parse_entity_kind(&t.entity_kind)?,
                chr_file_idx,
                death_script_idx,
                interaction: parse_entity_interaction(&t.interaction)?,
                source_action: t.source_action,
                source_type: t.source_type,
                source_class: t.source_class,
                source_wu_xing: t.source_wu_xing,
                fixed_position: t.fixed_position,
                name_idx,
                level: t.level,
                life_max: t.life_max,
                accuracy: t.accuracy,
                dodge: t.dodge,
                phys_atk: t.phys_atk,
                phys_def: t.phys_def,
                magic_atk: t.magic_atk,
                magic_def: t.magic_def,
                fire_atk: t.fire_atk,
                fire_def: t.fire_def,
                lightning_atk: t.lightning_atk,
                lightning_def: t.lightning_def,
                ice_atk: t.ice_atk,
                ice_def: t.ice_def,
                poison_atk: t.poison_atk,
                poison_def: t.poison_def,
                element: parse_wu_xing(&t.element)?,
                speed: t.speed,
                flying: t.flying,
                attack_interval_secs: t.attack_interval_secs,
                magic_count: t.magic_count,
                magic_level: t.magic_level,
                magic_interval_secs: t.magic_interval_secs,
                magic_file_indices,
                behavior: t.behavior,
                source_respawn_secs: t.source_respawn_secs,
                respawn_secs: t.respawn_secs,
                min_drop_count: t.min_drop_count,
                max_drop_count: t.max_drop_count,
                immune_slow: t.immune_slow,
                immune_fixup: t.immune_fixup,
                immune_faint: t.immune_faint,
                exp_reward: t.exp_reward,
                drop_table_idx,
            },
        );
        template_offs.push(off);
    }

    let mut fixed_total = 0usize;
    let mut fixed_map_offs = Vec::with_capacity(fixed_map.len());
    for (map_name, rows) in &fixed_map {
        let map_name_idx = pool.intern(map_name);
        let mut records = Vec::with_capacity(rows.len());
        for r in rows {
            records.push(fb::FixedSpawnRecord::new(
                pool.intern(&r.template_id),
                pool.intern(&r.spawn_id),
                pool.intern(&r.chr_file),
                pool.intern(&r.source_file),
                pool.intern(&r.name),
                pool.intern(&r.map_name),
                r.source_section,
                r.x,
                r.y,
                r.anchor_x,
                r.anchor_y,
                r.home_x,
                r.home_y,
                parse_entity_kind(&r.entity_kind)?,
                parse_entity_interaction(&r.interaction)?,
                r.direction,
                r.source_action,
                r.has_anchor,
            ));
        }
        fixed_total += records.len();
        let spawns = Some(b.create_vector(&records));
        fixed_map_offs.push(fb::MapFixedSpawnsTable::create(
            b,
            &fb::MapFixedSpawnsTableArgs {
                map_name_idx,
                spawns,
            },
        ));
    }

    let mut pop_total = 0usize;
    let mut pop_map_offs = Vec::with_capacity(pop_map.len());
    for (map_name, rows) in &pop_map {
        let map_name_idx = pool.intern(map_name);
        let mut records = Vec::with_capacity(rows.len());
        for r in rows {
            let canonical = format!(
                "npc-spawn/population/{}/{}/{:04}",
                map_name, r.name, r.source_slot
            );
            let spawn_id_override_idx = if r.spawn_id == canonical {
                0
            } else {
                pool.intern(&r.spawn_id)
            };
            records.push(fb::PopulationSpawnRecord::new(
                pool.intern(&r.template_id),
                spawn_id_override_idx,
                pool.intern(&r.name),
                pool.intern(&r.source_file),
                r.source_row,
                r.source_slot,
                r.x,
                r.y,
                r.anchor_x,
                r.anchor_y,
                r.direction,
                r.has_anchor,
            ));
        }
        pop_total += records.len();
        let spawns = Some(b.create_vector(&records));
        pop_map_offs.push(fb::MapPopulationSpawnsTable::create(
            b,
            &fb::MapPopulationSpawnsTableArgs {
                map_name_idx,
                spawns,
            },
        ));
    }

    let templates_vec = Some(b.create_vector(&template_offs));
    let fixed_by_map = Some(b.create_vector(&fixed_map_offs));
    let populations_by_map = Some(b.create_vector(&pop_map_offs));
    let table = fb::NpcCatalogueTable::create(
        b,
        &fb::NpcCatalogueTableArgs {
            templates: templates_vec,
            fixed_by_map,
            populations_by_map,
        },
    );
    Ok((table, templates.len(), fixed_total, pop_total))
}

