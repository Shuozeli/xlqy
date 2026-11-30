use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::detail_text::{paint_wrapped, source_markup_lines};
use super::npc_link;
use super::widgets::{action, close, image, text, window};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame};
use crate::ui::{
    MapNpcPlacement, TaskAct, TaskQueryView, TaskView, UiEvent, WindowId,
};

pub(super) const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
pub(super) const QUERY_WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
pub(super) const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    window: WindowId,
    task: Option<&TaskView>,
    query: Option<&TaskQueryView>,
    npc_placements: &[MapNpcPlacement],
) {
    match window {
        WindowId::Task => {
            if let Some(task) = task {
                task_view(ui, frame, assets, task, npc_placements)
            }
        }
        WindowId::TaskQuery => {
            if let Some(query) = query {
                super::query::draw(ui, frame, assets, query)
            }
        }
        _ => {}
    }
}

fn task_view(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    data: &TaskView,
    npc_placements: &[MapNpcPlacement],
) {
    window(frame, "window.Task", WINDOW);
    image(
        ui,
        frame,
        assets.image("task_log_panel"),
        "tasks.panel",
        "window.Task",
        "task_log_panel",
        WINDOW,
    );
    close(
        ui,
        frame,
        assets,
        "window.Task",
        (289.0, 28.0, 15.0, 15.0),
        WindowId::Task,
    );
    text(
        ui,
        frame,
        "tasks.count",
        "window.Task",
        (90.0, 50.0, 120.0, 12.0),
        &xlqy_core::tr!(
            "完成任务：{}/{}",
            data.quests
                .iter()
                .filter(|quest| quest.status == "已完成")
                .count(),
            data.quests.len()
        ),
        TEXT,
    );
    #[derive(Clone)]
    enum TreeRow<'a> {
        Group {
            completed: bool,
            heading: &'a str,
            collapsed: bool,
        },
        Category {
            completed: bool,
            first_index: usize,
            depth: usize,
            label: String,
        },
        Quest {
            index: usize,
            depth: usize,
        },
    }

    let collapsed_id = egui::Id::new("tasks.tree.collapsed");
    let mut collapsed = ui
        .ctx()
        .data_mut(|data| data.get_temp::<[bool; 2]>(collapsed_id).unwrap_or([false, false]));
    let mut rows = Vec::new();
    for (group_idx, (status, heading)) in [
        (false, xlqy_core::tr!("未完成任务")),
        (true, xlqy_core::tr!("已完成任务")),
    ]
    .into_iter()
    .enumerate()
    {
        rows.push(TreeRow::Group {
            completed: status,
            heading,
            collapsed: collapsed[group_idx],
        });
        if collapsed[group_idx] {
            continue;
        }
        // Source KmTaskLog::Update: 层次 parents, then the merged 类型 node.
        for row in xlqy_core::task_tree_rows(&data.quests, |quest| {
            (quest.status == "已完成") == status
        }) {
            rows.push(match row {
                xlqy_core::TaskTreeRow::Node {
                    depth,
                    label,
                    first_index,
                } => TreeRow::Category {
                    completed: status,
                    first_index,
                    depth,
                    label,
                },
                xlqy_core::TaskTreeRow::Quest { depth, index } => TreeRow::Quest { index, depth },
            });
        }
    }

    const TREE_VISIBLE: usize = 7;
    let tree_rect = frame.rect(26.0, 68.0, 262.0, TREE_VISIBLE as f32 * 15.0);
    let tree_scroll_id = egui::Id::new("tasks.tree.scroll");
    let max_tree_scroll = rows.len().saturating_sub(TREE_VISIBLE);
    let mut tree_scroll = ui
        .ctx()
        .data_mut(|data| data.get_temp::<usize>(tree_scroll_id).unwrap_or(0))
        .min(max_tree_scroll);
    let wheel_delta = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .filter(|pos| tree_rect.contains(*pos))
            .map(|_| input.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if wheel_delta > 0.0 {
        tree_scroll = tree_scroll.saturating_sub(1);
    } else if wheel_delta < 0.0 {
        tree_scroll = (tree_scroll + 1).min(max_tree_scroll);
    }
    if max_tree_scroll > 0 {
        let up_rect = frame.rect(289.0, 68.0, 12.0, 12.0);
        let down_rect = frame.rect(289.0, 161.0, 12.0, 12.0);
        if frame.interact(ui, "tasks.tree.scroll.up", up_rect).clicked() {
            tree_scroll = tree_scroll.saturating_sub(1);
        }
        if frame.interact(ui, "tasks.tree.scroll.down", down_rect).clicked() {
            tree_scroll = (tree_scroll + 1).min(max_tree_scroll);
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

    for (visible_row, entry) in rows
        .iter()
        .skip(tree_scroll)
        .take(TREE_VISIBLE)
        .enumerate()
    {
        let y = 68.0 + visible_row as f32 * 15.0;
        match entry.clone() {
            TreeRow::Group {
                completed,
                heading,
                collapsed: is_collapsed,
            } => {
                let rect = (26.0, y, 262.0, 15.0);
                let id = if completed {
                    "tasks.group.completed"
                } else {
                    "tasks.group.unfinished"
                };
                if frame
                    .interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3))
                    .clicked()
                {
                    collapsed[usize::from(completed)] = !is_collapsed;
                }
                let glyph = if is_collapsed { "▸" } else { "▾" };
                text(
                    ui,
                    frame,
                    id,
                    "window.Task",
                    rect,
                    &format!("{glyph} {heading}"),
                    egui::Color32::from_rgb(236, 200, 110),
                );
            }
            TreeRow::Category {
                completed,
                first_index,
                depth,
                label,
            } => {
                let indent = depth as f32 * 13.0;
                text(
                    ui,
                    frame,
                    &format!(
                        "tasks.type.{}.{}.{}",
                        if completed { "completed" } else { "unfinished" },
                        depth,
                        first_index
                    ),
                    "window.Task",
                    (38.0 + indent, y, 250.0 - indent, 15.0),
                    &format!("▾ {label}"),
                    TEXT,
                );
            }
            TreeRow::Quest { index, depth } => {
                let quest = &data.quests[index];
                let indent = depth.saturating_sub(1) as f32 * 13.0;
                let rect = (51.0 + indent, y, 237.0 - indent, 15.0);
                let response = frame.interact(
                    ui,
                    &format!("tasks.row.{index}"),
                    frame.rect(rect.0, rect.1, rect.2, rect.3),
                );
                if quest.selected {
                    ui.painter().rect_filled(
                        frame.rect(rect.0, rect.1, rect.2, rect.3),
                        0.0,
                        egui::Color32::from_rgba_unmultiplied(70, 56, 30, 180),
                    );
                }
                if response.clicked() {
                    frame.events.push(UiEvent::SelectTask(index));
                }
                text(
                    ui,
                    frame,
                    &format!("tasks.row.{index}.label"),
                    "window.Task",
                    rect,
                    &format!("· {}", xlqy_core::i18n::display_name(&quest.title)),
                    if quest.status == "进行中" {
                        egui::Color32::from_rgb(236, 200, 110)
                    } else {
                        egui::Color32::from_rgb(150, 210, 130)
                    },
                );
                frame.record(
                    format!("tasks.row.{index}"),
                    "window.Task",
                    UiNodeKind::Button,
                    rect,
                    Vec::new(),
                    Some("typed_ui_event"),
                );
            }
        }
    }
    ui.ctx().data_mut(|data| {
        data.insert_temp(collapsed_id, collapsed);
        data.insert_temp(tree_scroll_id, tree_scroll);
    });
    if let Some(detail) = &data.detail {
        let mut lines = vec![(
            format!("〖{}〗", xlqy_core::i18n::display_name(&detail.title)),
            egui::Color32::from_rgb(236, 200, 110),
        )];
        lines.push((xlqy_core::tr!("任务要求：").into(), egui::Color32::YELLOW));
        lines.extend(
            source_markup_lines(&detail.text)
                .into_iter()
                .map(|line| (line, TEXT)),
        );
        // Source ShowIntro links a step NPC found on the current map.
        let mut links = Vec::new();
        for link in crate::ui::project_task_npc_links(&detail.npc, npc_placements) {
            links.push((lines.len(), link));
            lines.push((String::new(), TEXT));
        }
        if links.is_empty() && !detail.npc.is_empty() {
            lines.push((
                xlqy_core::tr!("相关人物：{}", npc_link::display_names(&detail.npc)),
                egui::Color32::from_rgb(10, 250, 200),
            ));
        }
        // Source ShowIntro 时间 (TaskLog.cpp:281-300): count down locally from
        // the snapshot value; green while time remains, red at 0.
        if let Some(remaining) = detail.timer_remaining_seconds {
            let now = ui.input(|input| input.time);
            let timer_id = egui::Id::new(("tasks.timer", detail.id.as_str()));
            let (base, observed_at) = ui.ctx().data_mut(|data| {
                let entry = data
                    .get_temp::<(i64, f64)>(timer_id)
                    .filter(|(base, _)| *base == remaining)
                    .unwrap_or((remaining, now));
                data.insert_temp(timer_id, entry);
                entry
            });
            let shown = xlqy_core::task_timer_seconds_left(base, now - observed_at);
            lines.push((
                xlqy_core::tr!("剩余时间：{} 秒", shown),
                if shown > 0 {
                    egui::Color32::from_rgb(100, 200, 100)
                } else {
                    egui::Color32::from_rgb(200, 100, 100)
                },
            ));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        for objective in detail
            .objectives
            .iter()
            .filter(|objective| detail.timer_remaining_seconds.is_none() || objective.kind != "timer")
        {
            lines.push((
                format!(
                    "{} ({} / {}) ({})",
                    xlqy_core::i18n::display_name(&objective.target),
                    objective.progress,
                    objective.required.max(1),
                    if objective.complete {
                        xlqy_core::tr!("完成")
                    } else {
                        xlqy_core::tr!("未完成")
                    }
                ),
                if objective.complete {
                    egui::Color32::from_rgb(10, 250, 200)
                } else {
                    egui::Color32::from_rgb(240, 92, 72)
                },
            ));
        }
        if !detail.description.is_empty() {
            lines.push((xlqy_core::tr!("描述：").into(), egui::Color32::YELLOW));
            lines.extend(
                source_markup_lines(&detail.description)
                    .into_iter()
                    .map(|line| (line, TEXT)),
            );
        }
        if !detail.reward_text.is_empty() {
            lines.push((xlqy_core::tr!("奖励：").into(), egui::Color32::YELLOW));
            lines.extend(
                source_markup_lines(&detail.reward_text)
                    .into_iter()
                    .map(|line| (line, egui::Color32::from_rgb(10, 250, 200))),
            );
        } else if detail.reward.exp != 0 || detail.reward.gold != 0 {
            lines.push((
                xlqy_core::tr!(
                    "奖励：经验{}、仙币{}",
                    detail.reward.exp, detail.reward.gold
                ),
                egui::Color32::from_rgb(10, 250, 200),
            ));
        }
        paint_wrapped(ui, frame, &lines, &links, (26.0, 194.0, 260.0, 159.0));
    }
    for (index, (x, label, act)) in [
        (34.0, xlqy_core::tr!("重置"), TaskAct::Reset),
        (118.0, xlqy_core::tr!("查询"), TaskAct::Query),
        (201.0, xlqy_core::tr!("提示"), TaskAct::Hint),
    ]
    .into_iter()
    .enumerate()
    {
        let event = if act == TaskAct::Reset
            && data
                .quests
                .get(data.selected)
                .is_none_or(|quest| quest.status == "已完成")
        {
            None
        } else {
            Some(UiEvent::TaskAction(act))
        };
        action(
            ui,
            frame,
            assets.image("task_action_button"),
            &format!("tasks.action.{index}"),
            "window.Task",
            (x, 361.0, 72.0, 20.0),
            label,
            event,
        );
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
