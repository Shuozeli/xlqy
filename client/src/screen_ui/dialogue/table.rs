//! The source `KmChoice` list: a title, eleven 14px rows, 确定 and 取消.
//!
//! Source titles are one short line, which keeps the original layout. A
//! longer server-generated title (the 活动大使 menu pages) wraps at the title
//! width and `<BR>`, taking rows from the list; when the rows no longer fit,
//! the shared `KmUiListBox` scrollbar pages them.
//!
//! A row wider than the list (English `AddChoice` columns are wider than
//! their 20-byte Chinese slots) wraps onto further 14px lines at word
//! boundaries; every line of a row selects that row. Chinese rows fit one
//! line, so their layout is the source layout.

use super::{assets, state::DialogueState, view};
use crate::screen_ui::{frame::ScreenFrame, source_list_box, source_text};
use crate::ui::{Convo, UiEvent};
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
const TITLE_X: f32 = 276.0;
const TITLE_Y: f32 = 180.0;
const TITLE_WIDTH: f32 = 243.0;
const ROWS_Y: f32 = 202.0;
const ROW_HEIGHT: f32 = 14.0;
const ROWS: usize = 11;
/// Text width of one row line.
const ROW_TEXT_WIDTH: f32 = 245.0;
/// Choice.cpp:49-52 `AddCol(100)`, `AddCol(63)`, `AddCol(82)`: the x offset
/// and width of each `AddChoice` column.
const COLUMNS: [(f32, f32); 3] = [(0.0, 100.0), (100.0, 63.0), (163.0, 82.0)];
/// At most this many title lines; the list always keeps six rows.
const MAX_TITLE_LINES: usize = 6;

/// `text` split at `<BR>` and wrapped at `max_width` source pixels.
pub(super) fn title_lines(text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split("<BR>").flat_map(|part| part.split("<br>")) {
        let mut line = String::new();
        for character in paragraph.chars() {
            let candidate = format!("{line}{character}");
            if !line.is_empty() && source_text::width(&candidate) > max_width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(character);
        }
        lines.push(line);
    }
    lines
}

/// The source column texts of one choice when every column fits its
/// `KmChoice` slot; `None` for a single label or a too-wide (English) row.
pub(super) fn source_columns(columns: &[String]) -> Option<&[String]> {
    (columns.len() > 1
        && columns.len() <= COLUMNS.len()
        && columns
            .iter()
            .zip(COLUMNS)
            .all(|(column, (_, width))| source_text::width(column) <= width))
    .then_some(columns)
}

/// The lines of one choice row: the text itself when it fits `max_width`,
/// otherwise wrapped at spaces (a word wider than a line is broken).
pub(super) fn row_lines(text: &str, max_width: f32) -> Vec<String> {
    if source_text::width(text) <= max_width {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_inclusive(' ') {
        let candidate = format!("{line}{word}");
        if !line.trim().is_empty() && source_text::width(candidate.trim_end()) > max_width {
            lines.push(std::mem::take(&mut line).trim_end().to_owned());
        }
        for character in word.chars() {
            let candidate = format!("{line}{character}");
            if !line.trim().is_empty() && source_text::width(candidate.trim_end()) > max_width {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
            if !(line.is_empty() && character == ' ' && !lines.is_empty()) {
                line.push(character);
            }
        }
    }
    if !line.trim().is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    convo: &Convo,
    state: &mut DialogueState,
) {
    let panel = (240.0, 170.0, 317.0, 226.0);
    view::surface(frame, "dialogue.table", panel);
    view::panel_image(ui, frame, assets::uri(assets::CHOICE_PANEL), panel);
    let mut lines = title_lines(&convo.text, TITLE_WIDTH);
    if lines.len() > MAX_TITLE_LINES {
        lines.truncate(MAX_TITLE_LINES);
        if let Some(last) = lines.last_mut() {
            *last = source_text::ellipsize(&format!("{last}…"), TITLE_WIDTH);
        }
    }
    for (index, line) in lines.iter().enumerate() {
        source_text::paint(
            ui,
            frame.plane,
            frame
                .rect(
                    TITLE_X,
                    TITLE_Y + index as f32 * ROW_HEIGHT,
                    TITLE_WIDTH,
                    12.0,
                )
                .min,
            &[(line, TEXT)],
        );
    }
    let extra = lines.len().saturating_sub(1);
    let rows_y = ROWS_Y + extra as f32 * ROW_HEIGHT;
    let visible_rows = ROWS - extra;
    // (choice index, line number within the row, text, source columns) per
    // 14px list line.
    let row_lines: Vec<(usize, usize, String, Option<&[String]>)> = convo
        .choices
        .iter()
        .enumerate()
        .flat_map(|(index, choice)| {
            let columns = source_columns(&choice.columns);
            let lines = if columns.is_some() {
                vec![choice.display_text()]
            } else {
                row_lines(&choice.display_text(), ROW_TEXT_WIDTH)
            };
            lines
                .into_iter()
                .enumerate()
                .map(move |(part, line)| (index, part, line, columns))
        })
        .collect();
    let scrolled = row_lines.len() > visible_rows;
    let row_width = if scrolled { 249.0 } else { 261.0 };
    if scrolled {
        let list = source_list_box::SourceListBox {
            id: "dialogue.table.list",
            parent: "dialogue.table",
            rect: (273.0, rows_y, 261.0, visible_rows as f32 * ROW_HEIGHT),
            line_height: ROW_HEIGHT,
            line_index: state.scroll,
            item_count: row_lines.len(),
        };
        if let Some(line) = source_list_box::scrollbar(ui, frame, list) {
            state.scroll = line;
        }
        state.scroll = state.scroll.min(list.max_line());
    } else {
        state.scroll = 0;
    }
    for (visible, (index, part, text, columns)) in row_lines
        .iter()
        .skip(state.scroll)
        .take(visible_rows)
        .enumerate()
    {
        let index = *index;
        let rect = (
            273.0,
            rows_y + visible as f32 * ROW_HEIGHT,
            row_width,
            ROW_HEIGHT,
        );
        let id = if *part == 0 {
            format!("dialogue.table.row.{index}")
        } else {
            format!("dialogue.table.row.{index}.{part}")
        };
        let response = frame.interact(ui, &id, frame.rect(rect.0, rect.1, rect.2, rect.3));
        if state.selected == index {
            ui.painter().rect_filled(
                frame.rect(rect.0, rect.1, (row_width - 16.0).min(245.0), 12.0),
                0.0,
                egui::Color32::from_rgba_unmultiplied(0, 220, 0, 119),
            );
        }
        let size = match columns {
            Some(columns) => {
                let mut size = egui::Vec2::ZERO;
                for (column, (x, width)) in columns.iter().zip(COLUMNS) {
                    let painted = source_text::paint(
                        ui,
                        frame.plane,
                        frame.rect(275.0 + x, rect.1, width, 12.0).min,
                        &[(column, TEXT)],
                    );
                    size = egui::vec2(x * frame.plane.scale + painted.x, painted.y);
                }
                size
            }
            None => source_text::paint(
                ui,
                frame.plane,
                frame.rect(275.0, rect.1, ROW_TEXT_WIDTH, 12.0).min,
                &[(text, TEXT)],
            ),
        };
        frame.record(
            &id,
            "dialogue.table",
            UiNodeKind::Button,
            rect,
            vec![UiPaintTrace::Text {
                value: text.clone(),
                role: "dialogue.choice".into(),
                font_size_centi: 1200,
                color: "#e5ddbc".into(),
            }],
            Some("typed_ui_event"),
        );
        frame.observe_text(&id, text, 12.0, size);
        frame.observe_interaction(
            &id,
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        frame.resolve_geometry(&id, Some(rect), Some(rect));
        // KmUiListBox::OnMouseDown is the only way the mouse picks a row
        // (blade2/src/KmUiListBox.cpp:188); moving the mouse never changes
        // it, and the choice is confirmed with 确定 (KmChoice::OnOkClick).
        if response.clicked() {
            state.selected = index;
        }
    }
    if view::action(
        ui,
        frame,
        "dialogue.table.confirm",
        (324.0, 372.0, 74.0, 20.0),
        xlqy_core::tr!("确定"),
    ) && state.claim_response(convo)
    {
        frame
            .events
            .push(UiEvent::DialogueChoose(state.selected as u32));
    }
    let esc_pressed = ui.ctx().memory(|m| m.focused().is_none())
        && ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
    if (view::action(
        ui,
        frame,
        "dialogue.table.cancel",
        (398.0, 372.0, 74.0, 20.0),
        xlqy_core::tr!("取消"),
    ) || esc_pressed)
        && state.claim_response(convo)
    {
        frame.events.push(UiEvent::DialogueCancel);
    }
}
