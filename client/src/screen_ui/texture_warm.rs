//! Warm the small egui image sets every map uses before they are first shown:
//! HUD, cursors, the quick-bar cooldown sweep, dialogue panels/font and the
//! learned skills' icons (about 7 MiB decoded), plus the remembered
//! dialogue portrait of an NPC under the pointer.
//!
//! Entering the Game screen calls `forget_all_images` inside `screen_frame`,
//! so warming starts only on the Game screen and runs after `screen_frame`;
//! leaving the Game screen resets it. On WASM egui decodes a ready image
//! synchronously inside `try_load_texture`, so each frame warms only until a
//! small time budget is spent.

use std::collections::{HashMap, HashSet};

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

/// Main-thread time per frame spent decoding warm images.
const WARM_BUDGET_MS: f64 = 3.0;

#[derive(Resource, Default)]
pub struct TextureWarm {
    started: bool,
    pending: Vec<String>,
    queued: HashSet<String>,
    icon_count: usize,
    /// NPC id -> its dialogue portrait URI, learned from shown dialogues.
    portraits: HashMap<String, String>,
    /// The options the queued images are warmed with: the painters' options
    /// (`ui_texture_options`), which change only with the 界面缩放 setting.
    options: Option<egui::TextureOptions>,
    /// The 界面图片 the queued images were warmed with.
    art: xlqy_core::system_settings::ArtSet,
}

impl TextureWarm {
    fn enqueue(&mut self, uris: impl IntoIterator<Item = String>) {
        for uri in uris {
            if self.queued.insert(uri.clone()) {
                self.pending.push(uri);
            }
        }
    }

    fn reset(&mut self) {
        let portraits = std::mem::take(&mut self.portraits);
        *self = Self {
            portraits,
            ..Self::default()
        };
    }
}

/// HUD, cursor, cooldown-strip and dialogue images, in the exact URI form
/// their painters request.
pub fn static_uris(assets: &super::assets::ScreenAssets) -> Vec<String> {
    let hud = crate::presentation::embedded_manifests(
        crate::runtime_config::asset_urls::static_asset_base(),
    )
    .hud;
    let mut uris = crate::presentation::png_references(&hud);
    uris.extend(crate::presentation::png_references(&assets.cursors));
    uris.extend((0..super::hud::assets::COOLDOWN_FRAMES).map(super::hud::assets::cooldown_uri));
    use super::dialogue::assets as dialogue;
    for path in [
        dialogue::PANEL,
        dialogue::CHOICE_PANEL,
        dialogue::INPUT_PANEL,
        dialogue::BUTTON[0],
        dialogue::BUTTON[1],
        dialogue::FONT,
    ] {
        uris.push(dialogue::uri(path));
    }
    let mut seen = HashSet::new();
    uris.retain(|uri| seen.insert(uri.clone()));
    uris
}

/// Warm `pending` in order until `budget_ms` is spent; returns the URIs
/// still not ready. A failed image is dropped (its painter reports it).
fn warm(
    context: &egui::Context,
    pending: Vec<String>,
    options: egui::TextureOptions,
    budget_ms: f64,
) -> Vec<String> {
    let started = Instant::now();
    let mut remaining = Vec::new();
    for uri in pending {
        if started.elapsed().as_secs_f64() * 1000.0 >= budget_ms {
            remaining.push(uri);
            continue;
        }
        if let Ok(egui::load::TexturePoll::Pending { .. }) =
            context.try_load_texture(&uri, options, egui::load::SizeHint::default())
        {
            remaining.push(uri);
        }
    }
    remaining
}

pub fn warm_textures(
    mut contexts: EguiContexts,
    mut warm_state: ResMut<TextureWarm>,
    session: Res<crate::SessionFlow>,
    assets: Res<super::assets::ScreenAssets>,
    runtime: Res<super::root::ScreenUiRuntime>,
) -> Result {
    if !session.0.in_game_world() {
        if warm_state.started {
            warm_state.reset();
        }
        return Ok(());
    }
    let options = crate::screen_ui::root::sampling::ui_texture_options();
    let art = crate::runtime_config::art_set::shown();
    if warm_state.started && (warm_state.options != Some(options) || warm_state.art != art) {
        // A new 界面缩放 sampling or other pictures: the painters now ask for
        // these, so warm every image again.
        warm_state.reset();
    }
    if !warm_state.started {
        warm_state.started = true;
        warm_state.options = Some(options);
        warm_state.art = art;
        warm_state.enqueue(static_uris(&assets));
    }
    {
        let world = crate::runtime::inbox::FBS_WORLD.lock().unwrap();
        if let Some(world) = world.as_ref() {
            if world.skills.len() != warm_state.icon_count {
                warm_state.icon_count = world.skills.len();
                let icons = world
                    .skills
                    .iter()
                    .map(|skill| super::hud::assets::runtime_uri(&skill.skill_id))
                    .collect::<Vec<_>>();
                warm_state.enqueue(icons);
            }
            if let Some(convo) = world.convo.as_ref() {
                if let Some(portrait) =
                    super::dialogue::assets::portrait(&convo.presentation.resolved_portrait)
                {
                    warm_state.portraits.insert(convo.npc_id.clone(), portrait);
                }
            }
        }
    }
    // The pointer is on an NPC whose dialogue portrait is known: load it
    // before the talk click opens the dialogue.
    if let Some(npc_id) = runtime.selected_object.as_ref() {
        if let Some(portrait) = warm_state.portraits.get(npc_id).cloned() {
            warm_state.enqueue([portrait]);
        }
    }
    if warm_state.pending.is_empty() {
        return Ok(());
    }
    let context = contexts.ctx_mut()?;
    let pending = std::mem::take(&mut warm_state.pending);
    warm_state.pending = warm(context, pending, options, WARM_BUDGET_MS);
    Ok(())
}

#[cfg(test)]
#[path = "texture_warm_tests.rs"]
mod tests;
