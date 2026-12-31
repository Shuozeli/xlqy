//! FlatBuffers decoders for map obstacles, client obstacles, client traps, and actor sprites.

use std::collections::BTreeMap;

use anyhow::{anyhow, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::{decode_quad, opt_str, pool_str, verify};
use crate::passability::client_obstacles::{
    ObstacleCatalogue as ClientObstacleCatalogue, ObstacleRecord as ClientObstacleRecord,
};
use crate::passability::client_traps::{
    ClientMap, ClientTrap, ClientTrapCatalogue, SourceArchive, SourceCounts as TrapCounts,
    SourceSemantics,
};
use crate::passability::{ObstacleCatalogue, ObstacleRecord};
use crate::snapshot::sprite_catalogue::{
    ActorSpriteCatalogue, PlayerSpriteMetadata, SpriteActionDesc, SpriteDesc,
};

pub(crate) fn decode_obstacles(bytes: &[u8]) -> Result<ObstacleCatalogue> {
    let root = verify(bytes)?;
    let t = root
        .obstacles()
        .ok_or_else(|| anyhow!("missing obstacles"))?;
    let maps = t
        .maps()
        .map(|v| {
            v.iter()
                .map(|m| ObstacleRecord {
                    name: opt_str(m.name()),
                    cols: m.cols() as usize,
                    rows: m.rows() as usize,
                    byte_length: m.byte_length() as usize,
                    file: opt_str(m.file()),
                    city_quad: decode_quad(m.city_quad()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ObstacleCatalogue { maps })
}

pub(crate) fn decode_client_obstacles(bytes: &[u8]) -> Result<(u64, ClientObstacleCatalogue)> {
    let root = verify(bytes)?;
    let t = root
        .obstacles()
        .ok_or_else(|| anyhow!("missing obstacles"))?;
    let maps = t
        .maps()
        .map(|v| {
            v.iter()
                .map(|m| ClientObstacleRecord {
                    name: opt_str(m.name()),
                    cols: m.cols() as usize,
                    rows: m.rows() as usize,
                    sha256: opt_str(m.sha256()),
                    client_source: opt_str(m.client_source()),
                    client_sha256: opt_str(m.client_sha256()),
                    client_server_match: m.client_server_match(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((
        t.source_fnv1a64(),
        ClientObstacleCatalogue {
            version: t.version(),
            map_count: t.map_count() as usize,
            client_server_mismatch_count: t.client_server_mismatch_count() as usize,
            maps,
        },
    ))
}

pub(crate) fn decode_client_traps(bytes: &[u8]) -> Result<(u64, ClientTrapCatalogue)> {
    let root = verify(bytes)?;
    let t = root
        .client_traps()
        .ok_or_else(|| anyhow!("missing client_traps"))?;
    let later = t
        .later_mapless_patch()
        .ok_or_else(|| anyhow!("missing client_traps.later_mapless_patch"))?;
    let maps = t
        .maps()
        .map(|v| {
            v.iter()
                .map(|m| ClientMap {
                    name: opt_str(m.name()),
                    id: opt_str(m.id()),
                    source_archive: opt_str(m.source_archive()),
                    source_path: opt_str(m.source_path()),
                    source_sha256: opt_str(m.source_sha256()),
                    width_px: m.width_px() as usize,
                    height_px: m.height_px() as usize,
                    declared_trap_count: m.declared_trap_count() as usize,
                    traps: m
                        .traps()
                        .map(|tv| {
                            tv.iter()
                                .map(|tr| ClientTrap {
                                    source_index: tr.source_index() as usize,
                                    section_present: tr.section_present(),
                                    quad: decode_quad(tr.quad()),
                                    script: opt_str(tr.script()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((
        t.source_fnv1a64(),
        ClientTrapCatalogue {
            version: t.version(),
            source_semantics: SourceSemantics {
                client_lookup: opt_str(t.client_lookup()),
                point_test: opt_str(t.point_test()),
                missing_trap_section: opt_str(t.missing_trap_section()),
            },
            source_ini_sha256: opt_str(t.source_ini_sha256()),
            archive_precedence_low_to_high: t
                .archive_precedence_low_to_high()
                .map(|av| {
                    av.iter()
                        .map(|a| SourceArchive {
                            file: opt_str(a.file()),
                            sha256: opt_str(a.sha256()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            later_mapless_patch: SourceArchive {
                file: opt_str(later.file()),
                sha256: opt_str(later.sha256()),
            },
            counts: TrapCounts {
                maps: t.count_maps() as usize,
                maps_with_traps: t.count_maps_with_traps() as usize,
                declared_traps: t.count_declared_traps() as usize,
                defined_traps: t.count_defined_traps() as usize,
                missing_sections: t.count_missing_sections() as usize,
            },
            maps,
        },
    ))
}

fn decode_sprite_map(
    pool: &flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>,
    entries: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::SpriteDescEntryTable<'_>>>,
    >,
) -> Result<BTreeMap<String, SpriteDesc>> {
    let mut map = BTreeMap::new();
    let Some(vec) = entries else {
        return Ok(map);
    };
    for e in vec.iter() {
        let mut actions = Vec::new();
        if let Some(av) = e.actions() {
            actions.reserve(av.len());
            for a in av.iter() {
                actions.push(SpriteActionDesc {
                    name: pool_str(pool, a.name_idx())?.to_owned(),
                    category: pool_str(pool, a.category_idx())?.to_owned(),
                    id: pool_str(pool, a.id_idx())?.to_owned(),
                    fw: a.fw(),
                    fh: a.fh(),
                    dirs: a.dirs(),
                    frames: a.frames(),
                    cx: a.cx(),
                    cy: a.cy(),
                    frame_ms: a.frame_ms(),
                    first_frame_offset_y_by_direction: a
                        .first_frame_offset_y_by_direction()
                        .map(|v| v.iter().collect())
                        .unwrap_or_default(),
                    sheet_width: a.sheet_width(),
                    sheet_height: a.sheet_height(),
                    cell_width: a.cell_width(),
                    cell_height: a.cell_height(),
                });
            }
        }
        map.insert(
            pool_str(pool, e.key_idx())?.to_owned(),
            SpriteDesc {
                category: pool_str(pool, e.category_idx())?.to_owned(),
                id: pool_str(pool, e.id_idx())?.to_owned(),
                fw: e.fw(),
                fh: e.fh(),
                dirs: e.dirs(),
                frames: e.frames(),
                cx: e.cx(),
                cy: e.cy(),
                frame_ms: e.frame_ms(),
                first_frame_offset_y_by_direction: e
                    .first_frame_offset_y_by_direction()
                    .map(|v| v.iter().collect())
                    .unwrap_or_default(),
                sheet_width: e.sheet_width(),
                sheet_height: e.sheet_height(),
                cell_width: e.cell_width(),
                cell_height: e.cell_height(),
                actions,
                corpse_fades: e.corpse_fades(),
            },
        );
    }
    Ok(map)
}

pub(crate) fn decode_actor_sprites(bytes: &[u8]) -> Result<ActorSpriteCatalogue> {
    let root = verify(bytes)?;
    let pool = root.strings().ok_or_else(|| anyhow!("missing string pool"))?;
    let t = root
        .actor_sprites()
        .ok_or_else(|| anyhow!("missing actor_sprites"))?;
    let mut players = BTreeMap::new();
    if let Some(pv) = t.players() {
        for p in pv.iter() {
            players.insert(
                opt_str(p.key()),
                PlayerSpriteMetadata {
                    center_y: p.center_y(),
                    first_frame_offset_y_by_direction: p
                        .first_frame_offset_y_by_direction()
                        .map(|v| v.iter().collect())
                        .unwrap_or_default(),
                    actions: p
                        .actions()
                        .map(|av| {
                            av.iter()
                                .map(|a| (opt_str(a.name()), a.frames(), a.frame_ms()))
                                .collect()
                        })
                        .unwrap_or_default(),
                },
            );
        }
    }
    Ok(ActorSpriteCatalogue::from_decoded(
        t.schema_version(),
        decode_sprite_map(&pool, t.enemies())?,
        decode_sprite_map(&pool, t.npcs())?,
        decode_sprite_map(&pool, t.supplemental())?,
        players,
    ))
}
