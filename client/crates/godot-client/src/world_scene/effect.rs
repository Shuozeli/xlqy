//! Skill effects.

use godot::{
    builtin::Rect2,
    classes::{CanvasItem, ImageTexture, Texture2D},
    obj::Gd,
};
use xlqy_core::{
    select_frame,
    skill_presentation::{VfxHaloParams, DEFAULT_VFX_HALO_PRESET},
    FrameSelection, Playback,
};

use super::{state::WorldRenderState, Frame};
use crate::{map_view::ViewGeometry, world_overlays::stage_rows_with_direction};

/// Active 3.0.8 skill-VFX halo removal parameters shared with `VfxHalo.gd` /
/// `vfx_halo.gdshader` (strictly skill VFX, never actors/terrain/UI).
pub(crate) fn active_vfx_halo_params() -> VfxHaloParams {
    DEFAULT_VFX_HALO_PRESET.params()
}

pub(super) struct ActiveVfxDraw {
    pub(super) visual_idx: usize,
    pub(super) placement: xlqy_core::SkillVisualPlacement,
    pub(super) direction_dx: i32,
    pub(super) direction_dy: i32,
}

/// One resolved skill-effect quad queued during `draw_world` and painted onto
/// `WorldStage._vfx` (which carries `VfxHalo.material()`).
pub(super) struct QueuedVfxDraw {
    tex: Gd<ImageTexture>,
    dst: Rect2,
}

/// Resolve and queue one frame of a skill effect for the shaded VFX layer.
pub(super) fn queue_effect(frame: &mut Frame, vdraw: &ActiveVfxDraw) {
    let now_ms = frame.now_ms;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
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
        render_state.queued_vfx.push(QueuedVfxDraw {
            tex,
            dst: Rect2::from_components(tl.x, tl.y, w * scale, h * scale),
        });
    }
}

/// Paint every skill-effect quad queued during `draw_world` onto the dedicated
/// `WorldStage._vfx` canvas (`VfxHalo.material()`).
pub(crate) fn draw_queued_effects(canvas: &mut Gd<CanvasItem>, render_state: &WorldRenderState) {
    for quad in &render_state.queued_vfx {
        canvas.draw_texture_rect(
            &quad.tex.clone().upcast::<Texture2D>(),
            quad.dst,
            false,
        );
    }
}
