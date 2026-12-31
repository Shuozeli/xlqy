//! FlatBuffers decoders for NPC templates, map spawns, and quest target spawns.

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use xlqy3_shared::models::NpcTemplate;

use super::{
    decode_entity_interaction, decode_entity_kind, decode_wu_xing, opt_str, pool_str, verify,
};
pub(crate) use super::loot_scripts::{decode_death_scripts, decode_source_drops};
use crate::world::npc_catalogue::{PopulationSpawnEntry, SpawnEntry};
use crate::world::quest_target_spawns::{Declaration as QuestTargetDecl, GroupDecl};

pub(crate) fn decode_npc_templates(bytes: &[u8]) -> Result<Vec<NpcTemplate>> {
    let root = verify(bytes)?;
    let pool = root.strings().ok_or_else(|| anyhow!("missing string pool"))?;
    let cat = root
        .npc_catalogue()
        .ok_or_else(|| anyhow!("missing npc_catalogue"))?;
    let Some(tpls) = cat.templates() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(tpls.len());
    for t in tpls.iter() {
        let mut magic_files = Vec::new();
        if let Some(mfs) = t.magic_file_indices() {
            magic_files.reserve(mfs.len());
            for idx in mfs.iter() {
                magic_files.push(pool_str(&pool, idx)?.to_owned());
            }
        }
        out.push(NpcTemplate {
            template_id: pool_str(&pool, t.template_id_idx())?.to_owned(),
            npc_list_backed: t.npc_list_backed(),
            entity_kind: decode_entity_kind(t.entity_kind()),
            chr_file: pool_str(&pool, t.chr_file_idx())?.to_owned(),
            death_script: pool_str(&pool, t.death_script_idx())?.to_owned(),
            interaction: decode_entity_interaction(t.interaction()),
            source_action: t.source_action(),
            source_type: t.source_type(),
            source_class: t.source_class(),
            source_wu_xing: t.source_wu_xing(),
            fixed_position: t.fixed_position(),
            name: pool_str(&pool, t.name_idx())?.to_owned(),
            level: t.level(),
            life_max: t.life_max(),
            accuracy: t.accuracy(),
            dodge: t.dodge(),
            phys_atk: t.phys_atk(),
            phys_def: t.phys_def(),
            magic_atk: t.magic_atk(),
            magic_def: t.magic_def(),
            fire_atk: t.fire_atk(),
            fire_def: t.fire_def(),
            lightning_atk: t.lightning_atk(),
            lightning_def: t.lightning_def(),
            ice_atk: t.ice_atk(),
            ice_def: t.ice_def(),
            poison_atk: t.poison_atk(),
            poison_def: t.poison_def(),
            element: decode_wu_xing(t.element()),
            speed: t.speed(),
            flying: t.flying(),
            attack_interval_secs: t.attack_interval_secs(),
            magic_count: t.magic_count(),
            magic_level: t.magic_level(),
            magic_interval_secs: t.magic_interval_secs(),
            magic_files,
            behavior: t.behavior(),
            source_respawn_secs: t.source_respawn_secs(),
            respawn_secs: t.respawn_secs(),
            min_drop_count: t.min_drop_count(),
            max_drop_count: t.max_drop_count(),
            immune_slow: t.immune_slow(),
            immune_fixup: t.immune_fixup(),
            immune_faint: t.immune_faint(),
            exp_reward: t.exp_reward(),
            drop_table: pool_str(&pool, t.drop_table_idx())?.to_owned(),
        });
    }
    Ok(out)
}

pub(crate) fn decode_map_spawns(
    bytes: &[u8],
) -> Result<(
    HashMap<String, Vec<SpawnEntry>>,
    HashMap<String, Vec<PopulationSpawnEntry>>,
)> {
    let root = verify(bytes)?;
    let pool = root.strings().ok_or_else(|| anyhow!("missing string pool"))?;
    let cat = root
        .npc_catalogue()
        .ok_or_else(|| anyhow!("missing npc_catalogue"))?;
    let mut fixed = HashMap::new();
    if let Some(maps) = cat.fixed_by_map() {
        for m in maps.iter() {
            let map_name = pool_str(&pool, m.map_name_idx())?.to_owned();
            let mut entries = Vec::new();
            if let Some(spawns) = m.spawns() {
                entries.reserve(spawns.len());
                for s in spawns.iter() {
                    entries.push(SpawnEntry {
                        template_id: pool_str(&pool, s.template_id_idx())?.to_owned(),
                        spawn_id: pool_str(&pool, s.spawn_id_idx())?.to_owned(),
                        entity_kind: decode_entity_kind(s.entity_kind()),
                        chr_file: pool_str(&pool, s.chr_file_idx())?.to_owned(),
                        direction: s.direction(),
                        interaction: decode_entity_interaction(s.interaction()),
                        source_action: s.source_action(),
                        anchor_x: s.anchor_x(),
                        anchor_y: s.anchor_y(),
                        has_anchor: s.has_anchor(),
                        home_x: s.home_x(),
                        home_y: s.home_y(),
                        source_file: pool_str(&pool, s.source_file_idx())?.to_owned(),
                        source_section: s.source_section(),
                        name: pool_str(&pool, s.name_idx())?.to_owned(),
                        x: s.x(),
                        y: s.y(),
                        map_name: pool_str(&pool, s.map_name_idx())?.to_owned(),
                    });
                }
            }
            fixed.insert(map_name, entries);
        }
    }
    let mut populations = HashMap::new();
    if let Some(maps) = cat.populations_by_map() {
        for m in maps.iter() {
            let map_name = pool_str(&pool, m.map_name_idx())?.to_owned();
            let mut entries = Vec::new();
            if let Some(spawns) = m.spawns() {
                entries.reserve(spawns.len());
                for s in spawns.iter() {
                    let name = pool_str(&pool, s.name_idx())?.to_owned();
                    let spawn_id = if s.spawn_id_override_idx() == 0 {
                        format!(
                            "npc-spawn/population/{map_name}/{name}/{:04}",
                            s.source_slot()
                        )
                    } else {
                        pool_str(&pool, s.spawn_id_override_idx())?.to_owned()
                    };
                    entries.push(PopulationSpawnEntry {
                        template_id: pool_str(&pool, s.template_id_idx())?.to_owned(),
                        spawn_id,
                        name,
                        x: s.x(),
                        y: s.y(),
                        direction: s.direction(),
                        anchor_x: s.anchor_x(),
                        anchor_y: s.anchor_y(),
                        has_anchor: s.has_anchor(),
                        source_file: pool_str(&pool, s.source_file_idx())?.to_owned(),
                        source_row: s.source_row(),
                        source_slot: s.source_slot(),
                    });
                }
            }
            populations.insert(map_name, entries);
        }
    }
    Ok((fixed, populations))
}

pub(crate) fn decode_quest_target_spawns(bytes: &[u8]) -> Result<QuestTargetDecl> {
    let root = verify(bytes)?;
    let t = root
        .quest_target_spawns()
        .ok_or_else(|| anyhow!("missing quest_target_spawns"))?;
    let groups = t
        .groups()
        .map(|v| {
            v.iter()
                .map(|g| {
                    let anchor = g.source_anchor().map(|p| [p.x(), p.y()]).unwrap_or([0, 0]);
                    let positions = g
                        .positions()
                        .map(|ps| ps.iter().map(|p| [p.x(), p.y()]).collect())
                        .unwrap_or_default();
                    GroupDecl {
                        quest: opt_str(g.quest()),
                        name: opt_str(g.name()),
                        map: opt_str(g.map()),
                        source_script: opt_str(g.source_script()),
                        source_anchor: anchor,
                        positions,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(QuestTargetDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        respawn_secs: t.respawn_secs(),
        groups,
    })
}
