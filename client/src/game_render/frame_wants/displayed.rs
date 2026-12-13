//! The image an actor is drawn with this frame.

use bevy::asset::LoadState;
use bevy::prelude::*;

use super::{Viewed, WorldVisualRegistry};
use crate::game_render::sprite;

fn is_loaded(assets: &AssetServer, image: &Handle<Image>) -> bool {
    matches!(assets.load_state(image.id()), LoadState::Loaded)
}

impl WorldVisualRegistry {
    /// The requested frame when it has loaded, else the closest loaded frame
    /// of the same clip or the last one drawn; a frame that is missing is
    /// wanted from the asset reader as urgently as `viewed` says.
    #[allow(clippy::too_many_arguments)]
    pub fn displayed_actor_image(
        &mut self,
        assets: &AssetServer,
        visual_key: &str,
        identity: impl AsRef<str>,
        url: impl Into<String>,
        rect: Option<Rect>,
        geometry: sprite::FrameGeometry,
        compatible_urls: &[String],
        viewed: Viewed,
    ) -> (Handle<Image>, Option<Rect>, sprite::FrameGeometry) {
        let url = url.into();
        let requested = self.image(assets, url.clone());
        let loaded = is_loaded(assets, &requested);
        if !loaded {
            if let Some(compatible) = compatible_urls.iter().find_map(|url| {
                self.prepared_images
                    .get(url)
                    .or_else(|| self.prepared_remote_images.get(url))
                    .or_else(|| self.images.peek(url))
                    .filter(|handle| is_loaded(assets, handle))
                    .cloned()
            }) {
                self.displayed_images.select(
                    visual_key,
                    identity.as_ref(),
                    (compatible, None, Some(geometry)),
                    true,
                );
            }
        }
        let (handle, rect, displayed_geometry) = self.displayed_images.select(
            visual_key,
            identity.as_ref(),
            (requested, rect, Some(geometry)),
            loaded,
        );
        if !loaded {
            let shown = is_loaded(assets, &handle);
            if let Some(first) = self.frame_wants.missing(visual_key, &url, shown, compatible_urls, viewed) {
                self.image(assets, first);
            }
        }
        (handle, rect, displayed_geometry.unwrap_or(geometry))
    }
}
