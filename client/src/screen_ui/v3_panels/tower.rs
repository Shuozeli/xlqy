//! The tower ranking.

use super::*;

/// 通天榜: the ranking of the week.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_tower_ranking(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    server_msg: Option<&(bool, String)>,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let rows = live.map(|s| s.tower_ranks.clone()).unwrap_or_default();
    let win_src: SourceRect = (104.0, 68.0, 440.0, 328.0);
    let wp = plane.place_window(win_src);
    let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
    egui::Area::new(egui::Id::new("xlqy.v3.sheet.tower"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let s = frame.plane.scale;
            let _ = frame.interact(ui, "window.V3Tower", rect);
            frame.record("window.V3Tower", "ui.screen-tree", UiNodeKind::Window, win_src, Vec::new(), None);
            glass::paint_sheet(ui, &frame, win_src);
            paint_modal_header(
                ui,
                &mut frame,
                "window.V3Tower",
                win_src,
                xlqy_core::tr!("打宝指南 · 通天榜"),
                xlqy_core::tr!("周日 24:00 邮件结算"),
                theme::LABEL_2,
                theme::IOS_BLUE,
                "v3.tower.close",
                &mut state.tower_ranking_open,
                Some(xlqy_core::guide_links::GuideTopic::Tower),
            );
            let mut ftx = win_src.0 + win_src.2 - 216.0;
            for (tid, tlbl, tab_idx, tw) in [
                ("v3.tower.tab.guide", xlqy_core::tr!("找图"), 0u8, 46.0f32),
                ("v3.tower.tab.sky", xlqy_core::tr!("灵气"), 1, 46.0),
                ("v3.tower.tab.tower", xlqy_core::tr!("通天榜"), 2, 54.0),
            ] {
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Tower",
                    tid,
                    (ftx, win_src.1 + 14.0, tw, 21.0),
                    tlbl,
                    tab_idx == 2,
                    true,
                ) && tab_idx != 2
                {
                    state.open_farm_tab(tab_idx);
                }
                ftx += tw + 5.0;
            }

            // Fixed action bar (Challenge + Refresh)
            if glass_pill_button(
                ui,
                &mut frame,
                "window.V3Tower",
                "v3.tower.challenge",
                (win_src.0 + 16.0, win_src.1 + 56.0, 118.0, 26.0),
                xlqy_core::tr!("挑战下一层"),
                true,
                true,
            ) {
                frame.events.push(UiEvent::V3Action(V3ActionRequest::TowerChallenge));
            }
            if glass_pill_button(
                ui,
                &mut frame,
                "window.V3Tower",
                "v3.tower.refresh",
                (win_src.0 + 142.0, win_src.1 + 56.0, 68.0, 26.0),
                xlqy_core::tr!("刷新"),
                false,
                true,
            ) {
                frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
            }

            // Ranking rows
            if rows.is_empty() {
                let empty_src = (win_src.0 + 16.0, win_src.1 + 92.0, win_src.2 - 32.0, 44.0);
                fx::paint_ios_card(ui.painter(), frame.rect(empty_src.0, empty_src.1, empty_src.2, empty_src.3), 8.0 * s, false);
                glass::text(
                    ui,
                    &frame,
                    empty_src,
                    (xlqy_core::tr!("本周暂无记录"), 10.2, theme::LABEL_2),
                    Align2::CENTER_CENTER,
                );
            } else {
                for (i, r) in rows.iter().take(5).enumerate() {
                    let ry = win_src.1 + 92.0 + i as f32 * 40.0;
                    let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 34.0);
                    fx::paint_ios_card(ui.painter(), frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3), 8.0 * s, false);
                    let rank_col = match r.rank {
                        1 => theme::IOS_ORANGE,
                        2 => theme::LABEL,
                        3 => theme::IOS_TEAL,
                        _ => theme::LABEL_2,
                    };
                    glass::text(ui, &frame, (rsrc.0 + 10.0, ry, 28.0, 34.0), (&format!("#{}", r.rank), 11.0, rank_col), Align2::LEFT_CENTER);
                    let name_line = xlqy_core::tr!("{} · {} · {}层 ({}s)", r.player_name, xlqy_core::i18n::display_name(&r.profession), r.highest_floor, r.clear_time_secs);
                    glass::label(ui, &frame, (rsrc.0 + 40.0, ry, 185.0, 34.0), &name_line, 10.0, theme::LABEL);
                    glass::text(ui, &frame, (rsrc.0 + 225.0, ry, rsrc.2 - 235.0, 34.0), (&r.weekly_reward_preview, 9.0, theme::IOS_GREEN), Align2::RIGHT_CENTER);
                }
            }

            // Fixed footer status line
            if let Some((ok, msg)) = server_msg {
                glass::label(
                    ui,
                    &frame,
                    (win_src.0 + 16.0, win_src.1 + win_src.3 - 26.0, win_src.2 - 32.0, 18.0),
                    msg,
                    9.5,
                    if *ok { theme::IOS_GREEN } else { theme::IOS_RED },
                );
            }
        });
}
