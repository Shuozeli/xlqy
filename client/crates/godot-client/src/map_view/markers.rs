//! The locked-target ground ring and portal labels, as on desktop
//! (`game_render::vfx::click_marker`, `game_render::actors` portal labels).

use glam::Vec2;
use godot::builtin::{Color, Rect2, Vector2};
use godot::classes::{Font, Node2D, Texture2D};
use godot::obj::Gd;
use xlqy_core::RemoteMotionPoint;

use crate::tex_cache::GodotTextureCache;
use crate::ui;
use crate::world_scene::WorldRenderState;

/// `\Face\目标选定1.Img` export (`assets/ui/click-marker`).
const RING_FRAMES: u64 = 9;
const RING_FRAME_MS: u64 = 80;
const RING_SIZE: Vec2 = Vec2::new(300.0, 300.0);
const RING_CENTER: Vec2 = Vec2::new(149.0, 178.0);

fn ring_frame_path(frame: u64) -> String {
    format!("assets/ui/click-marker/target-select_f{frame:03}.png")
}

/// Ground position of the locked target when it is present and alive on the
/// current map (`GameMain.cpp:78-256`); `None` for corpses and stealthed targets.
pub(super) fn locked_target_ground_position(
    world: &ui::WorldSnapshot,
    positions: &[RemoteMotionPoint],
    lifts: &[i32],
    locked_target_id: Option<&str>,
) -> Option<Vec2> {
    let target_id = locked_target_id?;
    let index = world
        .entities
        .iter()
        .position(|entity| entity.id == target_id)?;
    let entity = &world.entities[index];
    if entity.state == 8
        || entity.kind == "corpse"
        || xlqy_core::entity_is_stealthed_from_viewer(
            world,
            entity,
            world.control.find_hide_seconds > 0,
        )
    {
        return None;
    }
    let point = positions
        .get(index)
        .map(|p| Vec2::new(p.x, p.y))
        .unwrap_or_else(|| Vec2::new(entity.x as f32, entity.y as f32));
    let lift = lifts.get(index).copied().unwrap_or(0) as f32;
    Some(Vec2::new(point.x, point.y + lift))
}

/// Persistent animated ground ring under the locked target (`GpSpc->m_Npc`),
/// drawn above ground objects and below actors and scene objects.
pub fn draw_target_ring(
    canvas: &mut Gd<Node2D>,
    tex_cache: &mut GodotTextureCache,
    (world, positions, lifts): (&ui::WorldSnapshot, &[RemoteMotionPoint], &[i32]),
    locked_target_id: Option<&str>,
    to_screen: &dyn Fn(f32, f32) -> Vector2,
    scale: f32,
    now_ms: u64,
) {
    let Some(point) = locked_target_ground_position(world, positions, lifts, locked_target_id)
    else {
        return;
    };
    let key = ring_frame_path((now_ms / RING_FRAME_MS) % RING_FRAMES);
    let Some((tex, _, _)) = tex_cache.get_or_request(&key) else {
        // Warm every frame so the loop does not stall on its first pass.
        for frame in 0..RING_FRAMES {
            tex_cache.prefetch(&ring_frame_path(frame));
        }
        return;
    };
    let top_left = to_screen(point.x - RING_CENTER.x, point.y - RING_CENTER.y);
    let rect = Rect2::from_components(
        top_left.x,
        top_left.y,
        RING_SIZE.x * scale,
        RING_SIZE.y * scale,
    );
    canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
}

/// A portal's destination label, centred on the portal and painted in the
/// shared draw order (plain text like the desktop `Text2d`, no disc).
pub fn draw_portal_label(
    canvas: &mut Gd<Node2D>,
    font: &Gd<Font>,
    render_state: &mut WorldRenderState,
    center: Vector2,
    destination: &str,
    font_px: i32,
) {
    let text = xlqy_core::tr!("传送 · {}", destination);
    let size = ((font_px * 5 / 4) & !1).max(14);
    let (width, height, ascent) = render_state.measure_text(font, &text, size);
    canvas
        .draw_string_ex(
            font,
            Vector2::new(center.x - width * 0.5, center.y - height * 0.5 + ascent),
            &text,
        )
        .font_size(size)
        .modulate(Color::from_rgb(0.80, 0.70, 0.95))
        .done();
}
