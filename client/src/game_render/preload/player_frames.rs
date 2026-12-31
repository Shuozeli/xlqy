//! Warm the local character's common clips in every direction.
//!
//! `local_prefetch` prepares only the current direction, so the first walk
//! in a new direction used to build that direction's whole run clip at once.
//! This plan prepares stand + run (or the mounted forms), the spell clip,
//! both basic attacks and the on-foot jump for all eight directions as soon
//! as the character (or its appearance/equipment) is known, and retains them
//! under a fixed bound.

use bevy::asset::LoadState;
use bevy::prelude::*;
use xlqy_core::system_settings::ArtSet;
use xlqy_core::{CharSnap, Sprite};

use crate::game_render::actors::{
    attack_prefetch, idle_prefetch, jump_prefetch, locomotion_prefetch, spell_prefetch,
};
use crate::game_render::prepared_images::{self, PreparedImages};
use crate::runtime_config::art_set;

/// Stand, run, spell, 攻01, 攻02 and 跳跃: 10 frames x 8 directions each.
pub(crate) const MAX_WARM_FRAMES: usize = 480;
/// Generated player frames share one 320x240 RGBA canvas.
#[cfg(test)]
pub(crate) const PLAYER_FRAME_BYTES: usize = 320 * 240 * 4;

/// The appearance a plan was made for.
#[derive(Clone, Debug, Default, PartialEq)]
struct Appearance {
    body: Option<Sprite>,
    mount: Option<Sprite>,
    mounted: bool,
    art: ArtSet,
}

impl Appearance {
    fn of(character: &CharSnap, art: ArtSet) -> Self {
        Self {
            body: character.sprite.clone(),
            mount: character.mount_sprite.clone(),
            mounted: character.mount,
            art,
        }
    }

    fn matches(&self, character: &CharSnap, art: ArtSet) -> bool {
        self.body == character.sprite
            && self.mount == character.mount_sprite
            && self.mounted == character.mount
            && self.art == art
    }
}

#[derive(Resource, Default)]
pub(crate) struct PlayerWarm {
    appearance: Option<Appearance>,
    urls: Vec<String>,
    complete: bool,
    images: PreparedImages<Handle<Image>, MAX_WARM_FRAMES>,
}

/// Every warm frame URL for `character`, deduplicated, idle and movement
/// first, bounded by `MAX_WARM_FRAMES`.
pub(crate) fn plan(character: &CharSnap) -> Vec<String> {
    let mounted = character.mount && character.mount_sprite.is_some();
    let active = if mounted {
        character.mount_sprite.as_ref()
    } else {
        character.sprite.as_ref()
    };
    let mut urls = Vec::new();
    if let Some(active) = active {
        urls.extend(idle_prefetch::frame_urls(active, mounted));
        urls.extend(locomotion_prefetch::frame_urls(active, mounted));
    }
    if let Some(body) = character.sprite.as_ref() {
        urls.extend(spell_prefetch::frame_urls(body));
        urls.extend(attack_prefetch::frame_urls(body));
        // DoJump refuses while mounted (`m_Mount > 255`).
        if !mounted {
            urls.extend(jump_prefetch::frame_urls(body));
        }
    }
    let mut seen = bevy::platform::collections::HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
    urls.truncate(MAX_WARM_FRAMES);
    urls
}

/// Decoded bytes the warm set retains for player frames of `count`.
#[cfg(test)]
pub(crate) fn retained_bytes(count: usize) -> usize {
    count * PLAYER_FRAME_BYTES
}

pub(crate) fn warm_player_frames(assets: Res<AssetServer>, mut warm: ResMut<PlayerWarm>) {
    if !crate::runtime::asset_loading::is_viewport_map_ready() {
        return;
    }
    {
        let world = crate::runtime::inbox::FBS_WORLD.lock().unwrap();
        let Some(world) = world.as_ref() else {
            return;
        };
        if world.char.sprite.is_none() {
            return;
        }
        let art = art_set::shown();
        if !warm
            .appearance
            .as_ref()
            .is_some_and(|appearance| appearance.matches(&world.char, art))
        {
            warm.appearance = Some(Appearance::of(&world.char, art));
            warm.urls = plan(&world.char);
            warm.complete = false;
        }
    }
    if warm.complete {
        return;
    }
    let warm = &mut *warm;
    prepared_images::advance(&mut warm.images, &assets, warm.urls.clone());
    warm.complete = warm.urls.iter().all(|url| {
        warm.images.get(url).is_some_and(|image| {
            matches!(
                assets.load_state(image.id()),
                LoadState::Loaded | LoadState::Failed(_)
            )
        })
    });
}

#[cfg(test)]
#[path = "player_frames_tests.rs"]
mod tests;
