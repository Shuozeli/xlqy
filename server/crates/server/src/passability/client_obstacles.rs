//! The nine selected Windows-client `.obs` grids that differ from the server
//! movement grids. Assistant `KmNpc::CheckObst` reads this client view; source
//! movement and `KmMapPath` continue to read the authoritative server grids.
//!
//! The sparse patches were replayed from the SHA-pinned map2/3/4/5 base and
//! map1 patch BIGs. Every unchanged selected client grid is byte-identical to
//! its server grid. `2012.big` contains no `.obs` or `.map` entries.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::Deserialize;

use super::{PassGrid, LOW_OBST, MAP_OBST};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const EXPECTED_LEGACY_MAPS: usize = 92;
/// Custom V3 maps registered alongside the 92 legacy Windows source maps.
/// Legacy parity fingerprints (`EXPECTED_SERVER_SET_FNV1A64`, `PATCHES`) still
/// validate all 92 source maps byte-for-byte; custom V3 maps are validated for
/// exact client/server match and empty trap provenance.
pub(crate) const CUSTOM_V3_MAPS: &[&str] = &["灵材秘境"];
const EXPECTED_MAPS: usize = EXPECTED_LEGACY_MAPS + CUSTOM_V3_MAPS.len();
const EXPECTED_MISMATCHES: usize = 9;
const EXPECTED_CHANGED_CELLS: usize = 1_588;

pub(crate) fn is_custom_v3_map(name: &str) -> bool {
    CUSTOM_V3_MAPS.contains(&name)
}

#[derive(Debug, Deserialize)]
pub(crate) struct ObstacleCatalogue {
    pub(crate) version: u32,
    pub(crate) map_count: usize,
    pub(crate) client_server_mismatch_count: usize,
    pub(crate) maps: Vec<ObstacleRecord>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ObstacleRecord {
    pub(crate) name: String,
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) sha256: String,
    pub(crate) client_source: String,
    pub(crate) client_sha256: String,
    pub(crate) client_server_match: bool,
}

struct PatchSpec {
    name: &'static str,
    source_archive: &'static str,
    archive_sha256: &'static str,
    virtual_path: &'static str,
    server_sha256: &'static str,
    client_sha256: &'static str,
    server_fnv1a64: u64,
    client_fnv1a64: u64,
    changed_cells: usize,
    packed: &'static str,
}

include!("client_obstacles_data.rs");

fn fnv_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME);
    }
    hash
}

fn grid_fingerprint(grid: &PassGrid) -> u64 {
    grid.values.iter().fold(FNV_OFFSET, |hash, value| {
        fnv_update(hash, &value.to_le_bytes())
    })
}

fn aggregate_grid_fingerprint(mut hash: u64, name: &str, grid: &PassGrid) -> Result<u64> {
    let name_length = u16::try_from(name.len()).context("client obstacle map name is too long")?;
    let cols = u32::try_from(grid.cols).context("client obstacle grid is too wide")?;
    let rows = u32::try_from(grid.rows).context("client obstacle grid is too tall")?;
    hash = fnv_update(hash, &name_length.to_le_bytes());
    hash = fnv_update(hash, name.as_bytes());
    hash = fnv_update(hash, &cols.to_le_bytes());
    hash = fnv_update(hash, &rows.to_le_bytes());
    for value in &grid.values {
        hash = fnv_update(hash, &value.to_le_bytes());
    }
    Ok(hash)
}

fn validate_provenance(record: &ObstacleRecord, patch: &PatchSpec) -> Result<()> {
    if record.sha256 != patch.server_sha256 || record.client_sha256 != patch.client_sha256 {
        bail!(
            "source obstacle SHA-256 declaration differs for {}",
            record.name
        );
    }
    let (_, declared_source) = record
        .client_source
        .split_once("/extracted_big/")
        .context("client obstacle source has no archive path")?;
    let (declared_archive, declared_path) = declared_source
        .split_once('/')
        .context("client obstacle source has no virtual path")?;
    if !format!("/{declared_path}").eq_ignore_ascii_case(patch.virtual_path) {
        bail!("client obstacle virtual path differs for {}", record.name);
    }
    // The checked-in obstacle catalogue labels 泰山 as map5, but the selected
    // map1 patch contains the exact same `.obs` bytes. The archive replay pins
    // map1 as the actual winner without altering the server-owned catalogue.
    if declared_archive != patch.source_archive.trim_end_matches(".big")
        && !(record.name == "泰山"
            && declared_archive == "map5"
            && patch.source_archive == "map1.big")
    {
        bail!(
            "client obstacle winning archive differs for {}",
            record.name
        );
    }
    if !SOURCE_ARCHIVES
        .iter()
        .any(|(name, sha)| *name == patch.source_archive && *sha == patch.archive_sha256)
    {
        bail!("unknown client obstacle archive digest for {}", record.name);
    }
    Ok(())
}

fn apply_patch(grid: &PassGrid, patch: &PatchSpec) -> Result<PassGrid> {
    if grid_fingerprint(grid) != patch.server_fnv1a64 {
        bail!("server obstacle bytes differ for {}", patch.name);
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(patch.packed)
        .with_context(|| format!("decode selected client obstacle patch for {}", patch.name))?;
    if raw.len() != patch.changed_cells * 6 {
        bail!(
            "selected client obstacle patch length differs for {}",
            patch.name
        );
    }
    let mut selected = grid.clone();
    let mut last_index = None;
    for cell in raw.chunks_exact(6) {
        let index = u32::from_le_bytes(cell[0..4].try_into().unwrap()) as usize;
        let value = u16::from_le_bytes(cell[4..6].try_into().unwrap());
        if last_index.is_some_and(|last| index <= last)
            || !matches!(value, 0 | LOW_OBST | MAP_OBST)
            || index >= selected.values.len()
            || selected.values[index] == value
        {
            bail!("invalid selected client obstacle cell in {}", patch.name);
        }
        selected.values[index] = value;
        last_index = Some(index);
    }
    if grid_fingerprint(&selected) != patch.client_fnv1a64 {
        bail!("selected client obstacle bytes differ for {}", patch.name);
    }
    Ok(selected)
}

/// Load a complete client obstacle view. Only the nine differing grids are
/// cloned; callers use the server grid for the other 83 verified matches.
pub(super) fn load(
    fbs_path: &Path,
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, PassGrid>> {
    let raw = std::fs::read(fbs_path).with_context(|| {
        format!(
            "read client obstacle declaration {}",
            fbs_path.display()
        )
    })?;
    let (source_fnv1a64, catalogue) =
        crate::world_tables_fbs::world_passability::decode_client_obstacles(&raw)
            .context("decode client obstacle declaration")?;
    validate(source_fnv1a64, catalogue, grids)
}

fn validate(
    source_fnv1a64: u64,
    catalogue: ObstacleCatalogue,
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, PassGrid>> {
    if source_fnv1a64 != EXPECTED_CATALOGUE_FNV1A64 {
        bail!("client obstacle declaration fingerprint differs from source replay");
    }
    if catalogue.version != 2
        || catalogue.map_count != EXPECTED_MAPS
        || catalogue.maps.len() != EXPECTED_MAPS
        || grids.len() != EXPECTED_MAPS
        || catalogue.client_server_mismatch_count != EXPECTED_MISMATCHES
        || PATCHES.len() != EXPECTED_MISMATCHES
        || PATCHES
            .iter()
            .map(|patch| patch.changed_cells)
            .sum::<usize>()
            != EXPECTED_CHANGED_CELLS
    {
        bail!("selected client obstacle map totals differ");
    }

    let mut aggregate = FNV_OFFSET;
    let mut custom_seen = 0usize;
    let mut overrides = HashMap::with_capacity(PATCHES.len());
    for record in catalogue.maps {
        let grid = grids
            .get(&record.name)
            .with_context(|| format!("client obstacle map has no server grid: {}", record.name))?;
        if grid.cols != record.cols || grid.rows != record.rows {
            bail!(
                "client and server obstacle dimensions differ for {}",
                record.name
            );
        }
        if is_custom_v3_map(&record.name) {
            if !record.client_server_match || record.sha256 != record.client_sha256 {
                bail!(
                    "custom V3 obstacle map '{}' must declare matching client/server grids",
                    record.name
                );
            }
            custom_seen += 1;
            continue;
        }
        aggregate = aggregate_grid_fingerprint(aggregate, &record.name, grid)?;
        let patch = PATCHES.iter().find(|patch| patch.name == record.name);
        if record.client_server_match {
            if record.sha256 != record.client_sha256 || patch.is_some() {
                bail!(
                    "client obstacle match declaration differs for {}",
                    record.name
                );
            }
        } else {
            let patch = patch.with_context(|| {
                format!("selected client obstacle patch missing for {}", record.name)
            })?;
            validate_provenance(&record, patch)?;
            let selected = apply_patch(grid, patch)?;
            if overrides.insert(record.name, selected).is_some() {
                bail!("duplicate selected client obstacle map");
            }
        }
    }
    if custom_seen != CUSTOM_V3_MAPS.len() {
        bail!(
            "custom V3 obstacle map count mismatch: found {custom_seen}, expected {}",
            CUSTOM_V3_MAPS.len()
        );
    }
    if aggregate != EXPECTED_SERVER_SET_FNV1A64 || overrides.len() != PATCHES.len() {
        bail!("source obstacle grid set differs from selected client replay");
    }
    Ok(overrides)
}

#[cfg(test)]
mod tests;
