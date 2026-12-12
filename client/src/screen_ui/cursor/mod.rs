use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace, UiRenderTree};

pub mod selection;
pub mod system_cursor;
#[cfg(test)]
use selection::hover_distance;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceCursorKind {
    Move,
    Pick,
    Talk,
    Attack,
    CheckUp,
    Repair,
}

impl SourceCursorKind {
    fn id(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Pick => "pick",
            Self::Talk => "talk",
            Self::Attack => "attack",
            Self::CheckUp => "check-up",
            Self::Repair => "repair",
        }
    }
}

fn source_cursor_kind(
    over_window: bool,
    target: Option<&crate::ui::Entity>,
    service: Option<crate::ui::ShopItemService>,
) -> SourceCursorKind {
    if let Some(service) = service {
        return match service {
            crate::ui::ShopItemService::Identify => SourceCursorKind::CheckUp,
            crate::ui::ShopItemService::Repair => SourceCursorKind::Repair,
        };
    }
    if over_window {
        return SourceCursorKind::Move;
    }
    let Some(target) = target else {
        return SourceCursorKind::Move;
    };
    if matches!(target.kind.as_str(), "player" | "pet" | "summon") {
        return SourceCursorKind::Move;
    }
    // GameMain.cpp:2249-2252 `NPC_DIE && m_Kind`: only a peelable corpse
    // takes the pick hand. Unpeelable corpses are filtered before this by
    // `KmObj::PtInObj`; the Move fallback keeps a stray one hand-free.
    if crate::corpse_peeling::is_dead_enemy(target) {
        return if crate::corpse_peeling::is_peelable_corpse(target) {
            SourceCursorKind::Pick
        } else {
            SourceCursorKind::Move
        };
    }
    match target.interaction {
        crate::ui::EntityInteraction::Talk => SourceCursorKind::Talk,
        crate::ui::EntityInteraction::Item
        | crate::ui::EntityInteraction::Dig
        | crate::ui::EntityInteraction::Gather => SourceCursorKind::Pick,
        crate::ui::EntityInteraction::PassiveAttack
        | crate::ui::EntityInteraction::ActiveAttack => SourceCursorKind::Attack,
        crate::ui::EntityInteraction::Unspecified => match target.kind.as_str() {
            "item" | "floor_item" | "gather" | "dig" => SourceCursorKind::Pick,
            "enemy" | "npc" => SourceCursorKind::Attack,
            _ => SourceCursorKind::Move,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_source(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &crate::screen_ui::assets::ScreenAssets,
    (world, frames): (&crate::ui::WorldSnapshot, &crate::object_selection::ActorFrames),
    (walker_position, zoom): (bevy::prelude::Vec2, f32),
    now_ms: u64,
    interactive: &[egui::Rect],
    service: Option<crate::ui::ShopItemService>,
    cursor_payload_active: bool,
    trace: &mut UiRenderTree,
) -> bool {
    let Some(pointer) = context.pointer_latest_pos() else {
        return false;
    };
    if !plane.rect.contains(pointer) {
        return false;
    }
    context.set_cursor_icon(egui::CursorIcon::None);
    if cursor_payload_active {
        // The carried item or skill icon is the cursor (cursor::draw).
        return true;
    }

    // The world is picked on the unplaced plane; only the cursor image
    // follows 界面缩放, scaled about the pointer so the hotspot stays put.
    let base = plane.base();
    let (plane_x, plane_y) = base.source_point(pointer);
    let cursor_plane = base.anchored((plane_x, plane_y), (plane_x, plane_y), plane.ui_scale());
    let (source_x, source_y) =
        crate::object_selection::unzoomed_plane_point(zoom, plane_x, plane_y);
    let target = selection::hover_target_for_world(world, frames, walker_position, source_x, source_y);
    let kind = source_cursor_kind(
        interactive.iter().any(|rect| rect.contains(pointer)),
        target,
        service,
    );
    let Some(entry) = assets.cursors["cursors"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|entry| entry["id"].as_str() == Some(kind.id()))
    else {
        return false;
    };
    let step = animation_step(entry, now_ms);
    let frame_index = entry["sequence"]
        .as_array()
        .and_then(|sequence| sequence.get(step))
        .and_then(serde_json::Value::as_u64)
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or(step);
    let Some(frame) = entry["frames"]
        .as_array()
        .and_then(|frames| frames.get(frame_index))
    else {
        return false;
    };
    let Some(uri) = frame["url"].as_str() else {
        return false;
    };
    let width = frame["width"].as_f64().unwrap_or(32.0) as f32;
    let height = frame["height"].as_f64().unwrap_or(32.0) as f32;
    let hotspot_x = frame["hotspot_x"].as_f64().unwrap_or(0.0) as f32;
    let hotspot_y = frame["hotspot_y"].as_f64().unwrap_or(0.0) as f32;
    let source = (plane_x - hotspot_x, plane_y - hotspot_y, width, height);
    let rect = cursor_plane.rect(source.0, source.1, source.2, source.3);
    let state = texture_state(context, uri);
    cursor_area("xlqy.screen.source-cursor")
        .fixed_pos(rect.min)
        .show(context, |ui| {
            egui::Image::from_uri(uri)
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .fit_to_exact_size(rect.size())
                .paint_at(ui, rect);
        });
    let mut cursor_interactive = Vec::new();
    let mut cursor_events = Vec::new();
    let mut frame =
        ScreenFrame::new(cursor_plane, &mut cursor_interactive, &mut cursor_events, trace);
    frame.record(
        "cursor.source",
        "ui.screen-tree",
        UiNodeKind::Image,
        source,
        vec![UiPaintTrace::Image {
            asset_id: kind.id().into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("cursor.source", uri.to_owned(), state);
    // Until the frame is on the GPU nothing marks the pointer, so the OS
    // cursor stays (a slow first download must not leave no cursor at all).
    state == "Loaded"
}

/// The layer every cursor image is painted on: egui's topmost `Debug` order.
/// Remake-only windows (宝石镶嵌, 装备回收, the 欧冶子 views, chat and guild
/// modals) sit in the `Tooltip` order so they stay above the re-raised bag;
/// a cursor in that order too was covered by any of them opened or clicked
/// after it, while the OS cursor was hidden (owner report 0.8.11).
fn cursor_area(id: &'static str) -> egui::Area {
    egui::Area::new(id.into())
        .order(egui::Order::Debug)
        .interactable(false)
}

fn animation_step(entry: &serde_json::Value, now_ms: u64) -> usize {
    let durations = entry["step_durations_ms"].as_array();
    let step_count = entry["sequence"]
        .as_array()
        .map_or_else(|| entry["frames"].as_array().map_or(1, Vec::len), Vec::len)
        .max(1);
    let total = (0..step_count)
        .map(|index| {
            durations
                .and_then(|values| values.get(index))
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(100.0)
                .max(1.0)
        })
        .sum::<f64>();
    let mut phase = now_ms as f64 % total;
    for index in 0..step_count {
        let duration = durations
            .and_then(|values| values.get(index))
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(100.0)
            .max(1.0);
        if phase < duration {
            return index;
        }
        phase -= duration;
    }
    0
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    cursor: &crate::ui::CursorView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_icon(
        context,
        plane,
        &cursor.icon,
        cursor.qty,
        "cursor.carried-item",
        interactive,
        events,
        trace,
    );
}

pub fn draw_skill(
    context: &egui::Context,
    plane: SourcePlane,
    cursor: &crate::ui::SkillCursorView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_icon(
        context,
        plane,
        &cursor.skill_id,
        1,
        "cursor.picked-skill",
        interactive,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_icon(
    context: &egui::Context,
    plane: SourcePlane,
    icon: &str,
    qty: i64,
    semantic_id: &str,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(pointer) = context.pointer_latest_pos() else {
        return;
    };
    // The carried icon is part of the UI: 界面缩放 sizes it about the pointer.
    let base = plane.base();
    let (plane_x, plane_y) = base.source_point(pointer);
    let plane = base.anchored((plane_x, plane_y), (plane_x, plane_y), plane.ui_scale());
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    let source = (plane_x - 17.0, plane_y - 17.0, 34.0, 34.0);
    let rect = plane.rect(source.0, source.1, source.2, source.3);
    let uri = crate::asset_url(icon);
    cursor_area("xlqy.screen.cursor")
        .fixed_pos(rect.min)
        .show(context, |ui| {
            if !icon.is_empty() {
                egui::Image::from_uri(&uri)
                    .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                    .fit_to_exact_size(rect.size())
                    .paint_at(ui, rect);
            }
            if qty > 1 {
                ui.painter().text(
                    rect.right_bottom(),
                    egui::Align2::RIGHT_BOTTOM,
                    qty.to_string(),
                    crate::screen_ui::fonts::source(plane.scale),
                    egui::Color32::WHITE,
                );
            }
        });
    frame.record(
        semantic_id,
        "ui.screen-tree",
        UiNodeKind::Image,
        source,
        vec![UiPaintTrace::Image {
            asset_id: icon.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image(semantic_id, uri.clone(), texture_state(context, &uri));
}

fn texture_state(context: &egui::Context, uri: &str) -> &'static str {
    match context.try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod layer_tests;
