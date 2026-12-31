//! Drawing the world and taps on it.

use std::time::Instant;

use godot::{
    builtin::{GString, VarDictionary},
    classes::{CanvasItem, Font, Node2D},
    obj::Gd,
    prelude::*,
};

use super::XlqyBridge;
use crate::{
    frame_cost, monotonic_elapsed, movement_sync, power_view, title_view, ui, v3_pages,
    world_click, world_scene,
};

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn draw_world(
        &mut self,
        mut canvas: Gd<Node2D>,
        vp_w: f32,
        vp_h: f32,
        font: Option<Gd<Font>>,
    ) {
        let in_game = self.core.session.in_game_world();
        let now_ms = (monotonic_elapsed().as_secs_f64() * 1_000.0)
            .round()
            .max(0.0) as u64;
        // Read cached `Arc<WorldSnapshot>` without holding `FBS_WORLD` during rendering!
        let world_arc = self.core.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let Some(tc) = self.tex_cache.as_mut() else {
            return;
        };
        let drawing = Instant::now();
        world_scene::draw_world(
            &mut canvas,
            vp_w,
            vp_h,
            font.as_ref(),
            in_game,
            world,
            &self.core.model,
            &self.core.walker,
            &self.core.grid,
            &self.core.remote_positions,
            &self.core.remote_poses,
            &self.core.remote_lifts,
            &self.core.preparation,
            &mut self.core.world_render,
            tc,
            self.core.elapsed_sec,
            now_ms,
        );
        frame_cost::record("draw", drawing.elapsed().as_micros() as u32);
    }

    /// Active 3.0.8 skill-VFX halo removal parameters `(alpha_cut, alpha_gamma)`
    /// shared with `VfxHalo.gd` / `vfx_halo.gdshader`.
    #[func]
    pub fn vfx_halo_params(&self) -> Vector2 {
        let p = world_scene::active_vfx_halo_params().sanitized();
        Vector2::new(p.alpha_cut, p.alpha_gamma)
    }

    /// Skill VFX queued during `draw_world`, rendered onto `WorldStage._vfx`
    /// (which binds `VfxHalo.material()`).
    #[func]
    pub fn draw_world_vfx(&self, mut canvas: Gd<CanvasItem>) {
        world_scene::draw_queued_effects(&mut canvas, &self.core.world_render);
    }

    /// The lettering of the titles in the frame `draw_world` has just drawn.
    #[func]
    pub fn draw_world_titles(&mut self, canvas: Gd<CanvasItem>) {
        let now = self.core.elapsed_sec;
        self.core
            .world_render
            .titles
            .draw_letters(canvas.get_canvas_item(), now);
    }

    /// The ring and the burst in the preview of 称号殿.
    #[func]
    pub fn draw_title_light(
        &self,
        canvas: Gd<CanvasItem>,
        title: GString,
        tier: i32,
        size: Vector2,
    ) {
        let title = title.to_string();
        let shown = (title.as_str(), tier.clamp(0, 4) as u8);
        let titles = &self.core.world_render.titles;
        titles.draw_preview_light(canvas.get_canvas_item(), shown, size, self.core.elapsed_sec);
    }

    /// What moves on the ring of 万兽仙坛 in this frame (`v3_pages/wheel.rs`).
    #[func]
    pub fn gacha_frame(&self) -> VarDictionary {
        let frame = self
            .core
            .mobile_runtime
            .v3_pages
            .wheel_frame(self.core.elapsed_sec);
        let colors = |of: fn(&v3_pages::wheel::SlotFrame) -> v3_pages::wheel::Rgba| {
            frame
                .slots
                .iter()
                .map(|slot| title_view::color(of(slot)))
                .collect::<PackedColorArray>()
        };
        let numbers = |of: fn(&v3_pages::wheel::SlotFrame) -> f32| {
            frame.slots.iter().map(of).collect::<PackedFloat32Array>()
        };
        let mut d = VarDictionary::new();
        let _ = d.insert("phase", frame.phase);
        let _ = d.insert("cursor", frame.cursor as i64);
        let _ = d.insert("locked", frame.locked);
        let _ = d.insert("pop", frame.pop);
        let _ = d.insert("open", i64::from(frame.open));
        let _ = d.insert("shake", Vector2::new(frame.shake[0], frame.shake[1]));
        let _ = d.insert("now", self.core.elapsed_sec);
        let _ = d.insert("fills", &colors(|slot| slot.fill));
        let _ = d.insert("edges", &colors(|slot| slot.edge));
        let _ = d.insert("halos", &colors(|slot| slot.halo.unwrap_or_default()));
        let _ = d.insert("widths", &numbers(|slot| slot.width));
        let _ = d.insert("grows", &numbers(|slot| slot.grows));
        d
    }

    /// The sparks and waves of the ring around (0, 0) of `canvas`.
    #[func]
    pub fn draw_gacha_sparks(&self, canvas: Gd<CanvasItem>) {
        title_view::draw_sparks(
            canvas.get_canvas_item(),
            &self.core.mobile_runtime.v3_pages.wheel_sparks(),
        );
    }

    #[func]
    pub fn power_change_shown(&self) -> bool {
        self.core.world_render.power.is_shown(self.core.elapsed_sec)
    }

    /// The combat power has changed; `beside` is where the HUD shows it.
    #[func]
    pub fn draw_power_change(
        &mut self,
        canvas: Gd<CanvasItem>,
        font: Gd<Font>,
        size: Vector2,
        beside: Vector2,
    ) {
        let place = power_view::Place { size, beside };
        let now = self.core.elapsed_sec;
        self.core
            .world_render
            .power
            .draw(canvas.get_canvas_item(), &font, &place, now);
    }

    #[func]
    pub fn draw_title_letters(
        &mut self,
        canvas: Gd<CanvasItem>,
        title: GString,
        tier: i32,
        size: Vector2,
    ) {
        let title = title.to_string();
        let shown = (title.as_str(), tier.clamp(0, 4) as u8);
        let now = self.core.elapsed_sec;
        self.core.world_render.titles.draw_preview_letters(
            canvas.get_canvas_item(),
            shown,
            size,
            now,
        );
    }

    #[func]
    pub fn world_tap(&mut self, sx: f32, sy: f32, vp_w: f32, vp_h: f32) {
        self.core.touch_world(None, (sx, sy), (vp_w, vp_h));
    }

    /// The key `kind` was held and then pointed at a place in the world.
    #[func]
    pub fn world_aim(&mut self, kind: GString, slot: i32, sx: f32, sy: f32, vp_w: f32, vp_h: f32) {
        if let Some(aim) = world_click::Aim::parse(&kind.to_string(), slot) {
            self.core.touch_world(Some(aim), (sx, sy), (vp_w, vp_h));
        }
    }

    #[func]
    pub fn set_world_zoom(&mut self, zoom: f32) {
        let clamped = zoom.clamp(0.5, 2.0);
        self.core.pinch_zoom = Some(clamped);
        self.core.walker.view = movement_sync::WorldView::with_zoom(clamped);
        self.core.ui_rev = self.core.ui_rev.wrapping_add(1);
    }

    #[func]
    pub fn get_world_zoom(&self) -> f32 {
        self.core.walker.view.zoom().clamp(0.5, 2.0)
    }
}
