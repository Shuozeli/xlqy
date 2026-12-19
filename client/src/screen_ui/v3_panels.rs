//! XLQY 3.0 "visionOS Dark Glass Lite" UI sheets & Live Activity widget —
//! built strictly with `screen_ui::glass` and `activity_hub::{theme, fx}` so
//! every XLQY 3.0 surface matches `活动中心` and `日常追踪` pixel-for-pixel:
//! - Right-side Live Activity widget (`天时灵气` + `秘境` / `天兽令` / `通天榜`
//!   glass capsules anchored cleanly below `日常追踪`, ZERO top cheat bar!)
//! - Glass Sheet 「天时灵气看板」 (4-layer dynamic multipliers + 90-min 华中
//!   灵气潮汐 countdown + walk-only clickable tide coordinates)
//! - Glass Sheet 「秘境卷轴 · 付费入场」 (real 「钱」 deduction & teleport)
//! - Glass Sheet 「天兽令摇奖轮盘」 (Apple capsule 120 / 25 hard pity bars)
//! - Glass Sheet 「通天塔周排行榜」 (live weekly ranks + floor challenge)
//! - Glass Stall Price Readout pill attached below `WindowId::VendingSeller`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke};
use xlqy_core::v3_ui::{
    click_chat_coord, format_money_zh, format_remaining_duration_zh, money_tier_rgb,
    parse_chat_coords, stall_price_input_readout, GachaWheelUiView, SkyBoardUiView,
    UiChatCoordClickResult, UiEquipFilterState, V3ActionRequest, V3BagTab, V3ItemCategory,
};
#[cfg(test)]
use xlqy_core::v3_ui::{
    filter_equip_entries, filter_stack_entries, SecretRealmOptionView, TowerRankRowUiView,
    UiEquipEntry, UiStackEntry,
};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;

/// Calm Morandi / Titanium tier badge styling for equipment tiers `0..=4`.
pub(crate) fn tier_style(tier: u8) -> (&'static str, Color32, Color32) {
    match tier {
        0 => ("凡器", theme::LABEL_2, theme::PILL_NEUTRAL),
        1 => ("法器", theme::IOS_GREEN, theme::IOS_GREEN_SOFT),
        2 => ("宝器", theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        3 => ("仙器", theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
        _ => ("神器", theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
    }
}

/// Restrained titanium color matching currency magnitude (adapted for Dark Glass).
pub(crate) fn money_color(amount: u64) -> Color32 {
    if amount >= 100_000_000 {
        theme::IOS_ORANGE
    } else if amount >= 10_000 {
        theme::IOS_TEAL
    } else {
        theme::LABEL
    }
}

/// Compact formatted 「钱」 text helper (`亿 / 万 / 千`).
pub(crate) fn money_label_text(amount: u64) -> String {
    format!("{} 钱", format_money_zh(amount))
}

/// Shared UI state owned by `ScreenUiRuntime` for XLQY 3.0 glass sheets and
/// the redesigned Infinite Dual-Region Bag (`WindowId::Inventory`).
pub struct V3HudState {
    pub sky_board_open: bool,
    pub secret_realm_open: bool,
    pub gacha_open: bool,
    pub tower_ranking_open: bool,
    pub titles_open: bool,
    pub title_category_filter: u8,
    pub title_only_owned: bool,
    pub title_page: usize,
    pub active_bag_tab: V3BagTab,
    pub equip_filter: UiEquipFilterState,
    pub equip_bag_page: usize,
    pub selected_equip_uid: Option<u64>,
    pub equip_filter_open: bool,
    pub inventory_sync_open: bool,
    pub item_category: V3ItemCategory,
    pub item_keyword: String,
    pub item_bag_page: usize,
    pub stall_price_draft: String,
    pub last_feedback: Option<String>,
    pub status_requested: bool,
    pub filter_min_tier: u8,
    pub filter_min_affixes: u8,
    pub filter_min_gold_affixes: u8,
}

impl Default for V3HudState {
    fn default() -> Self {
        Self {
            sky_board_open: false,
            secret_realm_open: false,
            gacha_open: false,
            tower_ranking_open: false,
            titles_open: false,
            title_category_filter: 0,
            title_only_owned: false,
            title_page: 0,
            active_bag_tab: V3BagTab::Equipment,
            equip_filter: UiEquipFilterState::default(),
            equip_bag_page: 0,
            selected_equip_uid: None,
            equip_filter_open: false,
            inventory_sync_open: false,
            item_category: V3ItemCategory::All,
            item_keyword: String::new(),
            item_bag_page: 0,
            stall_price_draft: String::new(),
            last_feedback: None,
            status_requested: false,
            filter_min_tier: 2,
            filter_min_affixes: 2,
            filter_min_gold_affixes: 1,
        }
    }
}

/// Paint a crisp rounded glass button pill directly on `ScreenFrame` and return
/// whether it was clicked.
pub(crate) fn glass_pill_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: &str,
    src: SourceRect,
    label: &str,
    primary: bool,
    enabled: bool,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = enabled && resp.hovered();
    let (fill, edge, fg) = if !enabled {
        (theme::WELL_BG, theme::CARD_EDGE, theme::LABEL_3)
    } else if primary {
        (
            if hovered {
                Color32::from_rgb(242, 243, 247)
            } else {
                theme::CTA_BG
            },
            theme::GLASS_SPECULAR,
            theme::CTA_TEXT,
        )
    } else if hovered {
        (theme::HUD_GLASS_HOVER, theme::GLASS_SPECULAR, theme::LABEL)
    } else {
        (theme::PILL_NEUTRAL, theme::CARD_EDGE, theme::LABEL)
    };
    let rad = (rect.height() * 0.5).min(11.0 * s);
    fx::paint_glass_surface(ui.painter(), rect, rad, fill, edge, theme::CARD_SPECULAR, 0.9);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, 9.6),
        fg,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, 9.6, fg)],
        Some("typed_ui_event"),
    );
    enabled && resp.clicked()
}

/// Paint a circular `×` close button that mutates a local modal boolean.
fn modal_close_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: &str,
    window: SourceRect,
    open: &mut bool,
) {
    let s = frame.plane.scale;
    let src = (window.0 + window.2 - 34.0, window.1 + 14.0, 22.0, 22.0);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let fill = if resp.hovered() {
        theme::HUD_GLASS_HOVER
    } else {
        theme::PILL_NEUTRAL
    };
    ui.painter()
        .circle_filled(rect.center(), rect.width() * 0.5, fill);
    ui.painter().circle_stroke(
        rect.center(),
        rect.width() * 0.5,
        Stroke::new(0.9, theme::GLASS_EDGE),
    );
    theme::paint_close_x(
        ui.painter(),
        rect.center(),
        4.2 * s,
        if resp.hovered() {
            Color32::WHITE
        } else {
            theme::LABEL_2
        },
    );
    if resp.clicked() {
        *open = false;
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        Vec::new(),
        Some("local_modal_close"),
    );
}

fn paint_modal_header(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    window: SourceRect,
    title: &str,
    subtitle: &str,
    sub_color: Color32,
    accent: Color32,
    close_id: &str,
    open: &mut bool,
) {
    let (wx, wy, ww, _) = window;
    let icon_rect = frame.rect(wx + 14.0, wy + 12.0, 26.0, 26.0);
    fx::paint_squircle_icon(ui.painter(), icon_rect, theme::PILL_NEUTRAL, |p, c, r| {
        p.circle_stroke(c, r * 0.56, Stroke::new(1.5, accent));
        p.circle_filled(c, r * 0.22, accent);
    });
    let tx = wx + 48.0;
    let tw = ww - 92.0;
    glass::text(
        ui,
        frame,
        (tx, wy + 11.0, tw, 16.0),
        (title, 13.5, theme::LABEL),
        Align2::LEFT_CENTER,
    );
    glass::text(
        ui,
        frame,
        (tx, wy + 27.0, tw, 13.0),
        (subtitle, 9.5, sub_color),
        Align2::LEFT_CENTER,
    );
    modal_close_button(ui, frame, parent, close_id, window, open);
    let sep_y = frame.rect(wx, wy + 46.0, ww, 1.0).top();
    let left = frame.rect(wx + 14.0, wy + 46.0, ww - 28.0, 1.0).left();
    let right = frame.rect(wx + 14.0, wy + 46.0, ww - 28.0, 1.0).right();
    ui.painter()
        .line_segment([Pos2::new(left, sep_y), Pos2::new(right, sep_y)], Stroke::new(1.0, theme::SEPARATOR));
}

/// Draw the right-side XLQY 3.0 Live Activity Glass Widget (exact visual twin
/// of `日常追踪`, anchored cleanly below it on the right rail — ZERO top bar!)
/// and any open XLQY 3.0 visionOS Glass Sheet modals.
pub fn draw_v3_hud_overlay(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: &xlqy_core::WorldSnapshot,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    if !state.status_requested {
        state.status_requested = true;
        events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let money = world.char.gold.max(0) as u64;
    let current_map = world.char.map.as_str();

    // 1. Right-side Live Activity Glass Card (anchored right below 日常追踪 at x=630, y=236)
    let widget_src: SourceRect = (630.0, 236.0, 166.0, 56.0);
    let widget_plane = plane.place_window(widget_src);
    let wrect = widget_plane.rect(widget_src.0, widget_src.1, widget_src.2, widget_src.3);
    egui::Area::new(egui::Id::new("xlqy.v3.live_widget"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(wrect.min)
        .show(ctx, |ui| {
            ui.set_min_size(wrect.size());
            let mut frame = ScreenFrame::new(widget_plane, interactive_rects, events, trace);
            let s = frame.plane.scale;
            let panel = frame.rect(widget_src.0, widget_src.1, widget_src.2, widget_src.3);
            fx::paint_drop_shadow(ui.painter(), panel, 12.0 * s, 5.0 * s);
            fx::paint_glass_surface(
                ui.painter(),
                panel,
                12.0 * s,
                theme::SHEET_BG,
                theme::GLASS_EDGE,
                theme::GLASS_SPECULAR,
                1.0,
            );
            frame.record(
                "v3.widget",
                "ui.screen-tree",
                UiNodeKind::Container,
                widget_src,
                Vec::new(),
                None,
            );

            // Top row: 天时灵气 live multiplier button
            let (period_lbl, mult) = live
                .as_ref()
                .and_then(|st| st.sky_board.as_ref())
                .map(|b| (b.period_label.as_str(), b.equip_drop_mult))
                .unwrap_or(("天时灵气", 1.0));
            let top_src: SourceRect = (widget_src.0 + 4.0, widget_src.1 + 4.0, widget_src.2 - 8.0, 22.0);
            let top_rect = frame.rect(top_src.0, top_src.1, top_src.2, top_src.3);
            let top_resp = frame.interact(ui, "v3.widget.sky_board", top_rect);
            if top_resp.hovered() || state.sky_board_open {
                ui.painter().rect_filled(
                    top_rect,
                    CornerRadius::same((7.0 * s) as u8),
                    if state.sky_board_open {
                        theme::HUD_GLASS_ACTIVE
                    } else {
                        theme::CARD_HOVER
                    },
                );
            }
            ui.painter().circle_filled(
                Pos2::new(top_rect.left() + 8.0 * s, top_rect.center().y),
                2.5 * s,
                theme::IOS_ORANGE,
            );
            glass::text(
                ui,
                &frame,
                (top_src.0 + 15.0, top_src.1, 88.0, top_src.3),
                (period_lbl, 9.8, theme::LABEL),
                Align2::LEFT_CENTER,
            );
            let mult_badge = format!("{mult:.2}x");
            glass::text(
                ui,
                &frame,
                (top_src.0 + 102.0, top_src.1, 52.0, top_src.3),
                (&mult_badge, 9.2, theme::IOS_GREEN),
                Align2::RIGHT_CENTER,
            );
            frame.record(
                "v3.widget.sky_board",
                "v3.widget",
                UiNodeKind::Button,
                top_src,
                vec![glass::text_trace(period_lbl, "v3.widget.sky_board", 9.8, theme::LABEL)],
                Some("local_modal_toggle"),
            );
            if top_resp.clicked() {
                state.sky_board_open = !state.sky_board_open;
                frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
            }

            // Bottom row: 4 sleek glass capsules (秘境 | 天兽令 | 通天榜 | 称号)
            let row_y = widget_src.1 + 30.0;
            let pills: [(&str, &str, f32, bool); 4] = [
                ("v3.widget.secret_realm", "秘境", 34.0, state.secret_realm_open),
                ("v3.widget.gacha", "天兽令", 42.0, state.gacha_open),
                ("v3.widget.tower", "通天榜", 42.0, state.tower_ranking_open),
                ("v3.widget.titles", xlqy_core::tr!("称号"), 34.0, state.titles_open),
            ];
            let mut px = widget_src.0 + 4.0;
            for (idx, (id, lbl, pill_w, active)) in pills.into_iter().enumerate() {
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "v3.widget",
                    id,
                    (px, row_y, pill_w, 20.0),
                    lbl,
                    active,
                    true,
                ) {
                    match idx {
                        0 => state.secret_realm_open = !state.secret_realm_open,
                        1 => state.gacha_open = !state.gacha_open,
                        2 => state.tower_ranking_open = !state.tower_ranking_open,
                        _ => state.titles_open = !state.titles_open,
                    }
                    frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
                }
                px += pill_w + 2.0;
            }
        });

    let server_msg = live
        .as_ref()
        .filter(|s| !s.message.is_empty())
        .map(|s| (s.ok, s.message.clone()));

    // 2. Glass Sheet: 天时灵气看板
    if state.sky_board_open {
        let win_src: SourceRect = (110.0, 76.0, 412.0, 276.0);
        let wp = plane.place_window(win_src);
        let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
        let board = live
            .as_ref()
            .and_then(|s| s.sky_board.clone())
            .unwrap_or_else(|| SkyBoardUiView {
                period_label: "正在同步天时灵气...".into(),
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
                    "天时灵气看板",
                    &format!("{} · 4层动态爆率与90分钟华中灵气潮汐", board.period_label),
                    theme::IOS_GREEN,
                    theme::IOS_ORANGE,
                    "v3.sky_board.close",
                    &mut state.sky_board_open,
                );

                // 3-metric Apple grouped stat cards
                let metrics = [
                    ("装备掉率", format!("{:.2}x", board.equip_drop_mult), theme::IOS_BLUE),
                    ("金词条权重", format!("{:.2}x", board.gold_affix_mult), theme::IOS_ORANGE),
                    ("稀有掉落", format!("{:.2}x", board.rare_drop_mult), theme::IOS_PURPLE),
                ];
                for (i, (lbl, val, col)) in metrics.into_iter().enumerate() {
                    let cx = win_src.0 + 16.0 + i as f32 * 128.0;
                    let csrc = (cx, win_src.1 + 58.0, 120.0, 50.0);
                    fx::paint_ios_card(ui.painter(), frame.rect(csrc.0, csrc.1, csrc.2, csrc.3), 9.0 * s, false);
                    glass::text(ui, &frame, (cx + 10.0, csrc.1 + 8.0, 100.0, 14.0), (lbl, 9.2, theme::LABEL_2), Align2::LEFT_CENTER);
                    glass::text(ui, &frame, (cx + 10.0, csrc.1 + 25.0, 100.0, 18.0), (&val, 15.0, col), Align2::LEFT_CENTER);
                }

                // Luck Tide section
                let tide_title = format!(
                    "当前华中「灵气潮汐」爆发图（{} 后轮换）",
                    format_remaining_duration_zh(board.next_rotation_secs)
                );
                glass::label(ui, &frame, (win_src.0 + 16.0, win_src.1 + 118.0, win_src.2 - 32.0, 16.0), &tide_title, 10.0, theme::LABEL_2);

                for (i, (map_name, coord)) in board.tide_maps.iter().take(2).enumerate() {
                    let ry = win_src.1 + 140.0 + i as f32 * 40.0;
                    let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 34.0);
                    fx::paint_ios_card(ui.painter(), frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3), 8.0 * s, false);
                    let row_lbl = format!("{}（{}, {}） · 金词条与稀有掉落 1.3x", map_name, coord[0], coord[1]);
                    glass::label(ui, &frame, (rsrc.0 + 12.0, ry, 250.0, 34.0), &row_lbl, 10.2, theme::LABEL);
                    if glass_pill_button(
                        ui,
                        &mut frame,
                        "window.V3SkyBoard",
                        &format!("v3.sky_board.tide.{i}"),
                        (rsrc.0 + rsrc.2 - 84.0, ry + 6.0, 74.0, 22.0),
                        "同图寻路",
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
                                state.last_feedback = Some(format!("同图自动寻路至 ({x}, {y})"));
                                state.sky_board_open = false;
                            }
                            UiChatCoordClickResult::UseLandScrollHint(h) => {
                                state.last_feedback = Some(h);
                            }
                        }
                    }
                }

                // Fixed footer hint
                let foot = state
                    .last_feedback
                    .as_deref()
                    .unwrap_or(xlqy_core::i18n::tr_ui(
                        "提示：华中地图禁止挂机与免死丹生效，高收益手动刷宝",
                    ));
                glass::label(
                    ui,
                    &frame,
                    (win_src.0 + 16.0, win_src.1 + win_src.3 - 28.0, win_src.2 - 32.0, 18.0),
                    foot,
                    9.5,
                    theme::IOS_TEAL,
                );
            });
    }

    // 3. Glass Sheet: 秘境卷轴（付费入场）
    if state.secret_realm_open {
        let mut opts = live
            .as_ref()
            .map(|s| s.realm_options.clone())
            .unwrap_or_default();
        for o in &mut opts {
            o.affordable = money >= o.entry_fee;
        }
        let win_src: SourceRect = (116.0, 68.0, 404.0, 332.0);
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
                    "秘境卷轴 · 付费入场",
                    &format!("当前携带：{} · 永久卷轴按次扣钱传送", money_label_text(money)),
                    money_color(money),
                    theme::IOS_TEAL,
                    "v3.secret_realm.close",
                    &mut state.secret_realm_open,
                );

                for (i, opt) in opts.iter().take(6).enumerate() {
                    let ry = win_src.1 + 56.0 + i as f32 * 40.0;
                    let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 34.0);
                    fx::paint_ios_card(ui.painter(), frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3), 8.0 * s, false);
                    glass::label(ui, &frame, (rsrc.0 + 12.0, ry, 232.0, 34.0), &opt.label, 10.4, theme::LABEL);
                    let btn_txt = format!("进入 ({} 钱)", opt.entry_fee_zh);
                    if glass_pill_button(
                        ui,
                        &mut frame,
                        "window.V3SecretRealm",
                        &format!("v3.secret_realm.enter.{i}"),
                        (rsrc.0 + rsrc.2 - 114.0, ry + 6.0, 104.0, 22.0),
                        &btn_txt,
                        opt.affordable,
                        opt.affordable,
                    ) {
                        frame.events.push(UiEvent::V3Action(V3ActionRequest::SecretRealmTravel(
                            opt.id.clone(),
                        )));
                    }
                }

                if let Some((ok, ref msg)) = server_msg {
                    glass::label(
                        ui,
                        &frame,
                        (win_src.0 + 16.0, win_src.1 + win_src.3 - 26.0, win_src.2 - 32.0, 18.0),
                        msg,
                        9.5,
                        if ok { theme::IOS_GREEN } else { theme::IOS_RED },
                    );
                }
            });
    }

    // 4. Glass Sheet: 天兽令摇奖轮盘
    if state.gacha_open {
        let gacha_view = live
            .as_ref()
            .and_then(|s| s.gacha.clone())
            .unwrap_or_else(|| GachaWheelUiView {
                token_count: 0,
                mythic_pity: 0,
                mythic_hard_pity: 120,
                rare_pity: 0,
                rare_hard_pity: 25,
                last_reward: None,
            });
        let win_src: SourceRect = (128.0, 86.0, 388.0, 266.0);
        let wp = plane.place_window(win_src);
        let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
        egui::Area::new(egui::Id::new("xlqy.v3.sheet.gacha"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
                let s = frame.plane.scale;
                let _ = frame.interact(ui, "window.V3Gacha", rect);
                frame.record("window.V3Gacha", "ui.screen-tree", UiNodeKind::Window, win_src, Vec::new(), None);
                glass::paint_sheet(ui, &frame, win_src);
                paint_modal_header(
                    ui,
                    &mut frame,
                    "window.V3Gacha",
                    win_src,
                    "天兽令摇奖轮盘",
                    &format!("当前拥有天兽令：{} 枚（可自由摆摊交易）", gacha_view.token_count),
                    theme::IOS_ORANGE,
                    theme::IOS_ORANGE,
                    "v3.gacha.close",
                    &mut state.gacha_open,
                );

                // Pity card 1: 传世神兽 120 硬保底
                let c1 = (win_src.0 + 16.0, win_src.1 + 58.0, win_src.2 - 32.0, 44.0);
                fx::paint_ios_card(ui.painter(), frame.rect(c1.0, c1.1, c1.2, c1.3), 9.0 * s, false);
                glass::label(ui, &frame, (c1.0 + 12.0, c1.1 + 6.0, 200.0, 14.0), "传世神兽大保底（冬/启娴仙子·雪刃虎·金猪·齐天大圣·高乐）", 9.4, theme::LABEL);
                glass::text(
                    ui,
                    &frame,
                    (c1.0 + c1.2 - 74.0, c1.1 + 6.0, 62.0, 14.0),
                    (&format!("{} / {}", gacha_view.mythic_pity, gacha_view.mythic_hard_pity), 9.6, theme::IOS_ORANGE),
                    Align2::RIGHT_CENTER,
                );
                let m_ratio = (gacha_view.mythic_pity as f32) / (gacha_view.mythic_hard_pity.max(1) as f32);
                fx::paint_ios_bar(ui.painter(), frame.rect(c1.0 + 12.0, c1.1 + 27.0, c1.2 - 24.0, 7.0), m_ratio, theme::IOS_ORANGE);

                // Pity card 2: 珍稀灵兽 25 小保底
                let c2 = (win_src.0 + 16.0, win_src.1 + 110.0, win_src.2 - 32.0, 44.0);
                fx::paint_ios_card(ui.painter(), frame.rect(c2.0, c2.1, c2.2, c2.3), 9.0 * s, false);
                glass::label(ui, &frame, (c2.0 + 12.0, c2.1 + 6.0, 200.0, 14.0), "珍稀灵兽小保底", 9.4, theme::LABEL);
                glass::text(
                    ui,
                    &frame,
                    (c2.0 + c2.2 - 74.0, c2.1 + 6.0, 62.0, 14.0),
                    (&format!("{} / {}", gacha_view.rare_pity, gacha_view.rare_hard_pity), 9.6, theme::IOS_BLUE),
                    Align2::RIGHT_CENTER,
                );
                let r_ratio = (gacha_view.rare_pity as f32) / (gacha_view.rare_hard_pity.max(1) as f32);
                fx::paint_ios_bar(ui.painter(), frame.rect(c2.0 + 12.0, c2.1 + 27.0, c2.2 - 24.0, 7.0), r_ratio, theme::IOS_BLUE);

                // Last reward + feedback (fixed height slot, never shifts the pull CTA!)
                let reward_line = gacha_view
                    .last_reward
                    .as_deref()
                    .map(|r| format!("上次获得：{r}"))
                    .or_else(|| server_msg.as_ref().map(|(_, m)| m.clone()))
                    .unwrap_or_else(|| "每次消耗 1 枚天兽令，保底进度永久跨重启保留".into());
                glass::label(
                    ui,
                    &frame,
                    (win_src.0 + 16.0, win_src.1 + 164.0, win_src.2 - 32.0, 22.0),
                    &reward_line,
                    10.2,
                    theme::IOS_GREEN,
                );

                // Fixed-position Platinum CTA Pull Button
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Gacha",
                    "v3.gacha.pull",
                    (win_src.0 + 16.0, win_src.1 + 206.0, win_src.2 - 32.0, 32.0),
                    "消耗 1 枚天兽令摇奖",
                    gacha_view.token_count > 0,
                    gacha_view.token_count > 0,
                ) {
                    frame.events.push(UiEvent::V3Action(V3ActionRequest::GachaPull));
                }
            });
    }

    // 5. Glass Sheet: 通天塔周排行榜
    if state.tower_ranking_open {
        let rows = live.as_ref().map(|s| s.tower_ranks.clone()).unwrap_or_default();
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
                    "通天塔周排行榜",
                    "每周日 24:00 自动邮件结算 · 天兽令 + 神器碎片 + 强化宝石 + 钱",
                    theme::LABEL_2,
                    theme::IOS_BLUE,
                    "v3.tower.close",
                    &mut state.tower_ranking_open,
                );

                // Fixed action bar (Challenge + Refresh)
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Tower",
                    "v3.tower.challenge",
                    (win_src.0 + 16.0, win_src.1 + 56.0, 146.0, 26.0),
                    "挑战通天塔下一层",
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
                    (win_src.0 + 170.0, win_src.1 + 56.0, 74.0, 26.0),
                    "刷新榜单",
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
                        ("本周尚无登榜记录，点击上方按钮挑战冲榜！", 10.2, theme::LABEL_2),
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
                        let name_line = format!("{} · {} · {}层 ({}s)", r.player_name, r.profession, r.highest_floor, r.clear_time_secs);
                        glass::label(ui, &frame, (rsrc.0 + 40.0, ry, 185.0, 34.0), &name_line, 10.0, theme::LABEL);
                        glass::text(ui, &frame, (rsrc.0 + 225.0, ry, rsrc.2 - 235.0, 34.0), (&r.weekly_reward_preview, 9.0, theme::IOS_GREEN), Align2::RIGHT_CENTER);
                    }
                }

                // Fixed footer status line
                if let Some((ok, ref msg)) = server_msg {
                    glass::label(
                        ui,
                        &frame,
                        (win_src.0 + 16.0, win_src.1 + win_src.3 - 26.0, win_src.2 - 32.0, 18.0),
                        msg,
                        9.5,
                        if ok { theme::IOS_GREEN } else { theme::IOS_RED },
                    );
                }
            });
    }

    // 5b. Glass Sheet: 称号图鉴（收集即生效 · 佩戴仅换外观 · 绝无付费续费）
    if state.titles_open {
        let win_src: SourceRect = (112.0, 42.0, 488.0, 448.0);
        let wp = plane.place_window(win_src);
        let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);
        let all_titles = live
            .as_ref()
            .map(|s| s.titles.clone())
            .unwrap_or_default();
        let milestones = live
            .as_ref()
            .map(|s| s.title_milestones.clone())
            .unwrap_or_default();
        let owned_count = live.as_ref().map(|s| s.title_owned_count).unwrap_or(0);
        let equipped_name = live
            .as_ref()
            .map(|s| s.equipped_title_name.clone())
            .unwrap_or_else(|| world.char.active_title.clone());
        let equipped_tier = live
            .as_ref()
            .map(|s| s.equipped_title_tier)
            .unwrap_or(world.char.active_title_tier);
        let total_bonus_summary = live
            .as_ref()
            .map(|s| s.title_total_bonus_summary.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| xlqy_core::tr!("暂无加成").to_string());

        let title_tier_badge = |tier: u8| -> (&'static str, Color32, Color32) {
            match tier {
                0 => (xlqy_core::tr!("凡"), theme::LABEL_2, theme::PILL_NEUTRAL),
                1 => (xlqy_core::tr!("法"), theme::IOS_GREEN, theme::IOS_GREEN_SOFT),
                2 => (xlqy_core::tr!("宝"), theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
                3 => (xlqy_core::tr!("仙"), theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
                _ => (xlqy_core::tr!("神"), theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
            }
        };

        egui::Area::new(egui::Id::new("xlqy.v3.sheet.titles"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
                let s = frame.plane.scale;
                let _ = frame.interact(ui, "window.V3Titles", rect);
                frame.record(
                    "window.V3Titles",
                    "ui.screen-tree",
                    UiNodeKind::Window,
                    win_src,
                    Vec::new(),
                    None,
                );
                glass::paint_sheet(ui, &frame, win_src);
                paint_modal_header(
                    ui,
                    &mut frame,
                    "window.V3Titles",
                    win_src,
                    xlqy_core::tr!("称号图鉴"),
                    xlqy_core::tr!("收集即激活被动属性 · 佩戴仅换头顶外观 · 竞技称号纯玩法角逐"),
                    theme::IOS_TEAL,
                    theme::IOS_ORANGE,
                    "v3.titles.close",
                    &mut state.titles_open,
                );

                // Hero summary card: worn overhead preview + total passive bonuses
                let hero_src: SourceRect = (win_src.0 + 16.0, win_src.1 + 54.0, win_src.2 - 32.0, 48.0);
                fx::paint_ios_card(
                    ui.painter(),
                    frame.rect(hero_src.0, hero_src.1, hero_src.2, hero_src.3),
                    9.0 * s,
                    false,
                );
                let (worn_text, worn_col) = if equipped_name.is_empty() {
                    (xlqy_core::tr!("头顶称号：已隐藏").to_string(), theme::LABEL_2)
                } else {
                    let (_, col, _) = title_tier_badge(equipped_tier);
                    (format!("【{equipped_name}】"), col)
                };
                glass::text(
                    ui,
                    &frame,
                    (hero_src.0 + 12.0, hero_src.1 + 5.0, 158.0, 18.0),
                    (&worn_text, 11.2, worn_col),
                    Align2::LEFT_CENTER,
                );
                let collected_line =
                    xlqy_core::tr!("图鉴收集：{} / {}", owned_count, all_titles.len());
                glass::text(
                    ui,
                    &frame,
                    (hero_src.0 + 12.0, hero_src.1 + 25.0, 158.0, 16.0),
                    (&collected_line, 9.2, theme::LABEL_2),
                    Align2::LEFT_CENTER,
                );
                if !equipped_name.is_empty()
                    && glass_pill_button(
                        ui,
                        &mut frame,
                        "window.V3Titles",
                        "v3.titles.unequip",
                        (hero_src.0 + 172.0, hero_src.1 + 13.0, 62.0, 22.0),
                        xlqy_core::tr!("隐藏头顶"),
                        false,
                        true,
                    )
                {
                    frame
                        .events
                        .push(UiEvent::V3Action(V3ActionRequest::EquipTitle(String::new())));
                }
                glass::text(
                    ui,
                    &frame,
                    (hero_src.0 + 240.0, hero_src.1 + 6.0, hero_src.2 - 252.0, 16.0),
                    (xlqy_core::tr!("当前生效总被动属性（含图鉴里程碑）"), 8.6, theme::LABEL_3),
                    Align2::RIGHT_CENTER,
                );
                glass::text(
                    ui,
                    &frame,
                    (hero_src.0 + 240.0, hero_src.1 + 24.0, hero_src.2 - 252.0, 18.0),
                    (&total_bonus_summary, 9.4, theme::IOS_GREEN),
                    Align2::RIGHT_CENTER,
                );

                // Collection gallery milestone strip (3 / 6 / 10 / 15 / 20)
                let ms_y = win_src.1 + 108.0;
                let ms_count = milestones.len().clamp(1, 5);
                let gap = 4.0;
                let ms_w = ((win_src.2 - 32.0) - gap * (ms_count as f32 - 1.0)) / ms_count as f32;
                for (i, m) in milestones.iter().take(5).enumerate() {
                    let mx = win_src.0 + 16.0 + i as f32 * (ms_w + gap);
                    let msrc = (mx, ms_y, ms_w, 42.0);
                    let mrect = frame.rect(msrc.0, msrc.1, msrc.2, msrc.3);
                    fx::paint_glass_surface(
                        ui.painter(),
                        mrect,
                        7.0 * s,
                        if m.reached { theme::IOS_ORANGE_SOFT } else { theme::WELL_BG },
                        if m.reached { theme::IOS_ORANGE } else { theme::CARD_EDGE },
                        theme::CARD_SPECULAR,
                        0.9,
                    );
                    let head = xlqy_core::tr!("{}个·{}", m.required_count, m.label);
                    glass::text(
                        ui,
                        &frame,
                        (msrc.0 + 4.0, msrc.1 + 4.0, msrc.2 - 8.0, 16.0),
                        (&head, 8.8, if m.reached { theme::IOS_ORANGE } else { theme::LABEL_2 }),
                        Align2::CENTER_CENTER,
                    );
                    glass::text(
                        ui,
                        &frame,
                        (msrc.0 + 4.0, msrc.1 + 22.0, msrc.2 - 8.0, 16.0),
                        (
                            &m.bonus_summary,
                            8.0,
                            if m.reached { theme::IOS_GREEN } else { theme::LABEL_3 },
                        ),
                        Align2::CENTER_CENTER,
                    );
                }

                // Category tabs + owned-only toggle
                let tab_y = win_src.1 + 156.0;
                let cat_tabs: [(u8, &str); 6] = [
                    (0, xlqy_core::tr!("全部")),
                    (1, xlqy_core::tr!("打宝")),
                    (2, xlqy_core::tr!("周榜")),
                    (3, xlqy_core::tr!("宠骑")),
                    (4, xlqy_core::tr!("经商")),
                    (5, xlqy_core::tr!("成长")),
                ];
                for (i, (code, lbl)) in cat_tabs.into_iter().enumerate() {
                    let tx = win_src.0 + 16.0 + i as f32 * 60.0;
                    if glass_pill_button(
                        ui,
                        &mut frame,
                        "window.V3Titles",
                        &format!("v3.titles.cat.{code}"),
                        (tx, tab_y, 56.0, 22.0),
                        lbl,
                        state.title_category_filter == code,
                        true,
                    ) {
                        state.title_category_filter = code;
                        state.title_page = 0;
                    }
                }
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Titles",
                    "v3.titles.only_owned",
                    (win_src.0 + win_src.2 - 104.0, tab_y, 88.0, 22.0),
                    if state.title_only_owned {
                        xlqy_core::tr!("仅已解锁")
                    } else {
                        xlqy_core::tr!("仅看已解锁")
                    },
                    state.title_only_owned,
                    true,
                ) {
                    state.title_only_owned = !state.title_only_owned;
                    state.title_page = 0;
                }

                // Filtered paginated list (4 rows per page, crisp zero-overlap layout)
                let filtered: Vec<_> = all_titles
                    .iter()
                    .filter(|t| {
                        (state.title_category_filter == 0 || t.category == state.title_category_filter)
                            && (!state.title_only_owned || t.owned)
                    })
                    .collect();
                let page_size = 4usize;
                let total_pages = filtered.len().div_ceil(page_size).max(1);
                if state.title_page >= total_pages {
                    state.title_page = total_pages - 1;
                }
                let start = state.title_page * page_size;
                let page_slice = &filtered[start..filtered.len().min(start + page_size)];

                if page_slice.is_empty() {
                    let empty_src = (win_src.0 + 16.0, win_src.1 + 186.0, win_src.2 - 32.0, 52.0);
                    fx::paint_ios_card(
                        ui.painter(),
                        frame.rect(empty_src.0, empty_src.1, empty_src.2, empty_src.3),
                        8.0 * s,
                        false,
                    );
                    glass::text(
                        ui,
                        &frame,
                        empty_src,
                        (xlqy_core::tr!("当前筛选下暂无称号记录"), 10.0, theme::LABEL_2),
                        Align2::CENTER_CENTER,
                    );
                } else {
                    for (idx, entry) in page_slice.iter().enumerate() {
                        let ry = win_src.1 + 186.0 + idx as f32 * 54.0;
                        let rsrc = (win_src.0 + 16.0, ry, win_src.2 - 32.0, 48.0);
                        fx::paint_ios_card(
                            ui.painter(),
                            frame.rect(rsrc.0, rsrc.1, rsrc.2, rsrc.3),
                            8.0 * s,
                            entry.equipped,
                        );
                        let (t_lbl, t_fg, t_bg) = title_tier_badge(entry.tier);
                        let badge_rect = frame.rect(rsrc.0 + 8.0, ry + 7.0, 24.0, 16.0);
                        ui.painter().rect_filled(badge_rect, CornerRadius::same((5.0 * s) as u8), t_bg);
                        glass::text(
                            ui,
                            &frame,
                            (rsrc.0 + 8.0, ry + 7.0, 24.0, 16.0),
                            (t_lbl, 8.8, t_fg),
                            Align2::CENTER_CENTER,
                        );
                        let name_plate = format!("【{}】", entry.name);
                        glass::text(
                            ui,
                            &frame,
                            (rsrc.0 + 38.0, ry + 5.0, 138.0, 19.0),
                            (&name_plate, 10.8, if entry.owned { t_fg } else { theme::LABEL_2 }),
                            Align2::LEFT_CENTER,
                        );
                        let (tag_text, tag_col) = if entry.owned && entry.timed {
                            (
                                format_remaining_duration_zh(entry.expires_remaining_secs),
                                theme::IOS_ORANGE,
                            )
                        } else if entry.owned {
                            (xlqy_core::tr!("永久生效").to_string(), theme::IOS_TEAL)
                        } else if entry.timed {
                            (xlqy_core::tr!("限时7天 · 玩法角逐").to_string(), theme::LABEL_3)
                        } else {
                            (xlqy_core::tr!("未解锁").to_string(), theme::LABEL_3)
                        };
                        glass::text(
                            ui,
                            &frame,
                            (rsrc.0 + 178.0, ry + 6.0, 206.0, 18.0),
                            (&tag_text, 8.8, tag_col),
                            Align2::RIGHT_CENTER,
                        );
                        glass::label(
                            ui,
                            &frame,
                            (rsrc.0 + 8.0, ry + 26.0, 212.0, 16.0),
                            &entry.condition_text,
                            8.6,
                            theme::LABEL_2,
                        );
                        glass::text(
                            ui,
                            &frame,
                            (rsrc.0 + 220.0, ry + 26.0, 164.0, 16.0),
                            (
                                &entry.bonus_summary,
                                8.6,
                                if entry.owned { theme::IOS_GREEN } else { theme::LABEL_3 },
                            ),
                            Align2::RIGHT_CENTER,
                        );
                        let (btn_lbl, btn_primary, btn_enabled) = if entry.equipped {
                            (xlqy_core::tr!("卸下"), false, true)
                        } else if entry.owned {
                            (xlqy_core::tr!("佩戴"), true, true)
                        } else {
                            (xlqy_core::tr!("未得"), false, false)
                        };
                        if glass_pill_button(
                            ui,
                            &mut frame,
                            "window.V3Titles",
                            &format!("v3.titles.equip.{}", entry.id),
                            (rsrc.0 + rsrc.2 - 64.0, ry + 12.0, 56.0, 24.0),
                            btn_lbl,
                            btn_primary,
                            btn_enabled,
                        ) {
                            let next_id = if entry.equipped {
                                String::new()
                            } else {
                                entry.id.clone()
                            };
                            frame
                                .events
                                .push(UiEvent::V3Action(V3ActionRequest::EquipTitle(next_id)));
                        }
                    }
                }

                // Footer pagination + server feedback
                let foot_y = win_src.1 + win_src.3 - 34.0;
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Titles",
                    "v3.titles.prev",
                    (win_src.0 + 16.0, foot_y, 52.0, 22.0),
                    xlqy_core::tr!("< 上页"),
                    false,
                    state.title_page > 0,
                ) {
                    state.title_page = state.title_page.saturating_sub(1);
                }
                let page_txt = format!("{} / {}", state.title_page + 1, total_pages);
                glass::text(
                    ui,
                    &frame,
                    (win_src.0 + 72.0, foot_y, 46.0, 22.0),
                    (&page_txt, 9.2, theme::LABEL_2),
                    Align2::CENTER_CENTER,
                );
                if glass_pill_button(
                    ui,
                    &mut frame,
                    "window.V3Titles",
                    "v3.titles.next",
                    (win_src.0 + 122.0, foot_y, 52.0, 22.0),
                    xlqy_core::tr!("下页 >"),
                    false,
                    state.title_page + 1 < total_pages,
                ) {
                    state.title_page = (state.title_page + 1).min(total_pages - 1);
                }
                if let Some((ok, ref msg)) = server_msg {
                    glass::text(
                        ui,
                        &frame,
                        (win_src.0 + 182.0, foot_y, win_src.2 - 198.0, 22.0),
                        (msg, 9.0, if ok { theme::IOS_GREEN } else { theme::IOS_RED }),
                        Align2::RIGHT_CENTER,
                    );
                }
            });
    }

    // 6. Clickable [地图名 (x, y)] walk-only coordinate glass bar right above
    // the chat log (surfaces latest Boss / Luck Tide / player coord links).
    let any_modal_open = state.sky_board_open
        || state.secret_realm_open
        || state.gacha_open
        || state.tower_ranking_open
        || state.titles_open;
    let mut recent_coords: Vec<xlqy_core::v3_ui::UiChatCoord> = Vec::new();
    for line in world.chat_log.iter().rev().take(24) {
        for c in parse_chat_coords(&line.text) {
            if !recent_coords
                .iter()
                .any(|e| e.map_name == c.map_name && e.x == c.x && e.y == c.y)
            {
                recent_coords.push(c);
                if recent_coords.len() >= 3 {
                    break;
                }
            }
        }
        if recent_coords.len() >= 3 {
            break;
        }
    }
    if !recent_coords.is_empty() && !any_modal_open {
        let bar_h = if state.last_feedback.is_some() { 44.0 } else { 24.0 };
        let bar_src: SourceRect = (6.0, 462.0 - bar_h, 396.0, bar_h);
        let bar_plane = plane.place_window(bar_src);
        let brect = bar_plane.rect(bar_src.0, bar_src.1, bar_src.2, bar_src.3);
        egui::Area::new(egui::Id::new("xlqy.v3.chat_coord_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(brect.min)
            .show(ctx, |ui| {
                ui.set_min_size(brect.size());
                let mut frame = ScreenFrame::new(bar_plane, interactive_rects, events, trace);
                let s = frame.plane.scale;
                let mut cx = bar_src.0;
                let chip_y = bar_src.1 + bar_h - 22.0;
                for (idx, coord) in recent_coords.iter().enumerate() {
                    let lbl = format!("[{} ({},{})]", coord.map_name, coord.x, coord.y);
                    let cw = (lbl.chars().count() as f32 * 6.8 + 14.0).clamp(94.0, 148.0);
                    if cx + cw > bar_src.0 + bar_src.2 {
                        break;
                    }
                    let same_map = coord.map_name == current_map;
                    if glass_pill_button(
                        ui,
                        &mut frame,
                        "ui.screen-tree",
                        &format!("v3.chat_coord.{idx}"),
                        (cx, chip_y, cw, 20.0),
                        &lbl,
                        same_map,
                        true,
                    ) {
                        match click_chat_coord(current_map, coord) {
                            UiChatCoordClickResult::WalkTo { x, y } => {
                                frame.events.push(UiEvent::MinimapWalk { x, y });
                                state.last_feedback = Some(format!("同图自动寻路至 ({x}, {y})"));
                            }
                            UiChatCoordClickResult::UseLandScrollHint(h) => {
                                state.last_feedback = Some(h);
                            }
                        }
                    }
                    cx += cw + 4.0;
                }
                if let Some(fb) = state.last_feedback.as_deref() {
                    let toast_src: SourceRect = (bar_src.0, bar_src.1, bar_src.2, 18.0);
                    let trect = frame.rect(toast_src.0, toast_src.1, toast_src.2, toast_src.3);
                    fx::paint_glass_surface(
                        ui.painter(),
                        trect,
                        6.0 * s,
                        theme::SHEET_BG,
                        theme::GLASS_EDGE,
                        theme::GLASS_SPECULAR,
                        0.95,
                    );
                    glass::text(
                        ui,
                        &frame,
                        (toast_src.0 + 8.0, toast_src.1, toast_src.2 - 16.0, 18.0),
                        (fb, 9.2, theme::IOS_TEAL),
                        Align2::LEFT_CENTER,
                    );
                    frame.record(
                        "v3.chat_coord.feedback",
                        "ui.screen-tree",
                        UiNodeKind::Text,
                        toast_src,
                        vec![glass::text_trace(fb, "v3.chat_coord.feedback", 9.2, theme::IOS_TEAL)],
                        None,
                    );
                }
            });
    }

    // 7. Stall 0%-tax live Chinese price readout pill (attached cleanly under WindowId::VendingSeller)
    if world.on_sale {
        let stall_src: SourceRect = (10.0, 400.0, 290.0, 62.0);
        let sp = plane.place_window(stall_src);
        let rect = sp.rect(stall_src.0, stall_src.1, stall_src.2, stall_src.3);
        egui::Area::new(egui::Id::new("xlqy.v3.stall_readout"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                let mut frame = ScreenFrame::new(sp, interactive_rects, events, trace);
                let s = frame.plane.scale;
                fx::paint_drop_shadow(ui.painter(), rect, 12.0 * s, 5.0 * s);
                fx::paint_glass_surface(ui.painter(), rect, 12.0 * s, theme::SHEET_BG, theme::GLASS_EDGE, theme::GLASS_SPECULAR, 1.0);
                let inner = rect.shrink2(egui::vec2(10.0 * s, 6.0 * s));
                let readout = stall_price_input_readout(&state.stall_price_draft);
                let amt = state.stall_price_draft.trim().parse::<u64>().unwrap_or(0);
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("摆摊定价(0%税)：").color(theme::LABEL_2).size(10.5));
                        ui.add(egui::TextEdit::singleline(&mut state.stall_price_draft).desired_width(120.0));
                    });
                    ui.label(egui::RichText::new(&readout).color(money_color(amt)).size(10.0));
                });
                frame.record(
                    "v3.stall.readout",
                    "ui.screen-tree",
                    UiNodeKind::Text,
                    stall_src,
                    vec![glass::text_trace(&readout, "v3.stall.readout", 10.0, money_color(amt))],
                    None,
                );
                frame.interactive_rects.push(rect);
            });
    }
}

/// Draw clickable `[地图名 (x, y)]` walk-only coordinate chips for chat/Boss messages.
#[cfg(test)]
pub fn draw_chat_coord_chips(
    ui: &mut egui::Ui,
    message: &str,
    current_map: &str,
) -> Option<UiChatCoordClickResult> {
    let coords = parse_chat_coords(message);
    if coords.is_empty() {
        return None;
    }
    let mut result = None;
    ui.horizontal_wrapped(|ui| {
        for c in coords {
            let chip = egui::Button::new(
                egui::RichText::new(format!("[{} ({}, {})]", c.map_name, c.x, c.y))
                    .color(theme::IOS_TEAL)
                    .size(10.0),
            );
            if ui.add(chip).clicked() {
                result = Some(click_chat_coord(current_map, &c));
            }
        }
    });
    result
}

/// Draw formatted 「钱」 in prose contexts.
#[cfg(test)]
pub fn draw_money_label(ui: &mut egui::Ui, amount: u64) {
    let [r, g, b] = money_tier_rgb(amount);
    ui.label(
        egui::RichText::new(money_label_text(amount))
            .color(Color32::from_rgb(r, g, b))
            .strong(),
    );
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
    use xlqy_core::v3_ui::{UiAffixLine, V3FeatureVisibility};

    fn sample_sky_board() -> SkyBoardUiView {
        SkyBoardUiView {
            period_label: "双休日狂欢（1.35x 掉率 / 1.4x 金词条）".into(),
            equip_drop_mult: 1.35,
            gold_affix_mult: 1.40,
            rare_drop_mult: 1.50,
            tide_maps: vec![
                ("武当山".into(), [1280, 960]),
                ("衡山".into(), [1400, 880]),
            ],
            next_rotation_secs: 3_420,
        }
    }

    fn sample_realm_options(money: u64) -> Vec<SecretRealmOptionView> {
        vec![
            SecretRealmOptionView { id: "qixing_2f".into(), label: "七星洞二层（挂机宝洞）".into(), map_name: "七星洞二层".into(), entry_fee: 20_000, entry_fee_zh: "2万".into(), affordable: money >= 20_000 },
            SecretRealmOptionView { id: "huayu_2f".into(), label: "花雨洞二层（挂机宝洞）".into(), map_name: "花雨洞二层".into(), entry_fee: 20_000, entry_fee_zh: "2万".into(), affordable: money >= 20_000 },
            SecretRealmOptionView { id: "trial_illusion".into(), label: "试炼幻境（试炼挂机）".into(), map_name: "试炼幻境".into(), entry_fee: 30_000, entry_fee_zh: "3万".into(), affordable: money >= 30_000 },
            SecretRealmOptionView { id: "sky_tower".into(), label: "通天塔（30层周榜）".into(), map_name: "通天塔".into(), entry_fee: 50_000, entry_fee_zh: "5万".into(), affordable: money >= 50_000 },
        ]
    }

    fn sample_equips() -> Vec<UiEquipEntry> {
        vec![
            UiEquipEntry {
                item_uid: 1001,
                name: "太古天雷剑".into(),
                slot_kind: 1,
                tier: 4,
                affixes: vec![
                    UiAffixLine { id: "lifesteal".into(), label: "攻击吸血".into(), value: 6, unit: "%".into(), is_gold: true },
                    UiAffixLine { id: "attack_pct".into(), label: "攻击百分比".into(), value: 12, unit: "%".into(), is_gold: true },
                ],
                enchant_label: Some("破军 +16%".into()),
                enchant_remaining_secs: 82_800,
            },
            UiEquipEntry {
                item_uid: 1002,
                name: "青云凡木剑".into(),
                slot_kind: 1,
                tier: 0,
                affixes: vec![UiAffixLine { id: "hp_regen".into(), label: "每秒回血".into(), value: 120, unit: "".into(), is_gold: true }],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
        ]
    }

    fn sample_items() -> Vec<UiStackEntry> {
        vec![
            UiStackEntry { item_uid: 2001, name: "神器碎片".into(), category: V3ItemCategory::GemsTalismans, quantity: 18, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2002, name: "天兽令".into(), category: V3ItemCategory::ScrollsTokens, quantity: 12, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2003, name: "齐天大圣（单宠灵泉）".into(), category: V3ItemCategory::PetsMounts, quantity: 1, pet_spring_remaining_secs: 518_400, mount_affixes: vec![] },
        ]
    }

    fn sample_ranking() -> Vec<TowerRankRowUiView> {
        vec![
            TowerRankRowUiView { rank: 1, player_name: "剑尊无极".into(), profession: "道家".into(), highest_floor: 30, clear_time_secs: 74, weekly_reward_preview: "天兽令×5 + 神器碎片×5 + 150万钱".into() },
            TowerRankRowUiView { rank: 2, player_name: "清风仙子".into(), profession: "儒家".into(), highest_floor: 28, clear_time_secs: 92, weekly_reward_preview: "天兽令×3 + 神器碎片×3 + 80万钱".into() },
        ]
    }

    fn non_blank_pixel_ratio(rgba: &[u8]) -> f64 {
        let lit = rgba.chunks_exact(4).filter(|px| px[0] > 18 || px[1] > 18 || px[2] > 18).count();
        lit as f64 / (rgba.len() / 4) as f64
    }

    #[test]
    fn v3_glass_sheets_and_right_widget_snapshot_and_layout_invariants() {
        let _guard = V3_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut renderer = EguiSoftwareRenderer::new();
        let vis = V3FeatureVisibility::default();
        assert!(!vis.show_cash_shop && !vis.show_yuanbao && !vis.show_offline_afk);

        let mut world = xlqy_core::WorldSnapshot::default();
        world.char.gold = 152_480_000;
        world.char.map = "武当山".into();
        world.on_sale = true;

        let mut items = sample_items();
        for i in 0..1_200 {
            items.push(UiStackEntry {
                item_uid: 10_000 + i as u64,
                name: format!("华东玄铁矿_{i}"),
                category: V3ItemCategory::Materials,
                quantity: 99,
                pet_spring_remaining_secs: 0,
                mount_affixes: vec![],
            });
        }
        assert!(filter_stack_entries(&items, V3ItemCategory::Materials, "玄铁矿").len() >= 1_200);
        assert_eq!(filter_equip_entries(&sample_equips(), &UiEquipFilterState::default()).len(), 2);

        crate::runtime::inbox::v3::set_for_test(xlqy_core::v3_ui::V3LiveState {
            ok: true,
            message: "通天塔第 1 层通关！获得 1万5千 钱与神器碎片×1".into(),
            sky_board: Some(sample_sky_board()),
            realm_options: sample_realm_options(world.char.gold as u64),
            gacha: Some(GachaWheelUiView {
                token_count: 5,
                mythic_pity: 32,
                mythic_hard_pity: 120,
                rare_pity: 11,
                rare_hard_pity: 25,
                last_reward: Some("珍稀灵兽「玄武幼崽」".into()),
            }),
            equips: sample_equips(),
            items,
            tower_ranks: sample_ranking(),
            filter_min_tier: 2,
            filter_min_affixes: 2,
            filter_min_gold_affixes: 1,
            titles: vec![
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "tower_weekly_rank1".into(),
                    name: "通天剑圣".into(),
                    category: 2,
                    tier: 4,
                    description: "本周通天塔全服榜首，剑指凌霄。".into(),
                    condition_text: "通天塔周结算第 1 名（有效期 7 天）".into(),
                    bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                    owned: true,
                    equipped: true,
                    timed: true,
                    expires_remaining_secs: 604_800,
                },
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "starter_welcome".into(),
                    name: "初入仙途".into(),
                    category: 5,
                    tier: 0,
                    description: "开启新手大礼包，踏入仙侣三界。".into(),
                    condition_text: "开启新手大礼包".into(),
                    bonus_summary: "气血+100".into(),
                    owned: true,
                    equipped: false,
                    timed: false,
                    expires_remaining_secs: 0,
                },
            ],
            title_milestones: vec![
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 3,
                    label: "初涉图鉴".into(),
                    bonus_summary: "气血+200 · 防御+1%".into(),
                    reached: false,
                },
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 6,
                    label: "名动一方".into(),
                    bonus_summary: "攻击+1% · 防御+1%".into(),
                    reached: false,
                },
            ],
            equipped_title_id: "tower_weekly_rank1".into(),
            equipped_title_name: "通天剑圣".into(),
            equipped_title_tier: 4,
            title_owned_count: 2,
            title_total_bonus_summary: "攻击+2% · 防御+2% · 气血+2% · 气血+100".into(),
        });

        let mut state = V3HudState {
            sky_board_open: true,
            secret_realm_open: true,
            gacha_open: true,
            tower_ranking_open: true,
            titles_open: true,
            stall_price_draft: "150000000".into(),
            ..V3HudState::default()
        };
        let mut rects = Vec::new();
        let (rgba, tree, events) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
            draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
        });
        assert!(non_blank_pixel_ratio(&rgba) > 0.25, "v3 glass sheets rendered blank");
        assert!(events.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::Status))));
        // Verify ZERO floating top bar exists; right-side Live Activity widget is at y=236
        let widget = tree.nodes.iter().find(|n| n.id == "v3.widget").expect("v3.widget node");
        assert!(widget.rect.expect("widget rect").y >= 20000, "v3.widget must sit below 日常追踪, not top bar");
        assert!(tree.nodes.iter().any(|n| n.id == "v3.widget.titles"));
        assert!(tree.nodes.iter().any(|n| n.id == "window.V3SkyBoard"));
        assert!(tree.nodes.iter().any(|n| n.id == "window.V3SecretRealm"));
        assert!(tree.nodes.iter().any(|n| n.id == "window.V3Gacha"));
        assert!(tree.nodes.iter().any(|n| n.id == "window.V3Tower"));
        assert!(tree.nodes.iter().any(|n| n.id == "window.V3Titles"));
        assert!(tree.nodes.iter().any(|n| n.id == "v3.titles.equip.tower_weekly_rank1"));
        assert!(tree.nodes.iter().any(|n| n.id == "v3.titles.equip.starter_welcome"));
    }

    static V3_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn title_gallery_sheet_renders_cleanly_and_emits_equip_and_unequip_actions() {
        let _guard = V3_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut renderer = EguiSoftwareRenderer::new();
        let mut world = xlqy_core::WorldSnapshot::default();
        world.char.gold = 250_000_000;
        world.char.map = "杭州城".into();
        world.char.active_title = "通天剑圣".into();
        world.char.active_title_tier = 4;

        crate::runtime::inbox::v3::set_for_test(xlqy_core::v3_ui::V3LiveState {
            ok: true,
            message: "已佩戴称号【通天剑圣】".into(),
            sky_board: Some(sample_sky_board()),
            realm_options: sample_realm_options(250_000_000),
            gacha: None,
            equips: vec![],
            items: vec![],
            tower_ranks: vec![],
            filter_min_tier: 0,
            filter_min_affixes: 0,
            filter_min_gold_affixes: 0,
            titles: vec![
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "tower_weekly_rank1".into(),
                    name: "通天剑圣".into(),
                    category: 2,
                    tier: 4,
                    description: "本周通天塔全服榜首，剑指凌霄。".into(),
                    condition_text: "通天塔周结算第 1 名（有效期 7 天）".into(),
                    bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                    owned: true,
                    equipped: true,
                    timed: true,
                    expires_remaining_secs: 518_400,
                },
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "boss_slayer_rare".into(),
                    name: "五神镇压者".into(),
                    category: 1,
                    tier: 4,
                    description: "于五神大Boss争夺战中斩获最高伤害归属。".into(),
                    condition_text: "独享稀有世界Boss归属（有效期 7 天）".into(),
                    bonus_summary: "攻击+2% · 爆率+1%".into(),
                    owned: true,
                    equipped: false,
                    timed: true,
                    expires_remaining_secs: 432_000,
                },
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "starter_welcome".into(),
                    name: "初入仙途".into(),
                    category: 5,
                    tier: 0,
                    description: "开启新手大礼包，踏入仙侣三界。".into(),
                    condition_text: "开启新手大礼包".into(),
                    bonus_summary: "气血+100".into(),
                    owned: true,
                    equipped: false,
                    timed: false,
                    expires_remaining_secs: 0,
                },
                xlqy_core::v3_ui::UiTitleEntry {
                    id: "all_six_mythic_pets".into(),
                    name: "六圣御主".into(),
                    category: 3,
                    tier: 4,
                    description: "集齐冬之仙子、启娴仙子、雪刃虎、金猪、齐天大圣、高乐。".into(),
                    condition_text: "集齐全部 6 只传世神兽".into(),
                    bonus_summary: "攻击+3% · 防御+3% · 气血+3% · 移速+2%".into(),
                    owned: false,
                    equipped: false,
                    timed: false,
                    expires_remaining_secs: 0,
                },
            ],
            title_milestones: vec![
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 3,
                    label: "初涉图鉴".into(),
                    bonus_summary: "气血+200 · 防御+1%".into(),
                    reached: true,
                },
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 6,
                    label: "名动一方".into(),
                    bonus_summary: "攻击+1% · 防御+1%".into(),
                    reached: false,
                },
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 10,
                    label: "九州闻达".into(),
                    bonus_summary: "气血+400 · 移速+2%".into(),
                    reached: false,
                },
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 15,
                    label: "绝代风华".into(),
                    bonus_summary: "攻击+2% · 爆率+1%".into(),
                    reached: false,
                },
                xlqy_core::v3_ui::UiTitleMilestone {
                    required_count: 20,
                    label: "万古留名".into(),
                    bonus_summary: "全攻防血+2% · 爆率+1%".into(),
                    reached: false,
                },
            ],
            equipped_title_id: "tower_weekly_rank1".into(),
            equipped_title_name: "通天剑圣".into(),
            equipped_title_tier: 4,
            title_owned_count: 3,
            title_total_bonus_summary: "攻击+4% · 防御+3% · 气血+2% · 气血+300 · 爆率+1%".into(),
        });

        let mut state = V3HudState {
            titles_open: true,
            status_requested: true,
            ..V3HudState::default()
        };
        let mut rects = Vec::new();
        // Frame 1: warm up egui::Area hit-test layers and font atlas textures.
        let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
            draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
        });
        rects.clear();
        // Frame 2: settled crisp glass render + semantic UiRenderTree.
        let (rgba, tree, _events) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
            draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
        });
        assert!(non_blank_pixel_ratio(&rgba) > 0.15, "title gallery rendered blank");
        if let Ok(path) = std::env::var("XLQY_DUMP_TITLES_PNG") {
            let img = image::RgbaImage::from_raw(800, 600, rgba.clone()).expect("800x600 rgba");
            img.save(&path).expect("save titles preview png");
        }

        // Verify zero overlap among all interactive buttons inside window.V3Titles!
        let btns: Vec<_> = tree
            .nodes
            .iter()
            .filter(|n| n.id.starts_with("v3.titles.") && n.kind == UiNodeKind::Button)
            .collect();
        assert!(btns.len() >= 12, "expected tabs, equip pills, unequip, pagination, and close buttons");
        for i in 0..btns.len() {
            for j in (i + 1)..btns.len() {
                let a = btns[i].rect.unwrap();
                let b = btns[j].rect.unwrap();
                let overlap = a.x < b.x + b.width
                    && a.x + a.width > b.x
                    && a.y < b.y + b.height
                    && a.y + a.height > b.y;
                assert!(!overlap, "buttons {} and {} overlap: {:?} vs {:?}", btns[i].id, btns[j].id, a, b);
            }
        }

        // Helper: realistic 2-frame egui click (move+press -> release).
        let mut click_at = |pos: egui::Pos2| -> Vec<UiEvent> {
            let mut out = Vec::new();
            rects.clear();
            let (_, _, ev_down) = renderer.render_frame(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                None,
                |ctx, plane, ev, trace| {
                    draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
                },
            );
            out.extend(ev_down);
            rects.clear();
            let (_, _, ev_up) = renderer.render_frame(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                None,
                |ctx, plane, ev, trace| {
                    draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
                },
            );
            out.extend(ev_up);
            out
        };

        // Click 佩戴 on boss_slayer_rare -> must emit EquipTitle("boss_slayer_rare")!
        let equip_node = tree
            .nodes
            .iter()
            .find(|n| n.id == "v3.titles.equip.boss_slayer_rare")
            .expect("equip button for boss_slayer_rare");
        let r = equip_node.rect.unwrap();
        let pos = egui::pos2(
            (r.x + r.width / 2) as f32 / 100.0,
            (r.y + r.height / 2) as f32 / 100.0,
        );
        let ev2 = click_at(pos);
        assert!(
            ev2.iter().any(|e| matches!(
                e,
                UiEvent::V3Action(V3ActionRequest::EquipTitle(id)) if id == "boss_slayer_rare"
            )),
            "clicking 佩戴 must emit EquipTitle(boss_slayer_rare), got {} events",
            ev2.len()
        );

        // Click 隐藏头顶 -> must emit EquipTitle("")!
        let unequip_node = tree
            .nodes
            .iter()
            .find(|n| n.id == "v3.titles.unequip")
            .expect("unequip button");
        let ur = unequip_node.rect.unwrap();
        let upos = egui::pos2(
            (ur.x + ur.width / 2) as f32 / 100.0,
            (ur.y + ur.height / 2) as f32 / 100.0,
        );
        let ev3 = click_at(upos);
        assert!(
            ev3.iter().any(|e| matches!(
                e,
                UiEvent::V3Action(V3ActionRequest::EquipTitle(id)) if id.is_empty()
            )),
            "clicking 隐藏头顶 must emit EquipTitle(\"\"), got {} events",
            ev3.len()
        );
    }
}
