//! XLQY 3.0 Classical Xianxia Carved-Jade & Gilded-Bronze Dual-Zone Infinite Bag (`WindowId::Inventory`).
//!
//! Clear Chinese text buttons/tabs + exact original 4-column paper-doll equipment layout
//! (`panel-inventory_f000.png` slot order: 宠物/坐骑 left, 武器/衣服/靴子 mid-left,
//! 头盔/项链/护腕 mid-right, 戒指×2 right) inside the adaptive 墨玉描金 frame:
//! - Opens directly onto **装备背包** (`V3BagTab::Equipment`) by default and auto-syncs live V3 state.
//! - Direct Chinese text labels on every tab, category pill, action button, and empty equipment slot;
//!   hovering any control or tile still reveals a classical dark-jade & gold detail tooltip.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    classify_bag_item, filter_equip_entries, filter_stack_entries, format_remaining_duration_zh,
    UiEquipEntry, UiStackEntry, V3ActionRequest, V3BagTab, V3ItemCategory,
};
use xlqy_core::{ItemKind, SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::activity_hub::fx;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{money_color, money_label_text, tier_style, V3HudState};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::icons::{self, HoverCard, InvIcon};
use super::{item, layout};

// Classical Xianxia Ink-Jade & Burnished-Gold Palette (adaptive lacquer frame)
const GOLD_BRIGHT: Color32 = Color32::from_rgb(232, 198, 122);
const GOLD_DIM: Color32 = Color32::from_rgb(176, 144, 84);
const BRONZE_EDGE: Color32 = Color32::from_rgb(126, 99, 54);
const BRONZE_SOFT: Color32 = Color32::from_rgba_premultiplied(116, 92, 50, 145);
const JADE_WELL: Color32 = Color32::from_rgba_premultiplied(8, 15, 18, 188);
const JADE_CARD: Color32 = Color32::from_rgba_premultiplied(15, 26, 30, 206);
const JADE_BTN: Color32 = Color32::from_rgba_premultiplied(21, 37, 42, 226);
const JADE_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(34, 58, 65, 242);
const JADE_TAB_ACTIVE: Color32 = Color32::from_rgba_premultiplied(38, 62, 62, 238);
const GOLD_CTA_BG: Color32 = Color32::from_rgb(174, 132, 64);
const GOLD_CTA_HOVER: Color32 = Color32::from_rgb(206, 162, 86);
const IVORY_INK: Color32 = Color32::from_rgb(238, 230, 210);
const MUTED_JADE: Color32 = Color32::from_rgb(152, 172, 166);
const FAINT_JADE: Color32 = Color32::from_rgb(104, 122, 118);
const EMERALD_ACCENT: Color32 = Color32::from_rgb(112, 206, 154);
const CYAN_ENCHANT: Color32 = Color32::from_rgb(112, 224, 232);
const CRIMSON_ACCENT: Color32 = Color32::from_rgb(218, 110, 102);

pub(super) const TEXT: Color32 = IVORY_INK;
const GOLD: Color32 = GOLD_BRIGHT;
const PARENT: &str = "window.Inventory";
const STARTER_PACK_NAME: &str = "新手大礼包";

fn is_native_equipment(kind: ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Weapon
            | ItemKind::Hat
            | ItemKind::Adorn
            | ItemKind::Cloth
            | ItemKind::Wrist
            | ItemKind::Shoes
            | ItemKind::Ring
    )
}

fn item_kind_for(world: &xlqy_core::WorldSnapshot, def_id: &str) -> ItemKind {
    xlqy_core::item_catalogue::definition_by_id(&world.item_defs, def_id)
        .map(|d| d.kind)
        .unwrap_or_default()
}

fn find_item_sprite_by_name<'a>(world: &'a xlqy_core::WorldSnapshot, name: &str) -> Option<&'a str> {
    world
        .item_defs
        .iter()
        .find(|d| d.name == name && !d.visual_asset_id.is_empty())
        .map(|d| d.visual_asset_id.as_str())
}

fn pointer_in(ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
    response.hovered()
        || ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|position| rect.contains(position))
        })
}

fn tier_short_crest(tier: u8) -> &'static str {
    match tier {
        0 => xlqy_core::tr!("凡"),
        1 => xlqy_core::tr!("法"),
        2 => xlqy_core::tr!("宝"),
        3 => xlqy_core::tr!("仙"),
        _ => xlqy_core::tr!("神"),
    }
}

fn tier_border_and_glow(tier: u8) -> (Color32, Color32) {
    match tier {
        0 => (
            Color32::from_rgb(126, 138, 142),
            Color32::from_rgba_unmultiplied(110, 128, 134, 24),
        ),
        1 => (
            Color32::from_rgb(86, 198, 134),
            Color32::from_rgba_unmultiplied(54, 186, 114, 34),
        ),
        2 => (
            Color32::from_rgb(86, 164, 240),
            Color32::from_rgba_unmultiplied(56, 140, 232, 38),
        ),
        3 => (
            Color32::from_rgb(196, 118, 244),
            Color32::from_rgba_unmultiplied(166, 86, 224, 42),
        ),
        _ => (
            Color32::from_rgb(246, 194, 82),
            Color32::from_rgba_unmultiplied(232, 174, 56, 48),
        ),
    }
}

fn compact_qty(qty: u64) -> String {
    if qty >= 10_000 {
        format!("{}w", qty / 10_000)
    } else if qty >= 1_000 {
        format!("{:.1}k", qty as f64 / 1000.0)
    } else {
        qty.to_string()
    }
}

fn clean_enchant_label(raw: &str) -> &str {
    raw.trim_start_matches("24h ").trim_start_matches("24h").trim()
}

fn format_raw_commas(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut parts = Vec::new();
    while n > 0 {
        if n >= 1000 {
            parts.push(format!("{:03}", n % 1000));
        } else {
            parts.push(format!("{n}"));
        }
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

/// Carved jade / burnished-gold Chinese text button with hover detail tooltip.
#[allow(clippy::too_many_arguments)]
fn text_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    label: &str,
    font_size: f32,
    primary_gold: bool,
    active: bool,
    enabled: bool,
    hover_title: &str,
    hover_detail: &str,
    hover_out: &mut Option<HoverCard>,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let radius = (3.5 * s).min(rect.height() * 0.35);

    let (bg, edge, fg) = if !enabled {
        (JADE_WELL, BRONZE_SOFT, FAINT_JADE)
    } else if primary_gold {
        (
            if hovered { GOLD_CTA_HOVER } else { GOLD_CTA_BG },
            GOLD_BRIGHT,
            Color32::from_rgb(20, 14, 6),
        )
    } else if active {
        (JADE_TAB_ACTIVE, GOLD_BRIGHT, GOLD_BRIGHT)
    } else if hovered {
        (JADE_BTN_HOVER, GOLD_BRIGHT, GOLD_BRIGHT)
    } else {
        (JADE_BTN, BRONZE_EDGE, IVORY_INK)
    };

    ui.painter().rect_filled(rect, radius, bg);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(if primary_gold || active || hovered { 1.1 } else { 0.8 }, edge),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, glass::font(frame, font_size), fg);

    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, font_size, fg)],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
    if hovered && !hover_title.is_empty() {
        *hover_out = Some(HoverCard::simple(src, hover_title, hover_detail));
    }
    enabled && resp.clicked()
}

fn short_category_label(cat: V3ItemCategory) -> &'static str {
    match cat {
        V3ItemCategory::All => xlqy_core::tr!("全部"),
        V3ItemCategory::Materials => xlqy_core::tr!("材料"),
        V3ItemCategory::GemsTalismans => xlqy_core::tr!("宝石"),
        V3ItemCategory::Potions => xlqy_core::tr!("丹药"),
        V3ItemCategory::ScrollsTokens => xlqy_core::tr!("卷轴"),
        V3ItemCategory::CosmeticsMisc => xlqy_core::tr!("外观"),
        V3ItemCategory::PetsMounts => xlqy_core::tr!("宠骑"),
        V3ItemCategory::QuestItems => xlqy_core::tr!("任务"),
    }
}

fn short_item_badge(name: &str) -> String {
    name.chars().take(2).collect()
}

/// Compact carved jade pill button for numeric steppers or arrow pagers.
#[allow(clippy::too_many_arguments)]
fn micro_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    label: &str,
    enabled: bool,
    hover_title: &str,
    hover_detail: &str,
    hover_out: &mut Option<HoverCard>,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let radius = (3.5 * s).min(rect.height() * 0.35);
    let (bg, edge, fg) = if !enabled {
        (JADE_WELL, BRONZE_SOFT, FAINT_JADE)
    } else if hovered {
        (JADE_BTN_HOVER, GOLD_BRIGHT, GOLD_BRIGHT)
    } else {
        (JADE_BTN, BRONZE_EDGE, IVORY_INK)
    };
    ui.painter().rect_filled(rect, radius, bg);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(if hovered && enabled { 1.0 } else { 0.8 }, edge),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, glass::font(frame, 8.8), fg);
    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, 8.8, fg)],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
    if hovered {
        *hover_out = Some(HoverCard::simple(src, hover_title, hover_detail));
    }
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
    let mut hovered_card: Option<HoverCard> = None;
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

    // Automatically refresh authoritative V3 equipment & infinite items whenever Inventory opens!
    if !v3.inventory_sync_open {
        v3.inventory_sync_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let money = view.gold.max(0) as u64;
    let v3_equips = live.as_ref().map(|st| st.equips.as_slice()).unwrap_or(&[]);
    let v3_items = live.as_ref().map(|st| st.items.as_slice()).unwrap_or(&[]);

    // 1. Adaptive Classical Xianxia Ink-Jade & Gilded-Bronze Lacquer Frame
    //    (reclaims legacy 38px dead middle gap so Item & Equipment icons render at 50-52px!)
    let win_cr = CornerRadius::same((9.0 * s) as u8);
    fx::paint_drop_shadow(ui.painter(), win_rect, 4.0 * s, 9.0 * s);
    ui.painter()
        .rect_filled(win_rect, win_cr, Color32::from_rgba_unmultiplied(11, 19, 24, 245));
    ui.painter().rect_stroke(
        win_rect,
        win_cr,
        Stroke::new(1.5 * s, GOLD_DIM),
        StrokeKind::Inside,
    );
    ui.painter().rect_stroke(
        win_rect.shrink(3.0 * s),
        CornerRadius::same((7.0 * s) as u8),
        Stroke::new(0.8 * s, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    // Top Header Band
    let hdr_bar = frame.rect(win.0 + 4.0, win.1 + 4.0, win.2 - 8.0, 36.0);
    ui.painter().rect_filled(
        hdr_bar,
        CornerRadius::same((7.0 * s) as u8),
        Color32::from_rgba_unmultiplied(18, 30, 36, 232),
    );
    ui.painter().line_segment(
        [
            Pos2::new(hdr_bar.left() + 6.0 * s, hdr_bar.bottom()),
            Pos2::new(hdr_bar.right() - 6.0 * s, hdr_bar.bottom()),
        ],
        Stroke::new(1.0 * s, BRONZE_EDGE),
    );
    // Left Column Carved Jade Cards (Equipment Paper-Doll / Stats / Gold)
    for card_src in [layout::EQUIP_CARD, layout::STATS_CARD, layout::GOLD_CARD] {
        let cr_c = CornerRadius::same((6.0 * s) as u8);
        let r = frame.rect(card_src.0, card_src.1, card_src.2, card_src.3);
        ui.painter().rect_filled(r, cr_c, JADE_CARD);
        ui.painter()
            .rect_stroke(r, cr_c, Stroke::new(0.9 * s, BRONZE_EDGE), StrokeKind::Inside);
    }

    // Header: Gold crest medallion + clear title + close button
    let seal_r = frame.rect(win.0 + 12.0, win.1 + 11.0, 22.0, 22.0);
    ui.painter().circle_filled(seal_r.center(), 10.5 * s, Color32::from_rgb(76, 48, 16));
    ui.painter()
        .circle_stroke(seal_r.center(), 10.5 * s, Stroke::new(1.1 * s, GOLD_BRIGHT));
    glass::text(
        ui,
        frame,
        (win.0 + 12.0, win.1 + 11.0, 22.0, 22.0),
        (xlqy_core::tr!("包"), 11.5, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    let header_title = match v3.active_bag_tab {
        V3BagTab::Equipment => xlqy_core::tr!("无限背包 · 装备库"),
        V3BagTab::Items => xlqy_core::tr!("无限背包 · 物品库"),
    };
    glass::label(
        ui,
        frame,
        (win.0 + 40.0, win.1 + 11.0, 200.0, 22.0),
        header_title,
        13.2,
        GOLD_BRIGHT,
    );

    let close_src = layout::CLOSE_BTN;
    let close_rect = frame.rect(close_src.0, close_src.1, close_src.2, close_src.3);
    let close_resp = frame.interact(ui, "window.Inventory.close", close_rect);
    let close_hov = pointer_in(ui, &close_resp, close_rect);
    if close_hov {
        ui.painter().circle_stroke(
            close_rect.center(),
            10.0 * s,
            Stroke::new(1.2 * s, GOLD_BRIGHT),
        );
        hovered_card = Some(HoverCard::simple(
            close_src,
            xlqy_core::tr!("关闭背包"),
            xlqy_core::tr!("快捷键 E 可随时开关背包"),
        ));
    }
    let xr = 4.2 * s;
    let xc = close_rect.center();
    let x_stroke = Stroke::new(1.5 * s, if close_hov { Color32::WHITE } else { GOLD_BRIGHT });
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

    // 2. Left Column — Original 4-Column Paper-Doll Equipment Bay (direct Chinese slot names!)
    glass::text(
        ui,
        frame,
        (layout::EQUIP_CARD.0, layout::EQUIP_CARD.1 + 2.0, layout::EQUIP_CARD.2, 14.0),
        (xlqy_core::tr!("当前装备"), 9.4, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    for (x, y, equip_slot) in layout::EQUIPMENT {
        let slot_label = layout::equip_slot_label(equip_slot);
        let cell_src = (x, y, layout::EQUIP_SLOT_SIZE, layout::EQUIP_SLOT_SIZE);
        let item_val = view
            .equip
            .get(equip_slot.to_idx() as usize)
            .and_then(|cell| cell.item.as_ref());
        let slot_ref = SlotRef::Equip(equip_slot);
        let (native_tip, empty_hov) = slot(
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
        );
        hovered_tooltip = native_tip.or(hovered_tooltip);
        if empty_hov {
            hovered_card = Some(HoverCard::simple(
                cell_src,
                xlqy_core::tr!("{}栏", slot_label),
                xlqy_core::tr!("空置 · 点击背包装备可穿戴"),
            ));
        }
    }

    // 3. Left Column — Compact Combat Attributes Plaque (with live Combat Power readout!)
    let stats_hdr = live
        .as_ref()
        .and_then(|st| st.combat_power.as_ref())
        .filter(|cp| cp.total_cp > 0)
        .map(|cp| {
            xlqy_core::tr!(
                "属性 · 战力 {}",
                xlqy_core::v3_ui::format_money_zh(cp.total_cp)
            )
        })
        .unwrap_or_else(|| xlqy_core::tr!("角色属性").to_string());
    glass::text(
        ui,
        frame,
        (layout::STATS_CARD.0, layout::STATS_CARD.1 + 2.0, layout::STATS_CARD.2, 14.0),
        (&stats_hdr, 9.0, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    for (index, (ax, ay, aw, ah, stat_lbl)) in layout::ATTRIBUTES.into_iter().enumerate() {
        let val_str = view.attributes[index].to_string();
        glass::label(ui, frame, (ax, ay, 30.0, ah), stat_lbl, 8.6, MUTED_JADE);
        glass::text(
            ui,
            frame,
            (ax + 26.0, ay, aw - 26.0, ah),
            (&val_str, 9.2, IVORY_INK),
            Align2::RIGHT_CENTER,
        );
        frame.record(
            &format!("inventory.attribute.{index}"),
            PARENT,
            UiNodeKind::Text,
            (ax, ay, aw, ah),
            vec![glass::text_trace(&val_str, "inventory.attribute", 9.2, IVORY_INK)],
            None,
        );
    }

    // 4. Left Column — Formatted 「钱」 Balance Tray (hover shows exact raw digits!)
    let gold_r = frame.rect(
        layout::GOLD_CARD.0,
        layout::GOLD_CARD.1,
        layout::GOLD_CARD.2,
        layout::GOLD_CARD.3,
    );
    let gold_resp = frame.interact(ui, "inventory.gold.hover", gold_r);
    ui.painter().circle_filled(
        Pos2::new(gold_r.left() + 10.0 * s, gold_r.center().y),
        3.2 * s,
        GOLD_BRIGHT,
    );
    let gold_str = money_label_text(money);
    glass::text(
        ui,
        frame,
        (layout::GOLD_CARD.0 + 18.0, layout::GOLD_CARD.1, layout::GOLD_CARD.2 - 26.0, layout::GOLD_CARD.3),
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
    if pointer_in(ui, &gold_resp, gold_r) {
        hovered_card = Some(HoverCard::simple(
            layout::GOLD_CARD,
            xlqy_core::tr!("携带金钱"),
            xlqy_core::tr!("精确余额：{} 钱（全服统一单一货币）", format_raw_commas(money)),
        ));
    }

    // 5. Left Column — 3 Clear Chinese Text Action Buttons (摆摊 / 加锁 + full-width 秘境卷轴;
    // infinite bag is always auto-sorted so legacy 整理 button is retired).
    if text_button(
        ui,
        frame,
        "inventory.vending",
        layout::VENDING,
        xlqy_core::tr!("摆摊"),
        9.4,
        true,
        false,
        true,
        xlqy_core::tr!("主城摆摊"),
        xlqy_core::tr!("0% 交易税自由交易，全服统一「钱」结算"),
        &mut hovered_card,
    ) {
        frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
    }
    let lock_btn_label = if world.item_locked {
        xlqy_core::tr!("已加锁")
    } else {
        xlqy_core::tr!("加锁")
    };
    if text_button(
        ui,
        frame,
        "inventory.lock",
        layout::LOCK,
        lock_btn_label,
        9.4,
        false,
        world.item_locked,
        true,
        if world.item_locked {
            xlqy_core::tr!("物品安全锁（已加锁）")
        } else {
            xlqy_core::tr!("物品安全锁（未加锁）")
        },
        xlqy_core::tr!("点击切换加锁状态，防止误丢弃或误交易"),
        &mut hovered_card,
    ) {
        frame.events.push(UiEvent::InventoryLockToggle {
            locked: world.item_locked,
        });
    }
    if text_button(
        ui,
        frame,
        "inventory.secret_realm",
        layout::SECRET_REALM_BTN,
        xlqy_core::tr!("秘境卷轴"),
        9.4,
        false,
        v3.secret_realm_open,
        true,
        xlqy_core::tr!("秘境卷轴"),
        xlqy_core::tr!("付费直达挂机宝洞与通天塔/灵兽谷/御风台"),
        &mut hovered_card,
    ) {
        v3.secret_realm_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    // Sync server 寻道大千 auto-filter defaults once when live V3 state first arrives
    // (0..=4 canonical EquipTier encoding: 0=凡器, 1=法器, 2=宝器, 3=仙器, 4=神器).
    if !v3.filter_synced {
        if let Some(st) = live.as_ref() {
            v3.filter_min_tier = st.filter_min_tier.min(4);
            v3.filter_min_affixes = st.filter_min_affixes.min(4);
            v3.filter_min_gold_affixes = st.filter_min_gold_affixes.min(3);
            v3.filter_synced = true;
        }
    }

    // 6. Right Main Area — Icon-First Dual-Zone Tab Bar (装备背包 FIRST | 物品背包 SECOND)
    let native_equip_count = world
        .bag
        .iter()
        .filter(|inst| is_native_equipment(item_kind_for(world, &inst.definition_id)))
        .count();
    let total_equip_count = v3_equips.len() + native_equip_count;

    // Exclude synthetic server mirrors of native bag slots (`item_uid >= 900_000`)
    // without hiding real V3 vault stacks that share a name with bag/sale items.
    let v3_extra_count = v3_items
        .iter()
        .filter(|it| it.name != STARTER_PACK_NAME && it.item_uid < 900_000)
        .count();
    let total_item_count = world.bag.len() + v3_extra_count;

    draw_bag_tab_bar(
        ui,
        frame,
        v3,
        total_equip_count,
        total_item_count,
        &mut hovered_card,
    );

    match v3.active_bag_tab {
        V3BagTab::Equipment => {
            hovered_tooltip = draw_equipment_tab(
                ui,
                frame,
                world,
                view,
                v3,
                v3_equips,
                &mut hovered_card,
            )
            .or(hovered_tooltip);
        }
        V3BagTab::Items => {
            hovered_tooltip = draw_items_tab(
                ui,
                frame,
                world,
                view,
                v3,
                v3_items,
                &mut hovered_card,
            )
            .or(hovered_tooltip);
        }
    }

    // 7. Subtle Footer Toast inside bottom of main vault (never shifts layout)
    if let Some(st) = live.as_ref().filter(|s| !s.message.is_empty()) {
        glass::label(
            ui,
            frame,
            (layout::RIGHT_X + 6.0, win.1 + win.3 - 26.0, layout::RIGHT_W - 12.0, 13.0),
            &st.message,
            8.4,
            if st.ok { EMERALD_ACCENT } else { CRIMSON_ACCENT },
        );
    }

    // 8. Paint floating hover tooltip LAST so it always renders cleanly above every slot & button!
    if !item_menu_open {
        if let Some((anchor, tooltip)) = hovered_tooltip {
            item_tooltip(ui, frame, anchor, &tooltip, "inventory", PARENT);
        } else if let Some(card) = hovered_card {
            icons::paint_hover_card(ui, frame, &card, PARENT);
        }
    }
}

fn draw_bag_tab_bar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    equip_count: usize,
    item_count: usize,
    hover_out: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    let bar = layout::SEGMENT_BAR;
    let half_w = (bar.2 - 6.0) * 0.5;
    let eq_lbl = xlqy_core::tr!("装备背包 ({})", equip_count);
    let it_lbl = xlqy_core::tr!("物品背包 ({})", item_count);
    let tabs = [
        (
            "inventory.tab.equips",
            eq_lbl.as_str(),
            V3BagTab::Equipment,
            xlqy_core::tr!("装备背包"),
            xlqy_core::tr!("共 {} 件装备 · 落地自动鉴定 · 无限容量", equip_count),
        ),
        (
            "inventory.tab.items",
            it_lbl.as_str(),
            V3BagTab::Items,
            xlqy_core::tr!("物品与材料背包"),
            xlqy_core::tr!("共 {} 项道具 · 7 大分类无限仓库", item_count),
        ),
    ];
    for (idx, (id, label, tab, tip_title, tip_detail)) in tabs.into_iter().enumerate() {
        let seg_src: SourceRect = (
            bar.0 + 2.0 + idx as f32 * (half_w + 2.0),
            bar.1 + 1.0,
            half_w,
            bar.3 - 2.0,
        );
        let seg_rect = frame.rect(seg_src.0, seg_src.1, seg_src.2, seg_src.3);
        let resp = frame.interact(ui, id, seg_rect);
        let hovered = pointer_in(ui, &resp, seg_rect);
        let selected = v3.active_bag_tab == tab;
        if selected {
            ui.painter().rect_filled(seg_rect, 3.5 * s, JADE_TAB_ACTIVE);
            ui.painter().rect_stroke(
                seg_rect,
                3.5 * s,
                Stroke::new(1.1, GOLD_BRIGHT),
                StrokeKind::Inside,
            );
        } else if hovered {
            ui.painter().rect_filled(seg_rect, 3.5 * s, JADE_BTN_HOVER);
            ui.painter().rect_stroke(
                seg_rect,
                3.5 * s,
                Stroke::new(0.8, BRONZE_EDGE),
                StrokeKind::Inside,
            );
        } else {
            ui.painter().rect_filled(seg_rect, 3.5 * s, JADE_WELL);
            ui.painter().rect_stroke(
                seg_rect,
                3.5 * s,
                Stroke::new(0.7, BRONZE_SOFT),
                StrokeKind::Inside,
            );
        }

        let fg = if selected { GOLD_BRIGHT } else if hovered { IVORY_INK } else { MUTED_JADE };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            label,
            glass::font(frame, 9.8),
            fg,
        );
        frame.record(
            id,
            PARENT,
            UiNodeKind::Button,
            seg_src,
            vec![glass::text_trace(label, id, 9.8, fg)],
            Some("local_tab_switch"),
        );
        if hovered {
            *hover_out = Some(HoverCard::simple(seg_src, tip_title, tip_detail));
        }
        if resp.clicked() && !selected {
            v3.active_bag_tab = tab;
            frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
        }
    }
}

fn build_v3_equip_hover_card(anchor: SourceRect, eq: &UiEquipEntry) -> HoverCard {
    let (tier_lbl, tier_col, _) = tier_style(eq.tier);
    let mut lines: Vec<(String, Color32)> = Vec::new();
    if eq.affixes.is_empty() {
        lines.push((xlqy_core::tr!("无附加词条").to_string(), MUTED_JADE));
    } else {
        for af in &eq.affixes {
            let prefix = if af.is_gold { "★ " } else { "• " };
            let col = if af.is_gold { GOLD_BRIGHT } else { IVORY_INK };
            let body = if af.label.contains('+') || af.label.contains('-') || af.value == 0 {
                af.label.clone()
            } else {
                format!("{} +{}{}", af.label, af.value, af.unit)
            };
            lines.push((format!("{prefix}{body}"), col));
        }
    }
    if let Some(ref enc) = eq.enchant_label {
        let clean = clean_enchant_label(enc);
        let rem = format_remaining_duration_zh(eq.enchant_remaining_secs);
        lines.push((
            xlqy_core::tr!("◆ 限时附魔：{}（{}）", clean, rem),
            CYAN_ENCHANT,
        ));
    }
    lines.push((
        xlqy_core::tr!("左键选中 · 底部按钮可保词条升品 / 24h附魔").to_string(),
        FAINT_JADE,
    ));
    HoverCard {
        anchor,
        title: format!("[{tier_lbl}] {}", eq.name),
        title_color: tier_col,
        lines,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_equipment_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    v3: &mut V3HudState,
    equips: &[UiEquipEntry],
    hover_out: &mut Option<HoverCard>,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rx = layout::RIGHT_X;
    let rw = layout::RIGHT_W;

    // Row 1 (`rel_y: 78..102`): Search Box + 4 Clear Chinese Text Buttons across wider 296px right bay
    let search_src: SourceRect = (rx, layout::WINDOW.1 + 78.0, 92.0, 24.0);
    let search_rect = frame.rect(search_src.0, search_src.1, search_src.2, search_src.3);
    ui.painter().rect_filled(search_rect, 3.5 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.5 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            Pos2::new(search_rect.left() + 6.0 * s, search_rect.top() + 2.0 * s),
            Pos2::new(search_rect.right() - 4.0 * s, search_rect.bottom() - 2.0 * s),
        )),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.equip_filter.keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text(xlqy_core::tr!("搜索装备")),
            );
        },
    );

    if text_button(
        ui,
        frame,
        "inventory.equip.only_enchanted",
        (rx + 96.0, layout::WINDOW.1 + 78.0, 44.0, 24.0),
        xlqy_core::tr!("仅附魔"),
        8.6,
        false,
        v3.equip_filter.only_enchanted,
        true,
        xlqy_core::tr!("仅看 24h 附魔装备"),
        if v3.equip_filter.only_enchanted {
            xlqy_core::tr!("当前已开启 · 点击显示全部装备")
        } else {
            xlqy_core::tr!("当前未开启 · 点击仅筛出带限时附魔的装备")
        },
        hover_out,
    ) {
        v3.equip_filter.only_enchanted = !v3.equip_filter.only_enchanted;
        v3.equip_bag_page = 0;
    }

    let tier_name = tier_style(v3.filter_min_tier.min(4)).0;
    let filter_summary = xlqy_core::tr!(
        "当前规则：品阶≥{} · 词条≥{} · 金词条≥{}（点击展开/收起）",
        tier_name,
        v3.filter_min_affixes,
        v3.filter_min_gold_affixes
    );
    if text_button(
        ui,
        frame,
        "inventory.equip.filter_toggle",
        (rx + 144.0, layout::WINDOW.1 + 78.0, 38.0, 24.0),
        xlqy_core::tr!("滤装"),
        8.6,
        false,
        v3.equip_filter_open,
        true,
        xlqy_core::tr!("寻道大千 · 自动滤装规则"),
        &filter_summary,
        hover_out,
    ) {
        v3.equip_filter_open = !v3.equip_filter_open;
    }

    if text_button(
        ui,
        frame,
        "inventory.material.repair",
        (rx + 186.0, layout::WINDOW.1 + 78.0, 48.0, 24.0),
        xlqy_core::tr!("材料修"),
        8.6,
        false,
        false,
        true,
        xlqy_core::tr!("0钱纯材料一键精修"),
        xlqy_core::tr!("优先消耗对应品阶修器包，无包自动用矿石+皮筋+灵砂替代，0 钱消耗"),
        hover_out,
    ) {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::MaterialRepair(
                "all".to_string(),
            )));
    }

    if text_button(
        ui,
        frame,
        "inventory.equip.recycle_all",
        (rx + 238.0, layout::WINDOW.1 + 78.0, rw - 238.0, 24.0),
        xlqy_core::tr!("一键回收"),
        8.6,
        true,
        false,
        true,
        xlqy_core::tr!("一键回收冗余装备"),
        xlqy_core::tr!("按寻道大千规则自动回收，返还钱、元神与碎片"),
        hover_out,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
    }

    // Optional Collapsible 寻道大千 Micro-Drawer (`rel_y: 106..128`)
    if v3.equip_filter_open {
        let sy = layout::WINDOW.1 + 106.0;
        let t_lbl = xlqy_core::tr!("≥{}", tier_name);
        if micro_button(
            ui,
            frame,
            "inventory.filter.tier",
            (rx, sy, 70.0, 22.0),
            &t_lbl,
            true,
            xlqy_core::tr!("自动保留最低品阶"),
            xlqy_core::tr!("点击循环切换：凡器 / 法器 / 宝器 / 仙器 / 神器"),
            hover_out,
        ) {
            v3.filter_min_tier = (v3.filter_min_tier + 1) % 5;
        }
        let a_lbl = xlqy_core::tr!("词≥{}", v3.filter_min_affixes);
        if micro_button(
            ui,
            frame,
            "inventory.filter.affix",
            (rx + 74.0, sy, 66.0, 22.0),
            &a_lbl,
            true,
            xlqy_core::tr!("自动保留最少词条数"),
            xlqy_core::tr!("点击切换保留门槛（0–4 条天生词条）"),
            hover_out,
        ) {
            v3.filter_min_affixes = (v3.filter_min_affixes + 1) % 5;
        }
        let g_lbl = xlqy_core::tr!("金≥{}", v3.filter_min_gold_affixes);
        if micro_button(
            ui,
            frame,
            "inventory.filter.gold",
            (rx + 144.0, sy, 66.0, 22.0),
            &g_lbl,
            true,
            xlqy_core::tr!("自动保留最少金词条"),
            xlqy_core::tr!("点击切换金色极品词条门槛（0–3 条）"),
            hover_out,
        ) {
            v3.filter_min_gold_affixes = (v3.filter_min_gold_affixes + 1) % 4;
        }
        if text_button(
            ui,
            frame,
            "inventory.equip.save_filter",
            (rx + 214.0, sy, rw - 214.0, 22.0),
            xlqy_core::tr!("保存规则"),
            8.6,
            false,
            false,
            true,
            xlqy_core::tr!("保存过滤规则"),
            xlqy_core::tr!("同步至服务端：野外掉装即时自动过滤与回收"),
            hover_out,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::UpdateEquipFilter {
                min_tier: v3.filter_min_tier,
                min_affixes: v3.filter_min_affixes,
                min_gold_affixes: v3.filter_min_gold_affixes,
            }));
        }
    }

    // Collect filtered V3 equipment + native bag equipment, ALWAYS auto-sorted
    // (tier desc -> enhance desc -> gold affixes desc -> affix count desc -> enchanted desc -> name -> uid).
    let mut v3_rows = filter_equip_entries(equips, &v3.equip_filter);
    v3_rows.sort_by(|a, b| {
        let a_gold = a.affixes.iter().filter(|af| af.is_gold).count();
        let b_gold = b.affixes.iter().filter(|af| af.is_gold).count();
        b.tier
            .cmp(&a.tier)
            .then_with(|| b_gold.cmp(&a_gold))
            .then_with(|| b.affixes.len().cmp(&a.affixes.len()))
            .then_with(|| b.enchant_label.is_some().cmp(&a.enchant_label.is_some()))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.item_uid.cmp(&b.item_uid))
    });
    let kw_lower = v3.equip_filter.keyword.trim().to_lowercase();
    let mut native_equips: Vec<(usize, xlqy_core::ItemView)> = if v3.equip_filter.only_enchanted {
        Vec::new()
    } else {
        world
            .bag
            .iter()
            .filter(|inst| {
                let carried_away = view
                    .bag
                    .iter()
                    .find(|c| c.index == inst.i)
                    .is_some_and(|c| c.item.is_none());
                !carried_away
                    && is_native_equipment(item_kind_for(world, &inst.definition_id))
                    && (kw_lower.is_empty() || inst.name.to_lowercase().contains(&kw_lower))
            })
            .map(|inst| (inst.i as usize, xlqy_core::ItemView::from_instance(inst, &world.item_defs)))
            .collect()
    };
    native_equips.sort_by(|(idx_a, a), (idx_b, b)| {
        b.enchant
            .cmp(&a.enchant)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| idx_a.cmp(idx_b))
    });

    // Keep selected V3 equipment valid (auto-select first available V3 equip!)
    let selected_v3 = v3
        .selected_equip_uid
        .and_then(|uid| v3_rows.iter().copied().find(|e| e.item_uid == uid))
        .or_else(|| v3_rows.first().copied());
    v3.selected_equip_uid = selected_v3.map(|e| e.item_uid);

    // Row 2: Enlarged 5-column Carved Equipment Icon Grid (`52×52` slots, `49×49` effective!)
    let grid_top_y = if v3.equip_filter_open {
        layout::WINDOW.1 + 134.0
    } else {
        layout::WINDOW.1 + 110.0
    };
    let grid_rows: usize = if v3.equip_filter_open { 4 } else { 5 };
    let per_page: usize = grid_rows * 5;
    let total_entries = v3_rows.len() + native_equips.len();
    let total_pages = total_entries.div_ceil(per_page).max(1);
    v3.equip_bag_page = v3.equip_bag_page.min(total_pages.saturating_sub(1));
    let page_start = v3.equip_bag_page * per_page;

    let mut native_hovered_tooltip = None;
    for local in 0..per_page {
        let global = page_start + local;
        let cell_src = layout::equip_grid(local, grid_top_y);

        if global < v3_rows.len() {
            let eq = v3_rows[global];
            let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
            let slot_id = format!("inventory.equip.slot.{local}");
            let resp = frame.interact(ui, &slot_id, rect);
            let hovered = pointer_in(ui, &resp, rect);
            let selected = v3.selected_equip_uid == Some(eq.item_uid);
            let (tier_edge, tier_wash) = tier_border_and_glow(eq.tier);
            let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_equip(eq);
            let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(eq.item_uid);

            let cr_px = 4.5 * s;
            let cr = CornerRadius::same(cr_px as u8);
            ui.painter().rect_filled(rect, cr, JADE_WELL);
            ui.painter().rect_filled(rect.shrink(1.0 * s), cr, tier_wash);
            crate::screen_ui::slot_aura::paint_slot_aura_back(
                ui,
                rect,
                cr_px,
                s,
                aura_tier,
                aura_flags,
                aura_phase,
            );
            ui.painter().rect_stroke(
                rect,
                cr,
                Stroke::new(
                    if selected { 1.8 } else if hovered { 1.4 } else { 1.0 },
                    if selected { GOLD_BRIGHT } else if hovered { Color32::WHITE } else { tier_edge },
                ),
                StrokeKind::Inside,
            );

            // Paint real game sprite if matched in item_defs, otherwise crisp Codex equipment icon!
            let inner = rect.shrink(1.5 * s);
            let icon_asset = if let Some(sprite_id) = find_item_sprite_by_name(world, &eq.name) {
                let uri = crate::asset_url(sprite_id);
                egui::Image::from_uri(uri.clone())
                    .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                    .fit_to_exact_size(inner.size())
                    .paint_at(ui, inner);
                sprite_id.to_owned()
            } else {
                let ic = InvIcon::for_v3_equip(eq.slot_kind, &eq.name);
                icons::paint(ui, inner, ic, Color32::WHITE);
                ic.uri().to_owned()
            };
            crate::screen_ui::slot_aura::paint_slot_aura_front(
                ui,
                rect,
                cr_px,
                s,
                aura_tier,
                aura_flags,
                aura_phase,
            );

            // Minimal visual corner badges: top-left 1-char tier crest, top-right ★gold, bottom-right enchant flame
            let (_, tier_fg, _) = tier_style(eq.tier);
            let crest = tier_short_crest(eq.tier);
            ui.painter().text(
                Pos2::new(rect.left() + 3.0 * s, rect.top() + 2.0 * s),
                Align2::LEFT_TOP,
                crest,
                glass::font(frame, 8.2),
                tier_fg,
            );
            let gold_cnt = eq.gold_count();
            if gold_cnt > 0 {
                ui.painter().text(
                    Pos2::new(rect.right() - 2.5 * s, rect.top() + 2.0 * s),
                    Align2::RIGHT_TOP,
                    format!("★{gold_cnt}"),
                    glass::font(frame, 7.8),
                    GOLD_BRIGHT,
                );
            }
            if eq.enchant_label.is_some() {
                ui.painter().text(
                    Pos2::new(rect.right() - 2.5 * s, rect.bottom() - 1.5 * s),
                    Align2::RIGHT_BOTTOM,
                    xlqy_core::tr!("附"),
                    glass::font(frame, 8.0),
                    CYAN_ENCHANT,
                );
            }

            if resp.clicked() {
                v3.selected_equip_uid = Some(eq.item_uid);
            }
            frame.record(
                &slot_id,
                PARENT,
                UiNodeKind::Button,
                cell_src,
                vec![
                    UiPaintTrace::Image {
                        asset_id: icon_asset,
                        mode: xlqy_testkit::UiImageMode::Exact,
                    },
                    glass::text_trace(&eq.name, &slot_id, 8.2, tier_fg),
                ],
                Some("select_v3_equip"),
            );
            if hovered {
                *hover_out = Some(build_v3_equip_hover_card(cell_src, eq));
            }
        } else if global < total_entries {
            let (real_idx, ref item_view) = native_equips[global - v3_rows.len()];
            let slot_ref = SlotRef::Bag(real_idx as u32);
            let (tip, _) = slot(
                ui,
                frame,
                &format!("inventory.bag.{real_idx}"),
                cell_src,
                None,
                Some(item_view),
                slot_ref,
                world,
                xlqy_core::slot_occupant(world, slot_ref),
                view.shop_service.as_ref(),
            );
            native_hovered_tooltip = tip.or(native_hovered_tooltip);
        } else {
            // Subtle empty carved obsidian-jade slot
            let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
            let cr = CornerRadius::same((4.5 * s) as u8);
            ui.painter().rect_filled(rect, cr, JADE_WELL);
            ui.painter()
                .rect_stroke(rect, cr, Stroke::new(0.7, BRONZE_SOFT), StrokeKind::Inside);
        }
    }

    // Subtle empty hint overlay ONLY when the player truly owns zero equipment
    if total_entries == 0 {
        let hint_src: SourceRect = (rx + 16.0, grid_top_y + 92.0, rw - 32.0, 38.0);
        let hr = frame.rect(hint_src.0, hint_src.1, hint_src.2, hint_src.3);
        ui.painter().rect_filled(hr, 5.0 * s, JADE_CARD);
        ui.painter()
            .rect_stroke(hr, 5.0 * s, Stroke::new(0.8, BRONZE_SOFT), StrokeKind::Inside);
        glass::text(
            ui,
            frame,
            hint_src,
            (xlqy_core::tr!("暂无装备 · 击杀野外怪物自动鉴定入包"), 8.8, MUTED_JADE),
            Align2::CENTER_CENTER,
        );
    }

    // Always-reachable Pagination Strip (`rel_y: 414..436`) above the selected action bar
    // whenever the equipment bag spans multiple pages (never hidden by selection!).
    if total_pages > 1 {
        let py = layout::WINDOW.1 + 414.0;
        let p_txt = format!("{}/{}", v3.equip_bag_page + 1, total_pages);
        if micro_button(
            ui,
            frame,
            "inventory.equip.prev",
            (rx + 6.0, py, 24.0, 20.0),
            "<",
            v3.equip_bag_page > 0,
            xlqy_core::tr!("上一页装备"),
            "",
            hover_out,
        ) {
            v3.equip_bag_page = v3.equip_bag_page.saturating_sub(1);
        }
        glass::text(
            ui,
            frame,
            (rx + 34.0, py, 44.0, 20.0),
            (&p_txt, 8.8, GOLD_DIM),
            Align2::CENTER_CENTER,
        );
        if micro_button(
            ui,
            frame,
            "inventory.equip.next",
            (rx + 82.0, py, 24.0, 20.0),
            ">",
            v3.equip_bag_page + 1 < total_pages,
            xlqy_core::tr!("下一页装备"),
            "",
            hover_out,
        ) {
            v3.equip_bag_page = (v3.equip_bag_page + 1).min(total_pages.saturating_sub(1));
        }
        let total_lbl = xlqy_core::tr!("共 {} 件装备", total_entries);
        glass::text(
            ui,
            frame,
            (rx + 114.0, py, rw - 120.0, 20.0),
            (&total_lbl, 8.2, MUTED_JADE),
            Align2::RIGHT_CENTER,
        );
    }

    // Row 3: Selected Equipment Compact Action Footer Bar (`rel_y: 444..480`)
    let bar_src: SourceRect = (rx + 2.0, layout::WINDOW.1 + 444.0, rw - 4.0, 36.0);
    let bar_rect = frame.rect(bar_src.0, bar_src.1, bar_src.2, bar_src.3);
    ui.painter().rect_filled(bar_rect, 4.0 * s, JADE_CARD);
    ui.painter()
        .rect_stroke(bar_rect, 4.0 * s, Stroke::new(0.8, BRONZE_EDGE), StrokeKind::Inside);

    if let Some(sel) = selected_v3 {
        let (tier_lbl, tier_col, _) = tier_style(sel.tier);
        let (sel_aura, sel_flags) = crate::screen_ui::slot_aura::classify_v3_equip(sel);
        let sel_phase = crate::screen_ui::slot_aura::phase_from_seed(sel.item_uid);
        let mini_r = frame.rect(bar_src.0 + 5.0, bar_src.1 + 6.0, 22.0, 22.0);
        crate::screen_ui::slot_aura::paint_slot_aura_back(ui, mini_r, 3.0 * s, s * 0.8, sel_aura, sel_flags, sel_phase);
        if let Some(sprite_id) = find_item_sprite_by_name(world, &sel.name) {
            egui::Image::from_uri(crate::asset_url(sprite_id))
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .fit_to_exact_size(mini_r.size())
                .paint_at(ui, mini_r);
        } else {
            icons::paint(ui, mini_r, InvIcon::for_v3_equip(sel.slot_kind, &sel.name), Color32::WHITE);
        }
        crate::screen_ui::slot_aura::paint_slot_aura_front(ui, mini_r, 3.0 * s, s * 0.8, sel_aura, sel_flags, sel_phase);
        glass::label(
            ui,
            frame,
            (bar_src.0 + 29.0, bar_src.1 + 4.0, 84.0, 14.0),
            &sel.name,
            8.8,
            tier_col,
        );
        let sub = if sel.enchant_label.is_some() {
            xlqy_core::tr!("{} · ★{} · 附", tier_lbl, sel.gold_count())
        } else {
            xlqy_core::tr!("{} · {}条 · ★{}", tier_lbl, sel.affixes.len(), sel.gold_count())
        };
        glass::label(
            ui,
            frame,
            (bar_src.0 + 29.0, bar_src.1 + 18.0, 84.0, 13.0),
            &sub,
            7.6,
            MUTED_JADE,
        );

        let can_upgrade = sel.tier < 4;
        let next_hint = match sel.tier {
            0 => xlqy_core::tr!("凡器 → 法器 · 消耗升级宝石与钱，原词条 100% 保留"),
            1 => xlqy_core::tr!("法器 → 宝器 · 消耗升级宝石与钱，原词条 100% 保留"),
            2 => xlqy_core::tr!("宝器 → 仙器 · 消耗升级宝石与钱，原词条 100% 保留"),
            3 => xlqy_core::tr!("仙器 → 神器 · 消耗神器碎片×15 + 150万钱，词条完整继承"),
            _ => xlqy_core::tr!("已达最高品阶「神器」"),
        };
        if text_button(
            ui,
            frame,
            "inventory.equip.upgrade_selected",
            (bar_src.0 + bar_src.2 - 174.0, bar_src.1 + 5.0, 40.0, 24.0),
            xlqy_core::tr!("升品"),
            8.4,
            can_upgrade,
            false,
            can_upgrade,
            xlqy_core::tr!("保词条升品"),
            next_hint,
            hover_out,
        ) {
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::TierUpgrade(sel.item_uid)));
        }

        if text_button(
            ui,
            frame,
            "inventory.equip.enchant_selected",
            (bar_src.0 + bar_src.2 - 131.0, bar_src.1 + 5.0, 42.0, 24.0),
            xlqy_core::tr!("24h附"),
            8.2,
            false,
            sel.enchant_label.is_some(),
            true,
            xlqy_core::tr!("24小时限时附魔"),
            xlqy_core::tr!("消耗华东怪物与采集材料激活「破军」增益，单件不可叠加"),
            hover_out,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::TempEnchant24h {
                item_uid: sel.item_uid,
                enchant_id: "breaker".into(),
            }));
        }

        let recycle_hint = match sel.tier {
            3 => xlqy_core::tr!("单件回收该仙器：获得 1万5千钱、35元神并有概率产出强化宝石碎片"),
            4 => xlqy_core::tr!("单件回收该神器：获得 6万钱、150元神并必出「神器碎片×1」（受金猪加成）"),
            _ => xlqy_core::tr!("单件回收选中装备：立即获得钱与元神（受金猪回收加成）"),
        };
        if text_button(
            ui,
            frame,
            "inventory.equip.recycle_selected",
            (bar_src.0 + bar_src.2 - 86.0, bar_src.1 + 5.0, 40.0, 24.0),
            xlqy_core::tr!("回收"),
            8.4,
            false,
            false,
            true,
            xlqy_core::tr!("单件回收装备"),
            recycle_hint,
            hover_out,
        ) {
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::RecycleSingleEquip(
                    sel.item_uid,
                )));
        }

        if text_button(
            ui,
            frame,
            "inventory.equip.list_stall",
            (bar_src.0 + bar_src.2 - 43.0, bar_src.1 + 5.0, 40.0, 24.0),
            xlqy_core::tr!("摆摊"),
            8.4,
            false,
            false,
            true,
            xlqy_core::tr!("上架摆摊（0% 交易税）"),
            xlqy_core::tr!("将选中装备移入「我的摊位」，完整保留天生词条与 24h 附魔计时"),
            hover_out,
        ) {
            frame
                .events
                .push(UiEvent::OpenWindow(WindowId::VendingSeller));
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::ListEquipToStall(
                    sel.item_uid,
                )));
        }
    } else {
        glass::text(
            ui,
            frame,
            bar_src,
            (xlqy_core::tr!("选中装备后可在此升品或开启 24h 限时附魔"), 8.4, FAINT_JADE),
            Align2::CENTER_CENTER,
        );
    }

    native_hovered_tooltip
}

fn category_sort_rank(cat: V3ItemCategory) -> u8 {
    match cat {
        V3ItemCategory::ScrollsTokens => 0,
        V3ItemCategory::Potions => 1,
        V3ItemCategory::GemsTalismans => 2,
        V3ItemCategory::Materials => 3,
        V3ItemCategory::PetsMounts => 4,
        V3ItemCategory::QuestItems => 5,
        V3ItemCategory::CosmeticsMisc => 6,
        V3ItemCategory::All => 7,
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
    let kind = item_kind_for(world, &inst.definition_id);
    classify_bag_item(&inst.name, kind)
}

fn build_v3_stack_hover_card(anchor: SourceRect, it: &UiStackEntry) -> HoverCard {
    let mut lines: Vec<(String, Color32)> = vec![(
        xlqy_core::tr!("分类：{} · 数量：{}", it.category.label(), it.quantity),
        MUTED_JADE,
    )];
    if it.pet_spring_remaining_secs > 0 {
        lines.push((
            xlqy_core::tr!(
                "◆ 单宠绑定灵泉：{}",
                format_remaining_duration_zh(it.pet_spring_remaining_secs)
            ),
            EMERALD_ACCENT,
        ));
    }
    for af in &it.mount_affixes {
        let prefix = if af.is_gold { "★ " } else { "• " };
        let col = if af.is_gold { GOLD_BRIGHT } else { IVORY_INK };
        let body = if af.label.contains('+') || af.label.contains('-') || af.value == 0 {
            af.label.clone()
        } else {
            format!("{} +{}{}", af.label, af.value, af.unit)
        };
        lines.push((format!("{prefix}{body}"), col));
    }
    if it.name == xlqy_core::tr!("天兽令") {
        lines.push((
            xlqy_core::tr!("左键点击打开「万兽仙坛摇奖」 · 右键上架摆摊").to_string(),
            GOLD_BRIGHT,
        ));
    } else if it.category == V3ItemCategory::PetsMounts {
        lines.push((
            xlqy_core::tr!("左键直接召唤出战/乘骑 · 右键一键上架摆摊（0% 交易税）").to_string(),
            EMERALD_ACCENT,
        ));
    } else {
        lines.push((
            xlqy_core::tr!("右键点击可一键上架至「我的摊位」（0% 交易税）").to_string(),
            GOLD_DIM,
        ));
    }
    HoverCard {
        anchor,
        title: it.name.clone(),
        title_color: category_tag_color(it.category),
        lines,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_items_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    v3: &mut V3HudState,
    v3_items: &[UiStackEntry],
    hover_out: &mut Option<HoverCard>,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rx = layout::RIGHT_X;
    let rw = layout::RIGHT_W;

    // Keep ALL real V3 vault items (`item_uid < 900_000`) visible even when the
    // player also holds or stalls a stack of the same item name in `world.bag` / `world.sale`.
    // Only filter out synthetic native-bag mirrors (`item_uid >= 900_000`) and starter pack.
    let deduped_v3_items: Vec<&UiStackEntry> = v3_items
        .iter()
        .filter(|it| it.name != STARTER_PACK_NAME && it.item_uid < 900_000)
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

    // 1. 2×4 Crisp Chinese Text Category Tabs (`rel_y: 78..118`) across 296px right bay
    for (idx, cat) in V3ItemCategory::ALL_TABS.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let psrc: SourceRect = (
            rx + col * 75.0,
            layout::WINDOW.1 + 78.0 + row * 21.0,
            71.0,
            18.0,
        );
        let cnt = count_for(cat);
        let short = short_category_label(cat);
        let pill_label = if cnt == 0 {
            short.to_string()
        } else if cnt > 99 {
            format!("{short} 99+")
        } else {
            format!("{short} {cnt}")
        };
        let detail = xlqy_core::tr!("共 {} 项 · 点击切换分类筛选", cnt);
        if text_button(
            ui,
            frame,
            &format!("inventory.cat.{idx}"),
            psrc,
            &pill_label,
            8.4,
            false,
            v3.item_category == cat,
            true,
            cat.label(),
            &detail,
            hover_out,
        ) {
            v3.item_category = cat;
            v3.item_bag_page = 0;
        }
    }

    // 2. Compact Search Input + Pager (`rel_y: 123..143`)
    let search_src: SourceRect = (rx, layout::WINDOW.1 + 123.0, 190.0, 20.0);
    let search_rect = frame.rect(search_src.0, search_src.1, search_src.2, search_src.3);
    ui.painter().rect_filled(search_rect, 3.5 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.5 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            Pos2::new(search_rect.left() + 6.0 * s, search_rect.top() + 1.0 * s),
            Pos2::new(search_rect.right() - 4.0 * s, search_rect.bottom() - 1.0 * s),
        )),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.item_keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text(xlqy_core::tr!("搜索物品...")),
            );
        },
    );

    let kw_lower = v3.item_keyword.trim().to_lowercase();
    // Infinite Bag is ALWAYS compacted and deterministically auto-sorted (never sparse 9-page holes):
    // category priority -> item name -> slot index.
    let mut matching_native: Vec<(usize, V3ItemCategory, xlqy_core::ItemView)> = world
        .bag
        .iter()
        .filter(|inst| {
            let carried_away = view
                .bag
                .iter()
                .find(|c| c.index == inst.i)
                .is_some_and(|c| c.item.is_none());
            !carried_away
                && (v3.item_category == V3ItemCategory::All
                    || bag_item_category(world, inst) == v3.item_category)
                && (kw_lower.is_empty() || inst.name.to_lowercase().contains(&kw_lower))
        })
        .map(|inst| {
            (
                inst.i as usize,
                bag_item_category(world, inst),
                xlqy_core::ItemView::from_instance(inst, &world.item_defs),
            )
        })
        .collect();
    matching_native.sort_by(|(idx_a, cat_a, a), (idx_b, cat_b, b)| {
        category_sort_rank(*cat_a)
            .cmp(&category_sort_rank(*cat_b))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| idx_a.cmp(idx_b))
    });

    const GRID_SLOTS: usize = 15;
    const NATIVE_BAG_SLOTS: usize = 200;
    let active_pages: usize = matching_native.len().div_ceil(GRID_SLOTS).max(1);
    v3.item_bag_page = v3.item_bag_page.min(active_pages.saturating_sub(1));
    let active_page: usize = v3.item_bag_page;
    let prev_ok = active_page > 0;
    let next_ok = active_page + 1 < active_pages;

    if micro_button(
        ui,
        frame,
        "inventory.previous",
        (rx + 196.0, layout::WINDOW.1 + 123.0, 26.0, 20.0),
        "<",
        prev_ok,
        xlqy_core::tr!("上一页"),
        "",
        hover_out,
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
        (rx + 224.0, layout::WINDOW.1 + 123.0, 42.0, 20.0),
        (&page_txt, 8.8, GOLD_DIM),
        Align2::CENTER_CENTER,
    );
    if micro_button(
        ui,
        frame,
        "inventory.next",
        (rx + 268.0, layout::WINDOW.1 + 123.0, 28.0, 20.0),
        ">",
        next_ok,
        xlqy_core::tr!("下一页"),
        "",
        hover_out,
    ) {
        v3.item_bag_page = (active_page + 1).min(active_pages.saturating_sub(1));
        frame
            .events
            .push(UiEvent::BagPage(((v3.item_bag_page * GRID_SLOTS) / 40).min(4) as u32));
    }

    let mut rows: Vec<_> = filter_stack_entries(v3_items, v3.item_category, &v3.item_keyword)
        .into_iter()
        .filter(|it| it.name != STARTER_PACK_NAME && it.item_uid < 900_000)
        .collect();
    rows.sort_by(|a, b| {
        category_sort_rank(a.category)
            .cmp(&category_sort_rank(b.category))
            .then_with(|| b.quantity.cmp(&a.quantity))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.item_uid.cmp(&b.item_uid))
    });

    // When filtering a specific category that lives purely in ∞ 无限仓库 (e.g. 宠骑 / 宝石 / 材料),
    // collapse the 15 empty native bag cells so ∞ 无限仓库 expands to a full 5×5 view (25 icons at once).
    let expand_infinite_bay =
        matching_native.is_empty() && v3.item_category != V3ItemCategory::All && !rows.is_empty();

    // 3. Interactive 5×3 Antique-Bronze Auto-Sorted Slot Grid (`rel_y: 150..312`)
    let mut hovered_tooltip = None;
    let first_free_native = (0..NATIVE_BAG_SLOTS)
        .find(|idx| !world.bag.iter().any(|inst| inst.i as usize == *idx))
        .unwrap_or(0);
    let page_slice = matching_native
        .get(active_page * GRID_SLOTS..)
        .unwrap_or(&[]);
    if !expand_infinite_bay {
        for local in 0..GRID_SLOTS {
            if let Some((real_idx, _, item_view)) = page_slice.get(local) {
                let slot_ref = SlotRef::Bag(*real_idx as u32);
                let (tip, _) = slot(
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
                );
                hovered_tooltip = tip.or(hovered_tooltip);
            } else {
                // Empty trailing cell stays clickable so carried items from Stall / Equipment
                // can always be dropped straight back into the first free native bag slot.
                let b = layout::bag(local);
                let rect = frame.rect(b.0, b.1, b.2, b.3);
                let cr = CornerRadius::same((3.5 * s) as u8);
                ui.painter().rect_filled(rect, cr, JADE_WELL);
                ui.painter()
                    .rect_stroke(rect, cr, Stroke::new(0.7, BRONZE_SOFT), StrokeKind::Inside);
                let empty_resp = frame.interact(ui, &format!("inventory.bag.empty.{local}"), rect);
                if empty_resp.clicked() {
                    let slot_ref = SlotRef::Bag(first_free_native as u32);
                    frame.events.push(UiEvent::SlotClicked {
                        slot: slot_ref,
                        occupant: xlqy_core::slot_occupant(world, slot_ref),
                    });
                }
            }
        }
    }

    // 4. Subtle Gilded Divider + Enlarged 5-Column Icon-Tile Infinite Vault
    let vault_top_rel = if expand_infinite_bay { 150.0 } else { 318.0 };
    if !expand_infinite_bay {
        let div_rect = frame.rect(rx + 6.0, layout::WINDOW.1 + vault_top_rel, rw - 12.0, 1.0);
        ui.painter().line_segment(
            [div_rect.left_top(), div_rect.right_top()],
            Stroke::new(0.8, BRONZE_SOFT),
        );
    }

    let hdr_y_rel = if expand_infinite_bay { 150.0 } else { 321.0 };
    let hdr_src: SourceRect = (rx + 6.0, layout::WINDOW.1 + hdr_y_rel, rw - 12.0, 13.0);
    let hdr_txt = xlqy_core::tr!("∞ 无限仓库 ({})", rows.len());
    glass::label(ui, frame, hdr_src, &hdr_txt, 8.2, GOLD_DIM);
    frame.record(
        "inventory.infinite.header",
        PARENT,
        UiNodeKind::Text,
        hdr_src,
        vec![glass::text_trace(&hdr_txt, "inventory.infinite.header", 8.2, GOLD_DIM)],
        None,
    );

    let scroll_y_rel = hdr_y_rel + 16.0;
    let scroll_src: SourceRect = (
        rx + 4.0,
        layout::WINDOW.1 + scroll_y_rel,
        rw - 8.0,
        483.0 - scroll_y_rel,
    );
    let scroll_rect = frame.rect(scroll_src.0, scroll_src.1, scroll_src.2, scroll_src.3);
    let mut open_gacha = false;
    let mut summon_pet_uid: Option<u64> = None;
    let mut stall_list_item: Option<String> = None;
    let mut tile_hover: Option<HoverCard> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
        ui.set_clip_rect(scroll_rect);
        egui::ScrollArea::vertical()
            .id_salt(("inventory.infinite.grid", v3.item_category))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(
                        egui::RichText::new(xlqy_core::tr!("当前分类暂无无限库物品"))
                            .color(FAINT_JADE)
                            .size(9.0),
                    );
                    return;
                }
                const COLS: usize = 5;
                let tile_px = 50.0 * s;
                let gap_px = 6.5 * s;
                let num_rows = rows.len().div_ceil(COLS);
                let total_h = num_rows as f32 * (tile_px + gap_px);
                let (grid_rect, _) =
                    ui.allocate_exact_size(egui::vec2(scroll_rect.width() - 6.0 * s, total_h), egui::Sense::hover());

                for (idx, it) in rows.iter().enumerate() {
                    let c = (idx % COLS) as f32;
                    let r = (idx / COLS) as f32;
                    let tile_rect = Rect::from_min_size(
                        Pos2::new(
                            grid_rect.left() + 2.0 * s + c * (tile_px + gap_px),
                            grid_rect.top() + r * (tile_px + gap_px),
                        ),
                        egui::vec2(tile_px, tile_px),
                    );
                    if !scroll_rect.intersects(tile_rect) {
                        continue;
                    }
                    let id = ui.make_persistent_id(("inventory.infinite.tile", it.item_uid));
                    let resp = ui.interact(tile_rect, id, egui::Sense::click());
                    let hovered = pointer_in(ui, &resp, tile_rect);
                    let cat_col = category_tag_color(it.category);
                    let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_stack(it);
                    let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(it.item_uid);
                    let cr_px = 3.5 * s;
                    let cr = CornerRadius::same(cr_px as u8);
                    ui.painter().rect_filled(tile_rect, cr, JADE_WELL);
                    crate::screen_ui::slot_aura::paint_slot_aura_back(
                        ui,
                        tile_rect,
                        cr_px,
                        s,
                        aura_tier,
                        aura_flags,
                        aura_phase,
                    );
                    ui.painter().rect_stroke(
                        tile_rect,
                        cr,
                        Stroke::new(
                            if hovered { 1.3 } else { 0.85 },
                            if hovered { GOLD_BRIGHT } else { cat_col.linear_multiply(0.55) },
                        ),
                        StrokeKind::Inside,
                    );

                    let inner = tile_rect.shrink(1.5 * s);
                    if let Some(sp) = crate::screen_ui::gacha_wheel::catalog::resolve_icon_sprite(world, &it.name) {
                        let mut img = egui::Image::from_uri(sp.uri)
                            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                            .fit_to_exact_size(inner.size());
                        if let Some(([u0, v0], [u1, v1])) = sp.uv {
                            img = img.uv(Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1)));
                        }
                        img.paint_at(ui, inner);
                    } else if let Some(sprite_id) = find_item_sprite_by_name(world, &it.name) {
                        egui::Image::from_uri(crate::asset_url(sprite_id))
                            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                            .fit_to_exact_size(inner.size())
                            .paint_at(ui, inner);
                    } else {
                        let short_nm = short_item_badge(&it.name);
                        ui.painter().text(
                            Pos2::new(tile_rect.center().x, tile_rect.center().y - 2.0 * s),
                            Align2::CENTER_CENTER,
                            &short_nm,
                            glass::font(frame, 8.6),
                            cat_col,
                        );
                    }
                    crate::screen_ui::slot_aura::paint_slot_aura_front(
                        ui,
                        tile_rect,
                        cr_px,
                        s,
                        aura_tier,
                        aura_flags,
                        aura_phase,
                    );

                    // Bottom-right compact quantity badge
                    let q_str = compact_qty(it.quantity);
                    ui.painter().text(
                        Pos2::new(tile_rect.right() - 2.0 * s, tile_rect.bottom() - 1.5 * s),
                        Align2::RIGHT_BOTTOM,
                        &q_str,
                        glass::font(frame, 7.8),
                        GOLD_BRIGHT,
                    );

                    // Top-right emerald indicator dot if pet-bound 灵泉 is active
                    if it.pet_spring_remaining_secs > 0 {
                        ui.painter().circle_filled(
                            Pos2::new(tile_rect.right() - 4.5 * s, tile_rect.top() + 4.5 * s),
                            2.8 * s,
                            EMERALD_ACCENT,
                        );
                    }

                    // Clicking 天兽令 directly opens the Gacha Wheel; clicking any pet/mount
                    // summons/equips it live; right-clicking lists any tradable stack to 我的摊位.
                    if resp.secondary_clicked() {
                        stall_list_item = Some(it.name.clone());
                    } else if it.name == xlqy_core::tr!("天兽令") && resp.clicked() {
                        open_gacha = true;
                    } else if it.category == V3ItemCategory::PetsMounts && resp.clicked() {
                        summon_pet_uid = Some(it.item_uid);
                    }

                    let tile_anchor: SourceRect = (
                        (tile_rect.left() - frame.plane.origin.x) / frame.plane.scale,
                        (tile_rect.top() - frame.plane.origin.y) / frame.plane.scale,
                        50.0,
                        50.0,
                    );
                    frame.record(
                        &format!("inventory.infinite.tile.{idx}"),
                        PARENT,
                        UiNodeKind::Button,
                        tile_anchor,
                        vec![glass::text_trace(&it.name, &format!("inventory.infinite.tile.{idx}"), 8.0, cat_col)],
                        Some("infinite_vault_tile"),
                    );
                    if hovered {
                        tile_hover = Some(build_v3_stack_hover_card(tile_anchor, it));
                    }
                }
            });
    });

    if let Some(card) = tile_hover {
        *hover_out = Some(card);
    }
    if open_gacha {
        v3.gacha_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }
    if let Some(uid) = summon_pet_uid {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::SummonV3Pet(uid)));
    }
    if let Some(item_name) = stall_list_item {
        frame
            .events
            .push(UiEvent::OpenWindow(WindowId::VendingSeller));
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::ListStackToStall {
                item_name,
                quantity: 0,
            }));
    }

    hovered_tooltip
}

#[allow(clippy::too_many_arguments)]
fn slot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    empty_label: Option<&str>,
    value: Option<&xlqy_core::ItemView>,
    slot: SlotRef,
    world: &xlqy_core::WorldSnapshot,
    occupant: Option<xlqy_core::ItemRef>,
    shop_service: Option<&xlqy_core::ShopServiceContext>,
) -> (Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)>, bool) {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &response, rect);

    // Classical carved obsidian-jade slot recess with antique-bronze trim + 60fps chasing rarity aura
    let cr_px = 3.5 * s;
    let cr = CornerRadius::same(cr_px as u8);
    let slot_aura = value.map(crate::screen_ui::slot_aura::classify_item_view);
    let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(
        id.bytes().fold(0x811C_9DC5u64, |a, b| a.wrapping_mul(31) ^ u64::from(b)),
    );
    ui.painter().rect_filled(rect, cr, JADE_WELL);
    if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_back(ui, rect, cr_px, s, tier, flags, aura_phase);
    }
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(
            if hovered { 1.3 } else { 0.9 },
            if hovered { GOLD_BRIGHT } else { BRONZE_EDGE },
        ),
        StrokeKind::Inside,
    );
    let mut slot_traces = Vec::new();
    if value.is_none() {
        if let Some(lbl) = empty_label {
            let fg = if hovered { GOLD_BRIGHT } else { MUTED_JADE };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                lbl,
                glass::font(frame, 9.2),
                fg,
            );
            slot_traces.push(glass::text_trace(lbl, id, 9.2, fg));
        }
    }

    let inner = rect.shrink(1.5 * s);
    let painted_item = value.and_then(|value| item::paint(ui, frame.plane, inner, value));
    if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_front(ui, rect, cr_px, s, tier, flags, aura_phase);
    }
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
        // Source Equip.cpp:303-321: right-clicking in repair or identify mode
        // cancels the cursor instead of opening the item context menu.
        if shop_service.is_some() {
            frame.events.push(UiEvent::SetShopService(None));
        } else if let Some(occupant) = occupant {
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
        slot_traces,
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
    let tip = (hovered && value.is_some())
        .then(|| xlqy_core::item_tooltip(world, slot))
        .flatten()
        .map(|tooltip| (source, tooltip));
    (tip, hovered && value.is_none() && empty_label.is_some())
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

    let width = lines
        .iter()
        .map(|(value, _)| source_text::width(value) + 12.0)
        .fold(ITEM_HINT_WIDTH, f32::max)
        .min(310.0);
    let height = (lines.len() as f32 * 12.0 + 6.0).max(18.0);
    let clamped_x = x.clamp(6.0, (794.0 - width).max(6.0));
    let clamped_y = y.clamp(6.0, (592.0 - height).max(6.0));
    let source = (clamped_x, clamped_y, width, height);
    let rect = frame.rect(clamped_x, clamped_y, width, height);
    let s = frame.plane.scale;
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
    let mut painted_sizes: Vec<(usize, egui::Vec2)> = Vec::with_capacity(lines.len());
    egui::Area::new(egui::Id::new(("xlqy.item_tooltip", domain)))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |tip_ui| {
            tip_ui.set_min_size(rect.size());
            fx::paint_drop_shadow(tip_ui.painter(), rect, 5.0 * s, 5.0 * s);
            tip_ui
                .painter()
                .rect_filled(rect, 4.0 * s, Color32::from_rgba_premultiplied(10, 18, 22, 246));
            tip_ui.painter().rect_stroke(
                rect,
                4.0 * s,
                Stroke::new(1.0 * s, BRONZE_EDGE),
                StrokeKind::Inside,
            );
            for (index, (value, color)) in lines.iter().enumerate() {
                let line = (
                    clamped_x + 5.0,
                    clamped_y + 3.0 + index as f32 * 12.0,
                    width - 10.0,
                    12.0,
                );
                let size = source_text::paint(
                    tip_ui,
                    frame.plane,
                    frame.rect(line.0, line.1, line.2, line.3).min,
                    &[(value.as_str(), *color)],
                );
                painted_sizes.push((index, size));
            }
        });
    for (index, size) in painted_sizes {
        let (ref value, color) = lines[index];
        let line = (
            clamped_x + 5.0,
            clamped_y + 3.0 + index as f32 * 12.0,
            width - 10.0,
            12.0,
        );
        let id = format!("{tooltip_id}.line.{index}");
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
