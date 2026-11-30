//! Typed adapter for original `SearchTask -> SmallMap::SearchNpc` behaviour.
//!
//! The visible table contains a display NPC name. The source client resolves
//! that name against the current map's complete static placement declaration,
//! not merely the entities currently inside the network visibility radius.

use crate::ui::WorldSnapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskNavigationError {
    MissingQueryRow { index: usize },
    NpcNotOnCurrentMap { name: String },
}

pub fn current_map_destination(
    world: &WorldSnapshot,
    query_index: usize,
) -> Result<(f32, f32), TaskNavigationError> {
    let row = world
        .task_query
        .get(query_index)
        .ok_or(TaskNavigationError::MissingQueryRow { index: query_index })?;
    row.destinations
        .iter()
        .find(|destination| destination.map == world.char.map)
        .map(|destination| (destination.x as f32, destination.y as f32))
        .ok_or_else(|| TaskNavigationError::NpcNotOnCurrentMap {
            name: row.npc.clone(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{QueryDestination, QueryRow};

    fn world_with_destination(map: &str, destination_map: &str) -> WorldSnapshot {
        WorldSnapshot {
            char: crate::ui::CharSnap {
                map: map.into(),
                ..Default::default()
            },
            task_query: vec![QueryRow {
                npc: "刘香".into(),
                task: "水草之患".into(),
                level: 5,
                taken: false,
                destinations: vec![QueryDestination {
                    map: destination_map.into(),
                    x: 123,
                    y: 456,
                }],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn resolves_only_matching_current_map_npc() {
        assert_eq!(
            current_map_destination(&world_with_destination("杭州城", "杭州城"), 0),
            Ok((123.0, 456.0))
        );
        assert_eq!(
            current_map_destination(&world_with_destination("杭州城", "武当山"), 0),
            Err(TaskNavigationError::NpcNotOnCurrentMap {
                name: "刘香".into()
            })
        );
    }

    #[test]
    fn missing_row_fails_closed() {
        assert_eq!(
            current_map_destination(&WorldSnapshot::default(), 7),
            Err(TaskNavigationError::MissingQueryRow { index: 7 })
        );
    }
}
