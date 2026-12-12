use super::PreparedImages;
use bevy::{asset::LoadState, prelude::*};

// Three independently retained pools (local/map/remote) issue at most 48
// speculative requests in flight. Currently drawn images still use the direct
// registry path and are not counted in this speculative admission budget.
const MAX_PENDING_PER_POOL: usize = 32;

pub(in crate::game_render) fn advance<const LIMIT: usize>(
    images: &mut PreparedImages<Handle<Image>, LIMIT>,
    assets: &AssetServer,
    urls: Vec<String>,
) {
    advance_with_pending_limit(images, assets, urls, MAX_PENDING_PER_POOL);
}

/// Large decoded atlases can each occupy close to 100 MiB. Keep admission
/// bounded in source-priority order so active nearby atlases finish quickly
/// in parallel without exhausting browser memory.
pub(in crate::game_render) fn advance_serial<const LIMIT: usize>(
    images: &mut PreparedImages<Handle<Image>, LIMIT>,
    assets: &AssetServer,
    urls: Vec<String>,
) {
    advance_with_pending_limit(images, assets, urls, 3);
}

/// Keep a fully admitted plan without rebuilding it: only drop finished
/// loads from the in-flight set, exactly as `advance` would.
pub(in crate::game_render) fn settle<const LIMIT: usize>(
    images: &mut PreparedImages<Handle<Image>, LIMIT>,
    assets: &AssetServer,
) {
    images.settle(|image| {
        matches!(
            assets.load_state(image.id()),
            LoadState::Loading | LoadState::NotLoaded
        )
    });
}

fn advance_with_pending_limit<const LIMIT: usize>(
    images: &mut PreparedImages<Handle<Image>, LIMIT>,
    assets: &AssetServer,
    urls: Vec<String>,
    max_pending: usize,
) {
    images.replace_with(
        urls,
        max_pending,
        |image| {
            matches!(
                assets.load_state(image.id()),
                LoadState::Loading | LoadState::NotLoaded
            )
        },
        |url| crate::load_runtime_image(assets, url.to_owned()),
    );
}
