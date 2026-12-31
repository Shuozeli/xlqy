//! One chat line laid out in its colours, with the parts that can be clicked.
use std::sync::Arc;

use bevy_egui::egui::{self, text::LayoutJob, Color32, TextFormat};
use xlqy_core::chat_window::{place_label, LinePart};

use super::super::HudFrame;
use super::log_links::{draw_link, link_areas, Link};
use crate::ui;

const PLACE: Color32 = Color32::from_rgb(0, 255, 255);
const SHOWN: Color32 = Color32::YELLOW;
const MENTION_BACK: Color32 = Color32::from_rgb(140, 24, 20);

/// How the lines of a list look, in screen pixels.
pub(in crate::screen_ui) struct LineStyle {
    pub(in crate::screen_ui) font: egui::FontId,
    pub(in crate::screen_ui) row: f32,
    pub(in crate::screen_ui) width: f32,
    pub(in crate::screen_ui) scale: f32,
}

pub(in crate::screen_ui) struct LaidLine {
    pub(in crate::screen_ui) galley: Arc<egui::Galley>,
    links: Vec<Link>,
}

/// `head` stands in front of the line: its time and its channel.
pub(in crate::screen_ui) fn lay_out(
    painter: &egui::Painter,
    style: &LineStyle,
    head: &[(&str, Color32)],
    parts: Vec<LinePart>,
    color: Color32,
) -> LaidLine {
    let plain = |color| TextFormat {
        font_id: style.font.clone(),
        color,
        line_height: Some(style.row),
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = style.width;
    job.wrap.break_anywhere = true;
    for (text, color) in head {
        job.append(text, 0.0, plain(*color));
    }
    let mut links = Vec::new();
    for part in parts {
        let (text, mut format) = match &part {
            LinePart::Text(text) | LinePart::Name(text) => (text.clone(), plain(color)),
            LinePart::Place(place) => (place_label(place), plain(PLACE)),
            LinePart::Shown(tag) => (tag.clone(), plain(SHOWN)),
            LinePart::Mention(name) => (name.clone(), plain(Color32::WHITE)),
        };
        match &part {
            LinePart::Place(_) | LinePart::Shown(_) => {
                format.underline = egui::Stroke::new(style.scale.max(1.0), format.color);
            }
            LinePart::Mention(_) => format.background = MENTION_BACK,
            LinePart::Text(_) | LinePart::Name(_) => {}
        }
        let start = job.text.chars().count();
        job.append(&text, 0.0, format);
        if matches!(part, LinePart::Name(_) | LinePart::Place(_) | LinePart::Shown(_)) {
            links.push(Link {
                chars: start..job.text.chars().count(),
                part,
            });
        }
    }
    LaidLine {
        galley: painter.layout_job(job),
        links,
    }
}

impl LaidLine {
    pub(in crate::screen_ui) fn rows(&self) -> usize {
        self.galley.rows.len()
    }

    /// The clickable parts of the line painted at `origin`, as far as they
    /// are inside `region`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::screen_ui) fn draw_links(
        &self,
        ui: &mut egui::Ui,
        frame: &mut HudFrame<'_>,
        world: &ui::WorldSnapshot,
        line: Option<&ui::ChatLine>,
        (id, parent): (&str, &str),
        origin: egui::Pos2,
        region: egui::Rect,
    ) {
        for link in &self.links {
            let name = match link.part {
                LinePart::Name(_) => "sender",
                LinePart::Place(_) => "place",
                _ => "shown",
            };
            for (row, area) in link_areas(&self.galley, link).into_iter().enumerate() {
                let area = area.translate(origin.to_vec2()).intersect(region);
                if area.is_positive() {
                    let id = if row == 0 {
                        format!("{id}.{name}")
                    } else {
                        format!("{id}.{name}.{row}")
                    };
                    draw_link(ui, frame, world, line, link, id, parent, area);
                }
            }
        }
    }
}
