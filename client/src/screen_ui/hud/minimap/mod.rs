use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{assets, HudFrame};

mod marker;
pub(crate) mod search;

#[cfg(test)]
mod marker_tests;
#[cfg(test)]
mod search_tests;

const Y: f32 = 17.0;

fn is_teammate(world: &crate::ui::WorldSnapshot, entity: &crate::ui::Entity) -> bool {
    entity.kind == "player"
        && world
            .team
            .members
            .iter()
            .any(|member| member.name == entity.name)
}

/// Wire `EntityState::Dead` (source `NPC_DIE`, KmNpc.h:24).
const NPC_DIE_STATE: i64 = 8;

/// SmallMap.cpp:56,64 `DrawPoint(GpSpc, 0)`: frame 0 of 坐标圆点.Img is white.
const SELF_POINT_COLOR: egui::Color32 = egui::Color32::WHITE;

/// A likely-next map's minimap (`warm`) and the frames spent loading it.
static WARM: std::sync::Mutex<Option<(String, u32)>> = std::sync::Mutex::new(None);
/// Give up warming after this many drawn frames (a minimap that never loads).
const WARM_FRAMES: u32 = 600;

/// Decode and upload the minimap `uri` before its map is entered (a portal
/// or teleport destination), so it shows at once on arrival.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn warm(uri: String) {
    *WARM.lock().unwrap_or_else(|p| p.into_inner()) = Some((uri, 0));
}

/// Keep asking egui for the warmed minimap until it is ready.
fn drive_warm(context: &egui::Context) {
    let mut warm = WARM.lock().unwrap_or_else(|p| p.into_inner());
    let Some((uri, frames)) = warm.as_mut() else {
        return;
    };
    let uri = assets::runtime_uri(uri);
    let poll = context.try_load_texture(
        &uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    );
    *frames += 1;
    let done = !matches!(poll, Ok(egui::load::TexturePoll::Pending { .. }));
    if done || *frames >= WARM_FRAMES {
        *warm = None;
    }
}

fn source_entity_point_color(
    world: &crate::ui::WorldSnapshot,
    entity: &crate::ui::Entity,
    state: u8,
) -> Option<egui::Color32> {
    // SmallMap.cpp:134 `DrawPlayerPos`: NPCs in `NPC_DIE` (killed monsters,
    // corpses, opened task chests) draw no minimap point.
    if entity.kind != "player"
        && (crate::corpse_peeling::is_dead_enemy(entity) || entity.state == NPC_DIE_STATE)
    {
        return None;
    }
    let teammate = is_teammate(world, entity);
    // Original `SmallMap.cpp`: whole-map state 2 shows teammates only.
    if state == 2 {
        return teammate.then_some(egui::Color32::from_rgb(255, 0, 255));
    }
    if teammate {
        // Original `SmallMap.cpp`: teammate dot frame 5 (purple).
        return Some(egui::Color32::from_rgb(255, 0, 255));
    }
    // Original KmSmallMap::DrawPlayerPos keys NPC dots by KsNpc::m_Action:
    // ACT_TALK green, ACT_PASS blue, ACT_INIT red.
    match entity.interaction {
        crate::ui::EntityInteraction::Talk => Some(egui::Color32::from_rgb(0, 255, 0)),
        crate::ui::EntityInteraction::PassiveAttack => Some(egui::Color32::from_rgb(0, 0, 255)),
        crate::ui::EntityInteraction::ActiveAttack => Some(egui::Color32::from_rgb(255, 0, 0)),
        _ => match entity.kind.as_str() {
            // Original `SmallMap.cpp:162`: hide non-teammate players with EFFECT_HIDE.
            "player" if !entity.hidden => Some(egui::Color32::from_rgb(255, 255, 0)),
            _ => None,
        },
    }
}

/// SmallMap.cpp:309-343 `DrawName`: the yellow names of `m_TaskNpc`, the
/// current map's NPC-file placements of the running task steps' NPCs and the
/// VIP guides (TaskLog.cpp:395-460), wherever they sit on the minimap, not
/// only NPCs in view. The name's top is 13 px above the point, or 1 px above
/// it when that would cross the minimap top (`Dy > 17 ? Dy : Dy + 12`).
fn draw_task_npc_names(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &crate::ui::WorldSnapshot,
    placements: &[xlqy_core::MapNpcPlacement],
    projection: &super::location::MinimapProjection,
    clip: egui::Rect,
    x_origin: f32,
) {
    use crate::ui::npc_task_marks::NpcTaskMarkKind::{Question, VipQuestion};
    let (width, height) = projection.size;
    for npc in placements {
        let mark = crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &npc.name);
        if !matches!(mark, Some(Question | VipQuestion)) {
            continue;
        }
        let (x, y) = projection.point((npc.x as f32, npc.y as f32));
        if !(x > 0.0 && y > 0.0 && x < width && y < height) {
            continue;
        }
        let top = if y + 4.0 > 17.0 { y - 13.0 } else { y - 1.0 };
        ui.painter().with_clip_rect(clip).text(
            frame.rect(x_origin + x - 1.0, Y + top, 0.0, 0.0).min,
            egui::Align2::LEFT_TOP,
            &npc.name,
            crate::screen_ui::fonts::source(frame.plane.scale),
            egui::Color32::from_rgb(255, 255, 0),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &egui::Ui,
    context: &egui::Context,
    frame: &mut HudFrame<'_>,
    world: &crate::ui::WorldSnapshot,
    grid: &crate::MapGrid,
    location: &super::location::HudLocation,
    show_entities: bool,
    show_coordinates: bool,
    state: u8,
    pan: Option<(i32, i32)>,
    now: f64,
) -> Option<f32> {
    drive_warm(context);
    if grid.img.is_empty() || grid.loaded_for != location.map {
        return None;
    }
    let uri = assets::runtime_uri(&grid.img);
    let Some(size) = context
        .try_load_texture(
            &uri,
            crate::screen_ui::root::sampling::ui_texture_options(),
            egui::load::SizeHint::default(),
        )
        .ok()
        .and_then(|poll| poll.size())
    else {
        context.request_repaint();
        return None;
    };
    crate::game_render::map::change_timeline::mark_minimap(&location.map);
    let Some(projection) = location.minimap_centered(
        (size.x, size.y),
        (grid.world_w, grid.world_h),
        state,
        pan.map(|(x, y)| (x as f32, y as f32)),
    ) else {
        return None;
    };
    let (width, height) = projection.size;
    let x_origin = 800.0 - width;
    let (source_w, source_h) = projection.source_size;
    let (source_x, source_y) = projection.source_origin;
    let uv = egui::Rect::from_min_max(
        egui::pos2(source_x / size.x, source_y / size.y),
        egui::pos2(
            (source_x + source_w) / size.x,
            (source_y + source_h) / size.y,
        ),
    );
    let rect = frame.rect(x_origin, Y, width, height);
    // The source minimap swallows every click inside its frame
    // (GameMain.cpp:595-611); a left click auto-moves to that map point.
    frame.interactive_rects.push(rect);
    let response = ui.interact(
        rect,
        egui::Id::new("hud.minimap.surface"),
        egui::Sense::click_and_drag(),
    );
    // GameMain.cpp:607-613 / SmallMap: a right-drag pans the minimap view.
    if response.dragged_by(egui::PointerButton::Secondary) {
        let delta = response.drag_delta() / frame.plane.scale;
        let center = (
            projection.source_origin.0 + projection.source_size.0 * 0.5
                - delta.x * projection.source_size.0 / projection.size.0,
            projection.source_origin.1 + projection.source_size.1 * 0.5
                - delta.y * projection.source_size.1 / projection.size.1,
        );
        frame.events.push(crate::ui::UiEvent::MinimapPan {
            x: center.0.round() as i32,
            y: center.1.round() as i32,
        });
    }
    if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let local = (
                (pointer.x - rect.min.x) / frame.plane.scale,
                (pointer.y - rect.min.y) / frame.plane.scale,
            );
            let (x, y) = projection.world_point(local);
            if x.is_finite() && y.is_finite() {
                frame.events.push(crate::ui::UiEvent::MinimapWalk {
                    x: x.round() as i32,
                    y: y.round() as i32,
                });
            }
        }
    }
    egui::Image::from_uri(uri.clone())
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .uv(uv)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
    ui.painter().rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(84, 72, 45)),
        egui::StrokeKind::Inside,
    );
    frame.record(
        "hud.minimap",
        "ui.screen-tree",
        UiNodeKind::Image,
        (x_origin, Y, width, height),
        vec![UiPaintTrace::Image {
            asset_id: grid.img.clone(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.minimap", uri, "Loaded");
    frame.observe_image_size("hud.minimap", [size.x as u32, size.y as u32]);

    let (player_x, player_y) = projection.point(location.position);
    let player_center = frame
        .rect(x_origin + player_x - 3.0, Y + player_y - 3.0, 6.0, 6.0)
        .center();
    ui.painter()
        .circle_filled(player_center, 3.0 * frame.plane.scale, SELF_POINT_COLOR);
    frame.record(
        "hud.minimap.player",
        "hud.minimap",
        UiNodeKind::Image,
        (x_origin + player_x - 3.0, Y + player_y - 3.0, 6.0, 6.0),
        Vec::new(),
        None,
    );

    for entity in world
        .entities
        .iter()
        .filter(|entity| show_entities || is_teammate(world, entity))
    {
        let Some(color) = source_entity_point_color(world, entity, state) else {
            continue;
        };
        let (x, y) = projection.point((entity.x as f32, entity.y as f32));
        if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
            continue;
        }
        let source_rect = (x_origin + x - 2.0, Y + y - 2.0, 4.0, 4.0);
        ui.painter().circle_filled(
            frame.rect(source_rect.0, source_rect.1, 4.0, 4.0).center(),
            2.0 * frame.plane.scale,
            color,
        );
        frame.record(
            format!("hud.minimap.entity.{}", entity.id),
            "hud.minimap",
            UiNodeKind::Image,
            source_rect,
            Vec::new(),
            None,
        );
    }
    if state != 2 && show_entities {
        draw_task_npc_names(ui, frame, world, &grid.npc_placements, &projection, rect, x_origin);
    }

    // Original `SmallMap.cpp:79-85` (`DrawDirection`): the isometric corners,
    // 西 top-left, 北 top-right, 南 bottom-left, 东 bottom-right, drawn
    // top-left aligned at (x+1, y+1) / (x+w-12, ...). Colour 0xfff0 (RGB565).
    // The original only draws them in the state 0/1 branch, not panorama 2.
    let font = crate::screen_ui::fonts::source(frame.plane.scale);
    if state != 2 {
        for (label, cx, cy) in [
            (xlqy_core::tr!("西"), x_origin + 1.0, Y + 1.0),
            (xlqy_core::tr!("北"), x_origin + width - 12.0, Y + 1.0),
            (xlqy_core::tr!("南"), x_origin + 1.0, Y + height - 12.0),
            (
                xlqy_core::tr!("东"),
                x_origin + width - 12.0,
                Y + height - 12.0,
            ),
        ] {
            ui.painter().text(
                frame.rect(cx, cy, 0.0, 0.0).min,
                egui::Align2::LEFT_TOP,
                label,
                font.clone(),
                egui::Color32::from_rgb(255, 255, 132),
            );
        }
    }

    // Original `SmallMap.cpp:347-389` (`ShowCursorPositon`/`All`) + the
    // `小地图坐标` option: "[x,y]" in HUD units (world x / 128, y / 64)
    // beside the cursor, at mouse (-12, -14).
    if show_coordinates {
        if let Some(pointer) = response.hover_pos().filter(|p| rect.contains(*p)) {
            let local = (
                (pointer.x - rect.min.x) / frame.plane.scale,
                (pointer.y - rect.min.y) / frame.plane.scale,
            );
            let (wx, wy) = projection.world_point(local);
            if let Some(coords) = cursor_coordinate_label(wx, wy) {
                let mouse_x = (pointer.x - frame.plane.origin.x) / frame.plane.scale;
                let mouse_y = (pointer.y - frame.plane.origin.y) / frame.plane.scale;
                ui.painter().text(
                    frame
                        .rect(mouse_x - 12.0, mouse_y - 14.0, 60.0, 12.0)
                        .left_top(),
                    egui::Align2::LEFT_TOP,
                    coords,
                    font,
                    egui::Color32::WHITE,
                );
            }
        }
    }

    // SmallMap.cpp:58-67: the search point is drawn after the dots.
    if let Some(search) = location.search {
        let marks = marker::search_marks(&projection, state, search);
        let now_ms = (now * 1_000.0).max(0.0) as u64;
        draw_marks(ui, frame, x_origin, marks, now_ms);
    }
    Some(height)
}

/// The source minimap cursor label: C integer division of the world point by
/// the 128 x 64 HUD cell (`PosX * Width / BitmapW / 128`), y clamped at 0.
fn cursor_coordinate_label(world_x: f32, world_y: f32) -> Option<String> {
    if !world_x.is_finite() || !world_y.is_finite() {
        return None;
    }
    let x = (world_x as i64) / 128;
    let y = ((world_y as i64) / 64).max(0);
    Some(format!("[{x},{y}]"))
}

fn draw_marks(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    x_origin: f32,
    marks: marker::SearchMarks,
    now_ms: u64,
) {
    let target = marks.target.map(|anchor| {
        let path = marker::target_frame_path(marker::target_frame(now_ms));
        (
            "hud.minimap.search-target",
            path,
            anchor,
            marker::TARGET_SIZE,
            marker::TARGET_CENTER,
        )
    });
    let direction = marks.direction.map(|anchor| {
        (
            "hud.minimap.search-direction",
            marker::DIRECTION_PATH.to_owned(),
            anchor,
            marker::DIRECTION_SIZE,
            marker::DIRECTION_CENTER,
        )
    });
    // LocationFromCoordinate draws the ring first, then DrawArrow.
    for (id, path, (x, y), size, (center_x, center_y)) in target.into_iter().chain(direction) {
        // KmImgFile::DrawAlpha puts the image centre on the anchor; like the
        // source canvas blit, the ring is not clipped to the minimap.
        let source_rect = (x_origin + x - center_x, Y + y - center_y, size, size);
        let rect = frame.rect(source_rect.0, source_rect.1, size, size);
        egui::Image::from_uri(assets::runtime_uri(&path))
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
        frame.record(
            id,
            "hud.minimap",
            UiNodeKind::Image,
            source_rect,
            vec![UiPaintTrace::Image {
                asset_id: path,
                mode: UiImageMode::Exact,
            }],
            None,
        );
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
