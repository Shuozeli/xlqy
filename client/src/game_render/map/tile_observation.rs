//! Bounded debug evidence for source tiles instantiated as scene sprites.
//! Uses actual Bevy entities/handles, not map declarations or HTTP successes.
use crate::game_render::WorldVisualKey;
use bevy::prelude::*;
use serde::Serialize;

#[derive(Serialize)]
pub(in crate::game_render) struct Entry {
    key: String,
    url: String,
    loaded: bool,
}

#[derive(Serialize)]
pub(in crate::game_render) struct Report {
    entries: Vec<Entry>,
    total: usize,
    truncated: bool,
}

fn matches(key: &str, url: &str) -> bool {
    (key.starts_with("map.ground.") || key.starts_with("map.scene."))
        && ["/assets/tiles/", "/assets/hd/tiles/", "/assets/bc/tiles/"]
            .iter()
            .any(|folder| url.contains(folder))
}

fn bounded(mut entries: Vec<Entry>) -> Report {
    let total = entries.len();
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    entries.truncate(32);
    Report {
        entries,
        total,
        truncated: total > 32,
    }
}

pub(in crate::game_render) fn observe<'a>(
    sprites: impl Iterator<Item = (&'a WorldVisualKey, &'a Sprite)>,
    assets: &AssetServer,
) -> Report {
    bounded(
        sprites
            .filter_map(|(key, sprite)| {
                let url = assets
                    .get_path(sprite.image.id())?
                    .path()
                    .to_string_lossy()
                    .into_owned();
                matches(&key.0, &url).then(|| Entry {
                    key: key.0.clone(),
                    url,
                    loaded: matches!(
                        assets.load_state(sprite.image.id()),
                        bevy::asset::LoadState::Loaded
                    ),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_fetch_or_actor_handle_is_not_scene_sprite_evidence() {
        // Arrange
        let url = "https://static.test/assets/tiles/七星洞/a.png";
        // Act
        let actual = [
            matches("map.scene.7", url),
            matches("map.ground.4", url),
            matches("map.tile.7", url),
            matches("actor.7.sprite", url),
            matches("map.scene.7", "/assets/img/a.png"),
            matches("map.scene.7", "/assets/hd/tiles/a.png"),
        ];
        // Assert
        assert_eq!(actual, [true, true, false, false, false, true]);
    }
    #[test]
    fn report_bounds_output_without_claiming_full_coverage() {
        // Arrange
        let entries = (0..40)
            .map(|n| Entry {
                key: format!("map.scene.{n}"),
                url: "/assets/tiles/a.png".into(),
                loaded: false,
            })
            .collect();
        // Act
        let report = bounded(entries);
        // Assert
        assert_eq!(
            (report.total, report.entries.len(), report.truncated),
            (40, 32, true)
        );
        assert!(report.entries.iter().all(|entry| !entry.loaded));
    }
}
