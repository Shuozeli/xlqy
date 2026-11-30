use bevy_egui::egui;
use xlqy_core::equipment_progression::RefineTier;
use xlqy_core::equipment_refine::{EquipmentRefineUiEvent, EquipmentRefineView};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{dialogue::assets, frame::ScreenFrame, root::SourcePlane, source_text};
use crate::ui::UiEvent;

const WINDOW_ID: &str = "equipment-refine";
/// The source `KmChoice` panel: 317×226 at (240, 170), 14-pixel rows.
const PANEL: (f32, f32, f32, f32) = (240.0, 170.0, 317.0, 226.0);
const FIRST_ROW_Y: f32 = 202.0;
const ROW_HEIGHT: f32 = 14.0;
const TEXT_X: f32 = 275.0;
const LOCK_X: f32 = 249.0;
const LOCK_SIZE: (f32, f32) = (24.0, 13.0);
const ROLL: (f32, f32, f32, f32) = (250.0, 372.0, 74.0, 20.0);
const KEEP: (f32, f32, f32, f32) = (324.0, 372.0, 74.0, 20.0);
const DISCARD: (f32, f32, f32, f32) = (398.0, 372.0, 74.0, 20.0);
const BACK: (f32, f32, f32, f32) = (472.0, 372.0, 74.0, 20.0);
const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
const NAME: egui::Color32 = egui::Color32::from_rgb(255, 255, 128);
const WARNING: egui::Color32 = egui::Color32::from_rgb(255, 96, 64);
const DISABLED: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);

fn tier_color(tier: Option<RefineTier>) -> egui::Color32 {
    match tier {
        None => DISABLED,
        Some(RefineTier::White) => TEXT,
        Some(RefineTier::Blue) => egui::Color32::from_rgb(96, 160, 255),
        Some(RefineTier::Purple) => egui::Color32::from_rgb(200, 112, 255),
        Some(RefineTier::Gold) => egui::Color32::from_rgb(255, 200, 64),
    }
}

/// One painted text row.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub(super) value: String,
    pub(super) color: egui::Color32,
    pub(super) role: &'static str,
}

fn row(value: String, color: egui::Color32, role: &'static str) -> Row {
    Row { value, color, role }
}

/// The painted rows in order; row `1 + 2 × i` is line `i`.
pub(super) fn rows(view: &EquipmentRefineView) -> Vec<Row> {
    let mut rows = vec![row(
        xlqy_core::tr!("洗练：{}", xlqy_core::i18n::display_name(&view.item_name)),
        NAME,
        "equipment-refine.item",
    )];
    for line in &view.rows {
        rows.push(row(
            xlqy_core::tr!("第{}条：{}", line.index + 1, line.current),
            tier_color(line.current_tier),
            "equipment-refine.line",
        ));
        let candidate = if line.candidate.is_empty() {
            String::new()
        } else {
            xlqy_core::tr!("　新：{}", line.candidate)
        };
        rows.push(row(
            candidate,
            tier_color(line.candidate_tier),
            "equipment-refine.candidate",
        ));
    }
    for (value, role) in [
        (&view.cost_line, "equipment-refine.cost"),
        (&view.pity_line, "equipment-refine.pity"),
    ] {
        if !value.is_empty() {
            rows.push(row(value.clone(), TEXT, role));
        }
    }
    if !view.message.is_empty() {
        rows.push(row(
            view.message.clone(),
            WARNING,
            "equipment-refine.message",
        ));
    }
    rows
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: &EquipmentRefineView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(PANEL);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    egui::Area::new("xlqy.screen.equipment-refine".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            paint_window(ui, &mut frame, view);
        });
}

fn paint_window(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentRefineView) {
    let window = frame.rect(PANEL.0, PANEL.1, PANEL.2, PANEL.3);
    frame.claim_surface(ui, WINDOW_ID, window);
    frame.record(
        WINDOW_ID,
        "ui.screen-tree",
        UiNodeKind::Window,
        PANEL,
        Vec::new(),
        Some("screen_input_capture"),
    );
    paint_image(ui, &assets::uri(assets::CHOICE_PANEL), window);
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(276.0, 180.0, 243.0, 12.0).min,
        &[(xlqy_core::tr!("洗练"), TEXT)],
    );
    for (index, painted) in rows(view).into_iter().enumerate() {
        let rect = (
            TEXT_X,
            FIRST_ROW_Y + index as f32 * ROW_HEIGHT,
            270.0,
            12.0,
        );
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(rect.0, rect.1, rect.2, rect.3).min,
            &[(&painted.value, painted.color)],
        );
        let id = format!("equipment-refine.row.{index}");
        let color = painted.color;
        frame.record(
            &id,
            WINDOW_ID,
            UiNodeKind::Text,
            rect,
            vec![UiPaintTrace::Text {
                value: painted.value.clone(),
                role: painted.role.into(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            None,
        );
        frame.observe_text(&id, &painted.value, 12.0, size);
    }
    for line in &view.rows {
        let y = FIRST_ROW_Y + f32::from(1 + 2 * line.index) * ROW_HEIGHT;
        let label = if line.locked { xlqy_core::tr!("已锁") } else { xlqy_core::tr!("锁定") };
        let id = format!("equipment-refine.lock.{}", line.index);
        let rect = (LOCK_X, y - 1.0, LOCK_SIZE.0, LOCK_SIZE.1);
        if small_button(ui, frame, &id, rect, label, line.lockable, line.locked) {
            frame.events.push(UiEvent::EquipmentRefine(
                EquipmentRefineUiEvent::SetLocks(line.toggled_mask),
            ));
        }
    }
    let buttons = [
        ("equipment-refine.roll", ROLL, xlqy_core::tr!("洗练"), view.roll_enabled),
        ("equipment-refine.keep", KEEP, xlqy_core::tr!("保留"), view.choice_enabled),
        ("equipment-refine.discard", DISCARD, xlqy_core::tr!("放弃"), view.choice_enabled),
        ("equipment-refine.back", BACK, xlqy_core::tr!("返回"), true),
    ];
    for (id, rect, label, enabled) in buttons {
        if button(ui, frame, id, rect, label, enabled) {
            frame.events.push(UiEvent::EquipmentRefine(match id {
                "equipment-refine.roll" => EquipmentRefineUiEvent::Roll(view.lock_mask),
                "equipment-refine.keep" => EquipmentRefineUiEvent::Keep,
                "equipment-refine.discard" => EquipmentRefineUiEvent::Discard,
                _ => EquipmentRefineUiEvent::Close,
            }));
        }
    }
}

fn paint_image(ui: &egui::Ui, uri: &str, rect: egui::Rect) {
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

/// A source choice button; a disabled one paints grey and never clicks.
fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    enabled: bool,
) -> bool {
    let screen = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, screen);
    let pressed = enabled && response.is_pointer_button_down_on();
    paint_image(
        ui,
        &assets::uri(assets::BUTTON[usize::from(pressed)]),
        screen,
    );
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 4.0, rect.2, 12.0).min,
        &[(label, if enabled { TEXT } else { DISABLED })],
    );
    frame.record(
        id,
        WINDOW_ID,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        enabled.then_some("typed_ui_event"),
    );
    frame.observe_interaction(id, response.hovered(), pressed);
    frame.resolve_geometry(id, Some(rect), Some(rect));
    enabled && response.clicked()
}

/// The 锁 box: text only, highlighted while locked.
fn small_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    enabled: bool,
    active: bool,
) -> bool {
    let screen = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, screen);
    let color = match (enabled, active) {
        (_, true) => NAME,
        (true, false) => TEXT,
        (false, false) => DISABLED,
    };
    source_text::paint(ui, frame.plane, screen.min, &[(label, color)]);
    frame.record(
        id,
        WINDOW_ID,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        enabled.then_some("typed_ui_event"),
    );
    frame.observe_interaction(id, response.hovered(), response.is_pointer_button_down_on());
    frame.resolve_geometry(id, Some(rect), Some(rect));
    enabled && response.clicked()
}
