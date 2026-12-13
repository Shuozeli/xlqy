//! 每日任务: the picks of the day with 选这个 / 交付 / 前往 / 退掉, and the
//! 自选奖励 of finished tasks.

use bevy_egui::egui::{self, Align2};
use xlqy_core::daily_panel::{
    DailyEvent, DailyPanelView, DailyTasksView, RewardPick, TaskCommand, TaskOption, TaskState,
};
use xlqy_testkit::UiNodeKind;

use super::{chip, event, text_node, BOTTOM, PARENT, TOP, W, X};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

const STRIP_H: f32 = 34.0;
const ROW_H: f32 = 39.0;
const ROW_STEP: f32 = 42.0;
const PICKS_TOP: f32 = TOP + STRIP_H + 4.0 + 5.0 * ROW_STEP + 1.0;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    let Some(tasks) = view.tasks.as_ref() else {
        waiting(ui, frame);
        return;
    };
    let head = xlqy_core::tr!("已选 {}/{} · 已完成 {}", tasks.picked, tasks.picks, tasks.done);
    let detail = xlqy_core::tr!("每个：{}，再自选1样，+{}活跃", tasks.reward, tasks.points);
    strip(ui, frame, &head, &detail);
    if tasks.options.is_empty() {
        let text = xlqy_core::tr!("今天先做完旧的每日委托，明天0点换成新的每日任务");
        let src = (X, TOP + 110.0, W, 20.0);
        text_node(ui, frame, ("daily-panel.tasks.empty", PARENT), src, (text, 12.0, theme::LABEL_2), Align2::CENTER_CENTER);
    }
    for (row, option) in tasks.options.iter().enumerate() {
        let y = TOP + STRIP_H + 4.0 + row as f32 * ROW_STEP;
        option_row(ui, frame, option, tasks.pending, (X, y, W, ROW_H));
    }
    for (row, pick) in tasks.rewards.iter().enumerate() {
        reward_row(ui, frame, pick, tasks.pending, PICKS_TOP + row as f32 * 25.0);
    }
    notice(ui, frame, tasks);
}

/// The panel waits for the first status.
pub(super) fn waiting(ui: &egui::Ui, frame: &mut ScreenFrame<'_>) {
    let text = xlqy_core::tr!("正在读取今日日常…");
    let src = (X, TOP + 110.0, W, 20.0);
    text_node(ui, frame, ("daily-panel.empty", PARENT), src, (text, 12.0, theme::LABEL_2), Align2::CENTER_CENTER);
}

/// The summary card over the rows.
pub(super) fn strip(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, head: &str, detail: &str) {
    let src = (X, TOP, W, STRIP_H);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_ios_card(ui.painter(), rect, 10.0 * frame.plane.scale, false);
    let head_src = (X + 12.0, TOP + 7.0, 150.0, 20.0);
    text_node(ui, frame, ("daily-panel.tasks.head", PARENT), head_src, (head, 12.0, theme::LABEL), Align2::LEFT_CENTER);
    let detail_src = (X + 166.0, TOP + 7.0, W - 178.0, 20.0);
    text_node(ui, frame, ("daily-panel.tasks.detail", PARENT), detail_src, (detail, 9.5, theme::LABEL_2), Align2::RIGHT_CENTER);
}

/// The last answer, or where to go.
pub(super) fn notice(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, tasks: &DailyTasksView) {
    if tasks.notice.is_empty() {
        return;
    }
    let src = (X, BOTTOM - 20.0, W, 20.0);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter().rect_filled(rect, egui::CornerRadius::same((6.0 * frame.plane.scale) as u8), theme::WELL_BG);
    let text = (X + 8.0, src.1, W - 16.0, 20.0);
    text_node(ui, frame, ("daily-panel.notice", PARENT), text, (&tasks.notice, 9.5, theme::LABEL), Align2::LEFT_CENTER);
}

pub(super) struct Button<'a> {
    pub(super) parent: &'a str,
    pub(super) id: &'a str,
    pub(super) label: &'a str,
    pub(super) style: Capsule,
    pub(super) enabled: bool,
    pub(super) event: DailyEvent,
}

pub(super) fn button(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, src: SourceRect, b: Button<'_>) {
    let id = format!("{}.{}", b.parent, b.id);
    let place = Place { parent: b.parent, id: &id, src };
    let label = (b.label, "daily-panel.task.action", b.style);
    glass::capsule_button(ui, frame, place, label, b.enabled, event(b.event));
}

fn option_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, option: &TaskOption, pending: bool, src: SourceRect) {
    let (x, y, w, _) = src;
    let id = format!("daily-panel.task.{}", option.index);
    let picked = matches!(option.state, TaskState::Chosen | TaskState::Done);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_ios_card(ui.painter(), rect, 9.0 * frame.plane.scale, false);
    if option.ready() {
        let edge = egui::Stroke::new(1.0, theme::IOS_ORANGE);
        let radius = egui::CornerRadius::same((9.0 * frame.plane.scale) as u8);
        ui.painter().rect_stroke(rect, radius, edge, egui::StrokeKind::Inside);
    }
    let tag = if option.deliver { (theme::IOS_TEAL_SOFT, theme::IOS_TEAL) } else { (theme::IOS_ORANGE_SOFT, theme::IOS_ORANGE) };
    chip(ui, frame, (x + 8.0, y + 6.0, 36.0, 14.0), &option.tag, tag);
    let ink = if option.state == TaskState::Closed { theme::LABEL_3 } else { theme::LABEL };
    glass::text(ui, frame, (x + 50.0, y + 4.0, 180.0, 17.0), (&option.title, 11.0, ink), Align2::LEFT_CENTER);
    let place_src = (x + 10.0, y + 22.0, w - 190.0, 13.0);
    glass::text(ui, frame, place_src, (&option.place, 9.0, theme::LABEL_2), Align2::LEFT_CENTER);
    let hover = frame.rect(place_src.0, place_src.1, place_src.2, place_src.3);
    let _ = frame.interact(ui, &format!("{id}.place"), hover).on_hover_text(&option.place);
    let progress = match (option.deliver, option.state) {
        (_, TaskState::Done) | (false, TaskState::Open | TaskState::Closed) => String::new(),
        (true, _) => xlqy_core::tr!("背包 {}/{}", option.progress, option.required),
        (false, _) => format!("{}/{}", option.progress, option.required),
    };
    let progress_ink = if option.ready() { theme::IOS_GREEN } else { theme::LABEL_2 };
    glass::text(ui, frame, (x + 234.0, y + 4.0, 84.0, 17.0), (&progress, 10.0, progress_ink), Align2::RIGHT_CENTER);
    let state = match option.state {
        TaskState::Open => "open",
        TaskState::Closed => "closed",
        TaskState::Chosen => "chosen",
        TaskState::Done => "done",
    };
    let paint = vec![
        glass::text_trace(&option.title, "daily-panel.task.title", 11.0, ink),
        glass::text_trace(&progress, "daily-panel.task.progress", 10.0, progress_ink),
        glass::text_trace(&option.place, "daily-panel.task.place", 9.0, theme::LABEL_2),
        glass::text_trace(state, "daily-panel.task.state", 0.0, ink),
    ];
    frame.record(&id, PARENT, UiNodeKind::Container, src, paint, None);
    let slot = |from_right: f32| (x + w - from_right * 56.0 - 4.0, y + 9.0, 52.0, 21.0);
    if option.state == TaskState::Done {
        chip(ui, frame, slot(1.0), xlqy_core::tr!("已完成"), (theme::IOS_GREEN_SOFT, theme::IOS_GREEN));
        return;
    }
    if !picked {
        let choose = Button {
            parent: &id,
            id: "choose",
            label: xlqy_core::tr!("选这个"),
            style: Capsule::Primary,
            enabled: option.state == TaskState::Open && !pending,
            event: DailyEvent::Task(TaskCommand::Choose(option.index)),
        };
        button(ui, frame, slot(1.0), choose);
        return;
    }
    let drop = Button {
        parent: &id,
        id: "drop",
        label: xlqy_core::tr!("退掉"),
        style: Capsule::Neutral,
        enabled: !pending,
        event: DailyEvent::Task(TaskCommand::Drop(option.index)),
    };
    button(ui, frame, slot(1.0), drop);
    if let Some(action) = option.go.clone() {
        let go = Button {
            parent: &id,
            id: "go",
            label: xlqy_core::tr!("前往"),
            style: Capsule::Neutral,
            enabled: true,
            event: DailyEvent::Act(action),
        };
        button(ui, frame, slot(2.0), go);
    }
    if option.deliver {
        let deliver = Button {
            parent: &id,
            id: "deliver",
            label: xlqy_core::tr!("交付"),
            style: Capsule::Primary,
            enabled: option.ready() && !pending,
            event: DailyEvent::Task(TaskCommand::Deliver(option.index)),
        };
        button(ui, frame, slot(3.0), deliver);
    }
}

/// 「杀怪自选 ×1」 and its three rewards.
fn reward_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, pick: &RewardPick, pending: bool, y: f32) {
    let id = format!("daily-panel.reward.{}", if pick.deliver { "deliver" } else { "kill" });
    let label = if pick.deliver {
        xlqy_core::tr!("材料自选 ×{}", pick.count)
    } else {
        xlqy_core::tr!("杀怪自选 ×{}", pick.count)
    };
    let src = (X, y, 78.0, 21.0);
    text_node(ui, frame, (&id, PARENT), src, (&label, 10.0, theme::IOS_ORANGE), Align2::LEFT_CENTER);
    let width = (W - 82.0) / pick.choices.len().max(1) as f32;
    for (index, choice) in pick.choices.iter().enumerate() {
        let option = index as u8;
        let choose = Button {
            parent: &id,
            id: &option.to_string(),
            label: choice,
            style: Capsule::Primary,
            enabled: !pending,
            event: DailyEvent::Task(TaskCommand::Pick { deliver: pick.deliver, option }),
        };
        button(ui, frame, (X + 82.0 + index as f32 * width, y, width - 4.0, 21.0), choose);
    }
}
