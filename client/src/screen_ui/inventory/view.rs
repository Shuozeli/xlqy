//! XLQY 3.0 Redesigned Infinite Dual-Region Bag & Equipment Sheet (`WindowId::Inventory`).
//!
//! Replaces the legacy DFM `panel-inventory` bitmap completely with the same
//! "visionOS Dark Glass Lite" design language (`screen_ui::glass` +
//! `activity_hub::{theme, fx}`) used by `活动中心` and `日常追踪`:
//! - Left column: 10 equipped slots (real native icons + tooltips), 6 combat
//!   attributes, formatted 「钱」 (`亿/万/千`), and `摆摊`/`加锁`/`整理`/`秘境`
//! - Right column: Apple Segmented Control switching cleanly between:
//!   1. `物品与材料`: 7-category capsule strip + search + interactive glass grid
//!      for all player bag items (`inventory.bag.{idx}`) + infinite server stacks
//!      with `单宠灵泉` countdown badges and `天兽令` direct `摇奖` action.
//!   2. `装备背包`: keyword search + `仅看24h附魔` iOS toggle + platinum CTA
//!      `一键回收` + `寻道大千` auto-filter steppers + scrollable equipment cards
//!      with tier pills, innate affix counts, 24h enchant timers, `[升品]`, and
//!      `[24h附魔]`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    filter_equip_entries, filter_stack_entries, format_remaining_duration_zh, V3ActionRequest,
    V3BagTab, V3ItemCategory,
};
use xlqy_core::{SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{
    glass_pill_button, money_color, money_label_text, tier_style, V3HudState,
};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::{item, layout};

pub(super) const TEXT: Color32 = theme::LABEL;
const GOLD: Color32 = theme::IOS_ORANGE;
const PARENT: &str = "window.Inventory";

fn paint_bag_glyph(painter: &egui::Painter, center: Pos2, r: f32, ink: Color32) {
    let st = Stroke::new((r * 0.24).max(1.1), ink);
    let body = egui::Rect::from_center_size(
        Pos2::new(center.x, center.y + r * 0.16),
        egui::vec2(r * 1.25, r * 1.05),
    );
    painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
    painter.line_segment(
        [
            Pos2::new(center.x - r * 0.35, body.top()),
            Pos2::new(center.x - r * 0.35, center.y - r * 0.56),
        ],
        st,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + r * 0.35, body.top()),
            Pos2::new(center.x + r * 0.35, center.y - r * 0.56),
        ],
        st,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - r * 0.35, center.y - r * 0.56),
            Pos2::new(center.x + r * 0.35, center.y - r * 0.56),
        ],
        st,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    _assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    item_menu_open: bool,
    v3: &mut V3HudState,
) {
    let mut hovered_tooltip = None;
    let s = frame.plane.scale;
    let win = layout::WINDOW;
    let win_rect = frame.rect(win.0, win.1, win.2, win.3);
    let _ = frame.interact(ui, PARENT, win_rect);
    frame.record(
        PARENT,
        "ui.screen-tree",
        UiNodeKind::Window,
        win,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(PARENT, None, Some(win));

    let live = crate::runtime::inbox::v3::latest();
    let money = view.gold.max(0) as u64;
    let v3_equips = live.as_ref().map(|st| st.equips.as_slice()).unwrap_or(&[]);
    let v3_items = live.as_ref().map(|st| st.items.as_slice()).unwrap_or(&[]);

    // 1. VisionOS Dark Glass Lite sheet + Header (matches 活动中心 pixel-for-pixel)
    glass::paint_sheet(ui, frame, win);
    let subtitle = format!("{} · 无限双区分类背包", money_label_text(money));
    glass::header(
        ui,
        frame,
        glass::Header {
            parent: PARENT,
            window: win,
            icon: Some(paint_bag_glyph),
            title: "道具与无限背包",
            subtitle: (&subtitle, money_color(money)),
            close_id: "window.Inventory.close",
            close: UiEvent::CloseWindow(WindowId::Inventory),
        },
    );
    let sep_rect = frame.rect(win.0 + 14.0, win.1 + 48.0, win.2 - 28.0, 1.0);
    ui.painter().line_segment(
        [sep_rect.left_top(), sep_rect.right_top()],
        Stroke::new(1.0, theme::SEPARATOR),
    );

    // 2. Left Column — Equipped Paperdoll Card
    fx::paint_ios_card(
        ui.painter(),
        frame.rect(
            layout::EQUIP_CARD.0,
            layout::EQUIP_CARD.1,
            layout::EQUIP_CARD.2,
            layout::EQUIP_CARD.3,
        ),
        10.0 * s,
        false,
    );
    glass::label(
        ui,
        frame,
        (layout::EQUIP_CARD.0 + 10.0, layout::EQUIP_CARD.1 + 4.0, 120.0, 16.0),
        "当前装备",
        9.6,
        theme::LABEL_2,
    );
    for (x, y, equip_slot, slot_label) in layout::EQUIPMENT {
        let cell_src = (x, y, 36.0, 36.0);
        let item_val = view
            .equip
            .get(equip_slot.to_idx() as usize)
            .and_then(|cell| cell.item.as_ref());
        let slot_ref = SlotRef::Equip(equip_slot);
        hovered_tooltip = slot(
            ui,
            frame,
            &format!("inventory.equip.{}", equip_slot.to_idx()),
            cell_src,
            Some(slot_label),
            item_val,
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
        )
        .or(hovered_tooltip);
    }

    // 3. Left Column — Combat Attributes Card
    fx::paint_ios_card(
        ui.painter(),
        frame.rect(
            layout::STATS_CARD.0,
            layout::STATS_CARD.1,
            layout::STATS_CARD.2,
            layout::STATS_CARD.3,
        ),
        10.0 * s,
        false,
    );
    glass::label(
        ui,
        frame,
        (layout::STATS_CARD.0 + 10.0, layout::STATS_CARD.1 + 4.0, 120.0, 16.0),
        "角色属性",
        9.6,
        theme::LABEL_2,
    );
    for (index, (ax, ay, aw, ah, stat_lbl)) in layout::ATTRIBUTES.into_iter().enumerate() {
        let val_str = view.attributes[index].to_string();
        glass::label(ui, frame, (ax, ay, 30.0, ah), stat_lbl, 9.2, theme::LABEL_2);
        glass::text(
            ui,
            frame,
            (ax + 26.0, ay, aw - 26.0, ah),
            (&val_str, 9.8, theme::LABEL),
            Align2::RIGHT_CENTER,
        );
        frame.record(
            &format!("inventory.attribute.{index}"),
            PARENT,
            UiNodeKind::Text,
            (ax, ay, aw, ah),
            vec![glass::text_trace(&val_str, "inventory.attribute", 9.8, theme::LABEL)],
            None,
        );
    }

    // 4. Left Column — Formatted 「钱」 Balance Card (`亿/万/千`)
    let gold_r = frame.rect(
        layout::GOLD_CARD.0,
        layout::GOLD_CARD.1,
        layout::GOLD_CARD.2,
        layout::GOLD_CARD.3,
    );
    fx::paint_ios_card(ui.painter(), gold_r, 9.0 * s, false);
    ui.painter().circle_filled(
        Pos2::new(gold_r.left() + 11.0 * s, gold_r.center().y),
        3.2 * s,
        theme::IOS_ORANGE,
    );
    let gold_str = money_label_text(money);
    glass::label(
        ui,
        frame,
        (layout::GOLD_CARD.0 + 18.0, layout::GOLD_CARD.1, 32.0, layout::GOLD_CARD.3),
        "携带",
        9.2,
        theme::LABEL_2,
    );
    glass::text(
        ui,
        frame,
        (layout::GOLD_CARD.0 + 46.0, layout::GOLD_CARD.1, layout::GOLD_CARD.2 - 56.0, layout::GOLD_CARD.3),
        (&gold_str, 10.6, money_color(money)),
        Align2::RIGHT_CENTER,
    );
    frame.record(
        "inventory.gold",
        PARENT,
        UiNodeKind::Text,
        layout::GOLD_CARD,
        vec![glass::text_trace(&gold_str, "inventory.gold", 10.6, money_color(money))],
        None,
    );

    // 5. Left Column — Action Capsules (摆摊 / 加锁 / 整理 / 秘境)
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.vending",
        layout::VENDING,
        "摆摊",
        true,
        true,
    ) {
        frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.lock",
        layout::LOCK,
        if world.item_locked { "已加锁" } else { "加锁" },
        false,
        true,
    ) {
        frame.events.push(UiEvent::InventoryLockToggle {
            locked: world.item_locked,
        });
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.sort",
        layout::SORT,
        "整理",
        false,
        true,
    ) {
        frame.events.push(UiEvent::SortBag);
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.secret_realm",
        layout::SECRET_REALM_BTN,
        "秘境卷轴",
        false,
        true,
    ) {
        v3.secret_realm_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    // 6. Right Main Area — Apple Segmented Control (物品与材料 | 装备背包)
    draw_bag_segmented_control(
        ui,
        frame,
        v3,
        view.bag.iter().filter(|c| c.item.is_some()).count() + v3_items.len(),
        v3_equips.len(),
    );

    match v3.active_bag_tab {
        V3BagTab::Items => {
            hovered_tooltip = draw_items_tab(
                ui,
                frame,
                world,
                view,
                v3,
                v3_items,
            )
            .or(hovered_tooltip);
        }
        V3BagTab::Equipment => {
            draw_equipment_tab(ui, frame, v3, v3_equips);
        }
    }

    // 7. Fixed Footer Toast Strip (never shifts layout or buttons!)
    if let Some(st) = live.as_ref().filter(|s| !s.message.is_empty()) {
        glass::label(
            ui,
            frame,
            (layout::RIGHT_X + 2.0, win.1 + win.3 - 22.0, layout::RIGHT_W - 4.0, 16.0),
            &st.message,
            9.2,
            if st.ok { theme::IOS_GREEN } else { theme::IOS_RED },
        );
    }

    if let Some((anchor, tooltip)) = hovered_tooltip.filter(|_| !item_menu_open) {
        item_tooltip(ui, frame, anchor, &tooltip, "inventory", PARENT);
    }
}

fn draw_bag_segmented_control(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    item_count: usize,
    equip_count: usize,
) {
    let s = frame.plane.scale;
    let bar = layout::SEGMENT_BAR;
    let well = frame.rect(bar.0, bar.1, bar.2, bar.3);
    ui.painter()
        .rect_filled(well, CornerRadius::same((8.0 * s) as u8), theme::WELL_BG);
    ui.painter().rect_stroke(
        well,
        CornerRadius::same((8.0 * s) as u8),
        Stroke::new(0.8, theme::CARD_EDGE),
        StrokeKind::Inside,
    );
    let half_w = (bar.2 - 4.0) * 0.5;
    let tabs = [
        ("inventory.tab.items", format!("物品与材料 ({item_count})"), V3BagTab::Items),
        ("inventory.tab.equips", format!("装备背包 ({equip_count})"), V3BagTab::Equipment),
    ];
    for (idx, (id, lbl, tab)) in tabs.into_iter().enumerate() {
        let seg_src: SourceRect = (bar.0 + 2.0 + idx as f32 * half_w, bar.1 + 2.0, half_w, bar.3 - 4.0);
        let seg_rect = frame.rect(seg_src.0, seg_src.1, seg_src.2, seg_src.3);
        let resp = frame.interact(ui, id, seg_rect);
        let selected = v3.active_bag_tab == tab;
        if selected {
            fx::paint_glass_surface(
                ui.painter(),
                seg_rect,
                6.5 * s,
                theme::THUMB_BG,
                theme::GLASS_EDGE,
                theme::GLASS_SPECULAR,
                0.8,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same((6.5 * s) as u8), theme::CARD_HOVER);
        }
        let fg = if selected { theme::LABEL } else { theme::LABEL_2 };
        ui.painter()
            .text(seg_rect.center(), Align2::CENTER_CENTER, &lbl, glass::font(frame, 10.2), fg);
        frame.record(
            id,
            PARENT,
            UiNodeKind::Button,
            seg_src,
            vec![glass::text_trace(&lbl, id, 10.2, fg)],
            Some("local_tab_switch"),
        );
        if resp.clicked() && !selected {
            v3.active_bag_tab = tab;
            frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
        }
    }
}

fn draw_items_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    v3: &mut V3HudState,
    v3_items: &[xlqy_core::v3_ui::UiStackEntry],
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rx = layout::RIGHT_X;
    let rw = layout::RIGHT_W;

    // 7-category compact pill strip (2 neat rows of 4 capsules)
    let short_labels: [(V3ItemCategory, &str); 8] = [
        (V3ItemCategory::All, "全部"),
        (V3ItemCategory::Materials, "材料"),
        (V3ItemCategory::GemsTalismans, "宝石"),
        (V3ItemCategory::Potions, "丹药"),
        (V3ItemCategory::ScrollsTokens, "卷轴"),
        (V3ItemCategory::CosmeticsMisc, "外观"),
        (V3ItemCategory::PetsMounts, "宠骑"),
        (V3ItemCategory::QuestItems, "任务"),
    ];
    let pill_w = (rw - 12.0) * 0.25;
    for (idx, (cat, lbl)) in short_labels.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let psrc: SourceRect = (rx + col * (pill_w + 4.0), layout::WINDOW.1 + 88.0 + row * 21.0, pill_w, 18.0);
        let prect = frame.rect(psrc.0, psrc.1, psrc.2, psrc.3);
        let id = format!("inventory.cat.{idx}");
        let resp = frame.interact(ui, &id, prect);
        let active = v3.item_category == cat;
        let (fill, fg) = if active {
            (theme::IOS_BLUE_SOFT, theme::IOS_BLUE)
        } else if resp.hovered() {
            (theme::CARD_HOVER, theme::LABEL)
        } else {
            (theme::CARD_BG, theme::LABEL_2)
        };
        ui.painter()
            .rect_filled(prect, CornerRadius::same((9.0 * s) as u8), fill);
        if active {
            ui.painter().rect_stroke(
                prect,
                CornerRadius::same((9.0 * s) as u8),
                Stroke::new(0.8, theme::IOS_BLUE),
                StrokeKind::Inside,
            );
        }
        ui.painter()
            .text(prect.center(), Align2::CENTER_CENTER, lbl, glass::font(frame, 9.0), fg);
        if resp.clicked() {
            v3.item_category = cat;
        }
        frame.record(&id, PARENT, UiNodeKind::Button, psrc, vec![glass::text_trace(lbl, &id, 9.0, fg)], Some("local_filter"));
    }

    // Search bar + Bag Pager strip (mathematically fits RIGHT_W = 298px)
    let search_src: SourceRect = (rx, layout::WINDOW.1 + 133.0, 166.0, 22.0);
    let search_rect = frame.rect(search_src.0, search_src.1, search_src.2, search_src.3);
    ui.painter()
        .rect_filled(search_rect, CornerRadius::same((7.0 * s) as u8), theme::WELL_BG);
    ui.scope_builder(egui::UiBuilder::new().max_rect(search_rect.shrink2(egui::vec2(6.0 * s, 2.0 * s))), |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut v3.item_keyword)
                .frame(egui::Frame::NONE)
                .hint_text("搜索道具或材料..."),
        );
    });
    let prev_ok = view.bag_page > 0;
    let next_ok = view.bag_page + 1 < view.bag_pages;
    if glass_pill_button(ui, frame, PARENT, "inventory.previous", (rx + 172.0, layout::WINDOW.1 + 134.0, 38.0, 20.0), "上页", false, prev_ok) {
        frame.events.push(UiEvent::BagPage(view.bag_page.saturating_sub(1) as u32));
    }
    let page_txt = format!("{}/{}", view.bag_page + 1, view.bag_pages.max(1));
    glass::text(ui, frame, (rx + 212.0, layout::WINDOW.1 + 134.0, 44.0, 20.0), (&page_txt, 9.4, theme::LABEL_2), Align2::CENTER_CENTER);
    if glass_pill_button(ui, frame, PARENT, "inventory.next", (rx + 258.0, layout::WINDOW.1 + 134.0, 40.0, 20.0), "下页", false, next_ok) {
        frame.events.push(UiEvent::BagPage((view.bag_page + 1) as u32));
    }

    // Interactive 8×3 Rounded Glass Grid for native player bag items (supports right-click 使用!)
    let mut hovered_tooltip = None;
    let kw_lower = v3.item_keyword.trim().to_lowercase();
    for (local, cell) in view.bag.iter().enumerate().take(24) {
        let shown_item = cell.item.as_ref().filter(|it| {
            kw_lower.is_empty() || it.name.to_lowercase().contains(&kw_lower)
        });
        let slot_ref = SlotRef::Bag(cell.index as u32);
        hovered_tooltip = slot(
            ui,
            frame,
            &format!("inventory.bag.{}", cell.index),
            layout::bag(local),
            None,
            shown_item,
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
        )
        .or(hovered_tooltip);
    }

    let native_names: std::collections::HashSet<&str> = view
        .bag
        .iter()
        .filter_map(|c| c.item.as_ref().map(|i| i.name.as_str()))
        .collect();
    let rows: Vec<_> = filter_stack_entries(v3_items, v3.item_category, &v3.item_keyword)
        .into_iter()
        .filter(|it| it.name != "新手大礼包" && !native_names.contains(it.name.as_str()))
        .collect();
    let vault_src: SourceRect = (rx, layout::WINDOW.1 + 284.0, rw, 184.0);
    let vault_rect = frame.rect(vault_src.0, vault_src.1, vault_src.2, vault_src.3);
    fx::paint_ios_card(ui.painter(), vault_rect, 10.0 * s, false);
    glass::label(
        ui,
        frame,
        (vault_src.0 + 10.0, vault_src.1 + 4.0, rw - 20.0, 16.0),
        &format!("无限分类材料与宠骑库（共 {} 项 · 无 200 格上限）", rows.len()),
        9.4,
        theme::LABEL_2,
    );
    let scroll_rect = frame.rect(vault_src.0 + 8.0, vault_src.1 + 22.0, vault_src.2 - 16.0, vault_src.3 - 28.0);
    let mut open_gacha = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            if rows.is_empty() {
                ui.label(egui::RichText::new("当前分类暂无无限库物品").color(theme::LABEL_3).size(10.0));
            }
            for it in rows {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} ×{}", it.name, it.quantity))
                            .color(theme::LABEL)
                            .size(10.5),
                    );
                    if it.name == "天兽令" {
                        if ui.small_button("摇奖").clicked() {
                            open_gacha = true;
                        }
                    }
                    if it.pet_spring_remaining_secs > 0 {
                        ui.label(
                            egui::RichText::new(format!(
                                "单宠灵泉 {}",
                                format_remaining_duration_zh(it.pet_spring_remaining_secs)
                            ))
                            .color(theme::IOS_GREEN)
                            .size(9.5),
                        );
                    }
                });
            }
        });
    });
    if open_gacha {
        v3.gacha_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    hovered_tooltip
}

fn draw_equipment_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    equips: &[xlqy_core::v3_ui::UiEquipEntry],
) {
    let s = frame.plane.scale;
    let rx = layout::RIGHT_X;
    let rw = layout::RIGHT_W;

    // Row 1: Search well + iOS Toggle 仅看24h附魔 + Platinum CTA 一键回收 (fits 298px)
    let search_rect = frame.rect(rx, layout::WINDOW.1 + 88.0, 96.0, 24.0);
    ui.painter()
        .rect_filled(search_rect, CornerRadius::same((7.0 * s) as u8), theme::WELL_BG);
    ui.scope_builder(egui::UiBuilder::new().max_rect(search_rect.shrink2(egui::vec2(6.0 * s, 2.0 * s))), |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut v3.equip_filter.keyword)
                .frame(egui::Frame::NONE)
                .hint_text("搜索装备..."),
        );
    });

    // iOS Toggle Pill: 仅看24h附魔 (explicitly recorded in UiRenderTree!)
    let tog_src: SourceRect = (rx + 102.0, layout::WINDOW.1 + 88.0, 100.0, 24.0);
    let tog_rect = frame.rect(tog_src.0, tog_src.1, tog_src.2, tog_src.3);
    let tog_resp = frame.interact(ui, "inventory.equip.only_enchanted", tog_rect);
    fx::paint_ios_card(ui.painter(), tog_rect, 7.0 * s, tog_resp.hovered());
    let ench_only_label = xlqy_core::tr!("仅24h附魔");
    glass::label(ui, frame, (tog_src.0 + 6.0, tog_src.1, 62.0, tog_src.3), ench_only_label, 8.8, theme::LABEL_2);
    let sw = frame.rect(tog_src.0 + tog_src.2 - 30.0, tog_src.1 + 5.0, 24.0, 14.0);
    fx::paint_ios_toggle(ui.painter(), sw, v3.equip_filter.only_enchanted, if v3.equip_filter.only_enchanted { 1.0 } else { 0.0 });
    frame.record(
        "inventory.equip.only_enchanted",
        PARENT,
        UiNodeKind::Button,
        tog_src,
        vec![glass::text_trace(ench_only_label, "inventory.equip.only_enchanted", 8.8, theme::LABEL_2)],
        Some("local_filter"),
    );
    if tog_resp.clicked() {
        v3.equip_filter.only_enchanted = !v3.equip_filter.only_enchanted;
    }

    // Platinum CTA: 一键回收
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.equip.recycle_all",
        (rx + 208.0, layout::WINDOW.1 + 88.0, rw - 208.0, 24.0),
        xlqy_core::tr!("一键回收"),
        true,
        true,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
    }

    // Row 2: 寻道大千 Auto-Filter Card
    let filt_src: SourceRect = (rx, layout::WINDOW.1 + 118.0, rw, 52.0);
    fx::paint_ios_card(ui.painter(), frame.rect(filt_src.0, filt_src.1, filt_src.2, filt_src.3), 9.0 * s, false);
    glass::label(ui, frame, (rx + 8.0, filt_src.1 + 4.0, 200.0, 16.0), "寻道大千 · 自动保留过滤规则", 9.2, theme::LABEL_2);
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "inventory.equip.save_filter",
        (rx + rw - 76.0, filt_src.1 + 4.0, 68.0, 18.0),
        "保存规则",
        false,
        true,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::UpdateEquipFilter {
            min_tier: v3.filter_min_tier,
            min_affixes: v3.filter_min_affixes,
            min_gold_affixes: v3.filter_min_gold_affixes,
        }));
    }
    let step_y = filt_src.1 + 26.0;
    let tier_name = tier_style(v3.filter_min_tier.saturating_sub(1)).0;
    if glass_pill_button(ui, frame, PARENT, "inventory.filter.tier", (rx + 8.0, step_y, 90.0, 20.0), &format!("品阶 ≥ {tier_name}"), false, true) {
        v3.filter_min_tier = if v3.filter_min_tier >= 5 { 1 } else { v3.filter_min_tier + 1 };
    }
    if glass_pill_button(ui, frame, PARENT, "inventory.filter.affix", (rx + 104.0, step_y, 90.0, 20.0), &format!("词条 ≥ {}", v3.filter_min_affixes), false, true) {
        v3.filter_min_affixes = (v3.filter_min_affixes + 1) % 5;
    }
    if glass_pill_button(ui, frame, PARENT, "inventory.filter.gold", (rx + 200.0, step_y, 90.0, 20.0), &format!("金词条 ≥ {}", v3.filter_min_gold_affixes), false, true) {
        v3.filter_min_gold_affixes = (v3.filter_min_gold_affixes + 1) % 4;
    }

    // Row 3: Scrollable Equipment Cards (per-item 升品 & 24h附魔)
    let rows = filter_equip_entries(equips, &v3.equip_filter);
    let list_y = layout::WINDOW.1 + 178.0;
    if rows.is_empty() {
        let empty_src: SourceRect = (rx, list_y, rw, 52.0);
        fx::paint_ios_card(ui.painter(), frame.rect(empty_src.0, empty_src.1, empty_src.2, empty_src.3), 9.0 * s, false);
        glass::text(
            ui,
            frame,
            empty_src,
            ("暂无符合条件的装备（野外击杀怪物自动鉴定入包）", 10.0, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    }
    for (idx, eq) in rows.iter().take(5).enumerate() {
        let cy = list_y + idx as f32 * 56.0;
        let csrc: SourceRect = (rx, cy, rw, 50.0);
        fx::paint_ios_card(ui.painter(), frame.rect(csrc.0, csrc.1, csrc.2, csrc.3), 9.0 * s, false);
        let (t_lbl, t_fg, t_bg) = tier_style(eq.tier);
        let badge_rect = frame.rect(rx + 10.0, cy + 8.0, 34.0, 16.0);
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same((5.0 * s) as u8), t_bg);
        ui.painter()
            .text(badge_rect.center(), Align2::CENTER_CENTER, t_lbl, glass::font(frame, 8.8), t_fg);
        glass::label(ui, frame, (rx + 48.0, cy + 7.0, 134.0, 18.0), &eq.name, 10.4, theme::LABEL);
        let affix_txt = if let Some(ref enc) = eq.enchant_label {
            format!(
                "{}词条 · {}金 · {}({})",
                eq.affixes.len(),
                eq.gold_count(),
                enc,
                format_remaining_duration_zh(eq.enchant_remaining_secs)
            )
        } else {
            format!("天生 {} 词条 · 金词条 {} 条", eq.affixes.len(), eq.gold_count())
        };
        glass::label(
            ui,
            frame,
            (rx + 10.0, cy + 28.0, 174.0, 16.0),
            &affix_txt,
            8.8,
            if eq.enchant_label.is_some() { theme::IOS_TEAL } else { theme::IOS_ORANGE },
        );
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("inventory.equip.upgrade.{idx}"),
            (rx + rw - 108.0, cy + 14.0, 44.0, 22.0),
            "升品",
            false,
            true,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::TierUpgrade(eq.item_uid)));
        }
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("inventory.equip.enchant.{idx}"),
            (rx + rw - 60.0, cy + 14.0, 54.0, 22.0),
            "24h附魔",
            false,
            true,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::TempEnchant24h {
                item_uid: eq.item_uid,
                enchant_id: "breaker".into(),
            }));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn slot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    empty_hint: Option<&str>,
    value: Option<&xlqy_core::ItemView>,
    slot: SlotRef,
    world: &xlqy_core::WorldSnapshot,
    occupant: Option<xlqy_core::ItemRef>,
    shop_service: Option<&xlqy_core::ShopServiceContext>,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let source_hovered = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|position| rect.contains(position))
    });
    let hovered = response.hovered() || source_hovered;

    // Rounded dark-glass slot well (matching 活动中心 / 宝石镶嵌 visual system)
    let cr = CornerRadius::same((7.0 * s) as u8);
    ui.painter().rect_filled(rect, cr, theme::WELL_BG);
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(
            if hovered { 1.2 } else { 0.8 },
            if hovered { theme::IOS_ORANGE } else { theme::GLASS_EDGE },
        ),
        StrokeKind::Inside,
    );
    if value.is_none() {
        if let Some(lbl) = empty_hint {
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, lbl, glass::font(frame, 8.5), theme::LABEL_3);
        }
    }

    let inner = rect.shrink(2.0 * s);
    let painted_item = value.and_then(|value| item::paint(ui, frame.plane, inner, value));
    if response.clicked() {
        let service_accepts_slot = shop_service.is_some_and(|context| {
            matches!(slot, SlotRef::Bag(_))
                || (context.service == xlqy_core::ShopItemService::Repair
                    && matches!(slot, SlotRef::Equip(_)))
        });
        if service_accepts_slot && occupant.is_some() {
            let context = shop_service.expect("checked above");
            frame.events.push(UiEvent::ApplyShopService {
                service: context.service,
                slot,
                shop_id: context.shop_id.clone(),
                npc_id: context.npc_id.clone(),
            });
        } else if shop_service.is_none() {
            frame.events.push(UiEvent::SlotClicked {
                slot,
                occupant: occupant.clone(),
            });
        }
    }
    if response.secondary_clicked() {
        if let Some(occupant) = occupant {
            let position = response
                .hover_pos()
                .or_else(|| ui.input(|input| input.pointer.latest_pos()))
                .unwrap_or(rect.center());
            let anchor_x = ((position.x - frame.plane.origin.x) / frame.plane.scale).trunc() as i32;
            let anchor_y = ((position.y - frame.plane.origin.y) / frame.plane.scale).trunc() as i32;
            frame.events.push(UiEvent::OpenItemMenu {
                slot,
                occupant,
                anchor_x,
                anchor_y,
            });
        }
    }
    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, value.map(|_| source), Some(source));
    if let (Some(value), Some(painted)) = (value, painted_item) {
        let icon_id = format!("{id}.icon");
        frame.record(
            &icon_id,
            id,
            UiNodeKind::Image,
            source,
            vec![UiPaintTrace::Image {
                asset_id: value.icon.clone(),
                mode: xlqy_testkit::UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image(&icon_id, painted.uri, painted.state);
        frame.resolve_geometry(&icon_id, Some(source), None);
    }
    (hovered && value.is_some())
        .then(|| xlqy_core::item_tooltip(world, slot))
        .flatten()
        .map(|tooltip| (source, tooltip))
}

/// VisionOS Dark Glass Lite context menu when right-clicking a bag item.
pub fn draw_item_menu(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    menu: &xlqy_core::ItemMenuView,
) {
    const WIDTH: f32 = 66.0;
    const ROW_X: f32 = 4.0;
    const ROW_Y: f32 = 4.0;
    const ROW_WIDTH: f32 = 58.0;
    const ROW_HEIGHT: f32 = 22.0;
    let height = (menu.rows.len().max(1) as f32 * ROW_HEIGHT + 8.0).max(32.0);
    let s = frame.plane.scale;
    let source = (menu.x, menu.y, WIDTH, height);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(frame.plane.rect);
    fx::paint_drop_shadow(ui.painter(), rect, 10.0 * s, 5.0 * s);
    fx::paint_glass_surface(
        ui.painter(),
        rect,
        10.0 * s,
        theme::SHEET_BG,
        theme::GLASS_EDGE,
        theme::GLASS_SPECULAR,
        1.0,
    );
    frame.record(
        "inventory.item-menu",
        "ui.screen-tree",
        UiNodeKind::Panel,
        source,
        Vec::new(),
        Some("modal_item_menu"),
    );
    frame.resolve_geometry("inventory.item-menu", Some(source), Some(source));
    for row in &menu.rows {
        let row_source = (
            menu.x + ROW_X,
            menu.y + ROW_Y + f32::from(row.index) * ROW_HEIGHT,
            ROW_WIDTH,
            ROW_HEIGHT,
        );
        let physical = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(
            ui,
            &format!("inventory.item-menu.action.{}", row.index),
            physical,
        );
        if response.hovered() {
            ui.painter()
                .rect_filled(physical, CornerRadius::same((6.0 * s) as u8), theme::HUD_GLASS_HOVER);
        }
        let color = if response.hovered() { GOLD } else { theme::LABEL };
        ui.painter().text(
            physical.center(),
            Align2::CENTER_CENTER,
            row.label,
            glass::font(frame, 10.5),
            color,
        );
        if response.clicked() {
            frame.events.push(UiEvent::ActivateItemMenu(row.index));
        }
        let id = format!("inventory.item-menu.action.{}", row.index);
        frame.record(
            &id,
            "inventory.item-menu",
            UiNodeKind::Button,
            row_source,
            vec![UiPaintTrace::Text {
                value: row.label.into(),
                role: "inventory.item-menu.action".into(),
                font_size_centi: 1050,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            Some("typed_ui_event"),
        );
        frame.observe_interaction(
            &id,
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        frame.resolve_geometry(&id, Some(row_source), Some(row_source));
    }
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .latest_pos()
                .is_some_and(|position| !rect.contains(position))
    });
    if clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        frame.events.push(UiEvent::CloseItemMenu);
    }
}

/// `W = 11 * FONT_WIDTH` (KmItem.cpp:331, 341).
pub(crate) const ITEM_HINT_WIDTH: f32 = 132.0;

/// KmItem::DrawHint (KmItem.cpp:329-337): right of the slot, flipped left of
/// it past the canvas edge, top-aligned with the slot.
pub(crate) fn item_tooltip(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    anchor: (f32, f32, f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let right = anchor.0 + anchor.2;
    let x = if right + ITEM_HINT_WIDTH > 800.0 {
        anchor.0 - ITEM_HINT_WIDTH
    } else {
        right
    };
    item_tooltip_at(ui, frame, (x, anchor.1), tooltip, domain, parent);
}

/// KmItem::DrawHintPos: the hint panel with its pen at source `(x, y)`.
pub(crate) fn item_tooltip_at(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y): (f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let lines = xlqy_core::item_hint::hint_lines(tooltip)
        .into_iter()
        .map(|line| (line.text, hint_color(line.tone)))
        .collect::<Vec<_>>();

    let width = ITEM_HINT_WIDTH;
    let height = lines.len() as f32 * 12.0;
    let source = (x, y, width, height);
    let rect = frame.rect(x, y, width, height);
    let s = frame.plane.scale;
    fx::paint_glass_surface(
        ui.painter(),
        rect,
        7.0 * s,
        theme::ISLAND_BG,
        theme::GLASS_EDGE,
        theme::CARD_SPECULAR,
        0.9,
    );
    let tooltip_id = format!("{domain}.tooltip");
    frame.record(
        &tooltip_id,
        parent,
        UiNodeKind::Panel,
        source,
        Vec::new(),
        None,
    );
    frame.resolve_geometry(&tooltip_id, Some(source), None);
    for (index, (value, color)) in lines.iter().enumerate() {
        let line = (x, y + index as f32 * 12.0, width, 12.0);
        let id = format!("{tooltip_id}.line.{index}");
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(line.0, line.1, line.2, line.3).min,
            &[(value.as_str(), *color)],
        );
        frame.record(
            &id,
            &tooltip_id,
            UiNodeKind::Text,
            line,
            vec![UiPaintTrace::Text {
                value: value.clone(),
                role: tooltip_id.clone(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            None,
        );
        frame.observe_text(&id, value, 12.0, size);
    }
}

fn hint_color(tone: xlqy_core::item_hint::HintTone) -> Color32 {
    use xlqy_core::item_hint::HintTone;
    const CLASS_COLORS: [Color32; 7] = [
        Color32::WHITE,
        Color32::from_rgb(50, 255, 50),
        Color32::from_rgb(0, 150, 255),
        Color32::from_rgb(200, 0, 200),
        Color32::from_rgb(255, 200, 0),
        Color32::from_rgb(250, 250, 0),
        Color32::from_rgb(255, 77, 0),
    ];
    match tone {
        HintTone::White => Color32::WHITE,
        HintTone::Red => Color32::from_rgb(255, 0, 0),
        HintTone::Yellow => Color32::from_rgb(255, 255, 0),
        HintTone::Cyan => Color32::from_rgb(0, 255, 255),
        HintTone::Blue => Color32::from_rgb(0, 150, 255),
        HintTone::Green => Color32::from_rgb(50, 255, 50),
        HintTone::Purple => Color32::from_rgb(200, 0, 200),
        HintTone::Class(index) => CLASS_COLORS[usize::from(index).min(6)],
        HintTone::Description => Color32::from_rgb(128, 255, 128),
    }
}
