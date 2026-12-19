use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke};
use xlqy_testkit::UiNodeKind;

use super::detail_text::{paint_wrapped, source_markup_lines};
use super::npc_link;
use super::widgets::{
    action_capsule, gold_divider, modern_text, quest_scroll_glyph, scroll_chevron, sheet_window,
};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, Capsule};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame};
use crate::ui::{MapNpcPlacement, TaskAct, TaskQueryView, TaskView, UiEvent, WindowId};

/// Spacious obsidian-jade & burnished gold sheet for 任务日志 on the left half
/// of the 800×600 source plane, leaving room for 任务查询 side-by-side.
pub(super) const WINDOW: (f32, f32, f32, f32) = (16.0, 26.0, 366.0, 444.0);
/// Companion 任务查询 sheet positioned cleanly beside 任务日志 with a 12px gutter.
pub(super) const QUERY_WINDOW: (f32, f32, f32, f32) = (394.0, 26.0, 390.0, 444.0);
pub(super) const TEXT: Color32 = theme::LABEL;

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    _assets: &ScreenAssets,
    window: WindowId,
    task: Option<&TaskView>,
    query: Option<&TaskQueryView>,
    npc_placements: &[MapNpcPlacement],
) {
    match window {
        WindowId::Task => {
            if let Some(task) = task {
                task_view(ui, frame, task, npc_placements)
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
    npc_placements: &[MapNpcPlacement],
) {
    let s = frame.plane.scale;
    let (wx, wy, ww, _) = WINDOW;
    let pad = 12.0;
    let inner_x = wx + pad;
    let inner_w = ww - pad * 2.0;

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

    // Top Inset Card: Quest Tree
    const TREE_VISIBLE: usize = 7;
    const TREE_ROW_H: f32 = 17.5;
    let tree_card_src = (inner_x, wy + 76.0, inner_w, 134.0);
    let tree_card = frame.rect(
        tree_card_src.0,
        tree_card_src.1,
        tree_card_src.2,
        tree_card_src.3,
    );
    fx::paint_ios_card(ui.painter(), tree_card, 11.0 * s, false);

    let tree_list_x = inner_x + 8.0;
    let tree_list_y = wy + 82.0;
    let tree_list_w = inner_w - 30.0;
    let tree_rect = frame.rect(
        tree_list_x,
        tree_list_y,
        tree_list_w,
        TREE_VISIBLE as f32 * TREE_ROW_H,
    );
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
        let scroll_x = inner_x + inner_w - 20.0;
        if scroll_chevron(ui, frame, "tasks.tree.scroll.up", (scroll_x, tree_list_y, 14.0, 14.0), true) {
            tree_scroll = tree_scroll.saturating_sub(1);
        }
        if scroll_chevron(
            ui,
            frame,
            "tasks.tree.scroll.down",
            (scroll_x, tree_list_y + TREE_VISIBLE as f32 * TREE_ROW_H - 14.0, 14.0, 14.0),
            false,
        ) {
            tree_scroll = (tree_scroll + 1).min(max_tree_scroll);
        }
    }

    for (visible_row, entry) in rows
        .iter()
        .skip(tree_scroll)
        .take(TREE_VISIBLE)
        .enumerate()
    {
        let y = tree_list_y + visible_row as f32 * TREE_ROW_H;
        match entry.clone() {
            TreeRow::Group {
                completed,
                heading,
                collapsed: is_collapsed,
            } => {
                let rect = (tree_list_x, y, tree_list_w, TREE_ROW_H);
                let screen = frame.rect(rect.0, rect.1, rect.2, rect.3);
                let id = if completed {
                    "tasks.group.completed"
                } else {
                    "tasks.group.unfinished"
                };
                let resp = frame.interact(ui, id, screen);
                if resp.hovered() {
                    ui.painter().rect_filled(
                        screen,
                        CornerRadius::same((5.0 * s) as u8),
                        theme::HUD_GLASS_HOVER,
                    );
                }
                if resp.clicked() {
                    collapsed[usize::from(completed)] = !is_collapsed;
                }
                let glyph = if is_collapsed { "▸" } else { "▾" };
                modern_text(
                    ui,
                    frame,
                    id,
                    "window.Task",
                    (rect.0 + 4.0, rect.1, rect.2 - 8.0, rect.3),
                    &format!("{glyph} {heading}"),
                    10.2,
                    theme::GOLD_TITLE,
                    Align2::LEFT_CENTER,
                );
            }
            TreeRow::Category {
                completed,
                first_index,
                depth,
                label,
            } => {
                let indent = depth as f32 * 12.0;
                modern_text(
                    ui,
                    frame,
                    &format!(
                        "tasks.type.{}.{}.{}",
                        if completed { "completed" } else { "unfinished" },
                        depth,
                        first_index
                    ),
                    "window.Task",
                    (tree_list_x + 12.0 + indent, y, tree_list_w - 16.0 - indent, TREE_ROW_H),
                    &format!("▾ {label}"),
                    9.6,
                    theme::LABEL_2,
                    Align2::LEFT_CENTER,
                );
            }
            TreeRow::Quest { index, depth } => {
                let quest = &data.quests[index];
                let indent = depth.saturating_sub(1) as f32 * 12.0;
                let rect = (
                    tree_list_x + 22.0 + indent,
                    y,
                    tree_list_w - 24.0 - indent,
                    TREE_ROW_H,
                );
                let screen = frame.rect(rect.0, rect.1, rect.2, rect.3);
                let response = frame.interact(ui, &format!("tasks.row.{index}"), screen);
                if quest.selected {
                    ui.painter().rect_filled(
                        screen,
                        CornerRadius::same((5.0 * s) as u8),
                        theme::THUMB_BG,
                    );
                    ui.painter().rect_stroke(
                        screen,
                        CornerRadius::same((5.0 * s) as u8),
                        Stroke::new(0.85, theme::GLASS_EDGE),
                        egui::StrokeKind::Inside,
                    );
                } else if response.hovered() {
                    ui.painter().rect_filled(
                        screen,
                        CornerRadius::same((5.0 * s) as u8),
                        theme::HUD_GLASS_HOVER,
                    );
                }
                if response.clicked() {
                    frame.events.push(UiEvent::SelectTask(index));
                }
                let is_active = quest.status == "进行中";
                let dot_color = if is_active {
                    theme::GOLD_BRIGHT
                } else {
                    theme::IOS_GREEN
                };
                ui.painter().circle_filled(
                    Pos2::new(screen.left() + 6.0 * s, screen.center().y),
                    2.2 * s,
                    dot_color,
                );
                modern_text(
                    ui,
                    frame,
                    &format!("tasks.row.{index}.label"),
                    "window.Task",
                    (rect.0 + 13.0, rect.1, rect.2 - 16.0, rect.3),
                    &xlqy_core::i18n::display_name(&quest.title),
                    9.8,
                    if is_active {
                        theme::GOLD_BRIGHT
                    } else {
                        theme::IOS_GREEN
                    },
                    Align2::LEFT_CENTER,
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

    // Middle Inset Card: Quest Detail + NPC Auto-Walk Links
    let detail_card_src = (inner_x, wy + 216.0, inner_w, 180.0);
    let detail_card = frame.rect(
        detail_card_src.0,
        detail_card_src.1,
        detail_card_src.2,
        detail_card_src.3,
    );
    fx::paint_ios_card(ui.painter(), detail_card, 11.0 * s, false);
    glass::label(
        ui,
        frame,
        (inner_x + 10.0, wy + 221.0, inner_w - 20.0, 15.0),
        xlqy_core::tr!("任务详情"),
        10.2,
        theme::GOLD_TITLE,
    );
    gold_divider(ui, frame, inner_x + 10.0, wy + 238.0, inner_w - 20.0);

    if let Some(detail) = &data.detail {
        let mut lines = vec![(
            format!("〖{}〗", xlqy_core::i18n::display_name(&detail.title)),
            theme::GOLD_BRIGHT,
        )];
        lines.push((xlqy_core::tr!("任务要求：").into(), theme::GOLD_TITLE));
        lines.extend(
            source_markup_lines(&detail.text)
                .into_iter()
                .map(|line| (line, TEXT)),
        );
        let mut links = Vec::new();
        for link in crate::ui::project_task_npc_links(&detail.npc, npc_placements) {
            links.push((lines.len(), link));
            lines.push((String::new(), TEXT));
        }
        if links.is_empty() && !detail.npc.is_empty() {
            lines.push((
                xlqy_core::tr!("相关人物：{}", npc_link::display_names(&detail.npc)),
                theme::IOS_TEAL,
            ));
        }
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
                    theme::IOS_GREEN
                } else {
                    theme::IOS_RED
                },
            ));
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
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
                    theme::IOS_GREEN
                } else {
                    theme::IOS_RED
                },
            ));
        }
        if !detail.description.is_empty() {
            lines.push((xlqy_core::tr!("描述：").into(), theme::GOLD_TITLE));
            lines.extend(
                source_markup_lines(&detail.description)
                    .into_iter()
                    .map(|line| (line, TEXT)),
            );
        }
        if !detail.reward_text.is_empty() {
            lines.push((xlqy_core::tr!("奖励：").into(), theme::GOLD_TITLE));
            lines.extend(
                source_markup_lines(&detail.reward_text)
                    .into_iter()
                    .map(|line| (line, theme::IOS_TEAL)),
            );
        } else if detail.reward.exp != 0 || detail.reward.gold != 0 {
            let money_txt = xlqy_core::v3_ui::format_money_zh(detail.reward.gold.max(0) as u64);
            lines.push((
                xlqy_core::tr!("奖励：经验{}、{}钱", detail.reward.exp, money_txt),
                theme::IOS_TEAL,
            ));
        }
        paint_wrapped(
            ui,
            frame,
            &lines,
            &links,
            (inner_x + 10.0, wy + 242.0, inner_w - 32.0, 148.0),
        );
    } else {
        glass::text(
            ui,
            frame,
            (inner_x + 12.0, wy + 296.0, inner_w - 24.0, 20.0),
            (xlqy_core::tr!("请从上方列表选择一条任务查看详情"), 9.8, theme::LABEL_3),
            Align2::CENTER_CENTER,
        );
    }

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
            && data
                .quests
                .get(data.selected)
                .is_none_or(|quest| quest.status == "已完成")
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
