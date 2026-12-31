use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke};
use xlqy_core::wayfinding::places::Here;
use xlqy_testkit::UiNodeKind;

use super::detail_text::{paint_wrapped, source_markup_lines, DetailLine};
use super::npc_link::{self, NpcLine};
use super::widgets::{
    action_capsule, gold_divider, modern_text, quest_scroll_glyph, scroll_chevron, sheet_window,
};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, Capsule};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame};
use crate::ui::{TaskAct, TaskQueryView, TaskView, UiEvent, WindowId};

mod detail;
mod tree;
use detail::draw_detail;
use tree::draw_tree;

/// Spacious obsidian-jade & burnished gold sheet for 任务日志 on the left half
/// of the 800×600 source plane, leaving room for 任务查询 side-by-side.
pub(super) const WINDOW: (f32, f32, f32, f32) = (16.0, 26.0, 366.0, 444.0);
/// Companion 任务查询 sheet positioned cleanly beside 任务日志 with a 12px gutter.
pub(super) const QUERY_WINDOW: (f32, f32, f32, f32) = (394.0, 26.0, 390.0, 444.0);
pub(super) const TEXT: Color32 = theme::LABEL;
const PAD: f32 = 12.0;

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    _assets: &ScreenAssets,
    window: WindowId,
    task: Option<&TaskView>,
    query: Option<&TaskQueryView>,
    here: Here<'_>,
) {
    match window {
        WindowId::Task => {
            if let Some(task) = task {
                task_view(ui, frame, task, here)
            }
        }
        WindowId::TaskQuery => {
            if let Some(query) = query {
                super::query::draw(ui, frame, query)
            }
        }
        _ => {}
    }
}

fn task_view(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &TaskView,
    here: Here<'_>,
) {
    let s = frame.plane.scale;
    let (wx, wy, ww, _) = WINDOW;
    let inner_x = wx + PAD;
    let inner_w = ww - PAD * 2.0;

    sheet_window(ui, frame, "window.Task", WINDOW);
    glass::header(
        ui,
        frame,
        glass::Header {
            parent: "window.Task",
            window: WINDOW,
            icon: Some(quest_scroll_glyph),
            title: xlqy_core::tr!("任务日志"),
            subtitle: (
                xlqy_core::tr!("主线与支线卷宗 · 点击 NPC 自动寻路"),
                theme::LABEL_2,
            ),
            close_id: "window.Task.close",
            close: UiEvent::CloseWindow(WindowId::Task),
            guide: Some(xlqy_core::guide_links::GuideTopic::Quests),
        },
    );

    // Status pill bar: completion counter + collapsible hint
    let completed_count = data
        .quests
        .iter()
        .filter(|quest| quest.status == "已完成")
        .count();
    let count_pill_src = (inner_x, wy + 50.0, 134.0, 20.0);
    let count_pill = frame.rect(
        count_pill_src.0,
        count_pill_src.1,
        count_pill_src.2,
        count_pill_src.3,
    );
    ui.painter().rect_filled(
        count_pill,
        CornerRadius::same((10.0 * s) as u8),
        theme::IOS_ORANGE_SOFT,
    );
    ui.painter().rect_stroke(
        count_pill,
        CornerRadius::same((10.0 * s) as u8),
        Stroke::new(0.8, theme::GLASS_EDGE),
        egui::StrokeKind::Inside,
    );
    modern_text(
        ui,
        frame,
        "tasks.count",
        "window.Task",
        count_pill_src,
        &xlqy_core::tr!("完成任务：{}/{}", completed_count, data.quests.len()),
        9.6,
        theme::GOLD_BRIGHT,
        Align2::CENTER_CENTER,
    );
    glass::text(
        ui,
        frame,
        (inner_x + 142.0, wy + 50.0, inner_w - 142.0, 20.0),
        (
            xlqy_core::tr!("点击分组可折叠 · 滚轮翻页"),
            9.0,
            theme::LABEL_3,
        ),
        Align2::RIGHT_CENTER,
    );

    draw_tree(ui, frame, data);
    draw_detail(ui, frame, data, here);

    // Bottom Action Bar
    gold_divider(ui, frame, inner_x, wy + 402.0, inner_w);
    let btn_w = (inner_w - 20.0) / 3.0;
    let btn_y = wy + 409.0;
    for (index, (label, act, style)) in [
        (xlqy_core::tr!("重置"), TaskAct::Reset, Capsule::Neutral),
        (xlqy_core::tr!("查询"), TaskAct::Query, Capsule::Primary),
        (xlqy_core::tr!("提示"), TaskAct::Hint, Capsule::Neutral),
    ]
    .into_iter()
    .enumerate()
    {
        let event = if act == TaskAct::Reset
            && (data
                .quests
                .get(data.selected)
                .is_none_or(|quest| quest.status == "已完成")
                || data.detail.as_ref().is_some_and(|quest| !xlqy_core::can_give_up(&quest.id)))
        {
            None
        } else {
            Some(UiEvent::TaskAction(act))
        };
        let x = inner_x + index as f32 * (btn_w + 10.0);
        action_capsule(
            ui,
            frame,
            &format!("tasks.action.{index}"),
            "window.Task",
            (x, btn_y, btn_w, 25.0),
            label,
            style,
            event,
        );
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
