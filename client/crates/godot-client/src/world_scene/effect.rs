//! Skill effects.

use godot::{builtin::Rect2, classes::Texture2D};
use xlqy_core::{
    select_frame,
    skill_presentation::{VfxHaloParams, DEFAULT_VFX_HALO_PRESET},
    FrameSelection, Playback,
};

use super::Frame;
use crate::{map_view::ViewGeometry, world_overlays::stage_rows_with_direction};

/// Active 3.0.8 skill-VFX halo removal parameters shared with `VfxHalo.gd` /
/// `vfx_halo.gdshader` (strictly skill VFX, never actors/terrain/UI).
#[allow(dead_code)]
pub(crate) fn active_vfx_halo_params() -> VfxHaloParams {
    DEFAULT_VFX_HALO_PRESET.params()
}

pub(super) struct ActiveVfxDraw {
    pub(super) visual_idx: usize,
    pub(super) placement: xlqy_core::SkillVisualPlacement,
    pub(super) direction_dx: i32,
    pub(super) direction_dy: i32,
}

/// One frame of a skill effect.
pub(super) fn draw_effect(frame: &mut Frame, vdraw: &ActiveVfxDraw) {
    let now_ms = frame.now_ms;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let Some(visual) = render_state.vfx_machine.active().get(vdraw.visual_idx) else {
        return;
    };
    let Some(art) = render_state
        .stage_art(visual)
        .filter(|art| !art.frames.is_empty())
    else {
        return;
    };
    let playback = match visual.playback {
        xlqy_core::SkillVisualPlayback::Once => Playback::Once,
        _ => Playback::Loop,
    };
    let (dir_row, per_dir) =
        stage_rows_with_direction(visual, art, vdraw.direction_dx, vdraw.direction_dy);
    let FrameSelection::Active {
        frame: local_frame, ..
    } = select_frame(
        now_ms.saturating_sub(visual.started_at_ms),
        per_dir,
        art.frame_ms.max(1),
        playback,
    )
    else {
        return;
    };
    let frame_idx = (dir_row * per_dir + local_frame).min(art.frames.len() - 1);
    if let Some((tex, ..)) = tex_cache.get_or_request(&art.frames[frame_idx]) {
        let (w, h) = (art.width as f32, art.height as f32);
        let x = vdraw.placement.x as f32 - art.center_x as f32;
        let y = (vdraw.placement.y - vdraw.placement.lift) as f32 - art.center_y as f32;
        let tl = to_screen(x, y);
        canvas.draw_texture_rect(
            &tex.upcast::<Texture2D>(),
            Rect2::from_components(tl.x, tl.y, w * scale, h * scale),
            false,
        );
    }
}
