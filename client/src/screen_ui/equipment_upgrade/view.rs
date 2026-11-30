use bevy_egui::egui;
use xlqy_core::equipment_refine::EquipmentRefineUiEvent;
use xlqy_core::equipment_upgrade::{
    EquipmentUpgradeMode, EquipmentUpgradeStat, EquipmentUpgradeUiEvent, EquipmentUpgradeView,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{dialogue::assets, frame::ScreenFrame, root::SourcePlane, source_text};
use crate::ui::UiEvent;

const WINDOW_ID: &str = "equipment-upgrade";
/// The source `KmChoice` panel: 317×226 at (240, 170), 14-pixel rows.
const PANEL: (f32, f32, f32, f32) = (240.0, 170.0, 317.0, 226.0);
const FIRST_ROW_Y: f32 = 202.0;
const ROW_HEIGHT: f32 = 14.0;
const VISIBLE_ROWS: usize = 11;
const CONFIRM: (f32, f32, f32, f32) = (324.0, 372.0, 74.0, 20.0);
const CANCEL: (f32, f32, f32, f32) = (398.0, 372.0, 74.0, 20.0);
/// Equipment progression v2: 升级 ⇄ 锻造神器 switch left of 确定, 洗练 right of 取消.
const MODE: (f32, f32, f32, f32) = (250.0, 372.0, 74.0, 20.0);
const REFINE: (f32, f32, f32, f32) = (472.0, 372.0, 74.0, 20.0);
const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
const NAME: egui::Color32 = egui::Color32::from_rgb(255, 255, 128);
const WARNING: egui::Color32 = egui::Color32::from_rgb(255, 96, 64);
const DISABLED: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);

/// Two stat cells share one 14-pixel source row.
const STAT_COLUMNS: usize = 2;
const STAT_COLUMN_WIDTH: f32 = 122.0;
const TEXT_X: f32 = 275.0;

/// One painted text cell at a source row and column.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cell {
    pub(super) value: String,
    pub(super) color: egui::Color32,
    pub(super) role: &'static str,
    pub(super) row: usize,
    pub(super) column: usize,
}

fn cell(value: String, color: egui::Color32, role: &'static str, row: usize) -> Cell {
    Cell {
        value,
        color,
        role,
        row,
        column: 0,
    }
}

/// The painted cells in order: names, two-column stat comparison, costs and
/// message. Every stat is painted: when the stats outgrow their rows, 需求等级
/// moves onto the target-name row instead of being dropped.
pub(super) fn cells(view: &EquipmentUpgradeView) -> Vec<Cell> {
    let required = EquipmentUpgradeStat::RequiredLevel.label();
    let fixed_rows = 1
        + usize::from(!view.target_name.is_empty())
        + view.cost_lines.len()
        + usize::from(!view.message.is_empty());
    let capacity = VISIBLE_ROWS.saturating_sub(fixed_rows) * STAT_COLUMNS;
    let fold = (!view.target_name.is_empty() && view.rows.len() > capacity)
        .then(|| view.rows.iter().find(|row| row.label == required))
        .flatten();
    let mut cells = vec![cell(
        xlqy_core::tr!("当前装备：{}", xlqy_core::i18n::display_name(&view.current_name)),
        NAME,
        "equipment-upgrade.current",
        0,
    )];
    if !view.target_name.is_empty() {
        let target = match fold {
            Some(row) => match view.target_name.strip_suffix('）') {
                Some(head) => format!("{head}，{required} {}）", row.after),
                None => format!("{}（{required} {}）", view.target_name, row.after),
            },
            None => view.target_name.clone(),
        };
        cells.push(cell(
            format!("{}：{target}", view.target_label),
            NAME,
            "equipment-upgrade.target",
            1,
        ));
    }
    let first_stat_row = cells.len();
    let stats = view
        .rows
        .iter()
        .filter(|row| !fold.is_some_and(|folded| std::ptr::eq(folded, *row)));
    for (index, row) in stats.enumerate() {
        cells.push(Cell {
            value: format!("{} {}→{}", row.label, row.before, row.after),
            color: TEXT,
            role: "equipment-upgrade.stat",
            row: first_stat_row + index / STAT_COLUMNS,
            column: index % STAT_COLUMNS,
        });
    }
    let mut next_row = cells.last().map_or(0, |last| last.row + 1);
    for cost in &view.cost_lines {
        cells.push(cell(cost.clone(), TEXT, "equipment-upgrade.cost", next_row));
        next_row += 1;
    }
    if !view.message.is_empty() {
        cells.push(cell(
            view.message.clone(),
            WARNING,
            "equipment-upgrade.message",
            next_row,
        ));
    }
    cells
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: &EquipmentUpgradeView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(PANEL);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    egui::Area::new("xlqy.screen.equipment-upgrade".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            paint_window(ui, &mut frame, view);
        });
}

fn paint_window(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &EquipmentUpgradeView) {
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
        &[(view.title, TEXT)],
    );
    for (index, cell) in cells(view).into_iter().enumerate() {
        let width = if cell.role == "equipment-upgrade.stat" {
            STAT_COLUMN_WIDTH
        } else {
            245.0
        };
        let rect = (
            TEXT_X + cell.column as f32 * STAT_COLUMN_WIDTH,
            FIRST_ROW_Y + cell.row as f32 * ROW_HEIGHT,
            width,
            12.0,
        );
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(rect.0, rect.1, rect.2, rect.3).min,
            &[(&cell.value, cell.color)],
        );
        let id = format!("equipment-upgrade.cell.{index}");
        let color = cell.color;
        frame.record(
            &id,
            WINDOW_ID,
            UiNodeKind::Text,
            rect,
            vec![UiPaintTrace::Text {
                value: cell.value.clone(),
                role: cell.role.into(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            None,
        );
        frame.observe_text(&id, &cell.value, 12.0, size);
    }
    if button(
        ui,
        frame,
        "equipment-upgrade.confirm",
        CONFIRM,
        xlqy_core::tr!("确定"),
        view.confirm_enabled,
    ) {
        frame.events.push(UiEvent::EquipmentUpgrade(
            EquipmentUpgradeUiEvent::Confirm {
                target_template_id: view.target_template_id.clone(),
                mode: view.mode,
            },
        ));
    }
    let (switch_label, other_mode) = match view.mode {
        EquipmentUpgradeMode::Upgrade => (xlqy_core::tr!("锻造神器"), EquipmentUpgradeMode::ForgeArtifact),
        EquipmentUpgradeMode::ForgeArtifact => (xlqy_core::tr!("装备升级"), EquipmentUpgradeMode::Upgrade),
    };
    if button(ui, frame, "equipment-upgrade.mode", MODE, switch_label, true) {
        frame.events.push(UiEvent::EquipmentUpgrade(
            EquipmentUpgradeUiEvent::SwitchMode(other_mode),
        ));
    }
    if button(ui, frame, "equipment-upgrade.refine", REFINE, xlqy_core::tr!("洗练"), true) {
        frame
            .events
            .push(UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Open));
    }
    if button(ui, frame, "equipment-upgrade.cancel", CANCEL, xlqy_core::tr!("取消"), true) {
        frame
            .events
            .push(UiEvent::EquipmentUpgrade(EquipmentUpgradeUiEvent::Close));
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
