//! 日历: the banner (running now / next event), the 周一..周日 strip and the
//! picked day's time slots, the next one highlighted.

use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::daily_panel::{DailyEvent, SlotStatus, WeekCalendar};
use xlqy_testkit::UiNodeKind;

use super::{chip, event, text_node, BOTTOM, PARENT, TOP, W, X};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass;

const BANNER_H: f32 = 24.0;
const DAYS_TOP: f32 = TOP + BANNER_H + 6.0;
const DAY_H: f32 = 34.0;
const DAY_GAP: f32 = 6.0;
const SLOTS_TOP: f32 = DAYS_TOP + DAY_H + 8.0;
const SLOT_H: f32 = 19.0;

fn slot_colors(status: SlotStatus) -> Option<(egui::Color32, egui::Color32)> {
    match status {
        SlotStatus::Running => Some((theme::IOS_GREEN_SOFT, theme::IOS_GREEN)),
        SlotStatus::Next => Some((theme::IOS_ORANGE_SOFT, theme::IOS_ORANGE)),
        SlotStatus::Later => Some((theme::PILL_NEUTRAL, theme::LABEL_2)),
        SlotStatus::Ended => Some((theme::WELL_BG, theme::LABEL_3)),
        SlotStatus::OtherDay => None,
    }
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, calendar: &WeekCalendar) {
    let s = frame.plane.scale;
    if !calendar.loaded {
        let text = xlqy_core::tr!("正在读取活动日历…");
        text_node(ui, frame, ("daily-panel.calendar.empty", PARENT), (X, TOP + 120.0, W, 20.0), (text, 12.0, theme::LABEL_2), Align2::CENTER_CENTER);
        return;
    }
    let banner = (X, TOP, W, BANNER_H);
    let rect = frame.rect(banner.0, banner.1, banner.2, banner.3);
    ui.painter().rect_filled(rect, CornerRadius::same((7.0 * s) as u8), theme::IOS_ORANGE_SOFT);
    text_node(ui, frame, ("daily-panel.calendar.banner", PARENT), (X + 10.0, TOP, W - 20.0, BANNER_H), (&calendar.banner, 10.5, theme::IOS_ORANGE), Align2::LEFT_CENTER);

    let day_w = (W - DAY_GAP * 6.0) / 7.0;
    for (index, day) in calendar.days.iter().enumerate() {
        let src = (X + index as f32 * (day_w + DAY_GAP), DAYS_TOP, day_w, DAY_H);
        let id = format!("daily-panel.calendar.day.{}", day.weekday);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let response = frame.interact(ui, &id, rect);
        let (fill, ink) = if day.selected {
            (theme::CTA_BG, theme::CTA_TEXT)
        } else if response.hovered() {
            (theme::HUD_GLASS_HOVER, theme::LABEL)
        } else {
            (theme::WELL_BG, theme::LABEL)
        };
        ui.painter().rect_filled(rect, CornerRadius::same((7.0 * s) as u8), fill);
        let label = if day.today { xlqy_core::tr!("{}·今天", day.label) } else { day.label.to_owned() };
        glass::text(ui, frame, (src.0, src.1 + 3.0, src.2, 15.0), (&label, 10.0, ink), Align2::CENTER_CENTER);
        let count = xlqy_core::tr!("{}项", day.events);
        let sub = if day.selected { theme::CTA_TEXT } else { theme::LABEL_2 };
        glass::text(ui, frame, (src.0, src.1 + 18.0, src.2, 13.0), (&count, 8.5, sub), Align2::CENTER_CENTER);
        if day.today && !day.selected {
            let dot = frame.rect(src.0 + src.2 - 7.0, src.1 + 7.0, 0.0, 0.0).min;
            ui.painter().circle_filled(dot, 2.4 * s, theme::IOS_ORANGE);
        }
        if response.clicked() && !day.selected {
            frame.events.push(event(DailyEvent::SelectDay(day.weekday)));
        }
        let paint = vec![glass::text_trace(&label, "daily-panel.calendar.day", 10.0, ink), glass::text_trace(&count, "daily-panel.calendar.day.count", 8.5, sub)];
        frame.record(&id, PARENT, UiNodeKind::Button, src, paint, Some("typed_ui_event"));
    }

    let rows = ((BOTTOM - SLOTS_TOP) / SLOT_H).floor() as usize;
    for (index, slot) in calendar.slots.iter().take(rows).enumerate() {
        let y = SLOTS_TOP + index as f32 * SLOT_H;
        let src = (X, y, W, SLOT_H - 2.0);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let colors = slot_colors(slot.status);
        match slot.status {
            SlotStatus::Running | SlotStatus::Next => {
                let fill = colors.map_or(theme::WELL_BG, |c| c.0);
                ui.painter().rect_filled(rect, CornerRadius::same((5.0 * s) as u8), fill);
            }
            _ => fx::paint_ios_card(ui.painter(), rect, 5.0 * s, false),
        }
        let status = slot.status.label();
        if let Some(colors) = colors {
            chip(ui, frame, (X + 6.0, y + 2.0, 44.0, SLOT_H - 6.0), status, colors);
        }
        let dim = slot.status == SlotStatus::Ended;
        let ink = if dim { theme::LABEL_3 } else { theme::LABEL };
        glass::text(ui, frame, (X + 56.0, y, 76.0, SLOT_H - 2.0), (&slot.hours, 9.5, ink), Align2::LEFT_CENTER);
        let mut names = slot.names.join(" · ");
        if slot.weekly {
            names = xlqy_core::tr!("{}（每周）", names);
        }
        glass::text(ui, frame, (X + 134.0, y, 236.0, SLOT_H - 2.0), (&names, 9.5, ink), Align2::LEFT_CENTER);
        let places = slot.places.join("、");
        glass::text(ui, frame, (X + 374.0, y, W - 380.0, SLOT_H - 2.0), (&places, 9.0, theme::LABEL_3), Align2::LEFT_CENTER);
        let paint = vec![
            glass::text_trace(status, "daily-panel.calendar.slot.status", 9.0, ink),
            glass::text_trace(&slot.hours, "daily-panel.calendar.slot.hours", 9.5, ink),
            glass::text_trace(&names, "daily-panel.calendar.slot.names", 9.5, ink),
            glass::text_trace(&places, "daily-panel.calendar.slot.places", 9.0, theme::LABEL_3),
        ];
        frame.record(&format!("daily-panel.calendar.slot.{index}"), PARENT, UiNodeKind::Container, src, paint, None);
    }
}
