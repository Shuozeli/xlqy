//! The chosen quest below the list.

use xlqy_core::wayfinding::QuestText;

use super::*;
use crate::screen_ui::tasks::detail_text::Span;

/// The chosen quest: what to do, with whom, and the reward.
pub(super) fn draw_detail(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &TaskView,
    here: Here<'_>,
) {
    let s = frame.plane.scale;
    let (wx, wy, ww, _) = WINDOW;
    let inner_x = wx + PAD;
    let inner_w = ww - PAD * 2.0;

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
        let lines = detail_lines(ui, detail, here);
        paint_wrapped(
            ui,
            frame,
            lines,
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
}

/// The lines of the step's people: a link to everybody the game knows, on
/// whatever map; the others share one plain line.
fn people_lines(quest: &QuestText<'_>, here: Here<'_>) -> Vec<DetailLine> {
    let mut lines = Vec::new();
    let mut unknown = Vec::new();
    for (name, link) in quest.named() {
        let shown = xlqy_core::i18n::display_name(name);
        match link {
            Some(link) => lines.push(DetailLine::Npc(NpcLine {
                shown,
                place: link.place_text(here),
                event: npc_link::go_to(&link),
            })),
            None => unknown.push(shown),
        }
    }
    if !unknown.is_empty() {
        let names = unknown.join("、");
        lines.push(DetailLine::plain(&xlqy_core::tr!("相关人物：{}", names), theme::IOS_TEAL));
    }
    lines
}

/// The text of the chosen quest, line by line.
pub(super) fn detail_lines(
    ui: &egui::Ui,
    detail: &xlqy_core::view::QuestDetailView,
    here: Here<'_>,
) -> Vec<DetailLine> {
    let quest = QuestText {
        quest: &detail.id,
        npc: &detail.npc,
        requirement: &detail.text,
        description: &detail.description,
    };
    let mut lines = vec![DetailLine::plain(
        &format!("〖{}〗", xlqy_core::i18n::display_name(&detail.title)),
        theme::GOLD_BRIGHT,
    )];
    lines.push(DetailLine::plain(xlqy_core::tr!("任务要求："), theme::GOLD_TITLE));
    lines.extend(
        quest.requirement_lines().into_iter().map(|runs| DetailLine::quest(runs, TEXT)),
    );
    lines.extend(people_lines(&quest, here));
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
        lines.push(DetailLine::plain(
            &xlqy_core::tr!("剩余时间：{} 秒", shown),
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
        let colour = if objective.complete { theme::IOS_GREEN } else { theme::IOS_RED };
        let count = format!(
            " ({} / {}) ({})",
            objective.progress,
            objective.required.max(1),
            if objective.complete {
                xlqy_core::tr!("完成")
            } else {
                xlqy_core::tr!("未完成")
            }
        );
        lines.push(DetailLine::Text(vec![
            Span {
                text: xlqy_core::i18n::display_name(&objective.target),
                color: colour,
                link: quest.objective(&objective.target),
            },
            Span { text: count, color: colour, link: None },
        ]));
    }
    if !detail.description.is_empty() {
        lines.push(DetailLine::plain(xlqy_core::tr!("描述："), theme::GOLD_TITLE));
        lines.extend(
            quest.description_lines().into_iter().map(|runs| DetailLine::quest(runs, TEXT)),
        );
    }
    if !detail.reward_text.is_empty() {
        lines.push(DetailLine::plain(xlqy_core::tr!("奖励："), theme::GOLD_TITLE));
        lines.extend(
            source_markup_lines(&detail.reward_text)
                .into_iter()
                .map(|line| DetailLine::plain(&line, theme::IOS_TEAL)),
        );
    } else if detail.reward.exp != 0 || detail.reward.gold != 0 {
        let money_txt = xlqy_core::v3_ui::format_money_zh(detail.reward.gold.max(0) as u64);
        lines.push(DetailLine::plain(
            &xlqy_core::tr!("奖励：经验{}、{}钱", detail.reward.exp, money_txt),
            theme::IOS_TEAL,
        ));
    }
    lines
}
