//! Whole skill-effect sets, loaded as one unit.
//!
//! Effect frames used to be requested only when each frame came due, so a
//! first cast showed late or missing frames. Skills on the quick bar have
//! their complete effect set (and sounds) loaded at map entry and whenever
//! the bar changes; any other skill's set starts loading when its cast
//! begins and its visuals are drawn only once the whole set is loaded.
//! Retention is bounded by `EffectLru`; a set that does not fit is drawn on
//! the previous lazy per-frame path.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use bevy::asset::LoadState;
use bevy::prelude::*;

use super::effect_lru::{EffectLru, BAR_PRELOAD_MAX_SET, EFFECT_SET_BUDGET};
use crate::presentation::SkillEffectSet;
use crate::runtime_config::art_set;
use xlqy_core::system_settings::ArtSet;

/// Skill id -> whether its managed set is fully loaded. Absent ids are not
/// managed and draw lazily.
static READY: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);

/// Whether the effect visuals of `skill_id` may draw this frame.
pub(crate) fn drawable(skill_id: &str) -> bool {
    READY.lock().unwrap().get(skill_id).copied() != Some(false)
}

/// Decoded bytes of a set with the pictures now shown (界面图片).
fn shown_bytes(set: &SkillEffectSet) -> usize {
    match art_set::shown() {
        ArtSet::Enlarged => art_set::effect_bytes(&set.frames).unwrap_or(set.bytes),
        ArtSet::Original => set.bytes,
    }
}

/// Quick-bar skills whose whole set is preloaded at map entry.
pub(crate) fn bar_preload_ids(
    bar: &[String],
    sets: &HashMap<String, SkillEffectSet>,
    bytes: impl Fn(&SkillEffectSet) -> usize,
) -> HashSet<String> {
    bar.iter()
        .filter(|id| {
            sets.get(id.as_str())
                .is_some_and(|set| !set.frames.is_empty() && bytes(set) <= BAR_PRELOAD_MAX_SET)
        })
        .cloned()
        .collect()
}

#[derive(Resource)]
pub(crate) struct SkillEffectSets {
    declarations: Option<HashMap<String, SkillEffectSet>>,
    lru: EffectLru,
    sets: HashMap<String, Vec<Handle<Image>>>,
    loading: HashSet<String>,
    refused: HashSet<String>,
    sounds: HashSet<String>,
    bar: Option<[String; 10]>,
    pinned: HashSet<String>,
    art: art_set::Look,
}

impl Default for SkillEffectSets {
    fn default() -> Self {
        Self {
            declarations: None,
            lru: EffectLru::new(EFFECT_SET_BUDGET),
            sets: HashMap::new(),
            loading: HashSet::new(),
            refused: HashSet::new(),
            sounds: HashSet::new(),
            bar: None,
            pinned: HashSet::new(),
            art: art_set::look(),
        }
    }
}

impl SkillEffectSets {
    fn request(&mut self, assets: &AssetServer, id: &str) {
        if self.sets.contains_key(id) {
            self.lru.touch(id);
            return;
        }
        if self.refused.contains(id) {
            return;
        }
        let Some(set) = self
            .declarations
            .as_ref()
            .and_then(|declarations| declarations.get(id))
            .filter(|set| !set.frames.is_empty())
        else {
            return;
        };
        let Some(evicted) = self.lru.admit(id, shown_bytes(set), &self.pinned) else {
            self.refused.insert(id.to_owned());
            return;
        };
        let handles = set
            .frames
            .iter()
            .map(|url| crate::runtime_config::asset_urls::load_runtime_image(assets, art_set::address(url.clone())))
            .collect();
        let mut ready = READY.lock().unwrap();
        for old in evicted {
            self.sets.remove(&old);
            self.loading.remove(&old);
            ready.remove(&old);
        }
        self.sets.insert(id.to_owned(), handles);
        self.loading.insert(id.to_owned());
        ready.insert(id.to_owned(), false);
    }

    fn finish_loaded(&mut self, assets: &AssetServer) {
        let finished = self
            .loading
            .iter()
            .filter(|id| {
                self.sets.get(*id).is_none_or(|handles| {
                    handles.iter().all(|handle| {
                        matches!(
                            assets.load_state(handle.id()),
                            LoadState::Loaded | LoadState::Failed(_)
                        )
                    })
                })
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut ready = READY.lock().unwrap();
        for id in finished {
            self.loading.remove(&id);
            ready.insert(id, true);
        }
    }

    /// The player picked other pictures: nothing loaded so far is drawn again.
    fn follow_art(&mut self, art: art_set::Look) {
        if self.art == art {
            return;
        }
        let declarations = self.declarations.take();
        let sounds = std::mem::take(&mut self.sounds);
        *self = Self { declarations, sounds, art, ..Self::default() };
        READY.lock().unwrap().clear();
    }

    /// The quick bar changed: re-plan pinned sets and their sounds.
    fn replan_bar(&mut self, assets: &AssetServer, bar: [String; 10]) {
        // A set refused for lack of room may fit now.
        self.refused.clear();
        let declarations = self.declarations.take().unwrap_or_default();
        self.pinned = bar_preload_ids(&bar, &declarations, shown_bytes);
        self.declarations = Some(declarations);
        self.bar = Some(bar);
        for id in self.pinned.clone() {
            self.request(assets, &id);
            if self.sounds.insert(id.clone()) {
                let set = self.declarations.as_ref().and_then(|sets| sets.get(&id));
                for sound in set.into_iter().flat_map(|set| set.sounds.iter()) {
                    crate::game_render::vfx::sound::preload(sound);
                }
            }
        }
    }
}

/// Skill sets to load this frame: the local preparation, every active
/// visual, and every applied Released cast. A monster spell that has only an
/// explode stage shows nothing between Released and Retired, so waiting for
/// an active visual would start its load at Retired and draw it late.
pub(crate) fn requested_effect_ids<'a>(
    preparing: impl Iterator<Item = &'a str>,
    active: impl Iterator<Item = &'a str>,
    applied: &'a [xlqy_core::SkillPresentation],
) -> HashSet<String> {
    preparing
        .chain(active)
        .chain(
            applied
                .iter()
                .filter(|event| event.kind == xlqy_core::SkillPresentationKind::Released)
                .map(|event| event.skill_id.as_str()),
        )
        .map(str::to_owned)
        .collect()
}

pub(crate) fn preload_skill_effects(
    assets: Res<AssetServer>,
    skills: Res<crate::Skills>,
    vfx: Res<crate::Vfx>,
    preparation: Res<crate::preparation_lifecycle::CastPreparation>,
    mut sets: ResMut<SkillEffectSets>,
) {
    if !skills.have {
        return;
    }
    let sets = &mut *sets;
    sets.follow_art(art_set::look());
    if sets.declarations.is_none() {
        sets.declarations = Some(crate::presentation::skill_effect_sets(&skills.m));
    }
    let bar = crate::runtime::inbox::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| world.quick_skill_ids.clone())
        .unwrap_or_default();
    if sets.bar.as_ref() != Some(&bar) && crate::runtime::asset_loading::is_viewport_map_ready() {
        sets.replan_bar(&assets, bar);
    }
    let casting = requested_effect_ids(
        preparation.active.iter().map(|active| active.skill_id.as_str()),
        vfx.machine.active().iter().map(|visual| visual.skill_id.as_str()),
        &vfx.applied_events,
    );
    for id in casting {
        sets.request(&assets, &id);
    }
    if !sets.loading.is_empty() {
        sets.finish_loaded(&assets);
    }
}

#[cfg(test)]
#[path = "skill_effects_tests.rs"]
mod tests;
