//! Verify submitted Bevy sprites, not only egui's screen-space image trace.

use std::collections::BTreeSet;

use bevy::asset::LoadState;
use bevy::prelude::*;

use crate::ui;

fn expected_remote_sprites(snapshot: &ui::WorldSnapshot) -> BTreeSet<String> {
    snapshot
        .entities
        .iter()
        // Nearby players may be hidden by the player's UI option. NPCs,
        // monsters, pets and floor items with a declared visual are not.
        .filter(|entity| entity.kind != "player")
        .filter(|entity| entity.sprite.is_some() || !entity.item_icon.is_empty())
        .map(|entity| format!("actor.{}.sprite", entity.id))
        .collect()
}

/// Called only by the opt-in local native E2E. The authoritative snapshot
/// declares which world actors ought to have a sprite; an absent visual must
/// not pass merely because the map and player happened to be colorful.
pub(super) fn ready(world: &mut World) -> Result<Vec<String>, String> {
    let Some(expected) = crate::FBS_WORLD
        .lock()
        .map_err(|_| "native E2E world snapshot lock was poisoned")?
        .as_ref()
        .map(expected_remote_sprites)
    else {
        return Ok(vec!["world.snapshot=Missing".into()]);
    };
    let mut query = world.query_filtered::<
        (&crate::game_render::WorldVisualKey, &Sprite),
        With<crate::game_render::WorldVisual>,
    >();
    let assets = world.resource::<AssetServer>();
    let mut found_player = false;
    let mut map_count = 0;
    let mut found_remote = BTreeSet::new();
    let mut pending = Vec::new();
    for (key, sprite) in query.iter(world) {
        let player = key.0 == "actor.player.local.sprite";
        let map = key.0 == "map.full" || key.0.starts_with("map.tile.");
        let remote = expected.contains(&key.0);
        if !player && !map && !remote {
            continue;
        }
        found_player |= player;
        map_count += usize::from(map);
        if remote {
            found_remote.insert(key.0.clone());
        }
        match assets.load_state(sprite.image.id()) {
            LoadState::Loaded => {}
            LoadState::Failed(_) => {
                let path = assets
                    .get_path(sprite.image.id())
                    .map(|path| path.path().display().to_string())
                    .unwrap_or_else(|| "no path".into());
                return Err(format!(
                    "native E2E world sprite failed to load: {} ({path})",
                    key.0
                ));
            }
            state => pending.push(format!("{}={state:?}", key.0)),
        }
    }
    if !found_player {
        pending.push("actor.player.local.sprite=Missing".into());
    }
    if map_count == 0 {
        pending.push("map.full/map.tile.*=Missing".into());
    }
    for key in expected.difference(&found_remote) {
        pending.push(format!("{key}=Missing"));
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::expected_remote_sprites;
    use crate::ui;

    #[test]
    fn declared_npc_pet_and_floor_item_require_world_sprites() {
        // Arrange
        let snapshot = ui::WorldSnapshot {
            entities: vec![
                ui::Entity {
                    id: "npc_1".into(),
                    kind: "npc".into(),
                    sprite: Some(ui::Sprite::default()),
                    ..Default::default()
                },
                ui::Entity {
                    id: "pet_2".into(),
                    kind: "pet".into(),
                    sprite: Some(ui::Sprite::default()),
                    ..Default::default()
                },
                ui::Entity {
                    id: "loot_3".into(),
                    kind: "item".into(),
                    item_icon: "assets/item.png".into(),
                    ..Default::default()
                },
                ui::Entity {
                    id: "remote_4".into(),
                    kind: "player".into(),
                    sprite: Some(ui::Sprite::default()),
                    ..Default::default()
                },
                ui::Entity {
                    id: "nonvisual_5".into(),
                    kind: "npc".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        // Act
        let expected = expected_remote_sprites(&snapshot);

        // Assert
        assert_eq!(
            expected.into_iter().collect::<Vec<_>>(),
            [
                "actor.loot_3.sprite",
                "actor.npc_1.sprite",
                "actor.pet_2.sprite"
            ]
        );
    }
}
