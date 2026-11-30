use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::equipment_recycle::{EquipmentRecycleUiEvent, EquipmentRecycleView};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::ui::UiEvent;

/// The window's semantic trace id; its controls are `recycle.*`.
pub const WINDOW: &str = "equipment-recycle";
/// The sheet in the 800x600 source plane, over the bag that opened it.
pub(super) const SHEET: SourceRect = (120.0, 36.0, 560.0, 460.0);
const PAD: f32 = 16.0;
const LEVEL_STEP: u8 = 5;
const MAX_LEVEL: u8 = 120;

fn classes() -> [(u8, &'static str); 4] {
    [
        (0, xlqy_core::tr!("法器（绿）— 1000仙币 + 1元神 + 0.1%强化宝石")),
        (1, xlqy_core::tr!("宝器（蓝）— 3000仙币 + 5元神 + 0.5%强化宝石 / 0.2%洗练石")),
        (2, xlqy_core::tr!("仙器（紫）— 10000仙币 + 30元神 + 5%强化 / 3%洗练 / 1%宝石 / 1%碎片")),
        (3, xlqy_core::tr!("神器（金）— 50000仙币 + 150元神 + 必得碎片 + 30%洗练 / 15%宝石")),
    ]
}

fn event(event: EquipmentRecycleUiEvent) -> UiEvent {
    UiEvent::EquipmentRecycle(event)
}

/// The 装备回收 sheet (一键回收, 一键分解, 自动回收) in the 活动中心 glass
/// style (`screen_ui::glass`).
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: &EquipmentRecycleView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new(egui::Id::new("equipment-recycle-window"))
        // Above the Foreground bag that opened it (the window stack
        // re-raises the bag every frame), like the 欧冶子 windows.
        .order(egui::Order::Tooltip)
        .fixed_pos(sheet.min)
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, view, sheet);
        });
}

fn recycle_glyph(painter: &egui::Painter, center: egui::Pos2, r: f32, ink: egui::Color32) {
    theme::paint_shortcut_icon(painter, xlqy_core::activity_shortcuts::ActivityShortcut::Welfare, center, r, ink);
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentRecycleView, sheet: egui::Rect) {
    let (wx, wy, ww, wh) = SHEET;
    let (x, w) = (wx + PAD, ww - PAD * 2.0);
    frame.claim_surface(ui, WINDOW, sheet);
    frame.record(WINDOW, "ui.screen-tree", UiNodeKind::Window, SHEET, Vec::new(), Some("screen_input_capture"));
    glass::paint_sheet(ui, frame, SHEET);
    let header = glass::Header {
        parent: WINDOW,
        window: SHEET,
        icon: Some(recycle_glyph),
        title: xlqy_core::tr!("装备回收（凡器以上）"),
        subtitle: (xlqy_core::tr!("一键回收 · 一键分解 · 自动回收"), theme::LABEL_2),
        close_id: "recycle.title-close",
        close: event(EquipmentRecycleUiEvent::Close),
    };
    glass::header(ui, frame, header);
    let protect = xlqy_core::tr!("自动保护：跳过已穿戴、已认主/绑定、有强化/镶嵌/洗练/升阶的装备（未鉴定可直接回收）。");
    glass::paragraph(ui, frame, (x, wy + 50.0, w, 26.0), (protect, 9.0, theme::LABEL_3));

    for (index, (bit, desc)) in classes().into_iter().enumerate() {
        let on = view.class_mask & (1 << bit) != 0;
        let text = xlqy_core::tr!("[{}件] {}", view.counts[usize::from(bit)], desc);
        let id = format!("recycle.class.{bit}");
        let place = Place { parent: WINDOW, id: &id, src: (x, wy + 80.0 + index as f32 * 30.0, w, 26.0) };
        let mask = view.class_mask ^ (1 << bit);
        glass::toggle_row(ui, frame, place, (&text, on, "recycle.class"), event(EquipmentRecycleUiEvent::SetMask(mask)));
    }

    summary(ui, frame, view, (x, wy + 206.0, w, 44.0));
    let decompose = xlqy_core::tr!("分解为材料（凡器～仙器，按原版分解表）：可分解 {} 件", view.decompose_items);
    glass::label(ui, frame, (x, wy + 256.0, w - 140.0, 26.0), &decompose, 10.0, theme::LABEL);
    let place = Place { parent: WINDOW, id: "recycle.decompose", src: (x + w - 130.0, wy + 256.0, 130.0, 26.0) };
    let label = xlqy_core::tr!("一键分解（{}件）", view.decompose_items);
    let decompose = event(EquipmentRecycleUiEvent::Decompose(view.class_mask));
    glass::capsule_button(ui, frame, place, (&label, "recycle.action", Capsule::Neutral), view.can_decompose, decompose);
    auto_recycle(ui, frame, view, wy + 292.0);

    if !view.message.is_empty() {
        let src = (x, wy + 386.0, w, 22.0);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let radius = CornerRadius::same((7.0 * frame.plane.scale) as u8);
        ui.painter().rect_filled(rect, radius, theme::IOS_GREEN_SOFT);
        let text = (src.0 + 12.0, src.1, src.2 - 24.0, src.3);
        glass::text(ui, frame, text, (&view.message, 10.0, theme::IOS_GREEN), Align2::LEFT_CENTER);
    }

    let footer_y = wy + wh - 46.0;
    ui.painter().line_segment(
        [frame.rect(x, footer_y, 0.0, 0.0).min, frame.rect(x + w, footer_y, 0.0, 0.0).min],
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    let button_y = wy + wh - 38.0;
    let place = Place { parent: WINDOW, id: "recycle.recycle", src: (x + w - 252.0, button_y, 148.0, 26.0) };
    let label = xlqy_core::tr!("一键回收（{}件）", view.preview_items);
    let recycle = event(EquipmentRecycleUiEvent::Recycle(view.class_mask));
    glass::capsule_button(ui, frame, place, (&label, "recycle.action", Capsule::Primary), view.can_recycle, recycle);
    let place = Place { parent: WINDOW, id: "recycle.close", src: (x + w - 96.0, button_y, 96.0, 26.0) };
    let close = event(EquipmentRecycleUiEvent::Close);
    glass::capsule_button(ui, frame, place, (xlqy_core::tr!("关闭"), "recycle.action", Capsule::Neutral), true, close);
}

/// 预计回收 and today's material caps.
fn summary(ui: &egui::Ui, frame: &ScreenFrame<'_>, view: &EquipmentRecycleView, src: SourceRect) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, src.3), 9.0 * s, false);
    let preview = xlqy_core::tr!(
        "预计回收：{} 件  |  保底获得：仙币 ×{}、元神 ×{}",
        view.preview_items,
        view.preview_gold,
        view.preview_numen
    );
    glass::label(ui, frame, (src.0 + 12.0, src.1 + 4.0, src.2 - 24.0, 18.0), &preview, 10.5, theme::LABEL);
    let caps = xlqy_core::tr!(
        "今日回收材料上限：强化宝石 {}/{}   洗练石 {}/{}   随机属性宝石 {}/{}",
        view.enhance_today,
        view.enhance_cap,
        view.refine_today,
        view.refine_cap,
        view.inlay_today,
        view.inlay_cap,
    );
    glass::label(ui, frame, (src.0 + 12.0, src.1 + 22.0, src.2 - 24.0, 16.0), &caps, 9.0, theme::LABEL_2);
}

/// 自动回收: the toggle, the 最高等级 stepper, the class chips and the note.
fn auto_recycle(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentRecycleView, y: f32) {
    let (x, w) = (SHEET.0 + PAD, SHEET.2 - PAD * 2.0);
    let auto = view.auto;
    let set = |auto| event(EquipmentRecycleUiEvent::SetAuto(view.class_mask, auto));
    let toggled = xlqy_core::equipment_recycle::AutoRecycleSettings { enabled: !auto.enabled, ..auto };
    let place = Place { parent: WINDOW, id: "recycle.auto.enabled", src: (x, y, w * 0.5 - 4.0, 26.0) };
    glass::toggle_row(ui, frame, place, (xlqy_core::tr!("自动回收"), auto.enabled, "recycle.auto"), set(toggled));

    let level = if auto.max_level == 0 {
        xlqy_core::tr!("最高等级 不限").to_owned()
    } else {
        xlqy_core::tr!("最高等级 {}", auto.max_level)
    };
    let right = x + w * 0.5 + 4.0;
    glass::label(ui, frame, (right + 8.0, y, w * 0.5 - 96.0, 26.0), &level, 10.0, theme::LABEL);
    let steps = [
        ("recycle.auto.level.minus", "-", auto.max_level > 0, auto.max_level.saturating_sub(LEVEL_STEP), x + w - 76.0),
        ("recycle.auto.level.plus", "+", auto.max_level < MAX_LEVEL, (auto.max_level + LEVEL_STEP).min(MAX_LEVEL), x + w - 36.0),
    ];
    for (id, glyph, enabled, max_level, left) in steps {
        let place = Place { parent: WINDOW, id, src: (left, y + 1.0, 36.0, 24.0) };
        let next = set(xlqy_core::equipment_recycle::AutoRecycleSettings { max_level, ..auto });
        glass::capsule_button(ui, frame, place, (glyph, "recycle.auto.level", Capsule::Neutral), enabled, next);
    }

    let chips = [xlqy_core::tr!("凡器"), xlqy_core::tr!("法器"), xlqy_core::tr!("宝器"), xlqy_core::tr!("仙器")];
    let chip_w = (w - 3.0 * 8.0) / 4.0;
    for (bit, label) in chips.into_iter().enumerate() {
        let on = auto.class_mask & (1 << bit) != 0;
        let id = format!("recycle.auto.class.{bit}");
        let place = Place { parent: WINDOW, id: &id, src: (x + bit as f32 * (chip_w + 8.0), y + 32.0, chip_w, 24.0) };
        let style = if on { Capsule::Primary } else { Capsule::Neutral };
        let next = set(xlqy_core::equipment_recycle::AutoRecycleSettings { class_mask: auto.class_mask ^ (1 << bit), ..auto });
        glass::capsule_button(ui, frame, place, (label, "recycle.auto.class", style), true, next);
    }
    let note = xlqy_core::tr!(
        "新获得的符合条件装备自动分解；已绑定、强化、镶嵌、洗练、神器与等级0装备不分解。最高等级 0 = 不限。"
    );
    glass::paragraph(ui, frame, (x, y + 62.0, w, 26.0), (note, 9.0, theme::LABEL_3));
}
