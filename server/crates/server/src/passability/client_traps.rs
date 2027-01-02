//! The selected Windows *client* map traps used by `KmNpc::CheckObst`.
//!
//! Server portal regions are a separate source. Their Taihu geometry and
//! seven client-only regions differ from the client's patch-selected `.map`
//! definitions, so assistant acquisition must load this catalogue directly.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use super::client_obstacles::{is_custom_v3_map, CUSTOM_V3_MAPS};
use super::{PassGrid, CELL_HEIGHT, CELL_WIDTH};

const ARCHIVE_ORDER: [&str; 5] = ["map2.big", "map3.big", "map4.big", "map5.big", "map1.big"];
const EXPECTED_LEGACY_MAPS: usize = 92;
const EXPECTED_MAPS: usize = EXPECTED_LEGACY_MAPS + CUSTOM_V3_MAPS.len();
const EXPECTED_TRAP_MAPS: usize = 86;
const EXPECTED_DECLARED_TRAPS: usize = 227;
const EXPECTED_DEFINED_TRAPS: usize = 210;
const EXPECTED_MISSING_SECTIONS: usize = 17;
// The replay tool writes byte-for-byte deterministic JSON. Pin those bytes so
// even a structurally valid runtime edit cannot silently change CheckObst.
// This is an accidental-corruption fingerprint, not a security signature.
const EXPECTED_CATALOGUE_FNV1A64: u64 = 0x4c39_5274_8f40_8be0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceTrapQuad {
    /// The `.map` loader assigns 0=top, 1=left, 2=bottom, 3=right directly.
    /// Unlike `Area.ini`, it does not sort these vertices.
    vertices: [[i32; 2]; 4],
    /// The trap script the client names in `NM_RUN_SCRIPT` (empty for a
    /// missing section).
    script: String,
}

impl SourceTrapQuad {
    #[cfg(test)]
    pub(super) fn new(vertices: [[i32; 2]; 4], script: &str) -> Self {
        Self {
            vertices,
            script: script.to_string(),
        }
    }

    pub(super) fn script(&self) -> &str {
        &self.script
    }

    /// Boolean form of `KmQuad::Compare(x,y) == 1`, including source boundary
    /// inclusion and 32-bit signed multiplication behavior.
    pub(super) fn contains(&self, x: u16, y: u16) -> bool {
        let x = i32::from(x);
        let y = i32::from(y);
        let [top, left, bottom, right] = self.vertices;
        if y < top[1] || y > bottom[1] || x < left[0] || x > right[0] {
            return false;
        }
        let relative = self.vertices.map(|point| [point[0] - x, point[1] - y]);
        let cross_gt = |a: [i32; 2], b: [i32; 2]| a[0].wrapping_mul(b[1]) > b[0].wrapping_mul(a[1]);
        !cross_gt(relative[0], relative[1])
            && !cross_gt(relative[1], relative[2])
            && !cross_gt(relative[2], relative[3])
            && !cross_gt(relative[3], relative[0])
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientTrapCatalogue {
    pub(crate) version: u32,
    pub(crate) source_semantics: SourceSemantics,
    pub(crate) source_ini_sha256: String,
    pub(crate) archive_precedence_low_to_high: Vec<SourceArchive>,
    pub(crate) later_mapless_patch: SourceArchive,
    pub(crate) counts: SourceCounts,
    pub(crate) maps: Vec<ClientMap>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceSemantics {
    pub(crate) client_lookup: String,
    pub(crate) point_test: String,
    pub(crate) missing_trap_section: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceArchive {
    pub(crate) file: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceCounts {
    pub(crate) maps: usize,
    pub(crate) maps_with_traps: usize,
    pub(crate) declared_traps: usize,
    pub(crate) defined_traps: usize,
    pub(crate) missing_sections: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientMap {
    pub(crate) name: String,
    pub(crate) id: String,
    pub(crate) source_archive: String,
    pub(crate) source_path: String,
    pub(crate) source_sha256: String,
    pub(crate) width_px: usize,
    pub(crate) height_px: usize,
    pub(crate) declared_trap_count: usize,
    pub(crate) traps: Vec<ClientTrap>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientTrap {
    pub(crate) source_index: usize,
    pub(crate) section_present: bool,
    pub(crate) quad: [[i32; 2]; 4],
    pub(crate) script: String,
}

fn looks_like_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn load(
    fbs_path: &Path,
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, Vec<SourceTrapQuad>>> {
    let raw = std::fs::read(fbs_path)
        .with_context(|| format!("read client trap catalogue {}", fbs_path.display()))?;
    let (source_fnv1a64, catalogue) =
        crate::world_tables_fbs::world_passability::decode_client_traps(&raw)
            .with_context(|| format!("decode client trap catalogue {}", fbs_path.display()))?;
    validate_with_pin(source_fnv1a64, catalogue, grids)
        .with_context(|| format!("validate client trap catalogue {}", fbs_path.display()))
}

fn validate_with_pin(
    source_fnv1a64: u64,
    catalogue: ClientTrapCatalogue,
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, Vec<SourceTrapQuad>>> {
    if source_fnv1a64 != EXPECTED_CATALOGUE_FNV1A64 {
        bail!("client trap catalogue fingerprint differs from replayed source");
    }
    validate(catalogue, grids)
}

#[cfg(test)]
fn decode(
    raw: &[u8],
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, Vec<SourceTrapQuad>>> {
    let catalogue: ClientTrapCatalogue =
        serde_json::from_slice(raw).context("parse versioned client trap catalogue")?;
    validate(catalogue, grids)
}

fn validate(
    catalogue: ClientTrapCatalogue,
    grids: &HashMap<String, PassGrid>,
) -> Result<HashMap<String, Vec<SourceTrapQuad>>> {
    if catalogue.version != 1 {
        bail!(
            "unsupported client trap catalogue version {}",
            catalogue.version
        );
    }
    if catalogue.source_semantics.client_lookup
        != "map1 patch precedes map5/map4/map3/map2 base archives"
        || catalogue.source_semantics.point_test != "KmQuad::Compare==1"
        || catalogue.source_semantics.missing_trap_section
            != "all four vertices default to [0,0]; script defaults to empty"
        || !looks_like_sha256(&catalogue.source_ini_sha256)
    {
        bail!("invalid client trap source semantics or source INI digest");
    }
    if catalogue.archive_precedence_low_to_high.len() != ARCHIVE_ORDER.len()
        || catalogue
            .archive_precedence_low_to_high
            .iter()
            .zip(ARCHIVE_ORDER)
            .any(|(source, expected)| source.file != expected || !looks_like_sha256(&source.sha256))
        || catalogue.later_mapless_patch.file != "2012.big"
        || !looks_like_sha256(&catalogue.later_mapless_patch.sha256)
    {
        bail!("invalid client trap archive precedence");
    }
    if grids.len() != EXPECTED_MAPS || catalogue.maps.len() != EXPECTED_MAPS {
        bail!("client trap catalogue must cover exactly {EXPECTED_MAPS} obstacle maps");
    }

    let mut selected = HashMap::with_capacity(catalogue.maps.len());
    let mut actual = SourceCounts {
        maps: 0,
        maps_with_traps: 0,
        declared_traps: 0,
        defined_traps: 0,
        missing_sections: 0,
    };
    let mut map1_winners = 0;
    let mut map4_winners = 0;
    let mut custom_v3_maps = 0;
    for map in catalogue.maps {
        let Some(grid) = grids.get(&map.name) else {
            bail!("client trap map has no obstacle grid: {}", map.name);
        };
        let width = grid.cols.checked_mul(usize::from(CELL_WIDTH));
        let height = grid.rows.checked_mul(usize::from(CELL_HEIGHT));
        if width != Some(map.width_px) || height != Some(map.height_px) {
            bail!(
                "client trap and obstacle dimensions differ for {}",
                map.name
            );
        }
        if map.id.len() != 8
            || !map.id.bytes().all(|byte| byte.is_ascii_hexdigit())
            || !looks_like_sha256(&map.source_sha256)
            || !map.source_path.starts_with("/map/")
            || !map.source_path.ends_with(&format!("/{}.map", map.name))
        {
            bail!("invalid client trap provenance for {}", map.name);
        }
        if is_custom_v3_map(&map.name) {
            if map.source_archive != "v3_custom"
                || map.declared_trap_count != 0
                || !map.traps.is_empty()
            {
                bail!("invalid custom V3 client trap entry for {}", map.name);
            }
            custom_v3_maps += 1;
            actual.maps += 1;
            if selected.insert(map.name.clone(), Vec::new()).is_some() {
                bail!("duplicate client trap map {}", map.name);
            }
            continue;
        }
        match map.source_archive.as_str() {
            "map1.big" => map1_winners += 1,
            "map4.big" => map4_winners += 1,
            _ => bail!("unexpected winning map archive for {}", map.name),
        }
        if map.declared_trap_count != map.traps.len() {
            bail!("client trap count mismatch for {}", map.name);
        }

        actual.maps += 1;
        actual.maps_with_traps += usize::from(!map.traps.is_empty());
        actual.declared_traps += map.traps.len();
        let mut quads = Vec::with_capacity(map.traps.len());
        for (index, trap) in map.traps.into_iter().enumerate() {
            if trap.source_index != index {
                bail!("noncontiguous client trap indices for {}", map.name);
            }
            if trap.section_present {
                actual.defined_traps += 1;
                if trap.script.is_empty() {
                    bail!("defined client trap has no script for {}", map.name);
                }
                if trap.quad.iter().any(|point| {
                    point[0] < 0
                        || point[1] < 0
                        || usize::try_from(point[0]).unwrap_or(usize::MAX) > map.width_px
                        || usize::try_from(point[1]).unwrap_or(usize::MAX) > map.height_px
                }) {
                    bail!("client trap lies outside map {}", map.name);
                }
            } else {
                actual.missing_sections += 1;
                if trap.quad != [[0, 0]; 4] || !trap.script.is_empty() {
                    bail!(
                        "missing client trap section is not zero-default for {}",
                        map.name
                    );
                }
            }
            quads.push(SourceTrapQuad {
                vertices: trap.quad,
                script: trap.script,
            });
        }
        if selected.insert(map.name.clone(), quads).is_some() {
            bail!("duplicate client trap map {}", map.name);
        }
    }
    if selected.len() != grids.len()
        || map1_winners != 63
        || map4_winners != 29
        || custom_v3_maps != CUSTOM_V3_MAPS.len()
    {
        bail!("client trap map set or patch winners differ from obstacle catalogue");
    }
    let expected = SourceCounts {
        maps: EXPECTED_MAPS,
        maps_with_traps: EXPECTED_TRAP_MAPS,
        declared_traps: EXPECTED_DECLARED_TRAPS,
        defined_traps: EXPECTED_DEFINED_TRAPS,
        missing_sections: EXPECTED_MISSING_SECTIONS,
    };
    if actual != expected || catalogue.counts != actual {
        bail!("client trap totals differ from selected source: {actual:?}");
    }
    Ok(selected)
}

#[cfg(test)]
mod tests;
