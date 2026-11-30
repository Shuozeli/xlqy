//! Embed the server's static source obstacle grids (`data/maps/obstacles`)
//! into the typed map frames, so the client runs `KmMapPath::FindPath`
//! locally over exactly the grid the server validates against.
//!
//! The catalogue JSON is an offline build input. Each `.obs` file is the
//! headerless little-endian `WORD` grid; it is packed to two bits per cell
//! (0 passable, 1 `LOW_OBST`, 2 `MAP_OBST`). Unknown values, size
//! mismatches, and catalogue maps without a typed frame fail the run.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

const LOW_OBST: u16 = 65_534;
const MAP_OBST: u16 = 65_535;

/// One map's grid in the frame encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackedObstacles {
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) classes: Vec<u8>,
}

#[derive(Deserialize)]
struct Catalogue {
    version: u32,
    format: String,
    cell_width: u32,
    cell_height: u32,
    maps: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    name: String,
    id: String,
    cols: u32,
    rows: u32,
    byte_length: usize,
    file: String,
}

/// Pack a source `.obs` grid of `columns` x `rows` cells.
pub(crate) fn pack(columns: u32, rows: u32, raw: &[u8]) -> Result<PackedObstacles> {
    let cells = usize::try_from(columns)?
        .checked_mul(usize::try_from(rows)?)
        .context("obstacle grid dimensions overflow")?;
    if cells == 0 || raw.len() != cells * 2 {
        bail!("obstacle grid has {} bytes for {cells} cells", raw.len());
    }
    let mut classes = vec![0_u8; cells.div_ceil(4)];
    for (cell, word) in raw.chunks_exact(2).enumerate() {
        let class = match u16::from_le_bytes([word[0], word[1]]) {
            0 => 0,
            LOW_OBST => 1,
            MAP_OBST => 2,
            value => bail!("unsupported static obstacle value {value} at cell {cell}"),
        };
        classes[cell / 4] |= class << ((cell % 4) * 2);
    }
    Ok(PackedObstacles {
        columns,
        rows,
        classes,
    })
}

fn load(obstacles: &Path) -> Result<HashMap<String, PackedObstacles>> {
    let path = obstacles.join("catalogue.json");
    let catalogue: Catalogue = serde_json::from_slice(
        &std::fs::read(&path).with_context(|| format!("read {}", path.display()))?,
    )
    .with_context(|| format!("decode {}", path.display()))?;
    if catalogue.version != 2
        || catalogue.format != "little-endian-u16"
        || (catalogue.cell_width, catalogue.cell_height) != (64, 32)
    {
        bail!(
            "unsupported obstacle catalogue {} v{}",
            catalogue.format,
            catalogue.version
        );
    }
    let mut grids = HashMap::new();
    for record in catalogue.maps {
        // Same resolution as the server's `load_catalogue`: the file name
        // under the obstacle directory.
        let file_name = Path::new(&record.file)
            .file_name()
            .context("obstacle record has no filename")?;
        let raw = std::fs::read(obstacles.join(file_name))
            .with_context(|| format!("read obstacle grid {}", record.file))?;
        if raw.len() != record.byte_length {
            bail!(
                "{}: {} bytes, catalogue says {}",
                record.name,
                raw.len(),
                record.byte_length
            );
        }
        let packed = pack(record.cols, record.rows, &raw)
            .with_context(|| format!("pack obstacle grid of {}", record.name))?;
        grids.insert(record.id, packed);
    }
    Ok(grids)
}

/// Rewrite every catalogue map's frame (`<assets>/maps/<id>.fbs`) with its grid.
pub(crate) fn run(assets: &Path, obstacles: &Path) -> Result<()> {
    let grids = load(obstacles)?;
    let mut ids = grids.keys().cloned().collect::<Vec<_>>();
    ids.sort();
    for (index, id) in ids.iter().enumerate() {
        let path = assets.join("maps").join(format!("{id}.fbs"));
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let frame = crate::enrich::rewrite_with_obstacles(&bytes, None, None, None, grids.get(id))?;
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify {}", path.display()))?;
        let map = wrapper
            .msg_as_s2c_map_resource()
            .and_then(|resource| resource.map())
            .unwrap_or("");
        let temporary = path.with_extension("fbs.tmp");
        std::fs::write(&temporary, &frame)?;
        std::fs::rename(temporary, &path)?;
        println!(
            "[{}] {map}: {} obstacle bytes",
            index + 1,
            grids[id].classes.len()
        );
    }
    println!("embedded {} obstacle grids", ids.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_words_pack_two_bits_per_cell() {
        // Arrange: passable, LOW_OBST, MAP_OBST, passable, MAP_OBST.
        let raw = [0_u16, LOW_OBST, MAP_OBST, 0, MAP_OBST]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();

        // Act
        let packed = pack(5, 1, &raw).unwrap();

        // Assert
        assert_eq!(packed.classes, vec![0b00_10_01_00, 0b10]);
    }

    #[test]
    fn unknown_source_value_fails_the_grid() {
        // Arrange
        let raw = 7_u16.to_le_bytes();

        // Act
        let packed = pack(1, 1, &raw);

        // Assert
        assert!(packed.is_err());
    }

    #[test]
    fn rewritten_frame_keeps_the_grid_through_later_enrichment() {
        // Arrange
        let mut builder = flatbuffers::FlatBufferBuilder::new();
        let map = builder.create_string("杭州城");
        let resource = p::S2cMapResource::create(
            &mut builder,
            &p::S2cMapResourceArgs {
                map: Some(map),
                ..Default::default()
            },
        );
        let wrapper = p::S2cWrapper::create(
            &mut builder,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cMapResource,
                msg: Some(resource.as_union_value()),
            },
        );
        builder.finish_size_prefixed(wrapper, None);
        let grid = pack(2, 1, &[0, 0, 0xFE, 0xFF]).unwrap();
        let embedded = crate::enrich::rewrite_with_obstacles(
            builder.finished_data(),
            None,
            None,
            None,
            Some(&grid),
        )
        .unwrap();

        // Act: an unrelated enrichment pass after embedding.
        let later = crate::enrich::rewrite(&embedded, None, Some("assets/tiles/x"), None).unwrap();

        // Assert
        let resource = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&later)
            .unwrap()
            .msg_as_s2c_map_resource()
            .unwrap();
        assert_eq!(
            (resource.obstacle_columns(), resource.obstacle_rows()),
            (2, 1)
        );
        assert_eq!(resource.obstacle_classes().unwrap().bytes(), &[0b01_00]);
    }
}
