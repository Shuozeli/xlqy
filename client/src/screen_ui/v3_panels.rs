//! XLQY 3.0 Rust Native Desktop & Web WASM `egui` UI panels (styled in the
//! game's obsidian-and-gold 仙侠 palette and backed by live binary FlatBuffers
//! `C2sV3Action` / `S2cV3State` frames):
//! - HUD 「天时灵气看板」 badge & expandable dynamic-rate + 灵气潮汐 popup
//! - 「秘境卷轴」 paid destination picker (real 「钱」 deduction & teleport)
//! - 「天兽令」 gacha wheel modal (real 120/25 hard pity bars & server roll)
//! - Infinite Dual-Region Bag (Equipment multi-filter, 寻道大千 auto-filter,
//!   one-click recycle, per-item tier upgrade & 24h enchant, and 7-category Item Bag)
//! - 通天塔 Weekly Ranking panel (live server ranks + floor challenge)
//! - Stall price input live `亿/万/千` Chinese readout & enchant/灵泉 tooltips
//! - Clickable `[地图名 (x, y)]` walk-only chat chips.

use bevy_egui::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use xlqy_core::v3_ui::{
    click_chat_coord, filter_equip_entries, filter_stack_entries, format_money_zh,
    format_remaining_duration_zh, money_tier_rgb, parse_chat_coords, stall_price_input_readout,
    GachaWheelUiView, SkyBoardUiView, UiChatCoordClickResult, UiEquipFilterState, V3ActionRequest,
    V3BagTab, V3ItemCategory,
};
#[cfg(test)]
use xlqy_core::v3_ui::{SecretRealmOptionView, TowerRankRowUiView, UiEquipEntry, UiStackEntry};
use xlqy_core::UiEvent;

const INK_BG: Color32 = Color32::from_rgba_premultiplied(16, 20, 30, 240);
const PANEL_BG: Color32 = Color32::from_rgba_premultiplied(22, 27, 40, 246);
const GOLD_BORDER: Color32 = Color32::from_rgb(198, 162, 92);
const GOLD_TEXT: Color32 = Color32::from_rgb(245, 214, 138);
const JADE_TEXT: Color32 = Color32::from_rgb(112, 232, 198);
const MUTED_TEXT: Color32 = Color32::from_rgb(176, 184, 202);

fn xianxia_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(PANEL_BG)
        .stroke(Stroke::new(1.5, GOLD_BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
}

fn dock_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(INK_BG)
        .stroke(Stroke::new(1.0, GOLD_BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(10, 4))
}

fn tier_label(tier: u8) -> (&'static str, Color32) {
    match tier {
        0 => ("凡器", Color32::from_rgb(200, 205, 215)),
        1 => ("法器", Color32::from_rgb(110, 215, 140)),
        2 => ("宝器", Color32::from_rgb(100, 185, 255)),
        3 => ("仙器", Color32::from_rgb(210, 130, 255)),
        _ => ("神器", Color32::from_rgb(255, 195, 70)),
    }
}

fn tier_color(amount: u64) -> Color32 {
    let [r, g, b] = money_tier_rgb(amount);
    Color32::from_rgb(r, g, b)
}

/// Draw formatted 「钱」 with Chinese `亿 / 万 / 千` units and magnitude color.
pub fn draw_money_label(ui: &mut egui::Ui, amount: u64) {
    ui.label(
        RichText::new(format!("{} 钱", format_money_zh(amount)))
            .color(tier_color(amount))
            .strong(),
    );
}

/// Draw live Chinese readout right beneath a stall price text input.
pub fn draw_stall_price_readout(ui: &mut egui::Ui, raw_input: &str) {
    let amount = raw_input.trim().parse::<u64>().unwrap_or(0);
    ui.label(
        RichText::new(stall_price_input_readout(raw_input))
            .color(tier_color(amount))
            .small(),
    );
}

/// Draw HUD 「天时灵气看板」 compact badge + expandable detail popup.
#[cfg(test)]
pub fn draw_sky_board_panel(
    ctx: &egui::Context,
    open: &mut bool,
    board: &SkyBoardUiView,
    current_map: &str,
) -> Option<UiChatCoordClickResult> {
    let mut clicked = None;
    if !*open {
        return None;
    }
    egui::Window::new("天时灵气看板")
        .open(open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.heading(&board.period_label);
            ui.label(format!(
                "装备掉率 {:.2}x · 金词条权重 {:.2}x · 稀有掉落 {:.2}x",
                board.equip_drop_mult, board.gold_affix_mult, board.rare_drop_mult
            ));
            ui.separator();
            ui.label(format!(
                "当前华中「灵气潮汐」爆发图（{} 后轮换）：",
                format_remaining_duration_zh(board.next_rotation_secs)
            ));
            for (map_name, coord) in &board.tide_maps {
                let btn_text = format!("[{} ({}, {})] 寻路", map_name, coord[0], coord[1]);
                if ui.button(btn_text).clicked() {
                    clicked = Some(click_chat_coord(
                        current_map,
                        &xlqy_core::v3_ui::UiChatCoord {
                            map_name: map_name.clone(),
                            x: coord[0],
                            y: coord[1],
                        },
                    ));
                }
            }
        });
    clicked
}

/// Draw paid 「秘境卷轴」 destination picker modal. Returns selected destination ID.
#[cfg(test)]
pub fn draw_secret_realm_picker(
    ctx: &egui::Context,
    open: &mut bool,
    player_money: u64,
    options: &[SecretRealmOptionView],
) -> Option<String> {
    let mut chosen = None;
    if !*open {
        return None;
    }
    egui::Window::new("秘境卷轴（付费入场）")
        .open(open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("当前携带：");
                draw_money_label(ui, player_money);
            });
            ui.separator();
            for opt in options {
                ui.horizontal(|ui| {
                    ui.label(&opt.label);
                    let btn = egui::Button::new(format!("进入（{} 钱）", opt.entry_fee_zh));
                    if ui.add_enabled(opt.affordable, btn).clicked() {
                        chosen = Some(opt.id.clone());
                    }
                });
            }
        });
    chosen
}

/// Draw 「天兽令」 gacha wheel modal with transparent 120 / 25 pity bars.
/// Returns `true` when the player clicks single pull.
#[cfg(test)]
pub fn draw_gacha_wheel_panel(
    ctx: &egui::Context,
    open: &mut bool,
    view: &GachaWheelUiView,
) -> bool {
    let mut pull_clicked = false;
    if !*open {
        return false;
    }
    egui::Window::new("天兽令摇奖轮盘")
        .open(open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("当前拥有天兽令：{}", view.token_count));
            ui.label(format!(
                "传世神兽大保底：{} / {}",
                view.mythic_pity, view.mythic_hard_pity
            ));
            ui.label(format!(
                "珍稀灵兽小保底：{} / {}",
                view.rare_pity, view.rare_hard_pity
            ));
            if let Some(ref last) = view.last_reward {
                ui.colored_label(Color32::from_rgb(255, 200, 90), format!("上次获得：{last}"));
            }
            if ui
                .add_enabled(view.token_count > 0, egui::Button::new("消耗 1 枚天兽令摇奖"))
                .clicked()
            {
                pull_clicked = true;
            }
        });
    pull_clicked
}

/// Draw Infinite Dual-Region Bag (Equipment multi-filter + one-click recycle &
/// 7-category Item Bag with live search). Returns `true` if one-click recycle clicked.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn draw_infinite_bag_panel(
    ctx: &egui::Context,
    open: &mut bool,
    active_tab: &mut V3BagTab,
    equip_filter: &mut UiEquipFilterState,
    item_category: &mut V3ItemCategory,
    item_keyword: &mut String,
    equips: &[UiEquipEntry],
    items: &[UiStackEntry],
) -> bool {
    let mut recycle_clicked = false;
    if !*open {
        return false;
    }
    egui::Window::new("无限分类背包")
        .open(open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(active_tab, V3BagTab::Equipment, format!("装备背包 ({})", equips.len()));
                ui.selectable_value(active_tab, V3BagTab::Items, format!("物品与材料 ({})", items.len()));
            });
            ui.separator();
            match *active_tab {
                V3BagTab::Equipment => {
                    ui.horizontal(|ui| {
                        ui.label("搜索：");
                        ui.text_edit_singleline(&mut equip_filter.keyword);
                        ui.checkbox(&mut equip_filter.only_enchanted, "仅看已附魔");
                        if ui.button("按规则一键回收").clicked() {
                            recycle_clicked = true;
                        }
                    });
                    let rows = filter_equip_entries(equips, equip_filter);
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for eq in rows {
                            ui.horizontal(|ui| {
                                ui.label(&eq.name);
                                ui.label(format!("词条:{} 金:{}", eq.affixes.len(), eq.gold_count()));
                                if let Some(ref enc) = eq.enchant_label {
                                    ui.colored_label(
                                        Color32::from_rgb(120, 220, 255),
                                        format!("{enc} ({})", format_remaining_duration_zh(eq.enchant_remaining_secs)),
                                    );
                                }
                            });
                        }
                    });
                }
                V3BagTab::Items => {
                    ui.horizontal_wrapped(|ui| {
                        for cat in V3ItemCategory::ALL_TABS {
                            ui.selectable_value(item_category, cat, cat.label());
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("搜索：");
                        ui.text_edit_singleline(item_keyword);
                    });
                    let rows = filter_stack_entries(items, *item_category, item_keyword);
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for it in rows {
                            ui.horizontal(|ui| {
                                ui.label(format!("{} ×{}", it.name, it.quantity));
                                if it.pet_spring_remaining_secs > 0 {
                                    ui.colored_label(
                                        Color32::from_rgb(110, 235, 170),
                                        format!("单宠灵泉 {}", format_remaining_duration_zh(it.pet_spring_remaining_secs)),
                                    );
                                }
                            });
                        }
                    });
                }
            }
        });
    recycle_clicked
}

/// Draw 通天塔 Weekly Ranking panel (settled every Sunday 24:00).
#[cfg(test)]
pub fn draw_tower_ranking_panel(
    ctx: &egui::Context,
    open: &mut bool,
    rows: &[TowerRankRowUiView],
) {
    if !*open {
        return;
    }
    egui::Window::new("通天塔周排行榜（每周日 24:00 结算发奖）")
        .open(open)
        .show(ctx, |ui| {
            for r in rows {
                ui.horizontal(|ui| {
                    ui.label(format!("#{}", r.rank));
                    ui.strong(&r.player_name);
                    ui.label(format!("{} · {}层 · {}秒", r.profession, r.highest_floor, r.clear_time_secs));
                    ui.colored_label(Color32::from_rgb(236, 198, 116), &r.weekly_reward_preview);
                });
            }
        });
}

/// Render clickable `[地图名 (x, y)]` walk-only buttons for a chat line.
pub fn draw_chat_coord_chips(
    ui: &mut egui::Ui,
    line: &str,
    current_map: &str,
) -> Option<UiChatCoordClickResult> {
    let mut clicked = None;
    for coord in parse_chat_coords(line) {
        let label = format!("📍 {} ({}, {})", coord.map_name, coord.x, coord.y);
        if ui.small_button(label).clicked() {
            clicked = Some(click_chat_coord(current_map, &coord));
        }
    }
    clicked
}

/// Live per-frame toggle & filter state for XLQY 3.0 desktop/web screen panels.
pub struct V3HudState {
    pub sky_board_open: bool,
    pub secret_realm_open: bool,
    pub gacha_open: bool,
    pub infinite_bag_open: bool,
    pub tower_ranking_open: bool,
    pub active_bag_tab: V3BagTab,
    pub equip_filter: UiEquipFilterState,
    pub item_category: V3ItemCategory,
    pub item_keyword: String,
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
            infinite_bag_open: false,
            tower_ranking_open: false,
            active_bag_tab: V3BagTab::Equipment,
            equip_filter: UiEquipFilterState::default(),
            item_category: V3ItemCategory::All,
            item_keyword: String::new(),
            stall_price_draft: String::new(),
            last_feedback: None,
            status_requested: false,
            filter_min_tier: 2,
            filter_min_affixes: 2,
            filter_min_gold_affixes: 1,
        }
    }
}

/// Draw the 仙侠-styled XLQY 3.0 HUD dock & any open 3.0 panels inside the live
/// `screen_frame` loop. Every panel displays authoritative `S2cV3State` data
/// from the server and dispatches real `UiEvent::V3Action` FlatBuffers frames.
pub fn draw_v3_hud_overlay(
    ctx: &egui::Context,
    plane: super::root::SourcePlane,
    world: &xlqy_core::WorldSnapshot,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
) {
    if !state.status_requested {
        state.status_requested = true;
        events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let money = world.char.gold.max(0) as u64;
    let current_map = world.char.map.as_str();

    // 仙侠 obsidian-gold top dock bar (cleanly below the 20px top HP/MP status bar)
    let dock_rect = plane.rect(165.0, 22.0, 400.0, 24.0);
    let resp = egui::Area::new(egui::Id::new("xlqy.v3.hud_dock"))
        .order(egui::Order::Foreground)
        .fixed_pos(dock_rect.min)
        .show(ctx, |ui| {
            dock_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let prev = (
                        state.sky_board_open,
                        state.secret_realm_open,
                        state.gacha_open,
                        state.infinite_bag_open,
                        state.tower_ranking_open,
                    );
                    ui.toggle_value(&mut state.sky_board_open, RichText::new("天时").color(GOLD_TEXT));
                    ui.toggle_value(&mut state.secret_realm_open, RichText::new("秘境").color(JADE_TEXT));
                    ui.toggle_value(&mut state.gacha_open, RichText::new("天兽令").color(GOLD_TEXT));
                    ui.toggle_value(&mut state.infinite_bag_open, RichText::new("无限背包").color(Color32::WHITE));
                    ui.toggle_value(&mut state.tower_ranking_open, RichText::new("通天榜").color(GOLD_TEXT));
                    let next = (
                        state.sky_board_open,
                        state.secret_realm_open,
                        state.gacha_open,
                        state.infinite_bag_open,
                        state.tower_ranking_open,
                    );
                    if next != prev {
                        events.push(UiEvent::V3Action(V3ActionRequest::Status));
                    }
                    ui.separator();
                    draw_money_label(ui, money);
                });
            });
        });
    interactive_rects.push(resp.response.rect);

    let server_msg = live
        .as_ref()
        .filter(|s| !s.message.is_empty())
        .map(|s| (s.ok, s.message.clone()));

    if state.sky_board_open {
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
        let win = egui::Window::new(RichText::new("天时灵气看板").color(GOLD_TEXT).strong())
            .order(egui::Order::Foreground)
            .open(&mut state.sky_board_open)
            .frame(xianxia_frame())
            .resizable(false)
            .default_pos(plane.rect(140.0, 56.0, 380.0, 220.0).min)
            .show(ctx, |ui| {
                ui.label(RichText::new(&board.period_label).color(GOLD_TEXT).size(15.0).strong());
                ui.label(
                    RichText::new(format!(
                        "装备掉率 {:.2}x · 金词条权重 {:.2}x · 稀有掉落 {:.2}x",
                        board.equip_drop_mult, board.gold_affix_mult, board.rare_drop_mult
                    ))
                    .color(JADE_TEXT),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "当前华中「灵气潮汐」爆发图（{} 后轮换）：",
                        format_remaining_duration_zh(board.next_rotation_secs)
                    ))
                    .color(MUTED_TEXT),
                );
                for (map_name, coord) in &board.tide_maps {
                    let btn_text = format!("[{} ({}, {})] 同图寻路", map_name, coord[0], coord[1]);
                    if ui.button(btn_text).clicked() {
                        let res = click_chat_coord(
                            current_map,
                            &xlqy_core::v3_ui::UiChatCoord {
                                map_name: map_name.clone(),
                                x: coord[0],
                                y: coord[1],
                            },
                        );
                        state.last_feedback = Some(match res {
                            UiChatCoordClickResult::WalkTo { x, y } => format!("同图自动寻路至 ({x}, {y})"),
                            UiChatCoordClickResult::UseLandScrollHint(h) => h,
                        });
                    }
                }
                if let Some(ref fb) = state.last_feedback {
                    ui.separator();
                    ui.colored_label(GOLD_TEXT, fb);
                }
            });
        if let Some(inner) = win {
            interactive_rects.push(inner.response.rect);
        }
    }

    if state.secret_realm_open {
        let mut opts = live
            .as_ref()
            .map(|s| s.realm_options.clone())
            .unwrap_or_default();
        for o in &mut opts {
            o.affordable = money >= o.entry_fee;
        }
        let win = egui::Window::new(RichText::new("秘境卷轴（付费入场）").color(JADE_TEXT).strong())
            .order(egui::Order::Foreground)
            .open(&mut state.secret_realm_open)
            .frame(xianxia_frame())
            .resizable(false)
            .default_pos(plane.rect(140.0, 56.0, 360.0, 260.0).min)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("当前携带：").color(MUTED_TEXT));
                    draw_money_label(ui, money);
                });
                if let Some((ok, ref msg)) = server_msg {
                    ui.colored_label(if ok { JADE_TEXT } else { Color32::LIGHT_RED }, msg);
                }
                ui.separator();
                for opt in &opts {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&opt.label).color(Color32::WHITE));
                        let btn = egui::Button::new(format!("进入（{} 钱）", opt.entry_fee_zh));
                        if ui.add_enabled(opt.affordable, btn).clicked() {
                            events.push(UiEvent::V3Action(V3ActionRequest::SecretRealmTravel(
                                opt.id.clone(),
                            )));
                        }
                    });
                }
            });
        if let Some(inner) = win {
            interactive_rects.push(inner.response.rect);
        }
    }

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
        let win = egui::Window::new(RichText::new("天兽令摇奖轮盘").color(GOLD_TEXT).strong())
            .order(egui::Order::Foreground)
            .open(&mut state.gacha_open)
            .frame(xianxia_frame())
            .resizable(false)
            .default_pos(plane.rect(150.0, 56.0, 350.0, 240.0).min)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("当前拥有天兽令：{} 枚", gacha_view.token_count))
                        .color(GOLD_TEXT)
                        .strong(),
                );
                let mythic_frac =
                    (gacha_view.mythic_pity as f32) / (gacha_view.mythic_hard_pity.max(1) as f32);
                ui.add(
                    egui::ProgressBar::new(mythic_frac.clamp(0.0, 1.0))
                        .text(format!(
                            "传世神兽大保底：{} / {}",
                            gacha_view.mythic_pity, gacha_view.mythic_hard_pity
                        ))
                        .fill(Color32::from_rgb(205, 145, 45)),
                );
                let rare_frac =
                    (gacha_view.rare_pity as f32) / (gacha_view.rare_hard_pity.max(1) as f32);
                ui.add(
                    egui::ProgressBar::new(rare_frac.clamp(0.0, 1.0))
                        .text(format!(
                            "珍稀灵兽小保底：{} / {}",
                            gacha_view.rare_pity, gacha_view.rare_hard_pity
                        ))
                        .fill(Color32::from_rgb(70, 155, 195)),
                );
                if let Some(ref last) = gacha_view.last_reward {
                    ui.colored_label(GOLD_TEXT, format!("上次获得：{last}"));
                }
                if let Some((ok, ref msg)) = server_msg {
                    ui.colored_label(if ok { JADE_TEXT } else { Color32::LIGHT_RED }, msg);
                }
                ui.separator();
                if ui
                    .add_enabled(
                        gacha_view.token_count > 0,
                        egui::Button::new("消耗 1 枚天兽令摇奖"),
                    )
                    .clicked()
                {
                    events.push(UiEvent::V3Action(V3ActionRequest::GachaPull));
                }
            });
        if let Some(inner) = win {
            interactive_rects.push(inner.response.rect);
        }
    }

    if state.infinite_bag_open {
        let equips = live.as_ref().map(|s| s.equips.clone()).unwrap_or_default();
        let items = live.as_ref().map(|s| s.items.clone()).unwrap_or_default();
        let win = egui::Window::new(RichText::new("无限分类背包 · 寻道大千").color(GOLD_TEXT).strong())
            .order(egui::Order::Foreground)
            .open(&mut state.infinite_bag_open)
            .frame(xianxia_frame())
            .default_pos(plane.rect(60.0, 56.0, 470.0, 360.0).min)
            .max_width(470.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut state.active_bag_tab,
                        V3BagTab::Equipment,
                        format!("装备背包 ({})", equips.len()),
                    );
                    ui.selectable_value(
                        &mut state.active_bag_tab,
                        V3BagTab::Items,
                        format!("物品与材料 ({})", items.len()),
                    );
                    if ui.small_button("刷新").clicked() {
                        events.push(UiEvent::V3Action(V3ActionRequest::Status));
                    }
                });
                if let Some((ok, ref msg)) = server_msg {
                    ui.colored_label(if ok { JADE_TEXT } else { Color32::LIGHT_RED }, msg);
                }
                ui.separator();
                match state.active_bag_tab {
                    V3BagTab::Equipment => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("搜索：").color(MUTED_TEXT));
                            ui.text_edit_singleline(&mut state.equip_filter.keyword);
                            ui.checkbox(&mut state.equip_filter.only_enchanted, "仅看24h附魔");
                            if ui.button("按规则一键回收").clicked() {
                                events.push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("自动保留≥品阶").color(MUTED_TEXT));
                            ui.add(egui::DragValue::new(&mut state.filter_min_tier).range(1..=5));
                            ui.label(RichText::new("词条≥").color(MUTED_TEXT));
                            ui.add(egui::DragValue::new(&mut state.filter_min_affixes).range(0..=6));
                            ui.label(RichText::new("金词条≥").color(MUTED_TEXT));
                            ui.add(egui::DragValue::new(&mut state.filter_min_gold_affixes).range(0..=4));
                            if ui.small_button("保存过滤").clicked() {
                                events.push(UiEvent::V3Action(V3ActionRequest::UpdateEquipFilter {
                                    min_tier: state.filter_min_tier,
                                    min_affixes: state.filter_min_affixes,
                                    min_gold_affixes: state.filter_min_gold_affixes,
                                }));
                            }
                        });
                        ui.separator();
                        let rows = filter_equip_entries(&equips, &state.equip_filter);
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            if rows.is_empty() {
                                ui.label(RichText::new("暂无符合条件的装备（打怪掉落自动鉴定入包）").color(MUTED_TEXT));
                            }
                            for eq in rows {
                                let (t_name, t_col) = tier_label(eq.tier);
                                ui.horizontal(|ui| {
                                    ui.colored_label(t_col, format!("[{t_name}] {}", eq.name));
                                    ui.label(
                                        RichText::new(format!(
                                            "词条:{} 金:{}",
                                            eq.affixes.len(),
                                            eq.gold_count()
                                        ))
                                        .color(GOLD_TEXT),
                                    );
                                    if let Some(ref enc) = eq.enchant_label {
                                        ui.colored_label(
                                            JADE_TEXT,
                                            format!(
                                                "{enc} ({})",
                                                format_remaining_duration_zh(eq.enchant_remaining_secs)
                                            ),
                                        );
                                    }
                                    if eq.tier < 5 && ui.small_button("升品").clicked() {
                                        events.push(UiEvent::V3Action(V3ActionRequest::TierUpgrade(
                                            eq.item_uid,
                                        )));
                                    }
                                    if eq.enchant_label.is_none() && ui.small_button("24h附魔").clicked() {
                                        events.push(UiEvent::V3Action(V3ActionRequest::TempEnchant24h {
                                            item_uid: eq.item_uid,
                                            enchant_id: String::new(),
                                        }));
                                    }
                                });
                            }
                        });
                    }
                    V3BagTab::Items => {
                        ui.horizontal_wrapped(|ui| {
                            for cat in V3ItemCategory::ALL_TABS {
                                ui.selectable_value(&mut state.item_category, cat, cat.label());
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("搜索：").color(MUTED_TEXT));
                            ui.text_edit_singleline(&mut state.item_keyword);
                        });
                        let rows = filter_stack_entries(&items, state.item_category, &state.item_keyword);
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for it in rows {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{} ×{}", it.name, it.quantity)).color(Color32::WHITE));
                                    if it.pet_spring_remaining_secs > 0 {
                                        ui.colored_label(
                                            JADE_TEXT,
                                            format!(
                                                "单宠灵泉 {}",
                                                format_remaining_duration_zh(it.pet_spring_remaining_secs)
                                            ),
                                        );
                                    }
                                });
                            }
                        });
                    }
                }
            });
        if let Some(inner) = win {
            interactive_rects.push(inner.response.rect);
        }
    }

    if state.tower_ranking_open {
        let rows = live.as_ref().map(|s| s.tower_ranks.clone()).unwrap_or_default();
        let win = egui::Window::new(RichText::new("通天塔周排行榜（每周日 24:00 结算）").color(GOLD_TEXT).strong())
            .order(egui::Order::Foreground)
            .open(&mut state.tower_ranking_open)
            .frame(xianxia_frame())
            .default_pos(plane.rect(130.0, 56.0, 410.0, 280.0).min)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("挑战通天塔下一层").clicked() {
                        events.push(UiEvent::V3Action(V3ActionRequest::TowerChallenge));
                    }
                    if ui.small_button("刷新榜单").clicked() {
                        events.push(UiEvent::V3Action(V3ActionRequest::Status));
                    }
                });
                if let Some((ok, ref msg)) = server_msg {
                    ui.colored_label(if ok { JADE_TEXT } else { Color32::LIGHT_RED }, msg);
                }
                ui.separator();
                if rows.is_empty() {
                    ui.label(RichText::new("本周尚无登榜记录，点击上方按钮挑战冲榜！").color(MUTED_TEXT));
                }
                for r in &rows {
                    ui.horizontal(|ui| {
                        ui.colored_label(GOLD_TEXT, format!("#{}", r.rank));
                        ui.strong(&r.player_name);
                        ui.label(format!(
                            "{} · {}层 · {}秒",
                            r.profession, r.highest_floor, r.clear_time_secs
                        ));
                        ui.colored_label(JADE_TEXT, &r.weekly_reward_preview);
                    });
                }
            });
        if let Some(inner) = win {
            interactive_rects.push(inner.response.rect);
        }
    }

    if world.on_sale {
        let stall_rect = plane.rect(315.0, 20.0, 240.0, 56.0);
        let sr = egui::Area::new(egui::Id::new("xlqy.v3.stall_readout"))
            .order(egui::Order::Foreground)
            .fixed_pos(stall_rect.min)
            .show(ctx, |ui| {
                xianxia_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("摆摊定价(0%税)：").color(GOLD_TEXT));
                        ui.text_edit_singleline(&mut state.stall_price_draft);
                    });
                    draw_stall_price_readout(ui, &state.stall_price_draft);
                    if let Some(ref fb) = state.last_feedback {
                        let _ = draw_chat_coord_chips(ui, fb, current_map);
                    }
                });
            });
        interactive_rects.push(sr.response.rect);
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::screen_ui::activity_hub::snapshot_tests::{save_png, EguiSoftwareRenderer};
    use xlqy_core::v3_ui::{UiAffixLine, V3FeatureVisibility};

    fn sample_sky_board() -> SkyBoardUiView {
        SkyBoardUiView {
            period_label: "双休日狂欢 · 灵气爆发".into(),
            equip_drop_mult: 1.35,
            gold_affix_mult: 1.40,
            rare_drop_mult: 1.50,
            tide_maps: vec![
                ("武当山".into(), [640, 480]),
                ("衡山".into(), [640, 480]),
            ],
            next_rotation_secs: 4_200,
        }
    }

    fn sample_realm_options(money: u64) -> Vec<SecretRealmOptionView> {
        vec![
            ("qixing_2f", "七星洞二层（挂机宝洞）", "七星洞二层", 20_000),
            ("huayu_2f", "花雨洞二层（挂机宝洞）", "花雨洞二层", 20_000),
            ("trial_illusion", "试炼幻境（试炼挂机）", "试炼幻境", 30_000),
            ("beast_valley", "灵兽谷（宠物副本）", "灵兽谷", 40_000),
            ("wind_platform", "御风台（坐骑副本）", "御风台", 40_000),
            ("sky_tower", "通天塔（30层周榜）", "通天塔", 50_000),
        ]
        .into_iter()
        .map(|(id, label, map_name, fee)| SecretRealmOptionView {
            id: id.into(),
            label: label.into(),
            map_name: map_name.into(),
            entry_fee: fee,
            entry_fee_zh: format_money_zh(fee),
            affordable: money >= fee,
        })
        .collect()
    }

    fn sample_equips() -> Vec<UiEquipEntry> {
        vec![
            UiEquipEntry {
                item_uid: 1001,
                name: "【神器】太古天雷剑".into(),
                slot_kind: 7,
                tier: 4,
                affixes: vec![
                    UiAffixLine { id: "lifesteal".into(), label: "攻击吸血".into(), value: 6, unit: "%".into(), is_gold: true },
                    UiAffixLine { id: "attack_pct".into(), label: "攻击百分比".into(), value: 12, unit: "%".into(), is_gold: true },
                    UiAffixLine { id: "crit_rate".into(), label: "暴击率".into(), value: 9, unit: "%".into(), is_gold: true },
                ],
                enchant_label: Some("破军 +16%".into()),
                enchant_remaining_secs: 82_800,
            },
            UiEquipEntry {
                item_uid: 1002,
                name: "【凡器】极品青铜胚".into(),
                slot_kind: 7,
                tier: 0,
                affixes: vec![
                    UiAffixLine { id: "hp_regen".into(), label: "每秒回血".into(), value: 135, unit: "".into(), is_gold: true },
                ],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
            UiEquipEntry {
                item_uid: 1003,
                name: "【凡器】普通铁刀".into(),
                slot_kind: 7,
                tier: 0,
                affixes: vec![
                    UiAffixLine { id: "defense_pct".into(), label: "防御百分比".into(), value: 2, unit: "%".into(), is_gold: false },
                ],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
        ]
    }

    fn sample_items() -> Vec<UiStackEntry> {
        vec![
            UiStackEntry { item_uid: 2001, name: "土地卷轴（永久）".into(), category: V3ItemCategory::ScrollsTokens, quantity: 1, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2002, name: "秘境卷轴（永久）".into(), category: V3ItemCategory::ScrollsTokens, quantity: 1, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2003, name: "天兽令".into(), category: V3ItemCategory::ScrollsTokens, quantity: 18, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2004, name: "神器碎片".into(), category: V3ItemCategory::GemsTalismans, quantity: 22, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2005, name: "强化宝石".into(), category: V3ItemCategory::GemsTalismans, quantity: 14, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2006, name: "一级矿藏".into(), category: V3ItemCategory::Materials, quantity: 320, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2007, name: "血灵食".into(), category: V3ItemCategory::Materials, quantity: 145, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2008, name: "冬之仙子（传世神兽）".into(), category: V3ItemCategory::PetsMounts, quantity: 1, pet_spring_remaining_secs: 79_200, mount_affixes: vec![] },
        ]
    }

    fn sample_ranking() -> Vec<TowerRankRowUiView> {
        vec![
            TowerRankRowUiView { rank: 1, player_name: "齐天战神".into(), profession: "道家".into(), highest_floor: 30, clear_time_secs: 72, weekly_reward_preview: "天兽令×5 神器碎片×5 150万钱「通天至尊」".into() },
            TowerRankRowUiView { rank: 2, player_name: "剑指武当".into(), profession: "释家".into(), highest_floor: 30, clear_time_secs: 84, weekly_reward_preview: "天兽令×3 神器碎片×3 80万钱「通天圣手」".into() },
            TowerRankRowUiView { rank: 3, player_name: "冰心儒生".into(), profession: "儒家".into(), highest_floor: 29, clear_time_secs: 91, weekly_reward_preview: "天兽令×3 神器碎片×3 80万钱「通天圣手」".into() },
        ]
    }

    fn non_blank_pixel_ratio(rgba: &[u8]) -> f64 {
        let mut lit = 0usize;
        for px in rgba.chunks_exact(4) {
            if px[0] > 20 || px[1] > 20 || px[2] > 20 {
                lit += 1;
            }
        }
        lit as f64 / (rgba.len() / 4) as f64
    }

    /// Real `EguiSoftwareRenderer` visual & interactive snapshot test for ALL
    /// XLQY 3.0 panels. Set `XLQY_V3_DEMO_FRAMES_DIR=/path` to export the full
    /// sequential PNG storyboard for MP4 video encoding.
    #[test]
    fn v3_panels_software_render_and_optional_video_storyboard() {
        let mut renderer = EguiSoftwareRenderer::new();
        let export_dir = std::env::var("XLQY_V3_DEMO_FRAMES_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from);
        if let Some(ref d) = export_dir {
            std::fs::create_dir_all(d).expect("create demo frames dir");
        }
        let mut frame_idx = 0usize;
        fn emit(
            renderer: &mut EguiSoftwareRenderer,
            export_dir: &Option<std::path::PathBuf>,
            frame_idx: &mut usize,
            repeat: usize,
            banner: &str,
            mut draw_body: impl FnMut(&egui::Context),
        ) {
            for _ in 0..repeat {
                let (rgba, _tree, _events) = renderer.render_frame(vec![], None, |ctx, _plane, _ev, _trace| {
                    egui::Area::new(egui::Id::new("v3_demo_banner"))
                        .fixed_pos(egui::pos2(12.0, 8.0))
                        .show(ctx, |ui| {
                            egui::Frame::window(ui.style()).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.colored_label(
                                        Color32::from_rgb(255, 200, 90),
                                        format!("XLQY 3.0 · {banner}"),
                                    );
                                    ui.separator();
                                    draw_money_label(ui, 152_480_000);
                                });
                            });
                        });
                    draw_body(ctx);
                });
                assert!(non_blank_pixel_ratio(&rgba) > 0.25, "frame {banner} rendered blank");
                if let Some(ref d) = export_dir {
                    save_png(&d.join(format!("frame_{:04}.png", *frame_idx)), &rgba);
                }
                *frame_idx += 1;
            }
        }

        // Scene 1: Character creation & 3.0 Starter Pack (10万钱, zero 元宝, 土地/秘境卷轴)
        let vis = V3FeatureVisibility::default();
        assert!(!vis.show_cash_shop && !vis.show_yuanbao && !vis.show_offline_afk);
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "① 新角色开局（10万钱 · 无藏珍阁 · 土地/秘境永久卷轴）", |ctx| {
            egui::Window::new("XLQY 3.0 新手开局礼包").default_pos([40.0, 72.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("起步资金：");
                    draw_money_label(ui, 100_000);
                });
                ui.label("• 实用起步宠物：仙灵兽 ×1（60级 5★）");
                ui.label("• 永久跑图卷轴：土地卷轴（传门口）+ 秘境卷轴（付费入场）");
                ui.label("• 飞升与经验：一至四次飞升丹 + 经验丹 ×3（直达三飞）");
                ui.colored_label(Color32::from_rgb(130, 225, 160), "✓ 已移除藏珍阁/元宝/洗练石/离线挂机，装备坐骑全靠打！");
            });
        });

        // Scene 2: HUD 「天时灵气看板」 (Weekend 1.4x + 90-min 华中 灵气潮汐)
        let board = sample_sky_board();
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "② 动态概率「天时灵气看板」（双休日 + 90分钟华中灵气潮汐）", |ctx| {
            let mut open = true;
            let _ = draw_sky_board_panel(ctx, &mut open, &board, "武当山");
        });

        // Scene 3: Paid 「秘境卷轴」 Destination Picker
        let realms = sample_realm_options(152_480_000);
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "③ 付费「秘境卷轴」（七星洞/花雨洞/试炼幻境/三副本）", |ctx| {
            let mut open = true;
            let _ = draw_secret_realm_picker(ctx, &mut open, 152_480_000, &realms);
        });

        // Scene 4: Infinite Equipment Bag + 寻道大千 Auto-Filter & One-Click Recycle
        let mut equips = sample_equips();
        let items = sample_items();
        let mut tab = V3BagTab::Equipment;
        let mut eq_filter = UiEquipFilterState::default();
        let mut cat = V3ItemCategory::All;
        let mut kw = String::new();
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "④ 无限装备背包 · 寻道大千规则滤装与一键回收", |ctx| {
            let mut open = true;
            let _ = draw_infinite_bag_panel(ctx, &mut open, &mut tab, &mut eq_filter, &mut cat, &mut kw, &equips, &items);
        });

        // Scene 4b: After One-Click Recycle (junk mortal iron sword recycled -> +钱 +元神)
        equips.retain(|e| e.item_uid != 1003);
        tab = V3BagTab::Items;
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "⑤ 一键回收完成 · 7分类无限物品包（含单宠灵泉倒计时）", |ctx| {
            let mut open = true;
            let _ = draw_infinite_bag_panel(ctx, &mut open, &mut tab, &mut eq_filter, &mut cat, &mut kw, &equips, &items);
        });

        // Scene 5: 0% Tax Traditional Stall (亿/万/千 live Chinese readout + 24h enchant countdown)
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "⑥ 0% 税率传统摆摊（亿/万/千实时大写读数 + 24h附魔倒计时）", |ctx| {
            egui::Window::new("主城传统摆摊 · 上架与悬浮提示").default_pos([40.0, 72.0]).show(ctx, |ui| {
                ui.label("上架装备：【神器】太古天雷剑（攻击吸血+6% 攻击+12% 暴击+9%）");
                ui.colored_label(Color32::from_rgb(120, 220, 255), "单件限时附魔：破军 +16%（剩余 23小时0分，交易不暂停）");
                ui.separator();
                ui.label("输入售价（钱）：150000000");
                draw_stall_price_readout(ui, "150000000");
            });
        });

        // Scene 6: World Boss & Clickable Walk-Only Chat Coordinates
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "⑦ 世界Boss纯个人最高伤归属 · 聊天可点击坐标自动寻路", |ctx| {
            egui::Window::new("世界频道 · Boss 刷新与寻路").default_pos([40.0, 72.0]).show(ctx, |ui| {
                let line1 = "【世界Boss】「武当魔尊」已刷新于 [武当山 (1280, 960)]！最高伤害独享归属（必爆随机词条神器）！";
                ui.label(line1);
                let _ = draw_chat_coord_chips(ui, line1, "武当山");
                ui.separator();
                let line2 = "【全服稀有大Boss】「巫山太古魔神」已降临 [巫山 (1480, 1020)]！可爆特殊属性可升级坐骑与天兽令！";
                ui.label(line2);
                let _ = draw_chat_coord_chips(ui, line2, "武当山");
            });
        });

        // Scene 7: 「天兽令」 Gacha Wheel (120/25 transparent hard pity + 齐天大圣 hit!)
        let gacha = GachaWheelUiView {
            token_count: 17,
            mythic_pity: 0,
            mythic_hard_pity: 120,
            rare_pity: 0,
            rare_hard_pity: 25,
            last_reward: Some("★ 传世神兽「齐天大圣」（对Boss终伤+15%，每6击必双倍暴击）".into()),
        };
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "⑧ 「天兽令」摇奖轮盘（120/25 透明保底 · 喜获齐天大圣）", |ctx| {
            let mut open = true;
            let _ = draw_gacha_wheel_panel(ctx, &mut open, &gacha);
        });

        // Scene 8: 通天塔 30-Floor Weekly Ranking (Sunday 24:00 settlement)
        let ranking = sample_ranking();
        emit(&mut renderer, &export_dir, &mut frame_idx, 18, "⑨ 通天塔 30 层周排行榜（每周日 24:00 定时结算发奖）", |ctx| {
            let mut open = true;
            draw_tower_ranking_panel(ctx, &mut open, &ranking);
        });

        assert!(frame_idx >= 9);
    }

    /// Snapshot test for the ACTUAL production `draw_v3_hud_overlay` (all 5
    /// obsidian-gold `Order::Foreground` windows + stall 0%-tax readout + 1,200+
    /// item infinite bag + strict non-overlap with top 20px bar).
    #[test]
    fn v3_live_overlay_all_panels_snapshot_and_layout_invariants() {
        let mut renderer = EguiSoftwareRenderer::new();
        let mut world = xlqy_core::WorldSnapshot::default();
        world.char.gold = 152_480_000;
        world.char.map = "武当山".into();
        world.on_sale = true;

        let mut equips = sample_equips();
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
        equips.push(UiEquipEntry {
            item_uid: 9999,
            name: "测试凡器木剑".into(),
            slot_kind: 1,
            tier: 1,
            affixes: vec![],
            enchant_label: None,
            enchant_remaining_secs: 0,
        });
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
            equips,
            items,
            tower_ranks: sample_ranking(),
            filter_min_tier: 2,
            filter_min_affixes: 2,
            filter_min_gold_affixes: 1,
        });

        let mut state = V3HudState {
            sky_board_open: true,
            secret_realm_open: true,
            gacha_open: true,
            infinite_bag_open: true,
            tower_ranking_open: true,
            stall_price_draft: "150000000".into(),
            last_feedback: Some("【世界Boss】「武当魔尊」刷新于 [武当山 (1620, 1140)]".into()),
            ..V3HudState::default()
        };
        let mut rects = Vec::new();
        let (rgba, _tree, events) = renderer.render_frame(vec![], None, |ctx, plane, ev, _trace| {
            draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev);
        });
        assert!(non_blank_pixel_ratio(&rgba) > 0.30, "live v3 overlay rendered blank");
        assert!(events.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::Status))));
        assert!(!rects.is_empty());
        assert!(rects[0].min.y >= 20.0, "v3 top dock overlapped top status bar: {:?}", rects[0]);
        assert!(rects.len() >= 7, "expected >=7 interactive rects, got {}", rects.len());
    }
}
