//! The list of quests at the top of the window.

use super::*;

#[derive(Clone)]
pub(super) enum TreeRow<'a> {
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

/// The rows of the tree: open quests first, then finished ones.
pub(super) fn tree_rows<'a>(data: &TaskView, collapsed: [bool; 2]) -> Vec<TreeRow<'a>> {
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
    rows
}

/// The list of quests, with folding groups and a wheel.
pub(super) fn draw_tree(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &TaskView,
) {
    let s = frame.plane.scale;
    let (wx, wy, ww, _) = WINDOW;
    let inner_x = wx + PAD;
    let inner_w = ww - PAD * 2.0;
    let collapsed_id = egui::Id::new("tasks.tree.collapsed");
    let mut collapsed = ui
        .ctx()
        .data_mut(|data| data.get_temp::<[bool; 2]>(collapsed_id).unwrap_or([false, false]));
    let rows = tree_rows(data, collapsed);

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
}
