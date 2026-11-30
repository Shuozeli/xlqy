//! The nearby-player roster shared by the renderer and the command dispatcher.
use crate::world::{NearbyPlayer, WorldSnapshot};

/// One deterministic nearby-player projection shared by the renderer and the
/// command dispatcher. Live sessions derive it from typed visible player
/// entities; declarative snapshots may provide an explicit fixture list.
pub fn nearby_players(world: &WorldSnapshot) -> Vec<NearbyPlayer> {
    if !world.nearby.is_empty() {
        return world.nearby.clone();
    }
    world
        .entities
        .iter()
        .filter(|entity| entity.kind == "player" && entity.name != world.char.name)
        .map(|entity| NearbyPlayer {
            id: entity.id.clone(),
            name: entity.name.clone(),
            level: entity.level,
            prof: entity.profession.clone(),
        })
        .collect()
}
