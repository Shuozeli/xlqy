use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::equipment_inlay::{EquipmentInlayRowView, EquipmentInlayUiEvent, EquipmentInlayView};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::UiEvent;

/// The panel's semantic trace id; its controls are `inlay.*`.
pub const WINDOW: &str = "equipment-inlay";
/// The sheet in the 800x600 source plane, above 生活技能 and the bag.
pub(super) const SHEET: SourceRect = (130.0, 40.0, 540.0, 456.0);
const PAD: f32 = 16.0;
const ROW_H: f32 = 30.0;
/// The list between the item / message cards and the 关闭 footer.
const LIST: SourceRect = (SHEET.0 + PAD, SHEET.1 + 118.0, SHEET.2 - PAD * 2.0, SHEET.3 - 170.0);
const CLOSE: SourceRect = (SHEET.0 + SHEET.2 - PAD - 96.0, SHEET.1 + SHEET.3 - 38.0, 96.0, 26.0);

fn tier_labels() -> [(u8, &'static str); 5] {
    [
        (1, xlqy_core::tr!("T1 基础（生命 / 体力 / 法力）")),
        (2, xlqy_core::tr!("T2 四维（力 / 敏 / 体 / 精）")),
        (3, xlqy_core::tr!("T3 元素防御（火 / 电 / 冰防）")),
        (4, xlqy_core::tr!("T4 回复（生命 / 体力 / 法力）")),
        (5, xlqy_core::tr!("T5 极品（摄取 / 元素攻击）")),
    ]
}

/// The 宝石镶嵌 sheet in the 活动中心 glass style (`screen_ui::glass`). Its
/// header × and the 关闭 capsule close it from fixed places, and the list
/// scrolls inside a fixed rectangle of the source plane, so every control
/// stays on screen in any viewport.
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: &EquipmentInlayView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new(egui::Id::new("equipment-inlay-window"))
        // Above the Foreground bag and 生活技能 window (the window stack
        // re-raises them every frame), like the 欧冶子 windows.
        .order(egui::Order::Tooltip)
        .fixed_pos(sheet.min)
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, view, sheet);
        });
}

fn close() -> UiEvent {
    UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close)
}

fn gem_glyph(painter: &egui::Painter, center: egui::Pos2, r: f32, ink: egui::Color32) {
    theme::paint_shortcut_icon(painter, ActivityShortcut::Main, center, r, ink);
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentInlayView, sheet: egui::Rect) {
    let (wx, wy, ww, wh) = SHEET;
    frame.claim_surface(ui, WINDOW, sheet);
    frame.record(WINDOW, "ui.screen-tree", UiNodeKind::Window, SHEET, Vec::new(), Some("screen_input_capture"));
    glass::paint_sheet(ui, frame, SHEET);
    let header = glass::Header {
        parent: WINDOW,
        window: SHEET,
        icon: Some(gem_glyph),
        title: &view.title,
        subtitle: (xlqy_core::tr!("消耗宝石为装备逐层叠加属性"), theme::LABEL_2),
        close_id: "inlay.title-close",
        close: close(),
        guide: Some(xlqy_core::guide_links::GuideTopic::Gems),
    };
    glass::header(ui, frame, header);

    let s = frame.plane.scale;
    let item = (wx + PAD, wy + 50.0, ww - PAD * 2.0, 30.0);
    fx::paint_ios_card(ui.painter(), frame.rect(item.0, item.1, item.2, item.3), 9.0 * s, false);
    let item_text = (item.0 + 12.0, item.1, item.2 - 24.0, item.3);
    glass::text(ui, frame, item_text, (&view.item_line, 11.0, theme::IOS_ORANGE), Align2::LEFT_CENTER);
    let paint = vec![glass::text_trace(&view.item_line, "inlay.item", 11.0, theme::IOS_ORANGE)];
    frame.record("inlay.item", WINDOW, UiNodeKind::Text, item, paint, None);
    message(ui, frame, view, (wx + PAD, wy + 86.0, ww - PAD * 2.0, 24.0));

    let list = frame.rect(LIST.0, LIST.1, LIST.2, LIST.3);
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        egui::ScrollArea::vertical()
            .id_salt("inlay-list")
            .max_height(list.height())
            .auto_shrink([false, false])
            .show(ui, |ui| rows(ui, frame, view));
    });

    let footer_y = wy + wh - 46.0;
    ui.painter().line_segment(
        [frame.rect(wx + PAD, footer_y, 0.0, 0.0).min, frame.rect(wx + ww - PAD, footer_y, 0.0, 0.0).min],
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    let hint = xlqy_core::tr!("宝石不足或装备不可镶嵌时按钮不可用");
    glass::label(ui, frame, (wx + PAD, CLOSE.1, 300.0, CLOSE.3), hint, 9.0, theme::LABEL_3);
    let place = Place { parent: WINDOW, id: "inlay.close", src: CLOSE };
    glass::capsule_button(ui, frame, place, (xlqy_core::tr!("关闭"), "inlay.action", Capsule::Neutral), true, close());
}

/// The server's answer: the 镶嵌 confirmation in green, a refusal (the
/// reason every 镶嵌 is disabled) in red.
fn message(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentInlayView, src: SourceRect) {
    if view.message.is_empty() {
        return;
    }
    let (fill, ink) = if view.is_error {
        (theme::IOS_RED_SOFT, theme::IOS_RED)
    } else {
        (theme::IOS_GREEN_SOFT, theme::IOS_GREEN)
    };
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter().rect_filled(rect, CornerRadius::same((7.0 * frame.plane.scale) as u8), fill);
    let text = (src.0 + 12.0, src.1, src.2 - 24.0, src.3);
    glass::text(ui, frame, text, (&view.message, 10.0, ink), Align2::LEFT_CENTER);
    let role = if view.is_error { "inlay.message.error" } else { "inlay.message" };
    let paint = vec![glass::text_trace(&view.message, role, 10.0, ink)];
    frame.record("inlay.message", WINDOW, UiNodeKind::Text, src, paint, None);
}

fn rows(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentInlayView) {
    let s = frame.plane.scale;
    ui.spacing_mut().item_spacing.y = 4.0 * s;
    let width = ui.available_width() - 8.0 * s;
    for (tier, heading) in tier_labels() {
        let tier_rows: Vec<_> = view.rows.iter().filter(|row| row.tier == tier).collect();
        if tier_rows.is_empty() {
            continue;
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0 * s), egui::Sense::hover());
        let heading_src = frame.plane.source_rect(rect);
        glass::text(ui, frame, heading_src, (heading, 9.5, theme::LABEL_2), Align2::LEFT_CENTER);
        for row in tier_rows {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H * s), egui::Sense::hover());
            row_card(ui, frame, row, rect);
        }
    }
}

/// One attribute: its stacked layers, the next bonus, the gems it needs and
/// its 镶嵌 button, labelled with the reason when it is disabled.
fn row_card(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, row: &EquipmentInlayRowView, rect: egui::Rect) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), rect, 7.0 * s, false);
    let (x, y, w, h) = frame.plane.source_rect(rect);
    let layer = if row.stacks > 0 {
        (xlqy_core::tr!("+{}（{}层）", row.total_bonus, row.stacks), theme::IOS_BLUE)
    } else {
        (xlqy_core::tr!("0层").to_owned(), theme::LABEL_3)
    };
    let enough = row.gems_available >= row.next_cost;
    let gem_ink = if enough { theme::IOS_GREEN } else { theme::IOS_RED };
    let gems = format!("{} {}/{}", row.gem, row.gems_available, row.next_cost);
    let next = xlqy_core::tr!("下次 +{}", row.next_bonus);
    let left = Align2::LEFT_CENTER;
    glass::text(ui, frame, (x + 10.0, y, 96.0, h), (&row.stat_label, 10.5, theme::LABEL), left);
    glass::text(ui, frame, (x + 108.0, y, 110.0, h), (&layer.0, 10.0, layer.1), left);
    glass::text(ui, frame, (x + 220.0, y, 80.0, h), (&next, 10.0, theme::LABEL_2), left);
    glass::text(ui, frame, (x + 302.0, y, w - 380.0, h), (&gems, 10.0, gem_ink), left);
    let label = if row.can_inlay {
        xlqy_core::tr!("镶嵌")
    } else if enough {
        xlqy_core::tr!("不可镶嵌")
    } else {
        xlqy_core::tr!("宝石不足")
    };
    let button: SourceRect = (x + w - 74.0, y + 4.0, 66.0, h - 8.0);
    let screen = frame.rect(button.0, button.1, button.2, button.3);
    if ui.clip_rect().contains_rect(screen) {
        // Only rows scrolled fully into view are clickable, traced controls.
        let id = format!("inlay.row.{}", row.stat.wire());
        let place = Place { parent: WINDOW, id: &id, src: button };
        let event = UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Inlay(row.stat));
        glass::capsule_button(ui, frame, place, (label, "inlay.action", Capsule::Primary), row.can_inlay, event);
    } else {
        let (fill, ink) = if row.can_inlay {
            (theme::CTA_BG, theme::CTA_TEXT)
        } else {
            (theme::WELL_BG, theme::LABEL_3)
        };
        glass::paint_capsule(ui.painter(), screen, screen.height() * 0.5, fill);
        glass::text(ui, frame, button, (label, 10.0, ink), Align2::CENTER_CENTER);
    }
}
