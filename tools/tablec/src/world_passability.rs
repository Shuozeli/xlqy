//! Compilers for `maps/obstacles/catalogue.json` and `maps/client_traps/catalogue.json`.

use crate::common::{quad_i32, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ObstacleRecordJson {
    name: String,
    cols: u32,
    rows: u32,
    byte_length: u32,
    file: String,
    #[serde(default)]
    city_quad: [[i32; 2]; 4],
    sha256: String,
    client_source: String,
    client_sha256: String,
    client_server_match: bool,
}

#[derive(Debug, Deserialize)]
struct ObstacleFileJson {
    version: u32,
    map_count: u32,
    client_server_mismatch_count: u32,
    maps: Vec<ObstacleRecordJson>,
}

pub fn compile_obstacles<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ObstacleCatalogueTable<'a>>> {
    let (src, fnv): (ObstacleFileJson, u64) =
        loader.read_json_with_fnv("maps/obstacles/catalogue.json")?;
    ensure!(src.version == 2, "unsupported obstacle catalogue version");
    let offs: Vec<_> = src
        .maps
        .iter()
        .map(|m| {
            let name = Some(b.create_string(&m.name));
            let file = Some(b.create_string(&m.file));
            let sha256 = Some(b.create_string(&m.sha256));
            let client_source = Some(b.create_string(&m.client_source));
            let client_sha256 = Some(b.create_string(&m.client_sha256));
            let q = quad_i32(m.city_quad);
            fb::ObstacleMapRecordTable::create(
                b,
                &fb::ObstacleMapRecordTableArgs {
                    name,
                    cols: m.cols,
                    rows: m.rows,
                    byte_length: m.byte_length,
                    file,
                    city_quad: Some(&q),
                    sha256,
                    client_source,
                    client_sha256,
                    client_server_match: m.client_server_match,
                },
            )
        })
        .collect();
    let maps = Some(b.create_vector(&offs));
    Ok(fb::ObstacleCatalogueTable::create(
        b,
        &fb::ObstacleCatalogueTableArgs {
            version: src.version,
            map_count: src.map_count,
            client_server_mismatch_count: src.client_server_mismatch_count,
            source_fnv1a64: fnv,
            maps,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrapSemanticsJson {
    client_lookup: String,
    point_test: String,
    missing_trap_section: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrapArchiveJson {
    file: String,
    sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrapCountsJson {
    maps: u32,
    maps_with_traps: u32,
    declared_traps: u32,
    defined_traps: u32,
    missing_sections: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrapEntryJson {
    source_index: u32,
    section_present: bool,
    quad: [[i32; 2]; 4],
    script: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrapMapJson {
    name: String,
    id: String,
    source_archive: String,
    source_path: String,
    source_sha256: String,
    width_px: u32,
    height_px: u32,
    declared_trap_count: u32,
    traps: Vec<TrapEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientTrapsFileJson {
    version: u32,
    source_semantics: TrapSemanticsJson,
    source_ini_sha256: String,
    archive_precedence_low_to_high: Vec<TrapArchiveJson>,
    later_mapless_patch: TrapArchiveJson,
    counts: TrapCountsJson,
    maps: Vec<TrapMapJson>,
}

pub fn compile_client_traps<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ClientTrapCatalogueTable<'a>>> {
    let (src, fnv): (ClientTrapsFileJson, u64) =
        loader.read_json_with_fnv("maps/client_traps/catalogue.json")?;
    ensure!(src.version == 1, "unsupported client_traps version");

    let arch_offs: Vec<_> = src
        .archive_precedence_low_to_high
        .iter()
        .map(|a| {
            let file = Some(b.create_string(&a.file));
            let sha256 = Some(b.create_string(&a.sha256));
            fb::ClientTrapArchiveTable::create(b, &fb::ClientTrapArchiveTableArgs { file, sha256 })
        })
        .collect();
    let later_file = Some(b.create_string(&src.later_mapless_patch.file));
    let later_sha = Some(b.create_string(&src.later_mapless_patch.sha256));
    let later_mapless_patch = Some(fb::ClientTrapArchiveTable::create(
        b,
        &fb::ClientTrapArchiveTableArgs {
            file: later_file,
            sha256: later_sha,
        },
    ));

    let map_offs: Vec<_> = src
        .maps
        .iter()
        .map(|m| {
            let trap_offs: Vec<_> = m
                .traps
                .iter()
                .map(|t| {
                    let q = quad_i32(t.quad);
                    let script = Some(b.create_string(&t.script));
                    fb::ClientTrapEntryTable::create(
                        b,
                        &fb::ClientTrapEntryTableArgs {
                            source_index: t.source_index,
                            section_present: t.section_present,
                            quad: Some(&q),
                            script,
                        },
                    )
                })
                .collect();
            let name = Some(b.create_string(&m.name));
            let id = Some(b.create_string(&m.id));
            let source_archive = Some(b.create_string(&m.source_archive));
            let source_path = Some(b.create_string(&m.source_path));
            let source_sha256 = Some(b.create_string(&m.source_sha256));
            let traps = Some(b.create_vector(&trap_offs));
            fb::ClientTrapMapTable::create(
                b,
                &fb::ClientTrapMapTableArgs {
                    name,
                    id,
                    source_archive,
                    source_path,
                    source_sha256,
                    width_px: m.width_px,
                    height_px: m.height_px,
                    declared_trap_count: m.declared_trap_count,
                    traps,
                },
            )
        })
        .collect();

    let client_lookup = Some(b.create_string(&src.source_semantics.client_lookup));
    let point_test = Some(b.create_string(&src.source_semantics.point_test));
    let missing_trap_section = Some(b.create_string(&src.source_semantics.missing_trap_section));
    let source_ini_sha256 = Some(b.create_string(&src.source_ini_sha256));
    let archive_precedence_low_to_high = Some(b.create_vector(&arch_offs));
    let maps = Some(b.create_vector(&map_offs));
    Ok(fb::ClientTrapCatalogueTable::create(
        b,
        &fb::ClientTrapCatalogueTableArgs {
            version: src.version,
            source_fnv1a64: fnv,
            client_lookup,
            point_test,
            missing_trap_section,
            source_ini_sha256,
            archive_precedence_low_to_high,
            later_mapless_patch,
            count_maps: src.counts.maps,
            count_maps_with_traps: src.counts.maps_with_traps,
            count_declared_traps: src.counts.declared_traps,
            count_defined_traps: src.counts.defined_traps,
            count_missing_sections: src.counts.missing_sections,
            maps,
        },
    ))
}
