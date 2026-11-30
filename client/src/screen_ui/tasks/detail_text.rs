//! 任务 detail text: source `<color=r,g,b>` markup, wrapping to the panel
//! width, NPC link rows and the scrollable detail pane.
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::npc_link;
use super::view::TEXT;
use crate::screen_ui::{frame::ScreenFrame, source_text};
use crate::ui::TaskNpcLink;

pub(super) fn paint_wrapped(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    lines: &[(String, egui::Color32)],
    links: &[(usize, TaskNpcLink)],
    rect: (f32, f32, f32, f32),
) {
    let mut y = rect.1;
    enum DetailVisual<'a> {
        Link(usize, &'a TaskNpcLink),
        Spans(Vec<(String, egui::Color32)>),
    }

    let mut visual_lines = Vec::new();
    for (source_line, (line, color)) in lines.iter().enumerate() {
        if let Some((link_index, (_, link))) = links
            .iter()
            .enumerate()
            .find(|(_, (at, _))| *at == source_line)
        {
            visual_lines.push(DetailVisual::Link(link_index, link));
            continue;
        }
        let spans = parse_source_color_spans(line, *color);
        for wrapped in wrap_colored_spans(&spans, rect.2) {
            visual_lines.push(DetailVisual::Spans(wrapped));
        }
    }

    let visible_lines = ((rect.3 / 15.0).floor() as usize).max(1);
    let max_scroll = visual_lines.len().saturating_sub(visible_lines);
    let scroll_id = egui::Id::new("tasks.detail.scroll");
    let mut detail_scroll = ui
        .ctx()
        .data_mut(|data| data.get_temp::<usize>(scroll_id).unwrap_or(0))
        .min(max_scroll);
    let detail_rect = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let wheel = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .filter(|pos| detail_rect.contains(*pos))
            .map(|_| input.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if wheel > 0.0 {
        detail_scroll = detail_scroll.saturating_sub(1);
    } else if wheel < 0.0 {
        detail_scroll = (detail_scroll + 1).min(max_scroll);
    }
    if max_scroll > 0 {
        let up_rect = frame.rect(rect.0 + rect.2 + 2.0, rect.1, 12.0, 12.0);
        let down_rect = frame.rect(rect.0 + rect.2 + 2.0, rect.1 + rect.3 - 12.0, 12.0, 12.0);
        if frame
            .interact(ui, "tasks.detail.scroll.up", up_rect)
            .clicked()
        {
            detail_scroll = detail_scroll.saturating_sub(1);
        }
        if frame
            .interact(ui, "tasks.detail.scroll.down", down_rect)
            .clicked()
        {
            detail_scroll = (detail_scroll + 1).min(max_scroll);
        }
        ui.painter().text(
            up_rect.center(),
            egui::Align2::CENTER_CENTER,
            "▲",
            crate::screen_ui::fonts::source(frame.plane.scale),
            TEXT,
        );
        ui.painter().text(
            down_rect.center(),
            egui::Align2::CENTER_CENTER,
            "▼",
            crate::screen_ui::fonts::source(frame.plane.scale),
            TEXT,
        );
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(scroll_id, detail_scroll));

    let mut line_index = 0usize;
    for item in visual_lines.iter().skip(detail_scroll).take(visible_lines) {
        if y + 12.0 > rect.1 + rect.3 {
            return;
        }
        match item {
            DetailVisual::Link(link_index, link) => {
                npc_link::paint(ui, frame, link, *link_index, (rect.0, y), TEXT);
            }
            DetailVisual::Spans(spans) => {
                let borrowed: Vec<(&str, egui::Color32)> = spans
                    .iter()
                    .map(|(text, color)| (text.as_str(), *color))
                    .collect();
                let value: String = spans.iter().map(|(text, _)| text.as_str()).collect();
                let first_color = spans.first().map_or(TEXT, |(_, color)| *color);
                let size = source_text::paint(
                    ui,
                    frame.plane,
                    frame.rect(rect.0, y, rect.2, 12.0).min,
                    &borrowed,
                );
                let id = format!("tasks.detail.line.{line_index}");
                frame.record(
                    &id,
                    "window.Task",
                    UiNodeKind::Text,
                    (rect.0, y, rect.2, 12.0),
                    vec![UiPaintTrace::Text {
                        value: value.clone(),
                        role: "tasks.detail".into(),
                        font_size_centi: 1200,
                        color: format!(
                            "#{:02x}{:02x}{:02x}",
                            first_color.r(),
                            first_color.g(),
                            first_color.b()
                        ),
                    }],
                    None,
                );
                frame.observe_text(&id, &value, 12.0, size);
                line_index += 1;
            }
        }
        y += 15.0;
    }
}

pub(super) fn source_markup_lines(value: &str) -> Vec<String> {
    value
        .replace("<BR>", "\n")
        .replace("<br>", "\n")
        .lines()
        .map(str::to_owned)
        .filter(|line| !strip_source_color_tags(line).is_empty())
        .collect()
}

pub(super) fn parse_source_color_spans(
    value: &str,
    default: egui::Color32,
) -> Vec<(String, egui::Color32)> {
    let mut spans: Vec<(String, egui::Color32)> = Vec::new();
    let mut current_color = default;
    let mut rest = value;
    while let Some(start) = rest.find('<') {
        if start > 0 {
            spans.push((rest[..start].to_owned(), current_color));
        }
        let Some(end) = rest[start..].find('>') else {
            spans.push((rest[start..].to_owned(), current_color));
            return spans;
        };
        let tag = &rest[start + 1..start + end];
        if let Some(rgb) = tag.strip_prefix("color=") {
            let parts: Vec<u8> = rgb
                .split(',')
                .filter_map(|p| p.trim().parse::<u8>().ok())
                .collect();
            if parts.len() == 3 {
                current_color = egui::Color32::from_rgb(parts[0], parts[1], parts[2]);
            }
        } else if tag == "/color" {
            current_color = default;
        } else {
            spans.push((rest[start..=start + end].to_owned(), current_color));
        }
        rest = &rest[start + end + 1..];
    }
    if !rest.is_empty() {
        spans.push((rest.to_owned(), current_color));
    }
    spans
}

pub(super) fn wrap_colored_spans(
    spans: &[(String, egui::Color32)],
    max_width: f32,
) -> Vec<Vec<(String, egui::Color32)>> {
    let mut lines: Vec<Vec<(String, egui::Color32)>> = Vec::new();
    let mut current_line: Vec<(String, egui::Color32)> = Vec::new();
    let mut line_width = 0.0;
    for (text, color) in spans {
        for ch in text.chars() {
            let ch_w = if ch.is_ascii() { 6.0 } else { 12.0 };
            if !current_line.is_empty() && line_width + ch_w > max_width {
                lines.push(std::mem::take(&mut current_line));
                line_width = 0.0;
            }
            if let Some((last_text, last_color)) = current_line.last_mut() {
                if *last_color == *color {
                    last_text.push(ch);
                } else {
                    current_line.push((ch.to_string(), *color));
                }
            } else {
                current_line.push((ch.to_string(), *color));
            }
            line_width += ch_w;
        }
    }
    if !current_line.is_empty() {
        lines.push(current_line);
    }
    lines
}

pub(super) fn strip_source_color_tags(value: &str) -> String {
    parse_source_color_spans(value, TEXT)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}
