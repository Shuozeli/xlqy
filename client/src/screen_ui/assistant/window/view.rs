use crate::screen_ui::{guide_link, loading_ring};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui::{self, Color32, CornerRadius, Stroke, StrokeKind};
use xlqy_core::{
    assistant::window::WindowEvent, AssistantTab, AssistantView, UiEvent, WindowId, WorldSnapshot,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

fn glass_visuals(scale: f32) -> egui::Visuals {
    let mut visuals =
        crate::screen_ui::local_images::without_spinners(egui::Visuals::dark());
    let r = CornerRadius::same((5.0 * scale).round().clamp(3.0, 10.0) as u8);
    visuals.override_text_color = Some(theme::LABEL);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = theme::SHEET_BG;
    visuals.window_stroke = Stroke::new(1.0, theme::GLASS_EDGE);
    visuals.window_corner_radius = CornerRadius::same((10.0 * scale).round().clamp(6.0, 16.0) as u8);
    visuals.extreme_bg_color = theme::WELL_BG;
    visuals.faint_bg_color = theme::CARD_BG;
    visuals.selection.bg_fill = theme::IOS_BLUE_SOFT;
    visuals.selection.stroke = Stroke::new(1.0, theme::IOS_BLUE);

    visuals.widgets.noninteractive.bg_fill = theme::CARD_BG;
    visuals.widgets.noninteractive.weak_bg_fill = theme::CARD_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(0.8, theme::CARD_EDGE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme::LABEL_2);
    visuals.widgets.noninteractive.corner_radius = r;

    visuals.widgets.inactive.bg_fill = theme::PILL_NEUTRAL;
    visuals.widgets.inactive.weak_bg_fill = theme::PILL_NEUTRAL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.9, theme::GLASS_EDGE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme::LABEL);
    visuals.widgets.inactive.corner_radius = r;

    visuals.widgets.hovered.bg_fill = theme::HUD_GLASS_HOVER;
    visuals.widgets.hovered.weak_bg_fill = theme::HUD_GLASS_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme::GLASS_SPECULAR);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = r;

    visuals.widgets.active.bg_fill = theme::THUMB_BG;
    visuals.widgets.active.weak_bg_fill = theme::THUMB_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, theme::GLASS_SPECULAR);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = r;

    visuals.widgets.open.bg_fill = theme::HUD_GLASS_ACTIVE;
    visuals.widgets.open.weak_bg_fill = theme::HUD_GLASS_ACTIVE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, theme::GLASS_SPECULAR);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = r;
    visuals
}

pub(crate) fn draw(
    context: &egui::Context,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    data: &AssistantView,
    server: &crate::assistant::AssistantServerStatus,
) {
    let [x, y] = data.window.position.map(|v| v as f32);
    let s = frame.plane.scale;
    let outer = frame.rect(x - 3.0, y - 21.0, 441.0, 390.0);
    let client = frame.rect(x, y, 435.0, 366.0);
    frame.record(
        "window.Assistant",
        "ui.screen-tree",
        UiNodeKind::Window,
        (x - 3.0, y - 21.0, 441.0, 390.0),
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(
        "window.Assistant",
        None,
        Some((x - 3.0, y - 21.0, 441.0, 390.0)),
    );
    frame.record(
        "assistant.client",
        "window.Assistant",
        UiNodeKind::Window,
        (x, y, 435.0, 366.0),
        Vec::new(),
        None,
    );
    egui::Area::new("xlqy.screen.assistant".into())
        .order(egui::Order::Foreground)
        // ScrollArea resolves wheel input through the containing Area's
        // layer hit-test. A click-through Area allowed explicit buttons but
        // discarded list wheel input. Position/drag still belongs to UiModel.
        .interactable(true)
        .movable(false)
        .fixed_pos(outer.min)
        .show(context, |ui| {
            ui.set_min_size(outer.size());
            ui.set_clip_rect(frame.plane.rect);
            ui.style_mut().visuals = glass_visuals(s);
            for font in ui.style_mut().text_styles.values_mut() {
                font.size = 11.5 * s;
            }
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0) * s;
            ui.spacing_mut().button_padding = egui::vec2(3.0, 1.5) * s;
            frame.claim_surface(ui, "window.Assistant", outer);

            // VisionOS Dark Glass Lite outer sheet (matches 活动中心)
            let sheet_radius = 12.0 * s;
            fx::paint_drop_shadow(ui.painter(), outer, sheet_radius, 6.0 * s);
            fx::paint_glass_surface(
                ui.painter(),
                outer,
                sheet_radius,
                theme::SHEET_BG,
                theme::GLASS_EDGE,
                theme::GLASS_SPECULAR,
                1.0,
            );

            title(ui, frame, data, server);

            // Segmented VisionOS glass tab rail
            let rail = frame.rect(x + 3.0, y + 1.0, 426.0, 22.0);
            ui.painter()
                .rect_filled(rail, 7.0 * s, theme::WELL_BG);
            ui.painter().rect_stroke(
                rail,
                7.0 * s,
                Stroke::new(0.8, theme::CARD_EDGE),
                StrokeKind::Inside,
            );
            for (index, (tab, label)) in data.tabs.iter().enumerate() {
                let r = frame.rect(x + 4.0 + index as f32 * 53.0, y + 2.0, 53.0, 20.0);
                let selected = *tab == data.selected_tab;
                let response = ui.interact(
                    r,
                    egui::Id::new(("assistant.glass.tab", index)),
                    egui::Sense::click(),
                );
                if selected {
                    fx::paint_glass_surface(
                        ui.painter(),
                        r.shrink(1.0 * s),
                        5.5 * s,
                        theme::THUMB_BG,
                        theme::GLASS_SPECULAR,
                        theme::CARD_SPECULAR,
                        0.9,
                    );
                } else if response.hovered() {
                    ui.painter()
                        .rect_filled(r.shrink(1.0 * s), 5.5 * s, theme::HUD_GLASS_HOVER);
                }
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    *label,
                    crate::screen_ui::fonts::modern((10.5 * s).max(9.0)),
                    if selected {
                        Color32::WHITE
                    } else if response.hovered() {
                        theme::LABEL
                    } else {
                        theme::LABEL_2
                    },
                );
                super::super::view::record_control(
                    frame,
                    &format!("assistant.tab.{}", tab.title()),
                    response.rect,
                    true,
                );
                if response.clicked() {
                    frame.events.push(UiEvent::AssistantTab(*tab));
                }
            }

            let page = frame.rect(x + 4.0, y + 24.0, 427.0, 301.0);
            ui.painter().rect_filled(page, 9.0 * s, theme::WELL_BG);
            ui.painter().rect_stroke(
                page,
                9.0 * s,
                Stroke::new(0.8, theme::CARD_EDGE),
                StrokeKind::Inside,
            );
            frame.record(
                "assistant.page",
                "window.Assistant",
                UiNodeKind::Window,
                (x + 4.0, y + 24.0, 427.0, 301.0),
                Vec::new(),
                None,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
                ui.set_clip_rect(page);
                ui.set_min_size(page.size());
                super::super::view::draw_body(ui, frame, world, data, server);
            });
            // These pages hold no settings; they stay as they are.
            let settings = !matches!(
                data.selected_tab,
                AssistantTab::Items | AssistantTab::Tasks | AssistantTab::Statistics
            );
            if let Some(note) = server.notes.veil().filter(|_| settings) {
                loading_ring::veil(ui, page, 9.0 * s, note.text, 12.0 * s);
                record_wait(frame, "assistant.veil", page, note.text);
            }
            super::controls::footer(ui, frame, client.min, server);
        });
}

fn record_wait(frame: &mut ScreenFrame<'_>, id: &str, rect: egui::Rect, text: &str) {
    let place = frame.plane.source_rect(rect);
    let paint = UiPaintTrace::Text {
        role: id.into(),
        value: text.into(),
        color: "#f3ead6".into(),
        font_size_centi: 1050,
    };
    frame.record(id, "window.Assistant", UiNodeKind::Text, place, vec![paint], None);
}

/// Right in the title bar, where it covers nothing: why an answer takes so
/// long, or what the server refused.
fn wait_line(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rect: egui::Rect,
    server: &crate::assistant::AssistantServerStatus,
) {
    let size = 10.0 * frame.plane.scale;
    if let Some(note) = server.notes.line() {
        loading_ring::notice(ui, rect, egui::Align::Max, note.text, size);
        record_wait(frame, "assistant.wait", rect, note.text);
    } else if let Some(reason) = server.control_error() {
        let reason = xlqy_core::action_feedback::rejection_message(reason);
        ui.painter().with_clip_rect(rect).text(
            rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            &reason,
            crate::screen_ui::fonts::modern(size.max(9.0)),
            theme::IOS_RED,
        );
        record_wait(frame, "assistant.refusal", rect, &reason);
    }
}

fn title(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &AssistantView,
    server: &crate::assistant::AssistantServerStatus,
) {
    let [x, y] = data.window.position.map(|v| v as f32);
    let s = frame.plane.scale;
    let title = frame.rect(x, y - 18.0, 435.0, 18.0);
    // Frosted subtle header wash + emerald pip + hairline divider
    ui.painter().circle_filled(
        egui::pos2(title.left() + 8.0 * s, title.center().y),
        3.2 * s,
        theme::IOS_GREEN,
    );
    ui.painter().text(
        egui::pos2(title.left() + 16.0 * s, title.center().y),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("仙侣助手"),
        crate::screen_ui::fonts::modern((11.2 * s).max(10.0)),
        theme::LABEL,
    );
    ui.painter().line_segment(
        [
            egui::pos2(title.left() + 2.0 * s, title.bottom()),
            egui::pos2(title.right() - 2.0 * s, title.bottom()),
        ],
        Stroke::new(0.8, theme::SEPARATOR),
    );
    let drag = frame.rect(x, y - 18.0, 415.0, 18.0);
    let response = ui.interact(drag, egui::Id::new("assistant.title"), egui::Sense::drag());
    frame.interactive_rects.push(drag);
    frame.record(
        "assistant.title",
        "window.Assistant",
        UiNodeKind::Button,
        (x, y - 18.0, 415.0, 18.0),
        vec![UiPaintTrace::Text {
            role: "assistant.title".into(),
            value: xlqy_core::tr!("仙侣助手").into(),
            color: "#ffffff".into(),
            font_size_centi: 1200,
        }],
        Some("typed_drag_event"),
    );
    if response.dragged() {
        // In plane pixels: the window is placed about its own centre, so a
        // plane-pixel move keeps it under the pointer at every 界面缩放 step.
        let delta = response.drag_delta() / frame.plane.base().scale;
        frame
            .events
            .push(UiEvent::AssistantWindow(WindowEvent::MoveTo {
                x: (x + delta.x).round() as i32,
                y: (y + delta.y).round() as i32,
            }));
    }
    // After the bar, so that a press here does not begin a move.
    let title_src = (x + 16.0, y - 18.0, 399.0, 18.0);
    let topic = xlqy_core::guide_links::GuideTopic::Assistant;
    guide_link::after_title(ui, frame, "window.Assistant", topic, title_src, (xlqy_core::tr!("仙侣助手"), 11.2));
    wait_line(ui, frame, frame.rect(x + 150.0, y - 18.0, 262.0, 18.0), server);
    let close = super::controls::button(
        ui,
        frame,
        "assistant.title.close",
        frame.rect(x + 418.0, y - 16.0, 15.0, 14.0),
        "",
        true,
        UiEvent::CloseWindow(WindowId::Assistant),
    );
    // Native tool-window decoration must not depend on the game's glyph atlas
    // (which has no multiplication-sign glyph and rendered this button as '?').
    super::controls::close_icon(ui.painter(), close.rect, s);
}
