//! 今日: the 活跃度 strip (bar, five chest pips, 一键接取) over two columns of
//! cards, and a footer with the last result line and the pager.

use bevy_egui::egui::{self, Align2, CornerRadius, Pos2};
use xlqy_core::daily_panel::{CardStatus, DailyCard, DailyEvent, DailyPanelView};
use xlqy_testkit::UiNodeKind;

use super::{chip, event, text_node, BOTTOM, PARENT, TOP, W, X};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

const STRIP_H: f32 = 44.0;
const CARD_W: f32 = (W - 8.0) / 2.0;
const CARD_H: f32 = 62.0;
const CARD_GAP: f32 = 6.0;
const CARDS_TOP: f32 = TOP + STRIP_H + 6.0;
const FOOTER: f32 = BOTTOM - 22.0;

pub(super) fn status_colors(status: CardStatus) -> (egui::Color32, egui::Color32) {
    match status {
        CardStatus::Claimable => (theme::IOS_ORANGE_SOFT, theme::IOS_ORANGE),
        CardStatus::Acceptable => (theme::IOS_BLUE_SOFT, theme::IOS_BLUE),
        CardStatus::InProgress => (theme::PILL_NEUTRAL, theme::LABEL),
        CardStatus::Waiting => (theme::WELL_BG, theme::LABEL_3),
        CardStatus::Done => (theme::IOS_GREEN_SOFT, theme::IOS_GREEN),
    }
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    strip(ui, frame, view);
    if view.cards.is_empty() {
        let text = if view.loaded { xlqy_core::tr!("今天没有日常") } else { xlqy_core::tr!("正在读取今日日常…") };
        text_node(ui, frame, ("daily-panel.empty", PARENT), (X, CARDS_TOP + 100.0, W, 20.0), (text, 12.0, theme::LABEL_2), Align2::CENTER_CENTER);
    }
    for (index, card) in view.page_cards().iter().enumerate() {
        let column = (index % 2) as f32;
        let row = (index / 2) as f32;
        let src = (X + column * (CARD_W + 8.0), CARDS_TOP + row * (CARD_H + CARD_GAP), CARD_W, CARD_H);
        draw_card(ui, frame, card, src);
    }
    footer(ui, frame, view);
}

/// 活跃度 bar, chest pips and 一键接取.
fn strip(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    let s = frame.plane.scale;
    let src = (X, TOP, W, STRIP_H);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_ios_card(ui.painter(), rect, 10.0 * s, false);
    frame.record("daily-panel.strip", PARENT, UiNodeKind::Container, src, Vec::new(), None);
    let sum = &view.summary;
    let points = xlqy_core::tr!("今日活跃度 {}/{}", sum.points, sum.points_cap);
    text_node(ui, frame, ("daily-panel.points", "daily-panel.strip"), (X + 12.0, TOP + 6.0, 150.0, 16.0), (&points, 11.0, theme::LABEL), Align2::LEFT_CENTER);
    let ratio = f32::from(sum.points) / f32::from(sum.points_cap.max(1));
    fx::paint_ios_bar(ui.painter(), frame.rect(X + 12.0, TOP + 28.0, 150.0, 5.0), ratio.clamp(0.0, 1.0), theme::IOS_GREEN);

    // Five chest pips: a reached chest glows and claims on click.
    let pip_x = X + 176.0;
    for (index, (required, claimed, claimable)) in sum.chests.iter().enumerate() {
        let pip = (pip_x + index as f32 * 46.0, TOP + 5.0, 42.0, 34.0);
        let id = format!("daily-panel.chest.{index}");
        let rect = frame.rect(pip.0, pip.1, pip.2, pip.3);
        let response = frame.interact(ui, &id, rect);
        let fill = if *claimable { theme::IOS_ORANGE_SOFT } else if *claimed { theme::IOS_GREEN_SOFT } else { theme::WELL_BG };
        ui.painter().rect_filled(rect, CornerRadius::same((7.0 * s) as u8), fill);
        let glyph = frame.rect(pip.0 + 21.0, pip.1 + 11.0, 0.0, 0.0).min;
        fx::paint_reward_glyph(ui.painter(), glyph, 6.0 * s, *claimed, *claimable);
        let label = xlqy_core::tr!("{}点", required);
        let ink = if *claimable { theme::IOS_ORANGE } else if *claimed { theme::IOS_GREEN } else { theme::LABEL_3 };
        glass::text(ui, frame, (pip.0, pip.1 + 20.0, pip.2, 13.0), (&label, 9.0, ink), Align2::CENTER_CENTER);
        if *claimable && response.clicked() {
            frame.events.push(event(DailyEvent::Act(xlqy_core::daily_panel::CardAction::ClaimChest(index as u8))));
        }
        let state = if *claimed { "claimed" } else if *claimable { "claimable" } else { "locked" };
        let paint = vec![glass::text_trace(&label, "daily-panel.chest", 9.0, ink), glass::text_trace(state, "daily-panel.chest.state", 0.0, ink)];
        frame.record(&id, "daily-panel.strip", UiNodeKind::Button, pip, paint, Some(if *claimable { "typed_ui_event" } else { "disabled" }));
    }

    if view.tasks.as_ref().is_some_and(|tasks| !tasks.options.is_empty()) {
        // Nothing to accept: the picks are made on their own tab.
        let go = Place { parent: "daily-panel.strip", id: "daily-panel.go-tasks", src: (X + W - 96.0, TOP + 11.0, 86.0, 22.0) };
        let label = (xlqy_core::tr!("选每日任务"), "daily-panel.action", Capsule::Primary);
        glass::capsule_button(ui, frame, go, label, true, event(DailyEvent::SelectTab(xlqy_core::daily_panel::DailyTab::Tasks)));
        return;
    }
    let accept = Place { parent: "daily-panel.strip", id: "daily-panel.accept-all", src: (X + W - 96.0, TOP + 11.0, 86.0, 22.0) };
    let label = if view.busy { xlqy_core::tr!("接取中…") } else { xlqy_core::tr!("一键接取") };
    let enabled = sum.acceptable > 0 && !view.busy;
    glass::capsule_button(ui, frame, accept, (label, "daily-panel.action", Capsule::Primary), enabled, event(DailyEvent::AcceptAll));
}

fn draw_card(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, card: &DailyCard, src: SourceRect) {
    let s = frame.plane.scale;
    let id = format!("daily-panel.card.{}", card.id);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_ios_card(ui.painter(), rect, 9.0 * s, false);
    if card.status == CardStatus::Claimable {
        let edge = egui::Stroke::new(1.0, theme::IOS_ORANGE);
        ui.painter().rect_stroke(rect, CornerRadius::same((9.0 * s) as u8), edge, egui::StrokeKind::Inside);
    }
    let (x, y, w) = (src.0, src.1, src.2);
    let title_ink = if card.status == CardStatus::Done { theme::LABEL_2 } else { theme::LABEL };
    glass::text(ui, frame, (x + 10.0, y + 5.0, w - 82.0, 16.0), (&card.title, 11.0, title_ink), Align2::LEFT_CENTER);
    let status = card.status_label();
    chip(ui, frame, (x + w - 64.0, y + 6.0, 54.0, 15.0), status, status_colors(card.status));
    glass::text(ui, frame, (x + 10.0, y + 21.0, w - 20.0, 13.0), (&card.detail, 9.0, theme::LABEL_2), Align2::LEFT_CENTER);
    let reward = if card.reward.is_empty() {
        String::new()
    } else {
        xlqy_core::tr!("奖励：{}", card.reward)
    };
    let reward_src = (x + 10.0, y + 34.0, w - 80.0, 13.0);
    glass::text(ui, frame, reward_src, (&reward, 8.5, theme::IOS_ORANGE), Align2::LEFT_CENTER);
    if !reward.is_empty() {
        // A long list is shortened on the card; hovering shows all of it.
        let hover = frame.rect(reward_src.0, reward_src.1, reward_src.2, reward_src.3);
        let _ = frame.interact(ui, &format!("{id}.reward"), hover).on_hover_text(&reward);
    }
    let tracked = card.required > 0;
    let progress = if tracked { format!("{}/{}", card.progress.min(card.required), card.required) } else { String::new() };
    glass::text(ui, frame, (x + w - 110.0, y + 47.0, 40.0, 12.0), (&progress, 8.5, theme::LABEL_2), Align2::RIGHT_CENTER);
    let ratio = card.progress as f32 / card.required.max(1) as f32;
    let bar_ink = if card.status == CardStatus::Done { theme::IOS_GREEN } else { theme::IOS_BLUE };
    if tracked {
        fx::paint_ios_bar(ui.painter(), frame.rect(x + 10.0, y + 51.0, w - 124.0, 4.0), ratio.clamp(0.0, 1.0), bar_ink);
    }
    if card.status == CardStatus::Done {
        let mark = frame.rect(x + w - 37.0, y + 44.0, 0.0, 0.0).min;
        theme::paint_checkmark(ui.painter(), Pos2::new(mark.x, mark.y), 4.0 * s, theme::IOS_GREEN);
    }
    let mut paint = vec![
        glass::text_trace(&card.title, "daily-panel.card.title", 11.0, title_ink),
        glass::text_trace(status, "daily-panel.card.status", 9.0, status_colors(card.status).1),
        glass::text_trace(&card.detail, "daily-panel.card.detail", 9.0, theme::LABEL_2),
        glass::text_trace(&progress, "daily-panel.card.progress", 8.5, theme::LABEL_2),
    ];
    if !reward.is_empty() {
        paint.push(glass::text_trace(&reward, "daily-panel.card.reward", 8.5, theme::IOS_ORANGE));
    }
    frame.record(&id, PARENT, UiNodeKind::Container, src, paint, None);
    if let (Some(label), Some(action)) = (card.action_label(), card.action.clone()) {
        let style = if card.status == CardStatus::InProgress { Capsule::Neutral } else { Capsule::Primary };
        let button_id = format!("{id}.action");
        let place = Place { parent: &id, id: &button_id, src: (x + w - 64.0, y + 33.0, 54.0, 20.0) };
        glass::capsule_button(ui, frame, place, (label, "daily-panel.card.action", style), true, event(DailyEvent::Act(action)));
    }
}

/// The last result line and ‹ page/pages ›.
fn footer(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    if !view.notice.is_empty() {
        let src = (X, FOOTER, W - 120.0, 20.0);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        ui.painter().rect_filled(rect, CornerRadius::same((6.0 * frame.plane.scale) as u8), theme::WELL_BG);
        text_node(ui, frame, ("daily-panel.notice", PARENT), (X + 8.0, FOOTER, W - 136.0, 20.0), (&view.notice, 9.5, theme::LABEL), Align2::LEFT_CENTER);
    }
    if view.pages <= 1 {
        return;
    }
    let page = |page: usize| event(DailyEvent::Page(u8::try_from(page).unwrap_or(u8::MAX)));
    let x = X + W - 110.0;
    let prev = Place { parent: PARENT, id: "daily-panel.page.prev", src: (x, FOOTER, 30.0, 20.0) };
    glass::capsule_button(ui, frame, prev, ("‹", "daily-panel.page", Capsule::Neutral), view.page > 0, page(view.page.saturating_sub(1)));
    let label = format!("{}/{}", view.page + 1, view.pages);
    text_node(ui, frame, ("daily-panel.page", PARENT), (x + 30.0, FOOTER, 50.0, 20.0), (&label, 10.0, theme::LABEL_2), Align2::CENTER_CENTER);
    let next = Place { parent: PARENT, id: "daily-panel.page.next", src: (x + 80.0, FOOTER, 30.0, 20.0) };
    let last = view.pages - 1;
    glass::capsule_button(ui, frame, next, ("›", "daily-panel.page", Capsule::Neutral), view.page < last, page(view.page + 1));
}
