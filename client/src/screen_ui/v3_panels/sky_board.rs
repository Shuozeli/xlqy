//! 天时灵气 and 秘境传送.

use super::*;
use crate::screen_ui::guide_link;

/// 天时灵气: the drop rates of the hour and the maps with the tide.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_sky_board(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    current_map: &str,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let win_src: SourceRect = (110.0, 76.0, 412.0, 276.0);
    let wp = plane.place_window(win_src);
    let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
    let board = live
        .and_then(|s| s.sky_board.clone())
        .unwrap_or_else(|| SkyBoardUiView {
            period_label: xlqy_core::tr!("同步中...").into(),
            equip_drop_mult: 1.0,
            gold_affix_mult: 1.0,
            rare_drop_mult: 1.0,
            tide_maps: Vec::new(),
            next_rotation_secs: 0,
        });
    egui::Area::new(egui::Id::new("xlqy.v3.sheet.sky_board"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let s = frame.plane.scale;
            let _ = frame.interact(ui, "window.V3SkyBoard", rect);
            frame.record("window.V3SkyBoard", "ui.screen-tree", UiNodeKind::Window, win_src, Vec::new(), None);
            glass::paint_sheet(ui, &frame, win_src);
            paint_modal_header(
                ui,
                &mut frame,
                "window.V3SkyBoard",
                win_src,
                xlqy_core::tr!("打宝指南 · 天时灵气"),
                &board.period_label,
                theme::IOS_GREEN,
                theme::IOS_ORANGE,
                "v3.sky_board.close",
                &mut state.sky_board_open,
                None,
            );
            let mut ftx = win_src.0 + win_src.2 - 216.0;
            for (tid, tlbl, tab_idx, tw) in [
                ("v3.sky.tab.guide", xlqy_core::tr!("找图"), 0u8, 46.0f32),
                ("v3.sky.tab.sky", xlqy_core::tr!("灵气"), 1, 46.0),
                ("v3.sky.tab.tower", xlqy_core::tr!("通天榜"), 2, 54.0),
            ] {
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3SkyBoard",
                    tid,
                    (ftx, win_src.1 + 14.0, tw, 21.0),
                    tlbl,
                    tab_idx == 1,
                    true,
                ) && tab_idx != 1
                {
                    state.open_farm_tab(tab_idx);
                }
                ftx += tw + 5.0;
            }
            // The title ends at the tabs here; the free place is behind them.
            let place = (ftx + 1.0, win_src.1 + 17.5);
            guide_link::draw(ui, &mut frame, "window.V3SkyBoard", xlqy_core::guide_links::GuideTopic::SpiritTide, place);

            let metrics = [
                (xlqy_core::tr!("装备掉率"), format!("{:.2}x", board.equip_drop_mult), theme::IOS_BLUE),
                (xlqy_core::tr!("金词条"), format!("{:.2}x", board.gold_affix_mult), theme::IOS_ORANGE),
                (xlqy_core::tr!("稀有掉落"), format!("{:.2}x", board.rare_drop_mult), theme::IOS_PURPLE),
            ];
            for (i, (lbl, val, col)) in metrics.into_iter().enumerate() {
                let cx = win_src.0 + 16.0 + i as f32 * 128.0;
                let csrc = (cx, win_src.1 + 58.0, 120.0, 50.0);
                fx::paint_ios_card(ui.painter(), frame.rect(csrc.0, csrc.1, csrc.2, csrc.3), 9.0 * s, false);
                glass::text(ui, &frame, (cx + 10.0, csrc.1 + 8.0, 100.0, 14.0), (lbl, 9.2, theme::LABEL_2), Align2::LEFT_CENTER);
                glass::text(ui, &frame, (cx + 10.0, csrc.1 + 25.0, 100.0, 18.0), (&val, 15.0, col), Align2::LEFT_CENTER);
            }

            let tide_title = xlqy_core::tr!(
                "灵气潮汐（{} 后轮换）",
                format_remaining_duration_zh(board.next_rotation_secs)
            );
            glass::label(ui, &frame, (win_src.0 + 16.0, win_src.1 + 118.0, win_src.2 - 32.0, 16.0), &tide_title, 10.0, theme::LABEL_2);

            for (i, (map_name, coord)) in board.tide_maps.iter().take(2).enumerate() {
                let ry = win_src.1 + 140.0 + i as f32 * 40.0;
                let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 34.0);
                fx::paint_ios_card(ui.painter(), frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3), 8.0 * s, false);
                let row_lbl = format!("{} ({}, {}) · 1.3x", xlqy_core::i18n::display_name(map_name), coord[0], coord[1]);
                glass::label(ui, &frame, (rsrc.0 + 12.0, ry, 250.0, 34.0), &row_lbl, 10.2, theme::LABEL);
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3SkyBoard",
                    &format!("v3.sky_board.tide.{i}"),
                    (rsrc.0 + rsrc.2 - 84.0, ry + 6.0, 74.0, 22.0),
                    xlqy_core::tr!("寻路"),
                    false,
                    true,
                ) {
                    let res = click_chat_coord(
                        current_map,
                        &xlqy_core::v3_ui::UiChatCoord {
                            map_name: map_name.clone(),
                            x: coord[0],
                            y: coord[1],
                        },
                    );
                    match res {
                        UiChatCoordClickResult::WalkTo { x, y } => {
                            frame.events.push(UiEvent::MinimapWalk { x, y });
                            state.last_feedback = Some(xlqy_core::tr!(fmt "前往 ({x}, {y})"));
                            state.sky_board_open = false;
                        }
                        UiChatCoordClickResult::UseLandScrollHint(h) => {
                            state.last_feedback = Some(h);
                        }
                    }
                }
            }

            if let Some(foot) = state.last_feedback.as_deref() {
                glass::label(
                    ui,
                    &frame,
                    (win_src.0 + 16.0, win_src.1 + win_src.3 - 28.0, win_src.2 - 32.0, 18.0),
                    foot,
                    9.5,
                    theme::IOS_TEAL,
                );
            }
        });
}

/// 秘境传送: the realms and what they cost.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_secret_realm(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    money: u64,
    server_msg: Option<&(bool, String)>,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let opts = xlqy_core::v3_ui::ordered_realms(live.map_or(&[][..], |s| &s.realm_options));
    let extra = opts.len().saturating_sub(6) as f32 * 40.0;
    let win_src: SourceRect = (116.0, 68.0 - extra / 2.0, 404.0, 332.0 + extra);
    let wp = plane.place_window(win_src);
    let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
    egui::Area::new(egui::Id::new("xlqy.v3.sheet.secret_realm"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let s = frame.plane.scale;
            let _ = frame.interact(ui, "window.V3SecretRealm", rect);
            frame.record("window.V3SecretRealm", "ui.screen-tree", UiNodeKind::Window, win_src, Vec::new(), None);
            glass::paint_sheet(ui, &frame, win_src);
            paint_modal_header(
                ui,
                &mut frame,
                "window.V3SecretRealm",
                win_src,
                xlqy_core::tr!("秘境传送"),
                &xlqy_core::tr!("携带：{}", money_label_text(money)),
                money_color(money),
                theme::IOS_TEAL,
                "v3.secret_realm.close",
                &mut state.secret_realm_open,
                None,
            );

            for (i, opt) in opts.iter().enumerate() {
                let ry = win_src.1 + 56.0 + i as f32 * 40.0;
                let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 34.0);
                fx::paint_ios_card(ui.painter(), frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3), 8.0 * s, false);
                glass::label(ui, &frame, (rsrc.0 + 12.0, ry, 232.0, 34.0), &opt.label, 10.4, theme::LABEL);
                let btn_txt = xlqy_core::tr!("传送 ({})", opt.entry_fee_zh);
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3SecretRealm",
                    &format!("v3.secret_realm.enter.{i}"),
                    (rsrc.0 + rsrc.2 - 104.0, ry + 6.0, 94.0, 22.0),
                    &btn_txt,
                    money >= opt.entry_fee,
                    money >= opt.entry_fee,
                ) {
                    frame.events.push(UiEvent::V3Action(V3ActionRequest::SecretRealmTravel(
                        opt.id.clone(),
                    )));
                    state.secret_realm_open = false;
                }
            }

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
