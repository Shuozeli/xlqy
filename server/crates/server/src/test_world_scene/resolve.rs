use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::Path;
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[derive(Debug, Serialize)]
pub struct SceneCheckpoint {
    pub map: String,
    pub reference: String,
    pub visual_key: String,
    pub rect: [i32; 4],
    pub position: [u16; 2],
}

fn nearby(rect: [i32; 4], point: (u16, u16)) -> bool {
    rect[2] > rect[0]
        && rect[3] > rect[1]
        && ((i64::from(rect[0]) + i64::from(rect[2])) / 2 - i64::from(point.0)).abs() <= 256
        && ((i64::from(rect[1]) + i64::from(rect[3])) / 2 - i64::from(point.1)).abs() <= 160
}

pub fn locate(
    data: &Path,
    assets: &Path,
    map_name: &str,
    reference: &str,
) -> Result<SceneCheckpoint> {
    let catalogue = crate::map_transport::MapCatalogue::load(assets)?;
    let frame = catalogue
        .frame(map_name)
        .context("map not present in typed catalogue")?;
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)?;
    let map = wrapper
        .msg_as_s2c_map_resource()
        .context("map frame type")?;
    let names = map.sprite_names().context("map has no sprites")?;
    let index = names
        .iter()
        .position(|name| name.trim_start_matches('/') == reference.trim_start_matches('/'))
        .context("source sprite reference absent in map")?;
    let passability = crate::passability::PassabilityMap::load(data);
    for (layer, objects) in [
        ("ground", map.ground_objects()),
        ("scene", map.scene_objects()),
    ] {
        for (object_index, object) in objects
            .into_iter()
            .flat_map(|items| items.iter())
            .enumerate()
        {
            if object.sprite_index() as usize != index {
                continue;
            }
            let rect = [object.x1(), object.y1(), object.x2(), object.y2()];
            let Ok(x) = u16::try_from((i64::from(rect[0]) + i64::from(rect[2])) / 2) else {
                continue;
            };
            let Ok(y) = u16::try_from((i64::from(rect[1]) + i64::from(rect[3])) / 2 + 80) else {
                continue;
            };
            let Some(point) = passability.nearest_passable_point(map_name, x, y, false) else {
                continue;
            };
            if nearby(rect, point) && passability.is_passable(map_name, point.0, point.1, false) {
                return Ok(SceneCheckpoint {
                    map: map_name.into(),
                    reference: names.get(index).into(),
                    visual_key: format!("map.{layer}.{object_index}"),
                    rect,
                    position: [point.0, point.1],
                });
            }
        }
    }
    bail!("no standable checkpoint close enough to the declared sprite")
}

#[cfg(test)]
mod tests {
    use super::nearby;
    #[test]
    fn viewport_checkpoint_accepts_nearby_but_rejects_far_and_empty_rectangles() {
        // Arrange
        let rect = [100, 100, 228, 164];
        // Act
        let actual = [
            nearby(rect, (164, 212)),
            nearby(rect, (900, 900)),
            nearby([1, 1, 1, 1], (1, 1)),
        ];
        // Assert
        assert_eq!(actual, [true, false, false]);
    }
}
