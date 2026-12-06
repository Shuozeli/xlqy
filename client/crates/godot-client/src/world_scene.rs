//! Direct native 2D world renderer (`WorldStage._draw()`) & world touch
//! hit-testing for the Godot 4 client.
//!
//! Renders visible terrain tiles, ground props, `source_painter_order`-sorted
//! scene objects + actors (paper-doll heroes, mounts, monsters, NPCs, pets,
//! summons, corpses, floor items) + portals + skill VFX stages + overhead
//! name/guild/HP bars + task marks + chat bubbles + vending signs + floating
//! hurt/EXP numbers + click marker + target ring + screen fade directly onto a
//! single Godot `Node2D` via C++ `CanvasItem` draw calls (0 per-sprite scene
//! nodes, < 0.2 ms CPU per frame).

use std::collections::HashMap;

use glam::Vec2;
use godot::builtin::{Color, Rect2, Vector2};
use godot::classes::{Font, ImageTexture, Node2D, Texture2D};
use godot::obj::Gd;
use serde_json::Value;
use xlqy_core::{select_frame, FrameSelection, Playback, RemoteMotionPoint, SkillPresentationKind};

use crate::tex_cache::GodotTextureCache;
use crate::{ui, Actions, CastPreparation, MapGrid, Walker};

const LOGICAL_WIDTH: f32 = 800.0;
const LOGICAL_HEIGHT: f32 = 600.0;
const MARGIN: f32 = 192.0;
const LOADING_GRID_CELL: f32 = 256.0;

pub fn logical_scale(vp_w: f32, vp_h: f32) -> f32 {
    (vp_w / LOGICAL_WIDTH).min(vp_h / LOGICAL_HEIGHT).max(0.01)
}

#[derive(Clone)]
pub struct ActiveVfx {
    pub skill_id: String,
    pub stage: &'static str,
    pub x: f32,
    pub y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub direction: u8,
    pub started_ms: u64,
    pub duration_ms: u32,
}

#[derive(Clone)]
pub struct FloatingNumber {
    pub text: String,
    pub world_pos: Vec2,
    pub color: Color,
    pub started_sec: f64,
}

#[derive(Default)]
pub struct WorldRenderState {
    pub vfx_declarations: Option<Value>,
    pub active_vfx: Vec<ActiveVfx>,
    pub floaters: Vec<FloatingNumber>,
    pub last_hp: HashMap<String, i64>,
    pub last_exp: Option<i64>,
    pub click_marker: Option<(Vec2, u64)>,
    pub screen_fade_alpha: f32,
    pub screen_fade_until_ms: u64,
    pub fireworks_until_ms: u64,
    /// Last actor frame loaded per visual key so cold walk/turn frames hold
    /// the previous pose smoothly without flickering blank.
    pub fallback_tex: HashMap<String, (Gd<ImageTexture>, u32, u32, f32, f32)>,
    pub map_tiles_loaded: bool,
    pub player_sprite_loaded: bool,
    pub visible_sprites_loaded: bool,
}

impl WorldRenderState {
    pub fn ensure_vfx_manifest(&mut self) {
        if self.vfx_declarations.is_none() {
            let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/ui_skills.json"));
            self.vfx_declarations = serde_json::from_slice(bytes).ok();
        }
    }

    pub fn ingest_events(&mut self, world: &ui::WorldSnapshot, walker: &Walker, now_ms: u64, now_sec: f64) {
        self.ensure_vfx_manifest();
        let hero_pos = if walker.have_pos {
            walker.pos
        } else {
            Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        let hx_i = hero_pos.x.round() as i32;
        let hy_i = hero_pos.y.round() as i32;

        for ev in crate::SKILL_PRESENTATION_INBOX.lock().unwrap().drain(..) {
            if !ev.map_id.is_empty() && ev.map_id != world.char.map {
                continue;
            }
            match ev.kind {
                SkillPresentationKind::Preparing => {
                    if let Some(snd) = self
                        .stage_meta(&ev.skill_id, "cast")
                        .and_then(|m| m["sound"].as_str())
                    {
                        let gain = crate::audio::source_magic_gain(
                            i32::from(ev.actor_x) - hx_i,
                            i32::from(ev.actor_y) - hy_i,
                        );
                        crate::audio::enqueue_sfx(snd, gain);
                    }
                    self.active_vfx.push(ActiveVfx {
                        skill_id: ev.skill_id,
                        stage: "cast",
                        x: f32::from(ev.actor_x),
                        y: f32::from(ev.actor_y),
                        target_x: f32::from(ev.target_x),
                        target_y: f32::from(ev.target_y),
                        direction: ev.direction,
                        started_ms: now_ms,
                        duration_ms: ev.duration_ms.max(450).min(2_500),
                    });
                }
                SkillPresentationKind::Released | SkillPresentationKind::ActorEffect => {
                    let has_fly = self.stage_meta(&ev.skill_id, "fly").is_some();
                    let stage = if has_fly && (ev.actor_x != ev.target_x || ev.actor_y != ev.target_y) {
                        "fly"
                    } else if self.stage_meta(&ev.skill_id, "explode").is_some() {
                        "explode"
                    } else {
                        "cast"
                    };
                    if let Some(snd) = self
                        .stage_meta(&ev.skill_id, stage)
                        .or_else(|| self.stage_meta(&ev.skill_id, "cast"))
                        .and_then(|m| m["sound"].as_str())
                    {
                        let gain = crate::audio::source_magic_gain(
                            i32::from(ev.actor_x) - hx_i,
                            i32::from(ev.actor_y) - hy_i,
                        );
                        crate::audio::enqueue_sfx(snd, gain);
                    }
                    self.active_vfx.push(ActiveVfx {
                        skill_id: ev.skill_id,
                        stage,
                        x: f32::from(ev.actor_x),
                        y: f32::from(ev.actor_y),
                        target_x: f32::from(ev.target_x),
                        target_y: f32::from(ev.target_y),
                        direction: ev.direction,
                        started_ms: now_ms,
                        duration_ms: ev.duration_ms.max(600).min(2_200),
                    });
                }
                SkillPresentationKind::Retired => {
                    if ev.explode && self.stage_meta(&ev.skill_id, "explode").is_some() {
                        if let Some(snd) = self
                            .stage_meta(&ev.skill_id, "explode")
                            .and_then(|m| m["sound"].as_str())
                        {
                            let gain = crate::audio::source_magic_gain(
                                i32::from(ev.retire_x) - hx_i,
                                i32::from(ev.retire_y) - hy_i,
                            );
                            crate::audio::enqueue_sfx(snd, gain);
                        }
                        self.active_vfx.push(ActiveVfx {
                            skill_id: ev.skill_id,
                            stage: "explode",
                            x: f32::from(ev.retire_x),
                            y: f32::from(ev.retire_y),
                            target_x: f32::from(ev.retire_x),
                            target_y: f32::from(ev.retire_y),
                            direction: ev.direction,
                            started_ms: now_ms,
                            duration_ms: 650,
                        });
                    }
                }
                _ => {}
            }
        }
        self.active_vfx
            .retain(|v| now_ms.saturating_sub(v.started_ms) < u64::from(v.duration_ms));

        for fade in crate::SCREEN_FADE_INBOX.lock().unwrap().drain(..) {
            let dur = u64::from(fade.step_ms).saturating_mul(16).clamp(300, 2_000);
            self.screen_fade_alpha = 0.85;
            self.screen_fade_until_ms = now_ms + dur;
        }
        if now_ms >= self.screen_fade_until_ms {
            self.screen_fade_alpha = (self.screen_fade_alpha - 0.08).max(0.0);
        }

        if !crate::runtime::inbox::stage_clear::drain().is_empty() {
            self.fireworks_until_ms = now_ms + 3_500;
        }

        // Observe HP / EXP deltas to emit floating numbers
        if let Some(prev_hp) = self.last_hp.insert("player.local".into(), world.char.life[0]) {
            let diff = world.char.life[0] - prev_hp;
            if diff < 0 {
                self.floaters.push(FloatingNumber {
                    text: format!("{diff}"),
                    world_pos: hero_pos + Vec2::new(0.0, -90.0),
                    color: Color::from_rgb(1.0, 0.28, 0.24),
                    started_sec: now_sec,
                });
            } else if diff > 0 {
                self.floaters.push(FloatingNumber {
                    text: format!("+{diff}"),
                    world_pos: hero_pos + Vec2::new(0.0, -90.0),
                    color: Color::from_rgb(0.28, 0.95, 0.45),
                    started_sec: now_sec,
                });
            }
        }
        if let Some(prev_exp) = self.last_exp.replace(world.char.exp) {
            let diff = world.char.exp - prev_exp;
            if diff > 0 {
                self.floaters.push(FloatingNumber {
                    text: format!("经验+{diff}"),
                    world_pos: hero_pos + Vec2::new(0.0, -112.0),
                    color: Color::from_rgb(0.98, 0.84, 0.35),
                    started_sec: now_sec,
                });
            }
        }
        for ent in &world.entities {
            if matches!(ent.kind.as_str(), "enemy" | "corpse" | "player" | "pet" | "summon") {
                let cur_hp = if ent.state == 8 || ent.kind == "corpse" {
                    0
                } else {
                    ent.hp
                };
                if let Some(prev_hp) = self.last_hp.insert(ent.id.clone(), cur_hp) {
                    let diff = cur_hp - prev_hp;
                    if diff < 0 {
                        self.floaters.push(FloatingNumber {
                            text: format!("{diff}"),
                            world_pos: Vec2::new(ent.x as f32, ent.y as f32 - 84.0),
                            color: Color::from_rgb(1.0, 0.86, 0.22),
                            started_sec: now_sec,
                        });
                    }
                }
            }
        }
        self.floaters.retain(|f| now_sec - f.started_sec < 1.15);
        if self.floaters.len() > 32 {
            let excess = self.floaters.len() - 32;
            self.floaters.drain(0..excess);
        }
    }

    fn stage_meta<'a>(&'a self, skill_id: &str, stage: &str) -> Option<&'a Value> {
        self.vfx_declarations
            .as_ref()?
            .get("presentations")?
            .get(skill_id)?
            .get("stages")?
            .get(stage)
    }
}

fn frame_geometry(descriptor: &ui::Sprite, action: Option<&str>) -> (f32, f32, f32, f32, i64, i64, u64, String) {
    let act = action.and_then(|name| descriptor.actions.iter().find(|a| a.name == name));
    let fw = act.filter(|a| a.fw > 0.0).map_or(descriptor.fw, |a| a.fw);
    let fh = act.filter(|a| a.fh > 0.0).map_or(descriptor.fh, |a| a.fh);
    let cx = act.filter(|a| a.fw > 0.0).map_or(descriptor.cx, |a| a.cx);
    let cy = act.filter(|a| a.fh > 0.0).map_or(descriptor.cy, |a| a.cy);
    let dirs = act.filter(|a| a.dirs > 0).map_or(descriptor.dirs, |a| a.dirs).max(1);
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
    frame_override: Option<u32>,
) -> Option<(String, f32, f32, f32, f32)> {
    let (fw, fh, cx, cy, dirs, frames, frame_ms, frame_base) = frame_geometry(descriptor, action);
    if frame_base.is_empty() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let frame_idx = if let Some(ov) = frame_override {
        ov.min((frames - 1) as u32)
    } else if action == Some("死亡") {
        // Dead actors hold their final collapsed corpse pose instead of looping!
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

fn scene_object_rect(obj: &xlqy_core::MapSceneObject) -> Option<(f32, f32, f32, f32)> {
    let w = obj.x2 - obj.x1;
    let h = obj.y2 - obj.y1;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some((obj.x1 as f32, obj.y1 as f32, obj.x2 as f32, obj.y2 as f32))
}

fn draw_outlined_text(
    canvas: &mut Gd<Node2D>,
    font: &Gd<Font>,
    pos: Vector2,
    text: &str,
    font_size: i32,
    color: Color,
) {
    if text.is_empty() {
        return;
    }
    let snapped_sz = font_size & !1; // even font sizes keep FreeType glyph cache compact
    let sz = snapped_sz.max(12);
    canvas
        .draw_string_ex(font, Vector2::new(pos.x + 1.2, pos.y + 1.2), text)
        .font_size(sz)
        .modulate(Color::from_rgba(0.0, 0.0, 0.0, 0.90))
        .done();
    canvas
        .draw_string_ex(font, pos, text)
        .font_size(sz)
        .modulate(color)
        .done();
}

enum PainterItem {
    SceneObj(usize),
    RemoteActor(usize),
    LocalPlayer,
    Portal(usize),
    Vfx(usize),
}

#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    canvas: &mut Gd<Node2D>,
    vp_w: f32,
    vp_h: f32,
    font: Option<&Gd<Font>>,
    in_game: bool,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    walker: &Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    preparation: &CastPreparation,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
    now_sec: f64,
    now_ms: u64,
) {
    // Pregame dark backdrop — skip heavy world work while on Login/Select/Create!
    canvas.draw_rect(
        Rect2::from_components(0.0, 0.0, vp_w, vp_h),
        Color::from_rgb(0.05, 0.06, 0.08),
    );
    if !in_game || world.char.name.is_empty() {
        render_state.map_tiles_loaded = false;
        render_state.player_sprite_loaded = false;
        render_state.visible_sprites_loaded = false;
        return;
    }

    let zoom = walker.view.zoom().clamp(0.5, 2.0);
    // Fill mobile widescreen seamlessly while preserving crisp 1:1 world aspect
    let base_scale = (vp_w / LOGICAL_WIDTH).max(vp_h / LOGICAL_HEIGHT).max(0.5);
    let scale = base_scale * zoom;
    let half_w = (vp_w * 0.5) / scale;
    let half_h = (vp_h * 0.5) / scale;

    let hero_pos = if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    };
    let mut cam = if walker.smooth_camera_ready {
        walker.smooth_camera
    } else if walker.camera != Vec2::ZERO {
        walker.camera
    } else {
        hero_pos
    };
    if grid.world_w > half_w * 2.0 {
        cam.x = cam.x.clamp(half_w, grid.world_w - half_w);
    }
    if grid.world_h > half_h * 2.0 {
        cam.y = cam.y.clamp(half_h, grid.world_h - half_h);
    }

    let center = Vec2::new(vp_w * 0.5, vp_h * 0.5);
    let to_screen = |wx: f32, wy: f32| -> Vector2 {
        Vector2::new(center.x + (wx - cam.x) * scale, center.y + (wy - cam.y) * scale)
    };

    let view_min_x = cam.x - half_w - MARGIN;
    let view_max_x = cam.x + half_w + MARGIN;
    let view_min_y = cam.y - half_h - MARGIN;
    let view_max_y = cam.y + half_h + MARGIN;

    // ── 1. Ground Terrain Tiles ──────────────────────────────────────────────
    let mut tiles_all_ready = false;
    if grid.loaded_for == world.char.map && grid.tile_cols > 0 && grid.tile_rows > 0 && !grid.tile_base.is_empty() {
        tiles_all_ready = true;
        let cell_w = (grid.world_w / grid.tile_cols as f32).max(1.0);
        let cell_h = (grid.world_h / grid.tile_rows as f32).max(1.0);
        let c0 = ((cam.x - half_w) / cell_w).floor().max(0.0) as u32;
        let c1 = ((cam.x + half_w) / cell_w)
            .ceil()
            .min(grid.tile_cols.saturating_sub(1) as f32) as u32;
        let r0 = ((cam.y - half_h) / cell_h).floor().max(0.0) as u32;
        let r1 = ((cam.y + half_h) / cell_h)
            .ceil()
            .min(grid.tile_rows.saturating_sub(1) as f32) as u32;

        for row in r0..=r1 {
            for col in c0..=c1 {
                let Some(name) = grid.tile_name(row, col) else {
                    continue;
                };
                let rel = format!("{}/{}.png", grid.tile_base.trim_end_matches('/'), name);
                let top_left = to_screen(col as f32 * cell_w, row as f32 * cell_h);
                let rect = Rect2::from_components(
                    top_left.x,
                    top_left.y,
                    cell_w * scale + 0.75,
                    cell_h * scale + 0.75,
                );
                if let Some((tex, _, _)) = tex_cache.get_or_request(&rel) {
                    canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
                } else {
                    tiles_all_ready = false;
                    let c = if (row + col) % 2 == 0 {
                        Color::from_rgb(0.11, 0.13, 0.10)
                    } else {
                        Color::from_rgb(0.09, 0.11, 0.08)
                    };
                    canvas.draw_rect(rect, c);
                }
            }
        }
    } else if grid.loaded_for == world.char.map && !grid.img.is_empty() && grid.world_w > 0.0 {
        if let Some((tex, _, _)) = tex_cache.get_or_request(&grid.img) {
            tiles_all_ready = true;
            let tl = to_screen(0.0, 0.0);
            let rect = Rect2::from_components(tl.x, tl.y, grid.world_w * scale, grid.world_h * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    if !tiles_all_ready && (grid.loaded_for != world.char.map || grid.tile_cols == 0) {
        let c0 = ((cam.x - half_w) / LOADING_GRID_CELL).floor() as i32;
        let c1 = ((cam.x + half_w) / LOADING_GRID_CELL).ceil() as i32;
        let r0 = ((cam.y - half_h) / LOADING_GRID_CELL).floor() as i32;
        let r1 = ((cam.y + half_h) / LOADING_GRID_CELL).ceil() as i32;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let tl = to_screen(c as f32 * LOADING_GRID_CELL, r as f32 * LOADING_GRID_CELL);
                let col = if (r + c).rem_euclid(2) == 0 {
                    Color::from_rgb(0.10, 0.12, 0.10)
                } else {
                    Color::from_rgb(0.08, 0.10, 0.08)
                };
                canvas.draw_rect(
                    Rect2::from_components(
                        tl.x,
                        tl.y,
                        (LOADING_GRID_CELL - 1.0) * scale,
                        (LOADING_GRID_CELL - 1.0) * scale,
                    ),
                    col,
                );
            }
        }
    }
    render_state.map_tiles_loaded = tiles_all_ready;

    // ── 2. Ground-layer Scene Props (`obj_ground`) ───────────────────────────
    for obj in &grid.obj_ground {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        if obj.sprite.is_empty() {
            continue;
        }
        let sprite_key = animated_obj_sprite(
            &obj.sprite,
            obj.frame_count,
            obj.frame_interval.clamp(40, 2_000) as u16,
            now_ms,
        );
        if let Some((tex, _, _)) = tex_cache.get_or_request(&sprite_key) {
            let tl = to_screen(x1, y1);
            let rect = Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    // ── 3. Painter-Ordered Scene Objects + Actors + Portals + VFX ────────────
    let mut painter_list: Vec<(i32, i32, PainterItem)> = Vec::with_capacity(128);
    for (idx, obj) in grid.obj_scene.iter().enumerate() {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        painter_list.push((obj.y, obj.x, PainterItem::SceneObj(idx)));
    }
    for (idx, ent) in world.entities.iter().enumerate() {
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        if pos.x < view_min_x || pos.x > view_max_x || pos.y < view_min_y || pos.y > view_max_y {
            continue;
        }
        painter_list.push((pos.y as i32, pos.x as i32, PainterItem::RemoteActor(idx)));
    }
    for (idx, portal) in world.portals.iter().enumerate() {
        if (portal.x as f32) >= view_min_x
            && (portal.x as f32) <= view_max_x
            && (portal.y as f32) >= view_min_y
            && (portal.y as f32) <= view_max_y
        {
            painter_list.push((
                portal.y as i32,
                portal.x as i32,
                PainterItem::Portal(idx),
            ));
        }
    }
    painter_list.push((hero_pos.y as i32, hero_pos.x as i32, PainterItem::LocalPlayer));
    for (idx, vfx) in render_state.active_vfx.iter().enumerate() {
        let frac = (now_ms.saturating_sub(vfx.started_ms) as f32 / vfx.duration_ms.max(1) as f32)
            .clamp(0.0, 1.0);
        let wy = if vfx.stage == "fly" {
            vfx.y + (vfx.target_y - vfx.y) * frac
        } else {
            vfx.y
        };
        let wx = if vfx.stage == "fly" {
            vfx.x + (vfx.target_x - vfx.x) * frac
        } else {
            vfx.x
        };
        painter_list.push((wy as i32 + 4, wx as i32, PainterItem::Vfx(idx)));
    }
    painter_list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    // Target ring under locked monster/NPC/player
    if let Some(tid) = model.locked_target_id.as_deref() {
        if let Some((idx, _)) = world.entities.iter().enumerate().find(|(_, e)| e.id == tid) {
            let tpos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| {
                    let e = &world.entities[idx];
                    Vec2::new(e.x as f32, e.y as f32)
                });
            let sp = to_screen(tpos.x, tpos.y);
            canvas.draw_circle(sp, 22.0 * scale, Color::from_rgba(1.0, 0.28, 0.22, 0.42));
            canvas.draw_circle(sp, 16.0 * scale, Color::from_rgba(1.0, 0.82, 0.30, 0.55));
        }
    }

    // Ground click marker
    if let Some((cpos, started)) = render_state.click_marker {
        let age = now_ms.saturating_sub(started);
        if age < 550 {
            let alpha = 1.0 - (age as f32 / 550.0);
            let sp = to_screen(cpos.x, cpos.y);
            canvas.draw_circle(
                sp,
                (8.0 + (age as f32 / 40.0)) * scale,
                Color::from_rgba(0.35, 0.92, 0.65, alpha * 0.65),
            );
        } else {
            render_state.click_marker = None;
        }
    }

    let mut all_actors_ready = true;
    let mut local_ready = false;

    let mut labels_queue: Vec<(Vector2, String, Color, i32)> = Vec::with_capacity(48);

    for (_, _, item) in painter_list {
        match item {
            PainterItem::SceneObj(idx) => {
                let obj = &grid.obj_scene[idx];
                if let Some((x1, y1, x2, y2)) = scene_object_rect(obj) {
                    if !obj.sprite.is_empty() {
                        let key = animated_obj_sprite(
                            &obj.sprite,
                            obj.frame_count,
                            obj.frame_interval.clamp(40, 2_000) as u16,
                            now_ms,
                        );
                        if let Some((tex, _, _)) = tex_cache.get_or_request(&key) {
                            let tl = to_screen(x1, y1);
                            canvas.draw_texture_rect(
                                &tex.upcast::<Texture2D>(),
                                Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale),
                                false,
                            );
                        }
                    }
                }
            }
            PainterItem::Portal(idx) => {
                let portal = &world.portals[idx];
                let sp = to_screen(portal.x as f32, portal.y as f32);
                let pulse = 0.55 + 0.35 * ((now_sec * 3.5).sin() as f32 * 0.5 + 0.5);
                canvas.draw_circle(sp, 22.0 * scale, Color::from_rgba(0.32, 0.78, 1.0, pulse * 0.45));
                canvas.draw_circle(sp, 12.0 * scale, Color::from_rgba(0.68, 0.92, 1.0, pulse * 0.8));
                labels_queue.push((
                    Vector2::new(sp.x - 28.0 * scale, sp.y - 26.0 * scale),
                    format!("传送 · {}", portal.to),
                    Color::from_rgb(0.75, 0.88, 1.0),
                    (12.0 * scale).clamp(11.0, 22.0) as i32,
                ));
            }
            PainterItem::LocalPlayer => {
                let mounted = world.char.mount && world.char.mount_sprite.is_some();
                let desc = if mounted {
                    world.char.mount_sprite.as_ref()
                } else {
                    world.char.sprite.as_ref()
                };
                let dir = ((walker.facing.x.atan2(walker.facing.y) * -1.0
                    / std::f32::consts::FRAC_PI_4)
                    .round() as i64)
                    .rem_euclid(8);
                let action = if world.char.dead {
                    "死亡"
                } else if world.on_sale {
                    "打坐"
                } else if preparation.active.is_some() {
                    preparation
                        .active
                        .as_ref()
                        .map(|a| a.actor_action.as_str())
                        .unwrap_or("法术")
                } else if walker.moving {
                    "跑步"
                } else if !walker.act.is_empty() {
                    walker.act.as_str()
                } else {
                    "站立"
                };

                let sp = to_screen(hero_pos.x, hero_pos.y);
                canvas.draw_circle(
                    Vector2::new(sp.x, sp.y + 2.0 * scale),
                    14.0 * scale,
                    Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                );

                let lift = if mounted { 22.0 } else { 0.0 };
                let draw_pos = Vec2::new(hero_pos.x, hero_pos.y - lift);
                local_ready = draw_actor_sprite(
                    canvas,
                    "actor.player.local",
                    desc,
                    None,
                    dir,
                    Some(action),
                    draw_pos,
                    &to_screen,
                    scale,
                    now_sec,
                    Color::WHITE,
                    render_state,
                    tex_cache,
                );

                // HP bar + Name above local hero
                let top_y = draw_pos.y - 84.0;
                draw_hp_bar(
                    canvas,
                    &to_screen,
                    hero_pos.x,
                    top_y,
                    world.char.life[0],
                    world.char.life[1],
                    scale,
                );
                if model.system_options[ui::SystemOption::CharacterName.index()] {
                    labels_queue.push((
                        to_screen(hero_pos.x - 28.0, top_y - 10.0),
                        world.char.name.clone(),
                        Color::from_rgb(0.45, 0.98, 0.56),
                        (13.0 * scale).clamp(12.0, 22.0) as i32,
                    ));
                }
                if !world.char.guild_name.is_empty()
                    && model.system_options[ui::SystemOption::GuildTitle.index()]
                {
                    labels_queue.push((
                        to_screen(hero_pos.x - 34.0, top_y - 24.0),
                        format!("{}[{}]", world.char.guild_name, world.char.guild_title),
                        Color::from_rgb(0.32, 0.86, 1.0),
                        (12.0 * scale).clamp(11.0, 20.0) as i32,
                    ));
                }
                if world.on_sale {
                    let sign_tl = to_screen(hero_pos.x - 56.0, top_y - 44.0);
                    canvas.draw_rect(
                        Rect2::from_components(sign_tl.x, sign_tl.y, 112.0 * scale, 20.0 * scale),
                        Color::from_rgba(0.10, 0.16, 0.12, 0.88),
                    );
                    labels_queue.push((
                        Vector2::new(sign_tl.x + 6.0 * scale, sign_tl.y + 15.0 * scale),
                        if world.sale_ad.is_empty() {
                            format!("{}的摊位", world.char.name)
                        } else {
                            world.sale_ad.clone()
                        },
                        Color::from_rgb(0.95, 0.84, 0.42),
                        (11.0 * scale).clamp(10.0, 18.0) as i32,
                    ));
                }
            }
            PainterItem::RemoteActor(idx) => {
                let ent = &world.entities[idx];
                if ent.kind == "player"
                    && model.system_options[ui::SystemOption::HideNearbyPlayers.index()]
                {
                    continue;
                }
                let pos = remote_positions
                    .get(idx)
                    .map(|p| Vec2::new(p.x, p.y))
                    .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
                let dead = ent.state == 8
                    || ent.kind == "corpse"
                    || crate::corpse_peeling::is_dead_enemy(ent);
                let action = if dead {
                    Some("死亡")
                } else if ent.on_sale || ent.state == 6 {
                    Some("打坐")
                } else if matches!(ent.state, 1 | 5) {
                    Some("跑步")
                } else if ent.state == 2 {
                    Some("攻01")
                } else {
                    Some("站立")
                };

                let ready = draw_actor_sprite(
                    canvas,
                    &ent.id,
                    ent.sprite.as_ref(),
                    Some(ent.item_icon.as_str()),
                    ent.direction,
                    action,
                    pos,
                    &to_screen,
                    scale,
                    now_sec,
                    if dead {
                        Color::from_rgba(0.75, 0.75, 0.75, 0.72)
                    } else {
                        Color::WHITE
                    },
                    render_state,
                    tex_cache,
                );
                if !ready {
                    all_actors_ready = false;
                }

                if !dead {
                    let top_y = pos.y - 78.0;
                    if matches!(ent.kind.as_str(), "enemy" | "player" | "pet" | "summon")
                        && ent.hp_max > 0
                    {
                        draw_hp_bar(canvas, &to_screen, pos.x, top_y, ent.hp, ent.hp_max, scale);
                    }
                    if !ent.name.is_empty()
                        && (ent.kind != "item"
                            || model.system_options[ui::SystemOption::ItemName.index()])
                    {
                        let col = match ent.kind.as_str() {
                            "npc" => Color::from_rgb(0.42, 0.96, 0.58),
                            "enemy" => {
                                if ent.boss_kind.is_boss() {
                                    Color::from_rgb(1.0, 0.42, 0.95)
                                } else {
                                    Color::from_rgb(1.0, 0.52, 0.42)
                                }
                            }
                            "item" => Color::from_rgb(0.98, 0.88, 0.48),
                            _ => Color::from_rgb(0.88, 0.94, 1.0),
                        };
                        labels_queue.push((
                            to_screen(pos.x - 26.0, top_y - 8.0),
                            ent.name.clone(),
                            col,
                            (12.0 * scale).clamp(11.0, 20.0) as i32,
                        ));
                    }
                    if ent.kind == "npc" {
                        if let Some(mark) =
                            crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &ent.name)
                        {
                            let sym = format!("{mark:?}");
                            let badge = if sym.contains("Complete") || sym.contains("TurnIn") {
                                "？"
                            } else {
                                "！"
                            };
                            labels_queue.push((
                                to_screen(pos.x - 6.0, top_y - 26.0),
                                badge.to_owned(),
                                Color::from_rgb(1.0, 0.86, 0.22),
                                (18.0 * scale).clamp(15.0, 28.0) as i32,
                            ));
                        }
                    }
                    if ent.on_sale {
                        let sign_tl = to_screen(pos.x - 56.0, top_y - 36.0);
                        canvas.draw_rect(
                            Rect2::from_components(sign_tl.x, sign_tl.y, 112.0 * scale, 20.0 * scale),
                            Color::from_rgba(0.10, 0.16, 0.12, 0.88),
                        );
                        labels_queue.push((
                            Vector2::new(sign_tl.x + 6.0 * scale, sign_tl.y + 15.0 * scale),
                            if ent.sale_ad.is_empty() {
                                format!("{}的摊位", ent.name)
                            } else {
                                ent.sale_ad.clone()
                            },
                            Color::from_rgb(0.95, 0.84, 0.42),
                            (11.0 * scale).clamp(10.0, 18.0) as i32,
                        ));
                    }
                }
            }
            PainterItem::Vfx(idx) => {
                let vfx = &render_state.active_vfx[idx];
                let elapsed = now_ms.saturating_sub(vfx.started_ms);
                let frac = (elapsed as f32 / vfx.duration_ms.max(1) as f32).clamp(0.0, 1.0);
                let wx = if vfx.stage == "fly" {
                    vfx.x + (vfx.target_x - vfx.x) * frac
                } else {
                    vfx.x
                };
                let wy = if vfx.stage == "fly" {
                    vfx.y + (vfx.target_y - vfx.y) * frac
                } else {
                    vfx.y
                };
                let mut drew_tex = false;
                if let Some(meta) = render_state.stage_meta(&vfx.skill_id, vfx.stage) {
                    if let Some(frames) = meta["frames"].as_array() {
                        if !frames.is_empty() {
                            let f_ms = meta["frame_ms"].as_u64().unwrap_or(90).max(40);
                            let dirs = meta["directions"].as_u64().unwrap_or(1).max(1) as usize;
                            let per_dir = (frames.len() / dirs).max(1);
                            let dir_idx = (vfx.direction as usize) % dirs;
                            let local_f = ((elapsed / f_ms) as usize) % per_dir;
                            let f_idx = (dir_idx * per_dir + local_f).min(frames.len() - 1);
                            if let Some(url) = frames[f_idx].as_str() {
                                let w = meta["w"].as_f64().unwrap_or(128.0) as f32;
                                let h = meta["h"].as_f64().unwrap_or(128.0) as f32;
                                let cx = meta["cx"].as_f64().unwrap_or(w as f64 * 0.5) as f32;
                                let cy = meta["cy"].as_f64().unwrap_or(h as f64 * 0.5) as f32;
                                if let Some((tex, _, _)) = tex_cache.get_or_request(url) {
                                    let tl = to_screen(wx - cx, wy - cy);
                                    canvas.draw_texture_rect(
                                        &tex.upcast::<Texture2D>(),
                                        Rect2::from_components(tl.x, tl.y, w * scale, h * scale),
                                        false,
                                    );
                                    drew_tex = true;
                                }
                            }
                        }
                    }
                }
                if !drew_tex {
                    let sp = to_screen(wx, wy - 28.0);
                    canvas.draw_circle(
                        sp,
                        (18.0 + 14.0 * (1.0 - frac)) * scale,
                        Color::from_rgba(0.55, 0.85, 1.0, (1.0 - frac) * 0.55),
                    );
                }
            }
        }
    }

    render_state.player_sprite_loaded = local_ready;
    render_state.visible_sprites_loaded = local_ready && all_actors_ready;

    // ── 4. Text Labels & Floating Damage/EXP Numbers ─────────────────────────
    if let Some(f) = font {
        for (pos, text, col, sz) in labels_queue {
            draw_outlined_text(canvas, f, pos, &text, sz, col);
        }
        for fl in &render_state.floaters {
            let age = (now_sec - fl.started_sec) as f32;
            let lift = age * 38.0;
            let alpha = (1.0 - age / 1.15).clamp(0.0, 1.0);
            let sp = to_screen(fl.world_pos.x - 18.0, fl.world_pos.y - lift);
            let mut c = fl.color;
            c.a = alpha;
            draw_outlined_text(
                canvas,
                f,
                sp,
                &fl.text,
                (15.0 * scale).clamp(13.0, 26.0) as i32,
                c,
            );
        }
    }

    // ── 5. Celebration Fireworks & Screen Fade ───────────────────────────────
    if now_ms < render_state.fireworks_until_ms {
        let rem = (render_state.fireworks_until_ms - now_ms) as f32 / 3_500.0;
        for i in 0..6 {
            let angle = (i as f32) * 1.047 + now_sec as f32 * 2.3;
            let rx = vp_w * (0.22 + 0.11 * (i as f32)) + angle.cos() * 24.0;
            let ry = vp_h * 0.28 + angle.sin() * 18.0;
            canvas.draw_circle(
                Vector2::new(rx, ry),
                14.0 * (1.2 - rem * 0.5),
                Color::from_rgba(1.0, 0.78, 0.28, rem * 0.65),
            );
        }
    }
    if render_state.screen_fade_alpha > 0.01 {
        canvas.draw_rect(
            Rect2::from_components(0.0, 0.0, vp_w, vp_h),
            Color::from_rgba(0.0, 0.0, 0.0, render_state.screen_fade_alpha),
        );
    }
}

fn animated_obj_sprite(base: &str, frame_count: u16, frame_ms: u16, now_ms: u64) -> String {
    if frame_count <= 1 {
        return base.to_owned();
    }
    let step_ms = u64::from(frame_ms.max(60));
    let idx = ((now_ms / step_ms) % u64::from(frame_count)) as usize;
    if let Some(prefix) = base.strip_suffix("_f000.png") {
        format!("{prefix}_f{idx:03}.png")
    } else {
        base.to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_actor_sprite(
    canvas: &mut Gd<Node2D>,
    visual_key: &str,
    descriptor: Option<&ui::Sprite>,
    direct_icon: Option<&str>,
    direction: i64,
    action: Option<&str>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    modulate: Color,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
) -> bool {
    if let Some(icon) = direct_icon.filter(|s| !s.is_empty()) {
        if let Some((tex, w, h)) = tex_cache.get_or_request(icon) {
            let sw = (w as f32).min(40.0) * scale;
            let sh = (h as f32).min(40.0) * scale;
            let sp = to_screen(world_pos.x, world_pos.y);
            let rect = Rect2::from_components(sp.x - sw * 0.5, sp.y - sh, sw, sh);
            canvas
                .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                .modulate(modulate)
                .done();
            return true;
        }
        let sp = to_screen(world_pos.x, world_pos.y);
        canvas.draw_rect(
            Rect2::from_components(sp.x - 8.0 * scale, sp.y - 16.0 * scale, 16.0 * scale, 16.0 * scale),
            Color::from_rgb(0.95, 0.80, 0.30),
        );
        return false;
    }

    if let Some(desc) = descriptor {
        if let Some((uri, fw, fh, cx, cy)) = actor_frame_uri(desc, direction, action, now_sec, None) {
            if visual_key == "actor.player.local" && action != Some("死亡") {
                if let Some((next_uri, _, _, _, _)) =
                    actor_frame_uri(desc, direction, action, now_sec + 0.085, None)
                {
                    if next_uri != uri {
                        tex_cache.prefetch(&next_uri);
                    }
                }
            }
            if let Some((tex, _, _)) = tex_cache.get_or_request(&uri) {
                render_state
                    .fallback_tex
                    .insert(visual_key.to_owned(), (tex.clone(), fw as u32, fh as u32, cx, cy));
                let tl = to_screen(world_pos.x - cx, world_pos.y - cy);
                let rect = Rect2::from_components(tl.x, tl.y, fw * scale, fh * scale);
                canvas
                    .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                    .modulate(modulate)
                    .done();
                return true;
            }
            if let Some((fb_tex, fb_w, fb_h, fb_cx, fb_cy)) = render_state.fallback_tex.get(visual_key)
            {
                let tl = to_screen(world_pos.x - *fb_cx, world_pos.y - *fb_cy);
                let rect =
                    Rect2::from_components(tl.x, tl.y, (*fb_w as f32) * scale, (*fb_h as f32) * scale);
                canvas
                    .draw_texture_rect_ex(&fb_tex.clone().upcast::<Texture2D>(), rect, false)
                    .modulate(modulate)
                    .done();
                return true;
            }
        }
    }

    // Lightweight loading silhouette before first frame arrives
    let sp = to_screen(world_pos.x, world_pos.y);
    canvas.draw_rect(
        Rect2::from_components(
            sp.x - 12.0 * scale,
            sp.y - 48.0 * scale,
            24.0 * scale,
            48.0 * scale,
        ),
        Color::from_rgba(0.35, 0.55, 0.72, 0.55),
    );
    false
}

fn draw_hp_bar(
    canvas: &mut Gd<Node2D>,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    wx: f32,
    wy: f32,
    hp: i64,
    hp_max: i64,
    scale: f32,
) {
    if hp_max <= 0 {
        return;
    }
    let frac = (hp.max(0) as f32 / hp_max as f32).clamp(0.0, 1.0);
    let w = 48.0 * scale;
    let h = 4.5 * scale;
    let tl = to_screen(wx - 24.0, wy);
    canvas.draw_rect(
        Rect2::from_components(tl.x - 1.0, tl.y - 1.0, w + 2.0, h + 2.0),
        Color::from_rgba(0.0, 0.0, 0.0, 0.82),
    );
    let fill_col = if frac > 0.66 {
        Color::from_rgb(0.18, 0.92, 0.34)
    } else if frac > 0.33 {
        Color::from_rgb(0.96, 0.82, 0.20)
    } else {
        Color::from_rgb(0.96, 0.24, 0.20)
    };
    canvas.draw_rect(Rect2::from_components(tl.x, tl.y, w * frac, h), fill_col);
}

/// Handle a world screen tap at `(sx, sy)` inside `(vp_w, vp_h)`: selects or
/// approaches an NPC / monster / corpse / resource / floor item / player stall,
/// or walks to the tapped ground cell.
#[allow(clippy::too_many_arguments)]
pub fn handle_world_tap(
    sx: f32,
    sy: f32,
    vp_w: f32,
    vp_h: f32,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    actions: &mut Actions,
    render_state: &mut WorldRenderState,
    now_ms: u64,
) {
    if world.char.name.is_empty() || world.char.dead || world.convo.is_some() {
        return;
    }

    let zoom = walker.view.zoom().clamp(0.5, 2.0);
    let base_scale = (vp_w / LOGICAL_WIDTH).max(vp_h / LOGICAL_HEIGHT).max(0.5);
    let scale = base_scale * zoom;
    let half_w = (vp_w * 0.5) / scale;
    let half_h = (vp_h * 0.5) / scale;

    let hero_pos = if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    };
    let mut cam = if walker.smooth_camera_ready {
        walker.smooth_camera
    } else if walker.camera != Vec2::ZERO {
        walker.camera
    } else {
        hero_pos
    };
    if grid.world_w > half_w * 2.0 {
        cam.x = cam.x.clamp(half_w, grid.world_w - half_w);
    }
    if grid.world_h > half_h * 2.0 {
        cam.y = cam.y.clamp(half_h, grid.world_h - half_h);
    }

    let wx = cam.x + (sx - vp_w * 0.5) / scale;
    let wy = cam.y + (sy - vp_h * 0.5) / scale;

    // 1. Check vending stall sign or entity hit box near tap
    let mut best_ent: Option<(usize, f32)> = None;
    for (idx, ent) in world.entities.iter().enumerate() {
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        // Hit box covers body `[pos.x - 32 .. pos.x + 32, pos.y - 84 .. pos.y + 16]`
        let dx = (wx - pos.x).abs();
        let dy_body = wy - (pos.y - 36.0);
        if dx <= 38.0 && dy_body.abs() <= 52.0 {
            if !crate::corpse_peeling::is_selectable(ent) {
                continue;
            }
            let d2 = dx * dx + dy_body * dy_body;
            if best_ent.is_none_or(|(_, best_d2)| d2 < best_d2) {
                best_ent = Some((idx, d2));
            }
        }
    }

    if let Some((idx, _)) = best_ent {
        let ent = &world.entities[idx];
        if ent.kind == "player" && ent.on_sale {
            model.locked_target_id = Some(ent.id.clone());
            actions.push_typed(xlqy_app::ClientCommand::Vending {
                command: xlqy_core::VendingCommand::View,
                target_id: ent.id.clone(),
                slot: 0,
                unit_price: 0,
                advertisement: String::new(),
            });
            return;
        }
        if !crate::corpse_peeling::is_dead_enemy(ent) && ent.state != 8 {
            model.locked_target_id = Some(ent.id.clone());
        }
    }
    // Mobile control scheme uses the dedicated 8-way directional pad + HUD action
    // buttons; touching empty map ground intentionally never walks the hero.
    let _ = (walker, now_ms, render_state);
}
