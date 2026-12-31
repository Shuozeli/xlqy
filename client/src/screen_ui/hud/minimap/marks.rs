//! Dots and marks on the small map.

use super::*;

pub(super) fn source_entity_point_color(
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

pub(super) fn draw_marks(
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
