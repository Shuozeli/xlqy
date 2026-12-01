//! `WebMapNavDigest` ⇄ `xlqy_core::MapNavDigest`: the text web client's
//! static per-map navigation file (`nav/<hash>.fbs`, size-prefixed root).

use flatbuffers::FlatBufferBuilder;
use xlqy_core::navigation::source_path::SourceObstacleGrid;
use xlqy_core::{MapNavDigest, MapNpcBehavior, MapNpcPlacement};

use crate::proto::wrapper::xlqy3::proto as p;

/// The only `WebMapNavDigest.version` this reader accepts.
pub const MAP_NAV_DIGEST_VERSION: u16 = 1;

fn behavior(value: MapNpcBehavior) -> p::MapNpcBehavior {
    match value {
        MapNpcBehavior::Friendly => p::MapNpcBehavior::Friendly,
        MapNpcBehavior::PassiveEnemy => p::MapNpcBehavior::PassiveEnemy,
        MapNpcBehavior::ActiveEnemy => p::MapNpcBehavior::ActiveEnemy,
    }
}

/// Encode `digest` as a size-prefixed `WebMapNavDigest` file.
pub fn encode_map_nav_digest(digest: &MapNavDigest) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let rows: Vec<_> = digest
        .npc_placements
        .iter()
        .map(|npc| {
            let name = b.create_string(&npc.name);
            p::MapNpcPlacement::create(
                &mut b,
                &p::MapNpcPlacementArgs {
                    name: Some(name),
                    x: npc.x,
                    y: npc.y,
                    behavior: behavior(npc.behavior),
                },
            )
        })
        .collect();
    let rows = b.create_vector(&rows);
    let bits = b.create_vector(&digest.blocked_bits);
    let obstacles = digest.obstacles.as_ref();
    let obstacle_classes = obstacles.map(|grid| b.create_vector(&grid.pack()));
    let map = b.create_string(&digest.map);
    let root = p::WebMapNavDigest::create(
        &mut b,
        &p::WebMapNavDigestArgs {
            version: MAP_NAV_DIGEST_VERSION,
            map: Some(map),
            cell_width: digest.cell_width,
            cell_height: digest.cell_height,
            grid_columns: digest.columns,
            grid_rows: digest.rows,
            blocked_bits: Some(bits),
            npc_placements: Some(rows),
            obstacle_columns: obstacles.map_or(0, |grid| grid.cols() as u32),
            obstacle_rows: obstacles.map_or(0, |grid| grid.rows() as u32),
            obstacle_classes,
        },
    );
    b.finish_size_prefixed(root, None);
    b.finished_data().to_vec()
}

/// Decode a static navigation file. Anything but a verified version-1 table
/// with a named map and a complete obstacle bit vector fails closed.
pub fn decode_map_nav_digest(bytes: &[u8]) -> Option<MapNavDigest> {
    let prefix = bytes.get(..4)?;
    let declared = u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]) as usize;
    if declared != bytes.len() - 4 {
        return None;
    }
    let root = flatbuffers::size_prefixed_root::<p::WebMapNavDigest>(bytes).ok()?;
    if root.version() != MAP_NAV_DIGEST_VERSION {
        return None;
    }
    let map = root.map().filter(|map| !map.is_empty())?.to_owned();
    let mut npc_placements = Vec::new();
    for row in root.npc_placements().iter().flatten() {
        let behavior = match row.behavior() {
            p::MapNpcBehavior::Friendly => MapNpcBehavior::Friendly,
            p::MapNpcBehavior::PassiveEnemy => MapNpcBehavior::PassiveEnemy,
            p::MapNpcBehavior::ActiveEnemy => MapNpcBehavior::ActiveEnemy,
            _ => return None,
        };
        let name = row.name().map(str::trim).filter(|name| !name.is_empty())?;
        npc_placements.push(MapNpcPlacement {
            name: name.to_owned(),
            x: row.x(),
            y: row.y(),
            behavior,
        });
    }
    let digest = MapNavDigest {
        map,
        cell_width: root.cell_width(),
        cell_height: root.cell_height(),
        columns: root.grid_columns(),
        rows: root.grid_rows(),
        blocked_bits: root
            .blocked_bits()
            .map(|bits| bits.bytes().to_vec())
            .unwrap_or_default(),
        npc_placements,
        obstacles: obstacles(&root),
    };
    digest.is_well_formed().then_some(digest)
}

/// The packed static obstacle grid; any inconsistency drops only the grid.
fn obstacles(root: &p::WebMapNavDigest<'_>) -> Option<SourceObstacleGrid> {
    let packed = root.obstacle_classes()?;
    let cols = usize::try_from(root.obstacle_columns()).ok()?;
    let rows = usize::try_from(root.obstacle_rows()).ok()?;
    SourceObstacleGrid::from_packed(cols, rows, packed.bytes()).ok()
}

#[cfg(test)]
#[path = "nav_digest_tests.rs"]
mod tests;
