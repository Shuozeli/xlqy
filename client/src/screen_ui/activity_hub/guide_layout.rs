//! Layout of a 玩法介绍 guide for [`super::guide_tab`]: every heading and
//! line laid out as an egui galley at the page width, then split into pages
//! no taller than the card (at line boundaries; a section continued on the
//! next page repeats its heading).

use std::sync::Arc;

use bevy_egui::egui::{self, Galley};
use xlqy_core::activity_hub::GuideEntry;

use super::theme::{IOS_BLUE, LABEL};

const LINE_GAP: f32 = 2.0;
const SECTION_GAP: f32 = 5.0;

/// One laid-out heading or body line of a guide.
pub(super) struct Row {
    pub(super) section: usize,
    pub(super) heading: bool,
    pub(super) text: &'static str,
    pub(super) galley: Arc<Galley>,
    /// Height in source units.
    pub(super) height: f32,
}

/// A row placed on a page, `y` relative to the page's text top.
pub(super) struct Placed<'a> {
    pub(super) row: &'a Row,
    pub(super) y: f32,
}

pub(super) fn layout_rows(ui: &egui::Ui, entry: &GuideEntry, wrap_w: f32, s: f32) -> Vec<Row> {
    let font_head = crate::screen_ui::fonts::modern((10.5 * s).max(9.5));
    let font_body = crate::screen_ui::fonts::modern((9.2 * s).max(8.5));
    let mut rows = Vec::new();
    for (section, block) in entry.sections.iter().enumerate() {
        let head = ui
            .painter()
            .layout_no_wrap(block.heading.to_owned(), font_head.clone(), IOS_BLUE);
        rows.push(Row {
            section,
            heading: true,
            text: block.heading,
            height: head.size().y / s,
            galley: head,
        });
        for line in &block.lines {
            let galley = ui
                .painter()
                .layout((*line).to_owned(), font_body.clone(), LABEL, wrap_w * s);
            rows.push(Row {
                section,
                heading: false,
                text: *line,
                height: galley.size().y / s,
                galley,
            });
        }
    }
    rows
}

/// Split `rows` into pages no taller than `avail`. A heading never ends a
/// page, and a section continued on a new page repeats its heading.
pub(super) fn paginate(rows: &[Row], avail: f32) -> Vec<Vec<Placed<'_>>> {
    let mut pages: Vec<Vec<Placed<'_>>> = vec![Vec::new()];
    let mut used = 0.0_f32;
    let mut heading_of: Option<&Row> = None;
    for (index, row) in rows.iter().enumerate() {
        let Some(page) = pages.last_mut() else {
            break;
        };
        if row.heading {
            heading_of = Some(row);
            let gap = if page.is_empty() { 0.0 } else { SECTION_GAP };
            let next_h = rows
                .get(index + 1)
                .filter(|next| !next.heading)
                .map_or(0.0, |next| next.height + LINE_GAP);
            if !page.is_empty() && used + gap + row.height + LINE_GAP + next_h > avail {
                pages.push(vec![Placed { row, y: 0.0 }]);
                used = row.height + LINE_GAP;
            } else {
                page.push(Placed { row, y: used + gap });
                used += gap + row.height + LINE_GAP;
            }
            continue;
        }
        let only_heading = page.last().is_some_and(|last| last.row.heading);
        if used + row.height > avail && !only_heading {
            let mut fresh = Vec::new();
            used = 0.0;
            if let Some(head) = heading_of {
                fresh.push(Placed { row: head, y: 0.0 });
                used = head.height + LINE_GAP;
            }
            fresh.push(Placed { row, y: used });
            used += row.height + LINE_GAP;
            pages.push(fresh);
        } else {
            page.push(Placed { row, y: used });
            used += row.height + LINE_GAP;
        }
    }
    pages
}
