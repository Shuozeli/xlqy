//! XLQY 3.0 Classical Xianxia Carved-Jade & Gilded-Bronze Dual-Zone Infinite Bag (`WindowId::Inventory`).
//!
//! Uses custom AI-generated remake artwork (`art/panel_bg.jpg`, embedded via
//! `bytes://` like `hud/mailbox_button`) with every interactive control
//! pixel-aligned to the panel's carved jade & antique-bronze bays:
//! - Top carved bar: circular gilded medallion, title + formatted 「钱」, top-right close socket
//! - Left column: 10 flanking equipment slots over a subtle Daoist Taiji Bagua watermark,
//!   6 combat attributes plaque, gold-rimmed 「钱」 tray, and 4 carved action buttons
//! - Right column: bronze tab trough (`物品与材料` | `装备背包`), celadon filter/search band,
//!   and deep obsidian-jade vault holding the 6×4 interactive bag grid + infinite library
//!   or `寻道大千` auto-filtered equipment cards with `[升品]` / `[24h附魔]`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    classify_bag_item, filter_equip_entries, filter_stack_entries, format_remaining_duration_zh,
    V3ActionRequest, V3BagTab, V3ItemCategory,
};
use xlqy_core::{SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::activity_hub::fx;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{money_color, money_label_text, tier_style, V3HudState};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::{item, layout};

const PANEL_BG_URI: &str = "bytes://xlqy/v3/inventory-panel-bg.jpg";
const PANEL_BG_BYTES: &[u8] = include_bytes!("art/panel_bg.jpg");

// Classical Xianxia Ink-Jade & Burnished-Gold Palette (color-matched to art/panel_bg.jpg)
const GOLD_BRIGHT: Color32 = Color32::from_rgb(232, 198, 122);
const GOLD_DIM: Color32 = Color32::from_rgb(176, 144, 84);
const BRONZE_EDGE: Color32 = Color32::from_rgb(126, 99, 54);
const BRONZE_SOFT: Color32 = Color32::from_rgba_premultiplied(116, 92, 50, 145);
const JADE_WELL: Color32 = Color32::from_rgba_premultiplied(8, 15, 18, 182);
const JADE_CARD: Color32 = Color32::from_rgba_premultiplied(15, 26, 30, 198);
const JADE_BTN: Color32 = Color32::from_rgba_premultiplied(21, 37, 42, 226);
const JADE_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(32, 55, 62, 240);
const JADE_TAB_ACTIVE: Color32 = Color32::from_rgba_premultiplied(38, 62, 62, 236);
const GOLD_CTA_BG: Color32 = Color32::from_rgb(184, 142, 72);
const GOLD_CTA_HOVER: Color32 = Color32::from_rgb(212, 168, 92);
const GOLD_CTA_INK: Color32 = Color32::from_rgb(20, 18, 14);
const IVORY_INK: Color32 = Color32::from_rgb(238, 230, 210);
const MUTED_JADE: Color32 = Color32::from_rgb(152, 172, 166);
const FAINT_JADE: Color32 = Color32::from_rgb(104, 122, 118);
const EMERALD_ACCENT: Color32 = Color32::from_rgb(112, 206, 154);
const CRIMSON_ACCENT: Color32 = Color32::from_rgb(218, 110, 102);

pub(super) const TEXT: Color32 = IVORY_INK;
const GOLD: Color32 = GOLD_BRIGHT;
const PARENT: &str = "window.Inventory";
const STARTER_PACK_NAME: &str = "新手大礼包";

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

/// Classical carved jade / gilded-bronze button tailored to the xianxia Inventory panel.
#[allow(clippy::too_many_arguments)]
fn jade_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: &str,
    src: SourceRect,
    label: &str,
    primary_gold: bool,
    enabled: bool,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let radius = (4.0 * s).min(rect.height() * 0.35);
    let (bg, edge, fg) = if !enabled {
        (JADE_WELL, BRONZE_SOFT, FAINT_JADE)
    } else if primary_gold {
        (
            if resp.hovered() { GOLD_CTA_HOVER } else { GOLD_CTA_BG },
            GOLD_BRIGHT,
            GOLD_CTA_INK,
        )
    } else if resp.hovered() {
        (JADE_BTN_HOVER, GOLD_BRIGHT, GOLD_BRIGHT)
    } else {
        (JADE_BTN, BRONZE_EDGE, IVORY_INK)
    };
    ui.painter().rect_filled(rect, radius, bg);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(if primary_gold || resp.hovered() { 1.0 } else { 0.8 }, edge),
        StrokeKind::Inside,
    );
    let font_px = if src.3 <= 18.0 { 8.6 } else { 9.4 };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, glass::font(frame, font_px), fg);
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, font_px, fg)],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
    enabled && resp.clicked()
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

    // 1. Custom AI-Generated Classical Xianxia Panel Art Backdrop (`art/panel_bg.jpg`)
    fx::paint_drop_shadow(ui.painter(), win_rect, 4.0 * s, 8.0 * s);
    egui::Image::from_bytes(PANEL_BG_URI, PANEL_BG_BYTES)
        .texture_options(egui::TextureOptions::LINEAR)
        .fit_to_exact_size(win_rect.size())
        .paint_at(ui, win_rect);

    // Header: Gilded pouch glyph inside top-left circular ring + Title & 「钱」 + top-right bronze close socket
    let ring_center = frame.rect(win.0 + 42.0, win.1 + 40.0, 0.0, 0.0).min;
    paint_bag_glyph(ui.painter(), ring_center, 8.5 * s, GOLD_BRIGHT);

    glass::label(
        ui,
        frame,
        (win.0 + 66.0, win.1 + 19.0, 260.0, 18.0),
        "道具与无限背包",
        13.2,
        GOLD_BRIGHT,
    );
    let subtitle = format!("{} · 无限双区分类背包", money_label_text(money));
    glass::label(
        ui,
        frame,
        (win.0 + 66.0, win.1 + 39.0, 320.0, 15.0),
        &subtitle,
        9.6,
        money_color(money),
    );

    let close_src = layout::CLOSE_BTN;
    let close_rect = frame.rect(close_src.0, close_src.1, close_src.2, close_src.3);
    let close_resp = frame.interact(ui, "window.Inventory.close", close_rect);
    if close_resp.hovered() {
        ui.painter().circle_stroke(
            close_rect.center(),
            10.0 * s,
            Stroke::new(1.2 * s, GOLD_BRIGHT),
        );
    }
    let xr = 4.2 * s;
    let xc = close_rect.center();
    let x_stroke = Stroke::new(1.5 * s, if close_resp.hovered() { Color32::WHITE } else { GOLD_BRIGHT });
    ui.painter()
        .line_segment([Pos2::new(xc.x - xr, xc.y - xr), Pos2::new(xc.x + xr, xc.y + xr)], x_stroke);
    ui.painter()
        .line_segment([Pos2::new(xc.x + xr, xc.y - xr), Pos2::new(xc.x - xr, xc.y + xr)], x_stroke);
    frame.record(
        "window.Inventory.close",
        PARENT,
        UiNodeKind::Button,
        close_src,
        Vec::new(),
        Some("typed_ui_event"),
    );
    if close_resp.clicked() {
        frame.events.push(UiEvent::CloseWindow(WindowId::Inventory));
    }

    // 2. Left Column — Equipped Paperdoll Bay (artwork's Taiji Bagua shines unobstructed between columns!)
    glass::text(
        ui,
        frame,
        (layout::EQUIP_CARD.0, layout::EQUIP_CARD.1 + 2.0, layout::EQUIP_CARD.2, 14.0),
        ("当前装备", 9.6, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    for (x, y, equip_slot, slot_label) in layout::EQUIPMENT {
        let cell_src = (x, y, 32.0, 32.0);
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

    // 3. Left Column — Combat Attributes Plaque (framed directly by panel_bg.jpg!)
    glass::text(
        ui,
        frame,
        (layout::STATS_CARD.0, layout::STATS_CARD.1 + 2.0, layout::STATS_CARD.2, 14.0),
        ("角色属性", 9.4, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    for (index, (ax, ay, aw, ah, stat_lbl)) in layout::ATTRIBUTES.into_iter().enumerate() {
        let val_str = view.attributes[index].to_string();
        glass::label(ui, frame, (ax, ay, 30.0, ah), stat_lbl, 8.8, MUTED_JADE);
        glass::text(
            ui,
            frame,
            (ax + 26.0, ay, aw - 26.0, ah),
            (&val_str, 9.4, IVORY_INK),
            Align2::RIGHT_CENTER,
        );
        frame.record(
            &format!("inventory.attribute.{index}"),
            PARENT,
            UiNodeKind::Text,
            (ax, ay, aw, ah),
            vec![glass::text_trace(&val_str, "inventory.attribute", 9.4, IVORY_INK)],
            None,
        );
    }

    // 4. Left Column — Formatted 「钱」 Balance Tray (framed directly by gold-trimmed trough!)
    let gold_r = frame.rect(
        layout::GOLD_CARD.0,
        layout::GOLD_CARD.1,
        layout::GOLD_CARD.2,
        layout::GOLD_CARD.3,
    );
    ui.painter().circle_filled(
        Pos2::new(gold_r.left() + 10.0 * s, gold_r.center().y),
        3.0 * s,
        GOLD_BRIGHT,
    );
    let gold_str = money_label_text(money);
    glass::label(
        ui,
        frame,
        (layout::GOLD_CARD.0 + 16.0, layout::GOLD_CARD.1, 30.0, layout::GOLD_CARD.3),
        "携带",
        8.8,
        GOLD_DIM,
    );
    glass::text(
        ui,
        frame,
        (layout::GOLD_CARD.0 + 44.0, layout::GOLD_CARD.1, layout::GOLD_CARD.2 - 52.0, layout::GOLD_CARD.3),
        (&gold_str, 10.2, money_color(money)),
        Align2::RIGHT_CENTER,
    );
    frame.record(
        "inventory.gold",
        PARENT,
        UiNodeKind::Text,
        layout::GOLD_CARD,
        vec![glass::text_trace(&gold_str, "inventory.gold", 10.2, money_color(money))],
        None,
    );

    // 5. Left Column — Carved Action Buttons (摆摊 / 加锁 / 整理 / 秘境卷轴)
    if jade_button(ui, frame, PARENT, "inventory.vending", layout::VENDING, "摆摊", true, true) {
        frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
    }
    if jade_button(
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
    if jade_button(ui, frame, PARENT, "inventory.sort", layout::SORT, "整理", false, true) {
        frame.events.push(UiEvent::SortBag);
    }
    if jade_button(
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

    // 6. Right Main Area — Bronze-Framed Dual-Zone Tab Bar (物品与材料 | 装备背包)
    let native_names_all: std::collections::HashSet<&str> =
        world.bag.iter().map(|i| i.name.as_str()).collect();
    let v3_extra_count = v3_items
        .iter()
        .filter(|it| it.name != STARTER_PACK_NAME && !native_names_all.contains(it.name.as_str()))
        .count();
    let total_item_count = world.bag.len() + v3_extra_count;
    draw_bag_tab_bar(
        ui,
        frame,
        v3,
        total_item_count,
        v3_equips.len(),
    );

    match v3.active_bag_tab {
        V3BagTab::Items => {
            hovered_tooltip = draw_items_tab(ui, frame, world, view, v3, v3_items).or(hovered_tooltip);
        }
        V3BagTab::Equipment => {
            draw_equipment_tab(ui, frame, v3, v3_equips);
        }
    }

    // 7. Footer Toast Strip inside bottom of main vault (never shifts layout!)
    if let Some(st) = live.as_ref().filter(|s| !s.message.is_empty()) {
        glass::label(
            ui,
            frame,
            (layout::RIGHT_X + 6.0, win.1 + win.3 - 30.0, layout::RIGHT_W - 12.0, 14.0),
            &st.message,
            8.8,
            if st.ok { EMERALD_ACCENT } else { CRIMSON_ACCENT },
        );
    }

    if let Some((anchor, tooltip)) = hovered_tooltip.filter(|_| !item_menu_open) {
        item_tooltip(ui, frame, anchor, &tooltip, "inventory", PARENT);
    }
}

fn draw_bag_tab_bar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    item_count: usize,
    equip_count: usize,
) {
    let s = frame.plane.scale;
    let bar = layout::SEGMENT_BAR;
    let half_w = (bar.2 - 4.0) * 0.5;
    let tabs = [
        ("inventory.tab.items", format!("物品与材料 ({item_count})"), V3BagTab::Items),
        ("inventory.tab.equips", format!("装备背包 ({equip_count})"), V3BagTab::Equipment),
    ];
    for (idx, (id, lbl, tab)) in tabs.into_iter().enumerate() {
        let seg_src: SourceRect = (bar.0 + 2.0 + idx as f32 * half_w, bar.1 + 1.0, half_w, bar.3 - 2.0);
        let seg_rect = frame.rect(seg_src.0, seg_src.1, seg_src.2, seg_src.3);
        let resp = frame.interact(ui, id, seg_rect);
        let selected = v3.active_bag_tab == tab;
        if selected {
            ui.painter()
                .rect_filled(seg_rect, 3.0 * s, JADE_TAB_ACTIVE);
            ui.painter().rect_stroke(
                seg_rect,
                3.0 * s,
                Stroke::new(1.0, GOLD_BRIGHT),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(seg_rect, 3.0 * s, JADE_BTN_HOVER);
        }
        let fg = if selected { GOLD_BRIGHT } else { MUTED_JADE };
        ui.painter()
            .text(seg_rect.center(), Align2::CENTER_CENTER, &lbl, glass::font(frame, 9.8), fg);
        frame.record(
            id,
            PARENT,
            UiNodeKind::Button,
            seg_src,
            vec![glass::text_trace(&lbl, id, 9.8, fg)],
            Some("local_tab_switch"),
        );
        if resp.clicked() && !selected {
            v3.active_bag_tab = tab;
            frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
        }
    }
}

fn category_tag_color(cat: V3ItemCategory) -> Color32 {
    match cat {
        V3ItemCategory::All => GOLD_BRIGHT,
        V3ItemCategory::Materials => Color32::from_rgb(154, 198, 146),
        V3ItemCategory::GemsTalismans => Color32::from_rgb(122, 188, 228),
        V3ItemCategory::Potions => Color32::from_rgb(228, 134, 134),
        V3ItemCategory::ScrollsTokens => Color32::from_rgb(232, 198, 122),
        V3ItemCategory::CosmeticsMisc => Color32::from_rgb(198, 158, 224),
        V3ItemCategory::PetsMounts => Color32::from_rgb(112, 206, 154),
        V3ItemCategory::QuestItems => Color32::from_rgb(236, 178, 114),
    }
}

fn bag_item_category(world: &xlqy_core::WorldSnapshot, inst: &xlqy_core::ItemInstance) -> V3ItemCategory {
    let kind = xlqy_core::item_catalogue::definition_by_id(&world.item_defs, &inst.definition_id)
        .map(|d| d.kind)
        .unwrap_or_default();
    classify_bag_item(&inst.name, kind)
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

    let native_names: std::collections::HashSet<&str> =
        world.bag.iter().map(|i| i.name.as_str()).collect();
    let deduped_v3_items: Vec<&xlqy_core::v3_ui::UiStackEntry> = v3_items
        .iter()
        .filter(|it| it.name != STARTER_PACK_NAME && !native_names.contains(it.name.as_str()))
        .collect();

    let count_for = |cat: V3ItemCategory| -> usize {
        let native_c = world
            .bag
            .iter()
            .filter(|inst| cat == V3ItemCategory::All || bag_item_category(world, inst) == cat)
            .count();
        let v3_c = deduped_v3_items
            .iter()
            .filter(|it| cat == V3ItemCategory::All || it.category == cat)
            .count();
        native_c + v3_c
    };

    // 1. 7-category carved jade strip with live per-category counts (`rel_y: 129..164`)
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
        let psrc: SourceRect = (
            rx + col * (pill_w + 4.0),
            layout::WINDOW.1 + 129.0 + row * 19.0,
            pill_w,
            16.0,
        );
        let prect = frame.rect(psrc.0, psrc.1, psrc.2, psrc.3);
        let id = format!("inventory.cat.{idx}");
        let resp = frame.interact(ui, &id, prect);
        let active = v3.item_category == cat;
        let cnt = count_for(cat);
        let pill_txt = if cnt > 0 {
            format!("{lbl}({cnt})")
        } else {
            lbl.to_string()
        };
        let (fill, edge, fg) = if active {
            (JADE_TAB_ACTIVE, GOLD_BRIGHT, GOLD_BRIGHT)
        } else if resp.hovered() {
            (JADE_BTN_HOVER, BRONZE_EDGE, IVORY_INK)
        } else {
            (JADE_WELL, BRONZE_SOFT, if cnt > 0 { IVORY_INK } else { MUTED_JADE })
        };
        ui.painter().rect_filled(prect, 3.0 * s, fill);
        ui.painter().rect_stroke(
            prect,
            3.0 * s,
            Stroke::new(if active { 1.0 } else { 0.7 }, edge),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(prect.center(), Align2::CENTER_CENTER, &pill_txt, glass::font(frame, 8.2), fg);
        if resp.clicked() {
            v3.item_category = cat;
            v3.item_bag_page = 0;
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            psrc,
            vec![glass::text_trace(&pill_txt, &id, 8.2, fg)],
            Some("local_filter"),
        );
    }

    // 2. Search input + Bag Pager strip (`rel_y: 168..186`)
    let search_src: SourceRect = (rx, layout::WINDOW.1 + 168.0, 136.0, 18.0);
    let search_rect = frame.rect(search_src.0, search_src.1, search_src.2, search_src.3);
    ui.painter().rect_filled(search_rect, 3.0 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.0 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(search_rect.shrink2(egui::vec2(5.0 * s, 1.0 * s))),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.item_keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text("搜索道具或材料..."),
            );
        },
    );
    let kw_lower = v3.item_keyword.trim().to_lowercase();
    let filtered_mode = v3.item_category != V3ItemCategory::All || !kw_lower.is_empty();
    let matching_native: Vec<(usize, xlqy_core::ItemView)> = if filtered_mode {
        world
            .bag
            .iter()
            .filter(|inst| {
                (v3.item_category == V3ItemCategory::All
                    || bag_item_category(world, inst) == v3.item_category)
                    && (kw_lower.is_empty() || inst.name.to_lowercase().contains(&kw_lower))
            })
            .map(|inst| (inst.i as usize, xlqy_core::ItemView::from_instance(inst, &world.item_defs)))
            .collect()
    } else {
        Vec::new()
    };
    const GRID_SLOTS: usize = 24;
    const NATIVE_BAG_SLOTS: usize = 200;
    let active_pages: usize = if filtered_mode {
        matching_native.len().div_ceil(GRID_SLOTS).max(1)
    } else {
        NATIVE_BAG_SLOTS.div_ceil(GRID_SLOTS)
    };
    v3.item_bag_page = v3.item_bag_page.min(active_pages.saturating_sub(1));
    let active_page: usize = v3.item_bag_page;
    let prev_ok = active_page > 0;
    let next_ok = active_page + 1 < active_pages;
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.previous",
        (rx + 140.0, layout::WINDOW.1 + 168.0, 34.0, 18.0),
        "上页",
        false,
        prev_ok,
    ) {
        v3.item_bag_page = active_page.saturating_sub(1);
        frame
            .events
            .push(UiEvent::BagPage(((v3.item_bag_page * GRID_SLOTS) / 40).min(4) as u32));
    }
    let page_txt = format!("{}/{}", active_page + 1, active_pages);
    glass::text(
        ui,
        frame,
        (rx + 176.0, layout::WINDOW.1 + 168.0, 36.0, 18.0),
        (&page_txt, 8.8, GOLD_DIM),
        Align2::CENTER_CENTER,
    );
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.next",
        (rx + 214.0, layout::WINDOW.1 + 168.0, 36.0, 18.0),
        "下页",
        false,
        next_ok,
    ) {
        v3.item_bag_page = (active_page + 1).min(active_pages.saturating_sub(1));
        frame
            .events
            .push(UiEvent::BagPage(((v3.item_bag_page * GRID_SLOTS) / 40).min(4) as u32));
    }

    // 3. Interactive 6×4 Antique-Bronze Slot Grid inside main vault (`rel_y: 207..356`)
    // In All + empty search: shows 24-slot strides across ALL 200 native slots (never hides slots 24..39!).
    // In any category or search filter: searches ALL pages of `world.bag` and compacts matches to top!
    let mut hovered_tooltip = None;
    if filtered_mode {
        let page_slice = matching_native
            .get(active_page * GRID_SLOTS..)
            .unwrap_or(&[]);
        for local in 0..GRID_SLOTS {
            if let Some((real_idx, item_view)) = page_slice.get(local) {
                let slot_ref = SlotRef::Bag(*real_idx as u32);
                hovered_tooltip = slot(
                    ui,
                    frame,
                    &format!("inventory.bag.{real_idx}"),
                    layout::bag(local),
                    None,
                    Some(item_view),
                    slot_ref,
                    world,
                    xlqy_core::slot_occupant(world, slot_ref),
                    view.shop_service.as_ref(),
                )
                .or(hovered_tooltip);
            } else {
                let rect = {
                    let b = layout::bag(local);
                    frame.rect(b.0, b.1, b.2, b.3)
                };
                let cr = CornerRadius::same((3.5 * s) as u8);
                ui.painter().rect_filled(rect, cr, JADE_WELL);
                ui.painter()
                    .rect_stroke(rect, cr, Stroke::new(0.8, BRONZE_SOFT), StrokeKind::Inside);
            }
        }
    } else {
        for local in 0..GRID_SLOTS {
            let global_idx = active_page * GRID_SLOTS + local;
            if global_idx < NATIVE_BAG_SLOTS {
                let carried_away = view
                    .bag
                    .iter()
                    .find(|c| c.index as usize == global_idx)
                    .is_some_and(|c| c.item.is_none());
                let item_view = if carried_away {
                    None
                } else {
                    world
                        .bag
                        .iter()
                        .find(|inst| inst.i as usize == global_idx)
                        .map(|inst| xlqy_core::ItemView::from_instance(inst, &world.item_defs))
                };
                let slot_ref = SlotRef::Bag(global_idx as u32);
                hovered_tooltip = slot(
                    ui,
                    frame,
                    &format!("inventory.bag.{global_idx}"),
                    layout::bag(local),
                    None,
                    item_view.as_ref(),
                    slot_ref,
                    world,
                    xlqy_core::slot_occupant(world, slot_ref),
                    view.shop_service.as_ref(),
                )
                .or(hovered_tooltip);
            } else {
                let rect = {
                    let b = layout::bag(local);
                    frame.rect(b.0, b.1, b.2, b.3)
                };
                let cr = CornerRadius::same((3.5 * s) as u8);
                ui.painter().rect_filled(rect, cr, JADE_WELL);
                ui.painter()
                    .rect_stroke(rect, cr, Stroke::new(0.8, BRONZE_SOFT), StrokeKind::Inside);
            }
        }
    }

    // Subtle gilded divider between 6x4 interactive grid & infinite material/pet library
    let div_rect = frame.rect(rx + 8.0, layout::WINDOW.1 + 362.0, rw - 16.0, 1.0);
    ui.painter().line_segment(
        [div_rect.left_top(), div_rect.right_top()],
        Stroke::new(0.8, BRONZE_SOFT),
    );

    let rows: Vec<_> = filter_stack_entries(v3_items, v3.item_category, &v3.item_keyword)
        .into_iter()
        .filter(|it| it.name != STARTER_PACK_NAME && !native_names.contains(it.name.as_str()))
        .collect();
    let vault_src: SourceRect = (rx + 6.0, layout::WINDOW.1 + 366.0, rw - 12.0, 102.0);
    let vault_hdr = format!("无限分类材料与宠骑库（共 {} 项 · 无 200 格上限）", rows.len());
    glass::label(
        ui,
        frame,
        (vault_src.0 + 2.0, vault_src.1, vault_src.2 - 4.0, 15.0),
        &vault_hdr,
        8.6,
        GOLD_DIM,
    );
    frame.record(
        "inventory.infinite.header",
        PARENT,
        UiNodeKind::Text,
        (vault_src.0 + 2.0, vault_src.1, vault_src.2 - 4.0, 15.0),
        vec![glass::text_trace(&vault_hdr, "inventory.infinite.header", 8.6, GOLD_DIM)],
        None,
    );
    let scroll_rect = frame.rect(vault_src.0 + 2.0, vault_src.1 + 17.0, vault_src.2 - 4.0, vault_src.3 - 18.0);
    let mut open_gacha = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
        ui.set_clip_rect(scroll_rect);
        egui::ScrollArea::vertical()
            .id_salt(("inventory.infinite.scroll", v3.item_category))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(egui::RichText::new("当前分类暂无无限库物品").color(FAINT_JADE).size(9.5));
                }
                for it in rows {
                    ui.horizontal(|ui| {
                        let tag_col = category_tag_color(it.category);
                        ui.label(
                            egui::RichText::new(format!("[{}]", it.category.short_label()))
                                .color(tag_col)
                                .size(9.0),
                        );
                        ui.label(
                            egui::RichText::new(format!("{} ×{}", it.name, it.quantity))
                                .color(IVORY_INK)
                                .size(9.8),
                        );
                        if it.name == "天兽令" && ui.small_button("摇奖").clicked() {
                            open_gacha = true;
                        }
                        if it.pet_spring_remaining_secs > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "单宠灵泉 {}",
                                    format_remaining_duration_zh(it.pet_spring_remaining_secs)
                                ))
                                .color(EMERALD_ACCENT)
                                .size(8.8),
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

    // Row 1 inside celadon band (`rel_y: 129..150`): Search + 仅24h附魔 toggle + Gilded CTA 一键回收
    let search_rect = frame.rect(rx, layout::WINDOW.1 + 129.0, 86.0, 21.0);
    ui.painter().rect_filled(search_rect, 3.0 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.0 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(search_rect.shrink2(egui::vec2(5.0 * s, 2.0 * s))),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.equip_filter.keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text("搜索装备..."),
            );
        },
    );

    let tog_src: SourceRect = (rx + 90.0, layout::WINDOW.1 + 129.0, 86.0, 21.0);
    let tog_rect = frame.rect(tog_src.0, tog_src.1, tog_src.2, tog_src.3);
    let tog_resp = frame.interact(ui, "inventory.equip.only_enchanted", tog_rect);
    let ench_on = v3.equip_filter.only_enchanted;
    ui.painter()
        .rect_filled(tog_rect, 3.0 * s, if ench_on { JADE_TAB_ACTIVE } else { JADE_WELL });
    ui.painter().rect_stroke(
        tog_rect,
        3.0 * s,
        Stroke::new(0.9, if ench_on { GOLD_BRIGHT } else { BRONZE_SOFT }),
        StrokeKind::Inside,
    );
    let ench_only_label = xlqy_core::tr!("仅24h附魔");
    glass::label(
        ui,
        frame,
        (tog_src.0 + 5.0, tog_src.1, 56.0, tog_src.3),
        ench_only_label,
        8.4,
        if ench_on { GOLD_BRIGHT } else { MUTED_JADE },
    );
    let sw = frame.rect(tog_src.0 + tog_src.2 - 24.0, tog_src.1 + 4.5, 20.0, 12.0);
    fx::paint_ios_toggle(ui.painter(), sw, ench_on, if ench_on { 1.0 } else { 0.0 });
    frame.record(
        "inventory.equip.only_enchanted",
        PARENT,
        UiNodeKind::Button,
        tog_src,
        vec![glass::text_trace(ench_only_label, "inventory.equip.only_enchanted", 8.4, MUTED_JADE)],
        Some("local_filter"),
    );
    if tog_resp.clicked() {
        v3.equip_filter.only_enchanted = !v3.equip_filter.only_enchanted;
    }

    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.equip.recycle_all",
        (rx + 180.0, layout::WINDOW.1 + 129.0, rw - 180.0, 21.0),
        xlqy_core::tr!("一键回收"),
        true,
        true,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
    }

    // Row 2 inside celadon band (`rel_y: 154..186`): 寻道大千 Auto-Filter Steppers + 保存规则
    glass::label(
        ui,
        frame,
        (rx, layout::WINDOW.1 + 153.0, 180.0, 13.0),
        "寻道大千 · 自动保留过滤规则",
        8.4,
        GOLD_DIM,
    );
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.equip.save_filter",
        (rx + rw - 58.0, layout::WINDOW.1 + 152.0, 58.0, 15.0),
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
    let step_y = layout::WINDOW.1 + 169.0;
    let tier_name = tier_style(v3.filter_min_tier.saturating_sub(1)).0;
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.filter.tier",
        (rx, step_y, 82.0, 17.0),
        &format!("品阶 ≥ {tier_name}"),
        false,
        true,
    ) {
        v3.filter_min_tier = if v3.filter_min_tier >= 5 { 1 } else { v3.filter_min_tier + 1 };
    }
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.filter.affix",
        (rx + 86.0, step_y, 80.0, 17.0),
        &format!("词条 ≥ {}", v3.filter_min_affixes),
        false,
        true,
    ) {
        v3.filter_min_affixes = (v3.filter_min_affixes + 1) % 5;
    }
    if jade_button(
        ui,
        frame,
        PARENT,
        "inventory.filter.gold",
        (rx + 170.0, step_y, 80.0, 17.0),
        &format!("金词条 ≥ {}", v3.filter_min_gold_affixes),
        false,
        true,
    ) {
        v3.filter_min_gold_affixes = (v3.filter_min_gold_affixes + 1) % 4;
    }

    // Row 3 inside main obsidian-jade vault (`rel_y: 207..462`): Equipment Cards (升品 & 24h附魔)
    let rows = filter_equip_entries(equips, &v3.equip_filter);
    let list_y = layout::WINDOW.1 + 207.0;
    if rows.is_empty() {
        let empty_src: SourceRect = (rx + 6.0, list_y + 12.0, rw - 12.0, 48.0);
        let er = frame.rect(empty_src.0, empty_src.1, empty_src.2, empty_src.3);
        ui.painter().rect_filled(er, 4.0 * s, JADE_CARD);
        ui.painter()
            .rect_stroke(er, 4.0 * s, Stroke::new(0.8, BRONZE_SOFT), StrokeKind::Inside);
        glass::text(
            ui,
            frame,
            empty_src,
            ("暂无符合条件的装备（野外击杀怪物自动鉴定入包）", 9.2, MUTED_JADE),
            Align2::CENTER_CENTER,
        );
        return;
    }
    for (idx, eq) in rows.iter().take(5).enumerate() {
        let cy = list_y + idx as f32 * 51.0;
        let csrc: SourceRect = (rx + 6.0, cy, rw - 12.0, 46.0);
        let cr = frame.rect(csrc.0, csrc.1, csrc.2, csrc.3);
        ui.painter().rect_filled(cr, 4.0 * s, JADE_CARD);
        ui.painter()
            .rect_stroke(cr, 4.0 * s, Stroke::new(0.9, BRONZE_EDGE), StrokeKind::Inside);
        let (t_lbl, t_fg, t_bg) = tier_style(eq.tier);
        let badge_rect = frame.rect(csrc.0 + 7.0, cy + 6.0, 32.0, 15.0);
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same((3.0 * s) as u8), t_bg);
        ui.painter()
            .text(badge_rect.center(), Align2::CENTER_CENTER, t_lbl, glass::font(frame, 8.4), t_fg);
        glass::label(ui, frame, (csrc.0 + 43.0, cy + 5.0, 114.0, 17.0), &eq.name, 9.8, IVORY_INK);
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
            (csrc.0 + 7.0, cy + 26.0, 144.0, 15.0),
            &affix_txt,
            8.4,
            if eq.enchant_label.is_some() { EMERALD_ACCENT } else { GOLD_BRIGHT },
        );
        if jade_button(
            ui,
            frame,
            PARENT,
            &format!("inventory.equip.upgrade.{idx}"),
            (csrc.0 + csrc.2 - 96.0, cy + 12.0, 40.0, 21.0),
            "升品",
            false,
            true,
        ) {
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::TierUpgrade(eq.item_uid)));
        }
        if jade_button(
            ui,
            frame,
            PARENT,
            &format!("inventory.equip.enchant.{idx}"),
            (csrc.0 + csrc.2 - 52.0, cy + 12.0, 48.0, 21.0),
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

    // Classical carved obsidian-jade slot recess with antique-bronze trim
    let cr = CornerRadius::same((3.5 * s) as u8);
    ui.painter().rect_filled(rect, cr, JADE_WELL);
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(
            if hovered { 1.3 } else { 0.9 },
            if hovered { GOLD_BRIGHT } else { BRONZE_EDGE },
        ),
        StrokeKind::Inside,
    );
    if value.is_none() {
        if let Some(lbl) = empty_hint {
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, lbl, glass::font(frame, 8.2), FAINT_JADE);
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

/// Classical dark-jade & burnished-bronze context menu when right-clicking a bag item.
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
    fx::paint_drop_shadow(ui.painter(), rect, 5.0 * s, 5.0 * s);
    ui.painter().rect_filled(rect, 5.0 * s, Color32::from_rgba_premultiplied(12, 22, 26, 242));
    ui.painter()
        .rect_stroke(rect, 5.0 * s, Stroke::new(1.1 * s, BRONZE_EDGE), StrokeKind::Inside);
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
                .rect_filled(physical, CornerRadius::same((3.0 * s) as u8), JADE_BTN_HOVER);
        }
        let color = if response.hovered() { GOLD } else { IVORY_INK };
        ui.painter().text(
            physical.center(),
            Align2::CENTER_CENTER,
            row.label,
            glass::font(frame, 10.2),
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
                font_size_centi: 1020,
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
    ui.painter()
        .rect_filled(rect, 4.0 * s, Color32::from_rgba_premultiplied(10, 18, 22, 240));
    ui.painter()
        .rect_stroke(rect, 4.0 * s, Stroke::new(1.0 * s, BRONZE_EDGE), StrokeKind::Inside);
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
