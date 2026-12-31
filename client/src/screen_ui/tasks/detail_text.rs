//! 任务 detail text: source `<color=r,g,b>` markup, wrapping to the panel
//! width, links inside the text, NPC link rows and the scrollable pane.
use bevy_egui::egui;
use xlqy_core::wayfinding::{LinkTarget, TextRun};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::npc_link::{self, NpcLine};
use super::view::TEXT;
use crate::screen_ui::{frame::ScreenFrame, source_text};

/// A piece of a line in one colour, one link or none.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Span {
    pub text: String,
    pub color: egui::Color32,
    pub link: Option<LinkTarget>,
}

pub(super) enum DetailLine {
    Text(Vec<Span>),
    Npc(NpcLine),
}

impl DetailLine {
    /// A line of the window itself; `<color>` markup counts.
    pub(super) fn plain(text: &str, color: egui::Color32) -> Self {
        Self::Text(
            parse_source_color_spans(text, color)
                .into_iter()
                .map(|(text, color)| Span { text, color, link: None })
                .collect(),
        )
    }

    /// A line of the quest's text with its links.
    pub(super) fn quest(runs: Vec<TextRun>, default: egui::Color32) -> Self {
        Self::Text(
            runs.into_iter()
                .map(|run| {
                    let own = run.color.map(|[r, g, b]| egui::Color32::from_rgb(r, g, b));
                    let plain = if run.link.is_some() { npc_link::LINK } else { default };
                    Span { text: run.text, color: own.unwrap_or(plain), link: run.link }
                })
                .collect(),
        )
    }
}

pub(super) fn paint_wrapped(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    lines: Vec<DetailLine>,
    rect: (f32, f32, f32, f32),
) {
    let mut y = rect.1;
    let mut visual_lines = Vec::new();
    for line in lines {
        match line {
            DetailLine::Text(spans) => {
                visual_lines.extend(wrap_spans(&spans, rect.2).into_iter().map(DetailLine::Text));
            }
            npc => visual_lines.push(npc),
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
        let up_src = (rect.0 + rect.2 + 4.0, rect.1, 14.0, 14.0);
        let down_src = (rect.0 + rect.2 + 4.0, rect.1 + rect.3 - 14.0, 14.0, 14.0);
        if super::widgets::scroll_chevron(ui, frame, "tasks.detail.scroll.up", up_src, true) {
            detail_scroll = detail_scroll.saturating_sub(1);
        }
        if super::widgets::scroll_chevron(ui, frame, "tasks.detail.scroll.down", down_src, false) {
            detail_scroll = (detail_scroll + 1).min(max_scroll);
        }
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(scroll_id, detail_scroll));

    // Counted from the top of the text, so that scrolling renames nothing.
    let links_in = |line: &DetailLine| match line {
        DetailLine::Text(spans) => (spans.iter().filter(|span| span.link.is_some()).count(), 0),
        DetailLine::Npc(_) => (0, 1),
    };
    let hidden = &visual_lines[..detail_scroll];
    let mut text_links: usize = hidden.iter().map(|line| links_in(line).0).sum();
    let mut npc_links: usize = hidden.iter().map(|line| links_in(line).1).sum();
    let mut line_index = 0usize;
    for item in visual_lines.iter().skip(detail_scroll).take(visible_lines) {
        if y + 12.0 > rect.1 + rect.3 {
            return;
        }
        match item {
            DetailLine::Npc(line) => {
                npc_link::paint(ui, frame, line, npc_links, (rect.0, y), TEXT);
                npc_links += 1;
            }
            DetailLine::Text(spans) => {
                paint_spans(ui, frame, spans, (rect.0, y, rect.2), line_index, &mut text_links);
                line_index += 1;
            }
        }
        y += 15.0;
    }
}

/// One line of text; its links are clickable.
fn paint_spans(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    spans: &[Span],
    (x, y, width): (f32, f32, f32),
    line_index: usize,
    text_links: &mut usize,
) {
    let mut painted: Vec<(&str, egui::Color32)> = Vec::new();
    let mut links = Vec::new();
    let mut at = x;
    for span in spans {
        let span_width = source_text::width(&span.text);
        let mut colour = span.color;
        if let Some(link) = &span.link {
            let id = npc_link::text_link_id(*text_links);
            *text_links += 1;
            let area = (at, y, span_width);
            let event = npc_link::go_to(link);
            let (response, shown) =
                npc_link::interact(ui, frame, &id, &event, area, Some(span.color));
            colour = shown;
            links.push((id, area, span, response, colour));
        }
        painted.push((span.text.as_str(), colour));
        at += span_width;
    }
    let value: String = spans.iter().map(|span| span.text.as_str()).collect();
    let first_color = spans.first().map_or(TEXT, |span| span.color);
    let size =
        source_text::paint(ui, frame.plane, frame.rect(x, y, width, 12.0).min, &painted);
    let id = format!("tasks.detail.line.{line_index}");
    frame.record(
        &id,
        "window.Task",
        UiNodeKind::Text,
        (x, y, width, 12.0),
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
    for (id, area, span, response, colour) in links {
        let text = (span.text.as_str(), span.text.clone());
        npc_link::observe(frame, &id, area, text, (&response, colour), size.y);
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

pub(super) fn wrap_spans(spans: &[Span], max_width: f32) -> Vec<Vec<Span>> {
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut current_line: Vec<Span> = Vec::new();
    let mut line_width = 0.0;
    for span in spans {
        // A piece never grows into the next one: two links stay two.
        let mut fresh = true;
        for ch in span.text.chars() {
            let ch_w = if ch.is_ascii() { 6.0 } else { 12.0 };
            if !current_line.is_empty() && line_width + ch_w > max_width {
                lines.push(std::mem::take(&mut current_line));
                line_width = 0.0;
                fresh = true;
            }
            match current_line.last_mut().filter(|_| !fresh) {
                Some(last) => last.text.push(ch),
                None => current_line.push(Span { text: ch.to_string(), ..span.clone() }),
            }
            fresh = false;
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
