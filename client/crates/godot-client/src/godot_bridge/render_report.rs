//! What is on the screen, for the E2E tests.

use std::sync::atomic::Ordering;

use godot::prelude::*;
use serde_json::{json, Value};

use super::XlqyBridge;
use crate::{
    audio, bridge_queue::SNAPSHOT_REV, corpse_peeling, e2e_rpc, fireworks, frame_cost, map_view,
    runtime::inbox::*, ui, world_overlays,
};

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn update_render_report(&mut self, vp_w: f32, vp_h: f32, win_w: f32, win_h: f32, fps: f64) {
        if !e2e_rpc::is_running() || frame_cost::recording() {
            return;
        }
        let vram_bytes = self.tex_cache.as_ref().map_or(0, |tc| tc.vram_bytes());
        let in_game = self.core.session.in_game_world();
        let world_arc = self.core.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;

        let hero_pos = if self.core.walker.have_pos {
            self.core.walker.pos
        } else {
            glam::Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        // The view the last frame was drawn with (`world_scene::draw_world`).
        let view = map_view::view_geometry(
            vp_w,
            vp_h,
            self.core.walker.view.zoom(),
            map_view::camera_follow(&self.core.walker, world),
            self.core.grid.world_w,
            self.core.grid.world_h,
        );
        let map_view::ViewGeometry {
            zoom,
            scale,
            half_w,
            half_h,
            cam,
        } = view;
        let tc = self.tex_cache.as_ref();
        let (failed_textures, prefetches) = tc.map_or((0, 0), |tc| tc.failure_stats());
        let (loaded, loading, _) = tc.map_or((0, 0, 0), |tc| tc.stats());
        let failed_keys = tc.map_or_else(Vec::new, |tc| tc.failed_keys(12));

        let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);
        let map_identity_ready =
            in_game && !base_map.is_empty() && self.core.grid.loaded_for == base_map;
        let bg_ready = map_identity_ready && self.core.world_render.map_tiles_loaded;
        let player_ready =
            in_game && !world.char.name.is_empty() && self.core.world_render.player_sprite_loaded;

        let bubbles = self.core.model.system_options[ui::SystemOption::OverheadChat.index()];
        let overhead = &self.core.world_render.overhead_chat;
        let now = self.core.elapsed_sec;
        let entities: Vec<Value> = if in_game {
            world
                .entities
                .iter()
                .enumerate()
                .map(|(idx, e)| {
                    let mut proj = e.clone();
                    if let Some(&(dir, app, st)) = self.core.remote_poses.get(idx) {
                        proj.direction = dir;
                        proj.appearance_action = app;
                        proj.state = st;
                    }
                    let act_str = world_overlays::remote_action_select(&proj).unwrap_or("站立");
                    // Where the frame drew it, in canvas pixels (what a tap must hit).
                    let drawn = self
                        .core
                        .remote_positions
                        .get(idx)
                        .map_or(glam::Vec2::new(e.x as f32, e.y as f32), |p| {
                            glam::Vec2::new(p.x, p.y)
                        });
                    let on_screen = view.world_to_screen(vp_w, vp_h, drawn);
                    json!({
                        "id": e.id,
                        "name": e.name,
                        "label": world_overlays::entity_label(&proj),
                        "kind": e.kind,
                        "state": proj.state,
                        "hp": e.hp,
                        "hp_max": e.hp_max,
                        "x": e.x,
                        "y": e.y,
                        "authoritative_world_x": e.x,
                        "authoritative_world_y": e.y,
                        "screen_x": (e.x as f32) - cam.x,
                        "screen_y": (e.y as f32) - cam.y,
                        "view_x": on_screen.x,
                        "view_y": on_screen.y,
                        "action": act_str,
                        "bubble": bubbles
                            .then(|| overhead.active_text(&e.name, now))
                            .flatten(),
                        "on_sale": e.on_sale,
                        "dead": corpse_peeling::is_dead_enemy(e),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        let (low_memory, reclaimed) = tc.map_or((false, 0), |tc| tc.reclaim_stats());
        // Everything the engine holds, not only what the cache counts.
        let engine_texture_bytes = godot::classes::Performance::singleton()
            .get_monitor(godot::classes::performance::Monitor::RENDER_TEXTURE_MEM_USED)
            as u64;

        let report = json!({
            "ready": SNAPSHOT_REV.load(Ordering::Acquire) > 0,
            "frame_rendered": true,
            "engine": "godot-4.7-native",
            "eguiNodeCount": 0,
            "ui_render_tree": { "nodes": [] },
            "ui_trace": { "nodes": [] },
            "viewportWidth": win_w,
            "viewportHeight": win_h,
            "canvasWidth": vp_w,
            "canvasHeight": vp_h,
            "fps": fps,
            "vramBytes": vram_bytes,
            "engineTextureBytes": engine_texture_bytes,
            "lowMemory": low_memory,
            "texturesReclaimed": reclaimed,
            "heldPoses": self.core.world_render.fallback_tex.len(),
            "inGame": in_game,
            "loadedMap": self.core.grid.loaded_for,
            "map_name": world.char.map,
            "map": map_view::map_report(
                &world.char.map,
                bg_ready,
                self.core.world_render.map_stats,
                (loaded, loading, failed_textures),
                &failed_keys,
            ),
            "asset_stream": {
                "failures": failed_textures,
                "prefetches": prefetches,
            },
            "camera": {
                "scale": scale,
                "world_zoom": zoom,
                "phone_world_scale": map_view::PHONE_WORLD_SCALE,
                "x": cam.x,
                "y": cam.y,
                "player_x": hero_pos.x,
                "player_y": hero_pos.y,
                "world_viewport": {
                    "min_x": cam.x - half_w,
                    "max_x": cam.x + half_w,
                    "min_y": cam.y - half_h,
                    "max_y": cam.y + half_h,
                },
            },
            "titles": self.core.world_render.titles.report(self.core.elapsed_sec),
            "power": self.core.world_render.power.report(self.core.elapsed_sec),
            "fireworks": fireworks::report(&self.core.world_render.fireworks, self.core.elapsed_sec),
            "player": {
                "name": world.char.name,
                "sprite_drawn": player_ready,
                "mount_sprite_drawn": world.char.mount && player_ready,
                "predicted": [hero_pos.x, hero_pos.y],
                "motion": {
                    "moving_frames": self.core.world_render.hero_motion.moving_frames,
                    "frozen_frames": self.core.world_render.hero_motion.frozen_frames,
                },
                "moving": self.core.walker.moving,
                "run_active": self.core.walker.run_active,
            },
            "last_action_seq": LAST_ACTION_OUTCOME_SEQ.load(Ordering::Relaxed),
            "cast_preparation": self.core.preparation.active.as_ref().map(|a| json!({
                "cast_id": a.cast_id,
                "skill_id": a.skill_id,
                "skill_name": a.skill_name,
            })),
            "audio": {
                "musicEnabled": self.core.audio_ctrl.music_enabled,
                "soundEnabled": self.core.audio_ctrl.sound_enabled,
                "desiredBgmUri": self.core.audio_ctrl.desired_bgm_uri,
                "bgmPlaying": audio::current_telemetry().bgm_playing,
                "bgmUri": audio::current_telemetry().bgm_uri,
                "activeSfxVoices": audio::current_telemetry().active_sfx_voices,
                "totalSfxPlayed": audio::current_telemetry().total_sfx_played,
            },
            "entities": entities,
        });
        e2e_rpc::set_render_report(report.to_string());
    }
}
