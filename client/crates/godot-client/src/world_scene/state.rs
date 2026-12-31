//! What the drawing keeps from frame to frame.

use std::collections::{HashMap, HashSet};

use glam::Vec2;
use godot::{
    classes::{Font, ImageTexture},
    obj::Gd,
};
use xlqy_core::{SkillVfxMachine, SkillVisualInstance};

use crate::{
    map_view::{self, MapDrawStats},
    world_overlays::{
        ActorStateClock, CorpseFadeTracker, HurtState, OneShotClips, OverheadChatState, PoseClock,
        SkillArtManifest, SkillArtStage,
    },
};

#[derive(Default)]
pub struct WorldRenderState {
    pub skill_art: Option<SkillArtManifest>,
    pub vfx_machine: SkillVfxMachine,
    pub(super) queued_vfx: Vec<super::effect::QueuedVfxDraw>,
    pub played_vfx_sounds: HashSet<String>,
    pub pose_clock: PoseClock,
    pub state_clock: ActorStateClock,
    pub one_shot_clips: OneShotClips,
    pub corpse_fade: CorpseFadeTracker,
    pub hurt_state: HurtState,
    pub hurt_digits_warmed: bool,
    pub last_tick_sec: Option<f64>,
    pub overhead_chat: OverheadChatState,
    pub(super) ground: map_view::GroundBlocks,
    pub text_lines: crate::text_lines::TextLines,
    pub text_metrics: HashMap<(String, i32), (f32, f32, f32)>,
    pub click_marker: Option<(Vec2, u64)>,
    pub screen_fade_alpha: f32,
    pub screen_fade: crate::screen_fade::ScreenFadeState,
    /// 过关特效 show (shared `xlqy_core::fireworks`), on the `now_sec` clock.
    pub fireworks: xlqy_core::fireworks::FireworksPlayer,
    pub titles: crate::title_view::Titles,
    pub power: crate::power_view::Power,
    /// Last actor frame loaded per visual key + body identity so cold walk/turn
    /// frames hold the previous pose smoothly without flickering blank.
    pub fallback_tex: HashMap<String, (String, Gd<ImageTexture>, u32, u32, f32, f32)>,
    /// The visible box of the 死亡 frame each corpse was last drawn with, as
    /// offsets from its feet in world pixels, by entity id (tap picking).
    pub corpse_boxes: HashMap<String, (Vec2, Vec2)>,
    pub map_tiles_loaded: bool,
    pub player_sprite_loaded: bool,
    pub visible_sprites_loaded: bool,
    /// Source per-object animation clocks (shared with the desktop client).
    pub(crate) object_clocks: crate::object_clock::ObjectClocks,
    /// Last loaded frame of each `(ground, index)` object, shown while the
    /// current frame is still decoding so animated objects never blink.
    pub object_displayed: HashMap<(bool, usize), String>,
    pub object_clock_sec: Option<f64>,
    pub map_stats: MapDrawStats,
    pub hero_motion: map_view::HeroMotionStats,
}

impl WorldRenderState {
    pub fn ensure_vfx_manifest(&mut self) {
        self.skill_art
            .get_or_insert_with(SkillArtManifest::built_in);
    }

    /// The pictures of the stage that this effect is in.
    pub(super) fn stage_art(&self, visual: &SkillVisualInstance) -> Option<&SkillArtStage> {
        self.skill_art
            .as_ref()?
            .skill(&visual.skill_id)?
            .stage(visual.stage)
    }

    pub(crate) fn measure_text(&mut self, font: &Gd<Font>, text: &str, sz: i32) -> (f32, f32, f32) {
        let key = (text.to_owned(), sz);
        if let Some(&cached) = self.text_metrics.get(&key) {
            return cached;
        }
        if self.text_metrics.len() >= 1024 {
            self.text_metrics.clear();
        }
        let size = font.get_string_size_ex(text).font_size(sz).done();
        let ascent = font.get_ascent_ex().font_size(sz).done();
        let metrics = (size.x, size.y, ascent);
        self.text_metrics.insert(key, metrics);
        metrics
    }
}
