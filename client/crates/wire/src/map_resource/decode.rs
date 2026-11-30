use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::navigation::source_path::SourceObstacleGrid;
use xlqy_core::{
    MapCoord, MapNpcBehavior, MapNpcPlacement, MapResource, MapSceneObject, PathResponse,
};

fn coord(value: &p::MapCoord) -> MapCoord {
    MapCoord {
        x: value.x(),
        y: value.y(),
    }
}

fn scene_object(value: p::MapSceneObject<'_>, sprites: &[String]) -> Option<MapSceneObject> {
    let sprite = sprites.get(value.sprite_index() as usize)?.clone();
    let mut quad = [MapCoord::default(); 4];
    if let Some(points) = value.quad() {
        if points.len() == 4 {
            for (index, point) in points.iter().enumerate() {
                quad[index] = coord(point);
            }
        }
    }
    Some(MapSceneObject {
        sprite,
        x: value.x(),
        y: value.y(),
        x1: value.x1(),
        y1: value.y1(),
        x2: value.x2(),
        y2: value.y2(),
        quad,
        frame_count: value.frame_count(),
        frame_interval: value.frame_interval(),
    })
}

fn scene_objects<'a>(
    values: Option<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::MapSceneObject<'a>>>>,
    sprites: &[String],
) -> Vec<MapSceneObject> {
    values
        .map(|items| {
            items
                .iter()
                .filter_map(|item| scene_object(item, sprites))
                .collect()
        })
        .unwrap_or_default()
}

fn npc_placements(
    values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::MapNpcPlacement<'_>>>>,
) -> Vec<MapNpcPlacement> {
    values
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.name()?.trim();
                    let behavior = match item.behavior() {
                        p::MapNpcBehavior::Friendly => MapNpcBehavior::Friendly,
                        p::MapNpcBehavior::PassiveEnemy => MapNpcBehavior::PassiveEnemy,
                        p::MapNpcBehavior::ActiveEnemy => MapNpcBehavior::ActiveEnemy,
                        _ => return None,
                    };
                    (!name.is_empty()).then(|| MapNpcPlacement {
                        name: name.to_owned(),
                        x: item.x(),
                        y: item.y(),
                        behavior,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn map_resource(value: p::S2cMapResource<'_>) -> MapResource {
    let tile_names = value
        .tile_names()
        .map(|values| values.iter().map(str::to_owned).collect())
        .unwrap_or_default();
    let sprites: Vec<String> = value
        .sprite_names()
        .map(|values| values.iter().map(str::to_owned).collect())
        .unwrap_or_default();
    MapResource {
        map: value.map().unwrap_or("").to_owned(),
        image: value.image().unwrap_or("").to_owned(),
        tile_base: value.tile_base().unwrap_or("").to_owned(),
        world_width: value.world_width(),
        world_height: value.world_height(),
        tile_columns: value.tile_columns(),
        tile_rows: value.tile_rows(),
        cell_width: value.cell_width(),
        cell_height: value.cell_height(),
        tile_names,
        tile_indices: value
            .tile_indices()
            .map(|values| values.iter().collect())
            .unwrap_or_default(),
        ground_objects: scene_objects(value.ground_objects(), &sprites),
        scene_objects: scene_objects(value.scene_objects(), &sprites),
        blocked: value
            .blocked()
            .map(|values| values.iter().map(coord).collect())
            .unwrap_or_default(),
        npc_placements: npc_placements(value.npc_placements()),
        obstacles: obstacles(&value),
    }
}

/// The packed static obstacle grid; any inconsistency drops the whole grid.
fn obstacles(value: &p::S2cMapResource<'_>) -> Option<SourceObstacleGrid> {
    let packed = value.obstacle_classes()?;
    let cols = usize::try_from(value.obstacle_columns()).ok()?;
    let rows = usize::try_from(value.obstacle_rows()).ok()?;
    SourceObstacleGrid::from_packed(cols, rows, packed.bytes()).ok()
}

pub(crate) fn path_response(value: p::S2cPathResponse<'_>) -> PathResponse {
    PathResponse {
        request_end: value.request_end().map(coord).unwrap_or_default(),
        effective_end: value.effective_end().map(coord).unwrap_or_default(),
        target_was_blocked: value.target_was_blocked(),
        waypoints: value
            .waypoints()
            .map(|values| values.iter().map(coord).collect())
            .unwrap_or_default(),
    }
}
