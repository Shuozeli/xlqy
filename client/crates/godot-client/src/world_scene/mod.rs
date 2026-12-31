//! Direct native 2D world renderer (`WorldStage._draw()`) & world touch
//! hit-testing for the Godot 4 client, with 100% visual & behavioral parity
//! with the Web/Bevy (`game_render`) world renderer:
//! - `KmObj::DrawName` nameplates (`[金..土]`, `[可剥取]`, `名[主人]`, `[切磋]/[仇杀]`),
//!   Talk NPC yellow `(255,255,0)`, 5-tier `MonsterGrade` & PK/`AscensionClass` colors,
//!   and `KmMpc::DrawMenpai` cyan `(0,219,255)` guild labels (`帮派名[称号]`).
//! - Exact per-sprite `overlay_frame_top` head anchors, sub-pixel centered text,
//!   and 4-neighbor `(-1,0),(1,0),(0,-1),(0,1)` black pixel outlines (`KmDotFont::DrawFontOutLine`).
//! - Exact `remote_pose` + `OneShotClips` + `PoseClock` + `CorpseFadeTracker` (`尸体=0`)
//!   + `entity_stealth_alpha` + local predicted swings & `效果/受伤` hit splatters.
//! - Exact `KmMapDraw::InsertObj` (`KmQuad::Compare`) isometric painter order
//!   with owner-layered `KmEffect`s (`SkillVisualStateMachine`).
//! - Authentic `KmHurtEffect` bitmap hurt/EXP digits, animated 10-frame NPC task
//!   marks, 15-frame player `cloth_effect` glow auras, `vending-sign_f000.png`
//!   stall banners, and 10s `OverheadChatState` speech bubbles.

mod actor;
mod effect;
mod events;
mod ground;
mod hurt;
mod local_player;
mod order;
mod overlays;
mod remote_actor;
mod scene_object;
mod state;
mod swing;
mod touch;

pub(crate) use effect::{active_vfx_halo_params, draw_queued_effects};
pub use overlays::vending_sign_world_rect;
pub use state::WorldRenderState;
pub use swing::{advance_local_swing, end_swing_for_cast, predict_local_attack};
pub use touch::{publish_combat_object, touch};

use effect::queue_effect;
use glam::Vec2;
use godot::{
    builtin::{Color, Rect2, Vector2},
    classes::{Font, Node2D},
    obj::Gd,
};
use ground::{draw_ground, draw_ground_objects};
use hurt::draw_hurt_digits;
use local_player::draw_local_player;
use order::painter_order;
use overlays::{draw_overlays, QueuedOverlay};
use remote_actor::draw_remote_actor;
use scene_object::{draw_portal, draw_scene_object};
use xlqy_core::RemoteMotionPoint;

use crate::{
    map_view::{self, MapDrawStats, ViewGeometry},
    tex_cache::GodotTextureCache,
    ui,
    world_overlays::{CorpsePresentation, DrawableKind, OrderedItem},
    CastPreparation, MapGrid, Walker,
};

include!(concat!(env!("OUT_DIR"), "/warrior_ultimate_skills.rs"));

pub(crate) const LOGICAL_WIDTH: f32 = 800.0;
pub(crate) const LOGICAL_HEIGHT: f32 = 600.0;
const MARGIN: f32 = 224.0;

pub fn logical_scale(vp_w: f32, vp_h: f32) -> f32 {
    (vp_w / LOGICAL_WIDTH).min(vp_h / LOGICAL_HEIGHT).max(0.01)
}

/// What one frame is drawn from and onto.
struct Frame<'a> {
    canvas: &'a mut Gd<Node2D>,
    vp_w: f32,
    vp_h: f32,
    font: Option<&'a Gd<Font>>,
    world: &'a ui::WorldSnapshot,
    model: &'a ui::UiModel,
    walker: &'a Walker,
    grid: &'a MapGrid,
    remote_positions: &'a [RemoteMotionPoint],
    remote_poses: &'a [(i64, u8, i64)],
    remote_lifts: &'a [i32],
    preparation: &'a CastPreparation,
    render_state: &'a mut WorldRenderState,
    tex_cache: &'a mut GodotTextureCache,
    now_sec: f64,
    now_ms: u64,
    view: ViewGeometry,
    hero_pos: Vec2,
    shown: Shown,
    stats: MapDrawStats,
    /// Of every entity, in the order of `world.entities`.
    remote_corpse_fade: Vec<CorpsePresentation>,
    remote_phase_ms: Vec<u64>,
    /// Names, bars and signs, drawn after everybody.
    overlays: Vec<QueuedOverlay>,
    local_ready: bool,
    all_actors_ready: bool,
}

impl Frame<'_> {
    fn to_screen(&self) -> impl Fn(f32, f32) -> Vector2 {
        let (view, vp_w, vp_h) = (self.view, self.vp_w, self.vp_h);
        move |wx, wy| {
            let p = view.world_to_screen(vp_w, vp_h, Vec2::new(wx, wy));
            Vector2::new(p.x, p.y)
        }
    }
}

/// What the player chose to see above the heads.
#[derive(Clone, Copy)]
struct Shown {
    show_char_name: bool,
    show_char_life: bool,
    show_guild_title: bool,
    show_item_name: bool,
    show_overhead_chat: bool,
    show_life_numbers: bool,
    viewer_find_hide: bool,
}

impl Shown {
    fn new(model: &ui::UiModel, world: &ui::WorldSnapshot, walker: &Walker) -> Self {
        let show_char_name = model.system_options[ui::SystemOption::CharacterName.index()];
        let show_char_life = model.system_options[ui::SystemOption::CharacterLife.index()];
        let show_guild_title = model.system_options[ui::SystemOption::GuildTitle.index()];
        let show_item_name = model.system_options[ui::SystemOption::ItemName.index()];
        let show_overhead_chat = model.system_options[ui::SystemOption::OverheadChat.index()];
        let show_life_numbers = model.assistant.config.show_life;
        let viewer_find_hide =
            walker.control.finding_hidden() || world.control.find_hide_seconds > 0;
        Self {
            show_char_name,
            show_char_life,
            show_guild_title,
            show_item_name,
            show_overhead_chat,
            show_life_numbers,
            viewer_find_hide,
        }
    }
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
    remote_poses: &[(i64, u8, i64)],
    remote_lifts: &[i32],
    preparation: &CastPreparation,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
    now_sec: f64,
    now_ms: u64,
) {
    // Clear previous frame's queued skill VFX before early pregame return.
    render_state.queued_vfx.clear();
    // Pregame dark backdrop — skip heavy world work while on Login/Select/Create!
    canvas.draw_rect(
        Rect2::from_components(0.0, 0.0, vp_w, vp_h),
        Color::from_rgb(0.05, 0.06, 0.08),
    );
    if !in_game || world.char.name.is_empty() {
        render_state.map_tiles_loaded = false;
        render_state.player_sprite_loaded = false;
        render_state.visible_sprites_loaded = false;
        render_state.map_stats = MapDrawStats::default();
        render_state.titles.leave_world();
        render_state.power.leave_world();
        return;
    }

    render_state.ensure_vfx_manifest();
    let hero = &world.char;
    render_state
        .titles
        .begin_frame(&hero.active_title, hero.active_title_tier, now_sec);
    crate::runtime::inbox::v3::with_latest(|live| {
        if let Some(live) = live {
            render_state.power.observe(live, now_sec);
        }
    });

    let hero_pos = map_view::hero_draw_pos(walker, world);
    render_state.hero_motion.observe(walker.moving, hero_pos);
    let view = map_view::view_geometry(
        vp_w,
        vp_h,
        walker.view.zoom(),
        map_view::camera_follow(walker, world),
        grid.world_w,
        grid.world_h,
    );
    let mut frame = Frame {
        canvas,
        vp_w,
        vp_h,
        font,
        world,
        model,
        walker,
        grid,
        remote_positions,
        remote_poses,
        remote_lifts,
        preparation,
        render_state,
        tex_cache,
        now_sec,
        now_ms,
        view,
        hero_pos,
        shown: Shown::new(model, world, walker),
        stats: MapDrawStats::default(),
        remote_corpse_fade: Vec::with_capacity(world.entities.len()),
        remote_phase_ms: Vec::with_capacity(world.entities.len()),
        overlays: Vec::with_capacity(64),
        local_ready: false,
        all_actors_ready: true,
    };
    draw_ground(&mut frame);
    draw_ground_objects(&mut frame);
    let (order, effects) = painter_order(&mut frame);
    for item in order {
        match item {
            OrderedItem::World(DrawableKind::SceneObj(idx)) => draw_scene_object(&mut frame, idx),
            OrderedItem::World(DrawableKind::Portal(idx)) => draw_portal(&mut frame, idx),
            OrderedItem::World(DrawableKind::LocalPlayer) => draw_local_player(&mut frame),
            OrderedItem::World(DrawableKind::RemoteActor(idx)) => {
                draw_remote_actor(&mut frame, idx)
            }
            OrderedItem::Vfx(idx) => queue_effect(&mut frame, &effects[idx]),
        }
    }
    let local_ready = frame.local_ready;
    frame.render_state.player_sprite_loaded = local_ready;
    frame.render_state.visible_sprites_loaded = local_ready && frame.all_actors_ready;
    draw_overlays(&mut frame);
    draw_hurt_digits(&mut frame);
    finish(&mut frame);
}

/// The screen fade, then the 过关特效 fireworks above it.
fn finish(frame: &mut Frame) {
    let font = frame.font;
    let now_sec = frame.now_sec;
    let vp_w = frame.vp_w;
    let vp_h = frame.vp_h;
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    if render_state.screen_fade_alpha > 0.01 {
        canvas.draw_rect(
            Rect2::from_components(0.0, 0.0, vp_w, vp_h),
            Color::from_rgba(0.0, 0.0, 0.0, render_state.screen_fade_alpha),
        );
    }
    crate::fireworks::draw(canvas, font, render_state, (vp_w, vp_h), now_sec);
    render_state.map_stats = std::mem::take(&mut frame.stats);
}

#[cfg(test)]
#[path = "../world_scene_tests.rs"]
mod tests;
