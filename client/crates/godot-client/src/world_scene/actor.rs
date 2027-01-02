//! The picture of one actor.

use std::collections::HashSet;

use glam::Vec2;
use godot::{
    builtin::{Color, Rect2, Vector2},
    classes::{Node2D, Texture2D},
    obj::Gd,
};
use xlqy_core::{
    npc_task_marks::{NpcTaskMarkKind, MARK_ABOVE_FRAME_TOP, MARK_FRAMES},
    select_frame, FrameSelection, Playback,
};

use super::state::WorldRenderState;
use crate::{
    package_assets::frames::{parse_equipment_appearance, player},
    tex_cache::GodotTextureCache,
    ui,
    world_overlays::{clip_timing, overlay_frame_top},
};

const MOUNTED_Z: f32 = 60.0;

fn frame_geometry(
    descriptor: &ui::Sprite,
    action: Option<&str>,
) -> (f32, f32, f32, f32, i64, i64, u64, String) {
    let act = action.and_then(|name| descriptor.actions.iter().find(|a| a.name == name));
    let fw = act.filter(|a| a.fw > 0.0).map_or(descriptor.fw, |a| a.fw);
    let fh = act.filter(|a| a.fh > 0.0).map_or(descriptor.fh, |a| a.fh);
    let cx = act.filter(|a| a.fw > 0.0).map_or(descriptor.cx, |a| a.cx);
    let cy = act.filter(|a| a.fh > 0.0).map_or(descriptor.cy, |a| a.cy);
    let dirs = act
        .filter(|a| a.dirs > 0)
        .map_or(descriptor.dirs, |a| a.dirs)
        .max(1);
    let frames = act.map_or(descriptor.frames, |a| a.frames).max(1);
    let frame_ms = act.map_or(descriptor.frame_ms, |a| a.frame_ms).max(40) as u64;
    let base = act
        .filter(|a| !a.frame_base.is_empty())
        .map_or(descriptor.frame_base.as_str(), |a| a.frame_base.as_str())
        .to_owned();
    (fw, fh, cx, cy, dirs, frames, frame_ms, base)
}

fn actor_frame_uri(
    descriptor: &ui::Sprite,
    direction: i64,
    action: Option<&str>,
    seconds: f64,
    frame_override: Option<usize>,
) -> Option<(String, f32, f32, f32, f32)> {
    let (fw, fh, cx, cy, dirs, frames, frame_ms, frame_base) = frame_geometry(descriptor, action);
    if frame_base.is_empty() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let frame_idx = if let Some(ov) = frame_override {
        (ov as u32).min((frames - 1) as u32)
    } else if action == Some("死亡") {
        (frames - 1) as u32
    } else {
        let FrameSelection::Active { frame, .. } = select_frame(
            (seconds * 1_000.0).max(0.0) as u64,
            frames as usize,
            frame_ms,
            Playback::Loop,
        ) else {
            return None;
        };
        frame as u32
    };
    let uri = crate::package_assets::generated_sprite_uri(
        &frame_base,
        action,
        &descriptor.extra,
        direction.rem_euclid(dirs) as u32,
        frame_idx,
        fw as u32,
        fh as u32,
        frames as u32,
        dirs as u32,
    )?;
    Some((uri, fw, fh, cx, cy))
}

pub(super) fn draw_ground_shadow(
    canvas: &mut Gd<Node2D>,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    ground_pos: Vec2,
    scale: f32,
) {
    let sp = to_screen(ground_pos.x, ground_pos.y);
    let w = 42.0 * scale;
    let h = 16.0 * scale;
    canvas.draw_rect(
        Rect2::from_components(sp.x - w * 0.5, sp.y - h * 0.5, w, h),
        Color::from_rgba(0.0, 0.0, 0.0, 0.35),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_cloth_effect(
    canvas: &mut Gd<Node2D>,
    descriptor: Option<&ui::Sprite>,
    action: Option<&str>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    modulate: Color,
    tex_cache: &mut GodotTextureCache,
) {
    let Some(desc) = descriptor else {
        return;
    };
    let fb = desc.frame_base.trim_start_matches('/');
    let mounted = fb.starts_with("mount/");
    if !mounted && !fb.starts_with("player/") {
        return;
    }
    let Some(app) = parse_equipment_appearance(&desc.extra) else {
        return;
    };
    let act_name = action.unwrap_or(if mounted { "骑站" } else { "站立" });
    let (_, frame_ms) = clip_timing(desc, act_name);
    let ticks = (now_sec.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let Some(frame) = player::cloth_effect_frame(app.cloth_class, ticks) else {
        return;
    };
    let drop_y = if mounted {
        -MOUNTED_Z
    } else if act_name == "打坐" {
        player::SITTING_DROP
    } else {
        0.0
    };
    let sheet_path = format!("assets/{}", frame.sheet);
    if let Some((tex, _, _)) = tex_cache.get_or_request(&sheet_path) {
        let tl = to_screen(
            world_pos.x - frame.center_x as f32,
            world_pos.y + drop_y - frame.center_y as f32,
        );
        let dst = Rect2::from_components(
            tl.x,
            tl.y,
            frame.width as f32 * scale,
            frame.height as f32 * scale,
        );
        let src = Rect2::from_components(
            frame.x as f32,
            frame.y as f32,
            frame.width as f32,
            frame.height as f32,
        );
        let tint = xlqy_core::v3_ui::aura_tint_rgba(app.aura_tint);
        let tinted_modulate = Color::from_rgba(
            modulate.r * tint[0],
            modulate.g * tint[1],
            modulate.b * tint[2],
            modulate.a * tint[3],
        );
        canvas
            .draw_texture_rect_region_ex(&tex.upcast::<Texture2D>(), dst, src)
            .modulate(tinted_modulate)
            .done();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_npc_task_mark(
    canvas: &mut Gd<Node2D>,
    kind: NpcTaskMarkKind,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    tex_cache: &mut GodotTextureCache,
) {
    let top = overlay_frame_top(world_pos, descriptor, direction, action);
    let frame_ms = descriptor.map_or(160, |d| clip_timing(d, action.unwrap_or("站立")).1);
    let ticks = (now_sec.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let frame = ticks % MARK_FRAMES;
    let url = format!("assets/ui/tasks/{}_f{frame:03}.png", kind.asset_id());
    if frame + 1 < MARK_FRAMES {
        tex_cache.prefetch(&format!(
            "assets/ui/tasks/{}_f{:03}.png",
            kind.asset_id(),
            frame + 1
        ));
    }
    if let Some((tex, _, _)) = tex_cache.get_or_request(&url) {
        let center_sp = to_screen(world_pos.x, top - MARK_ABOVE_FRAME_TOP);
        let sz = 32.0 * scale;
        canvas.draw_texture_rect(
            &tex.upcast::<Texture2D>(),
            Rect2::from_components(center_sp.x - sz * 0.5, center_sp.y - sz * 0.5, sz, sz),
            false,
        );
    }
}

/// A held pose keeps a whole texture outside the cache budget, so it goes with
/// its actor. Only the player is not in the entity list.
pub(super) fn held_pose_stays(visual_key: &str, visible_ids: &HashSet<&str>) -> bool {
    visual_key == "actor.player.local" || visible_ids.contains(visual_key)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_actor_sprite(
    canvas: &mut Gd<Node2D>,
    visual_key: &str,
    descriptor: Option<&ui::Sprite>,
    direct_icon: Option<&str>,
    actor_kind: &str,
    direction: i64,
    action: Option<&str>,
    frame_override: Option<usize>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    modulate: Color,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
) -> bool {
    if let Some(icon) = direct_icon.filter(|s| !s.is_empty()) {
        if let Some((tex, _, _)) = tex_cache.get_or_request(icon) {
            let sz = 32.0 * scale;
            let sp = to_screen(world_pos.x, world_pos.y);
            let rect = Rect2::from_components(sp.x - sz * 0.5, sp.y - sz, sz, sz);
            canvas
                .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                .modulate(modulate)
                .done();
            return true;
        }
        let sp = to_screen(world_pos.x, world_pos.y);
        canvas.draw_rect(
            Rect2::from_components(
                sp.x - 8.0 * scale,
                sp.y - 16.0 * scale,
                16.0 * scale,
                16.0 * scale,
            ),
            Color::from_rgb(0.95, 0.80, 0.30),
        );
        return false;
    }

    if let Some(desc) = descriptor {
        let identity = format!("{}|{}", desc.frame_base, desc.extra);
        if let Some((uri, fw, fh, cx, cy)) =
            actor_frame_uri(desc, direction, action, now_sec, frame_override)
        {
            if visual_key == "actor.player.local" && action != Some("死亡") {
                let next_ov = frame_override.map(|f| f + 1);
                if let Some((next_uri, _, _, _, _)) =
                    actor_frame_uri(desc, direction, action, now_sec + 0.085, next_ov)
                {
                    if next_uri != uri {
                        tex_cache.prefetch(&next_uri);
                    }
                }
            }
            if let Some((tex, _, _)) = tex_cache.get_or_request(&uri) {
                render_state.fallback_tex.insert(
                    visual_key.to_owned(),
                    (identity, tex.clone(), fw as u32, fh as u32, cx, cy),
                );
                if action == Some("死亡") {
                    if let Some([left, top, right, bottom]) = tex_cache.visible_box(&uri) {
                        let centre = Vec2::new(cx, cy);
                        render_state.corpse_boxes.insert(
                            visual_key.to_owned(),
                            (
                                Vec2::new(left as f32, top as f32) - centre,
                                Vec2::new(right as f32, bottom as f32) - centre,
                            ),
                        );
                    }
                }
                let tl = to_screen(world_pos.x - cx, world_pos.y - cy);
                let rect = Rect2::from_components(tl.x, tl.y, fw * scale, fh * scale);
                canvas
                    .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                    .modulate(modulate)
                    .done();
                return true;
            }
            if action != Some("死亡") {
                if let Some((fb_id, fb_tex, fb_w, fb_h, fb_cx, fb_cy)) =
                    render_state.fallback_tex.get(visual_key)
                {
                    if fb_id == &identity {
                        let tl = to_screen(world_pos.x - *fb_cx, world_pos.y - *fb_cy);
                        let rect = Rect2::from_components(
                            tl.x,
                            tl.y,
                            (*fb_w as f32) * scale,
                            (*fb_h as f32) * scale,
                        );
                        canvas
                            .draw_texture_rect_ex(
                                &fb_tex.clone().upcast::<Texture2D>(),
                                rect,
                                false,
                            )
                            .modulate(modulate)
                            .done();
                        return true;
                    }
                }
            }
        }
    }

    // Grounded silhouette before first frame streams in
    let (ph_col, ph_w, ph_h) = if visual_key == "actor.player.local" {
        (Color::from_rgba(0.92, 0.78, 0.35, 0.65), 26.0, 44.0)
    } else {
        match actor_kind {
            "player" => (Color::from_rgba(0.45, 0.80, 0.95, 0.55), 26.0, 44.0),
            "enemy" | "corpse" => (Color::from_rgba(0.88, 0.32, 0.30, 0.55), 28.0, 40.0),
            "npc" => (Color::from_rgba(0.38, 0.85, 0.52, 0.55), 24.0, 42.0),
            _ => (Color::from_rgba(0.35, 0.55, 0.72, 0.55), 24.0, 40.0),
        }
    };
    let sp = to_screen(world_pos.x, world_pos.y);
    canvas.draw_rect(
        Rect2::from_components(
            sp.x - ph_w * 0.5 * scale,
            sp.y - ph_h * scale,
            ph_w * scale,
            ph_h * scale,
        ),
        ph_col,
    );
    false
}
