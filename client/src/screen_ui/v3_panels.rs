//! XLQY 3.0 Rust Native Desktop & Web WASM `egui` UI panels:
//! - HUD 「天时灵气看板」 badge & popup
//! - 「秘境卷轴」 paid destination picker (shows 「钱」 fee)
//! - 「天兽令」 gacha wheel modal with transparent 120/25 pity progress
//! - Infinite Dual-Region Bag (Equipment multi-filter + 寻道大千 one-click
//!   recycle, and 7-category Item Bag with live search)
//! - Stall price input live `亿/万/千` Chinese readout & enchant/灵泉 tooltips
//! - Clickable `[地图名 (x, y)]` walk-only chat chips.

use bevy_egui::egui::{self, Color32, RichText};
use xlqy_core::v3_ui::{
    click_chat_coord, filter_equip_entries, filter_stack_entries, format_money_zh,
    format_remaining_duration_zh, money_tier_rgb, parse_chat_coords, stall_price_input_readout,
    GachaWheelUiView, SecretRealmOptionView, SkyBoardUiView, TowerRankRowUiView,
    UiChatCoordClickResult, UiEquipEntry, UiEquipFilterState, UiStackEntry, V3BagTab,
    V3ItemCategory,
};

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
