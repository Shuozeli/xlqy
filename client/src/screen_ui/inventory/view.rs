//! Classic-scale (`309×376` + `50px` extension) Unified Single Bag (`WindowId::Inventory`).
//!
//! Uses the original 4× HD `panel-inventory_f000.png` artwork so the 10 worn
//! equipment slots and the `8×5 = 40` unified single-bag grid share an exact
//! 1:1 `36×36` scale and stay neatly docked on the right (`x=490..799`), keeping
//! the center character and left-side shop/stall/storage windows 100% clear.
//!
//! All items — native bag items, V3 equipment, and V3 stackable items — live in
//! one unified auto-sorted grid with a single-row category filter strip
//! (`全部 / 装备 / 材料 / 丹药 / 宝石 / 卷轴 / 宠骑 / 任务`, zero `外观`).
//! Every empty slot is an interactive `SlotRef::Bag(first_free_native)` target
//! so unequipping worn gear or returning QuickItem bar items always succeeds.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    classify_bag_item, format_compact_money_zh, format_money_commas, format_money_zh,
    format_remaining_duration_zh, UiEquipEntry, UiStackEntry, V3ActionRequest, V3ItemCategory,
};
use xlqy_core::{ItemKind, SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::activity_hub::fx;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{
    money_color, tier_style, V3BagContextMenu, V3BagMenuTarget, V3HudState,
};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::icons::{self, HoverCard, InvIcon};
use super::{item, layout, widgets};

const GOLD_BRIGHT: Color32 = Color32::from_rgb(232, 198, 122);
const GOLD_DIM: Color32 = Color32::from_rgb(176, 144, 84);
const BRONZE_EDGE: Color32 = Color32::from_rgb(126, 99, 54);
const BRONZE_SOFT: Color32 = Color32::from_rgba_premultiplied(116, 92, 50, 145);
const JADE_WELL: Color32 = Color32::from_rgba_premultiplied(10, 18, 22, 210);
const JADE_EXT_BG: Color32 = Color32::from_rgba_premultiplied(12, 20, 24, 244);
const JADE_BTN: Color32 = Color32::from_rgba_premultiplied(21, 37, 42, 226);
const JADE_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(34, 58, 65, 242);
const JADE_TAB_ACTIVE: Color32 = Color32::from_rgba_premultiplied(44, 70, 68, 244);
const GOLD_CTA_BG: Color32 = Color32::from_rgb(174, 132, 64);
const GOLD_CTA_HOVER: Color32 = Color32::from_rgb(206, 162, 86);
const IVORY_INK: Color32 = Color32::from_rgb(238, 230, 210);
const MUTED_JADE: Color32 = Color32::from_rgb(152, 172, 166);
const FAINT_JADE: Color32 = Color32::from_rgb(104, 122, 118);
const EMERALD_ACCENT: Color32 = Color32::from_rgb(112, 206, 154);
const CYAN_ENCHANT: Color32 = Color32::from_rgb(112, 224, 232);

pub(super) const TEXT: Color32 = IVORY_INK;
const GOLD: Color32 = GOLD_BRIGHT;
const PARENT: &str = "window.Inventory";
const STARTER_PACK_NAME: &str = "新手大礼包";
const GRID_SLOTS: usize = 40;
const NATIVE_BAG_SLOTS: usize = 200;

enum UnifiedEntry<'a> {
    V3Equip(&'a UiEquipEntry),
    NativeBag {
        slot_idx: usize,
        category: V3ItemCategory,
        item_view: xlqy_core::ItemView,
    },
    V3Stack(&'a UiStackEntry),
}

fn item_kind_for(world: &xlqy_core::WorldSnapshot, def_id: &str) -> ItemKind {
    xlqy_core::item_catalogue::definition_by_id(&world.item_defs, def_id)
        .map(|d| d.kind)
        .unwrap_or_default()
}

fn bag_item_category(
    world: &xlqy_core::WorldSnapshot,
    inst: &xlqy_core::ItemInstance,
) -> V3ItemCategory {
    let kind = item_kind_for(world, &inst.definition_id);
    classify_bag_item(&inst.name, kind)
}

fn find_item_sprite_by_name<'a>(
    world: &'a xlqy_core::WorldSnapshot,
    name: &str,
) -> Option<&'a str> {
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

fn tier_border_color(tier: u8) -> Color32 {
    match tier {
        0 => Color32::from_rgb(138, 150, 154),
        1 => Color32::from_rgb(86, 198, 134),
        2 => Color32::from_rgb(86, 164, 240),
        3 => Color32::from_rgb(196, 118, 244),
        _ => Color32::from_rgb(246, 194, 82),
    }
}

fn category_sort_rank(cat: V3ItemCategory) -> u8 {
    match cat {
        V3ItemCategory::Equipment => 0,
        V3ItemCategory::ScrollsTokens => 1,
        V3ItemCategory::Potions => 2,
        V3ItemCategory::GemsTalismans => 3,
        V3ItemCategory::Materials => 4,
        V3ItemCategory::PetsMounts => 5,
        V3ItemCategory::QuestItems => 6,
        V3ItemCategory::Misc => 7,
        V3ItemCategory::All => 8,
    }
}

fn category_tag_color(cat: V3ItemCategory) -> Color32 {
    match cat {
        V3ItemCategory::All => GOLD_BRIGHT,
        V3ItemCategory::Equipment => Color32::from_rgb(236, 192, 114),
        V3ItemCategory::Materials => Color32::from_rgb(154, 198, 146),
        V3ItemCategory::Potions => Color32::from_rgb(228, 134, 134),
        V3ItemCategory::GemsTalismans => Color32::from_rgb(122, 188, 228),
        V3ItemCategory::ScrollsTokens => Color32::from_rgb(232, 198, 122),
        V3ItemCategory::PetsMounts => Color32::from_rgb(112, 206, 154),
        V3ItemCategory::QuestItems => Color32::from_rgb(236, 178, 114),
        V3ItemCategory::Misc => MUTED_JADE,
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
    raw.trim_start_matches("24h ")
        .trim_start_matches("24h")
        .trim()
}

fn short_item_badge(name: &str) -> String {
    name.chars().take(2).collect()
}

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
    let radius = (3.0 * s).min(rect.height() * 0.35);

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
        Stroke::new(
            if primary_gold || active || hovered {
                1.1
            } else {
                0.8
            },
            edge,
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, font_size),
        fg,
    );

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

fn build_v3_equip_hover_card(anchor: SourceRect, eq: &UiEquipEntry) -> HoverCard {
    let (tier_lbl, tier_col, _) = tier_style(eq.tier);
    let mut lines: Vec<(String, Color32)> = Vec::new();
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
    if let Some(ref enc) = eq.enchant_label {
        let clean = clean_enchant_label(enc);
        let rem = format_remaining_duration_zh(eq.enchant_remaining_secs);
        lines.push((xlqy_core::tr!("附魔：{}（{}）", clean, rem), CYAN_ENCHANT));
    }
    lines.push((xlqy_core::tr!("右键：升品 / 附魔 / 摆摊 / 回收").to_string(), MUTED_JADE));
    HoverCard {
        anchor,
        title: format!("[{tier_lbl}] {}", eq.name),
        title_color: tier_col,
        lines,
    }
}

fn build_v3_stack_hover_card(anchor: SourceRect, it: &UiStackEntry) -> HoverCard {
    let mut lines: Vec<(String, Color32)> = vec![(
        xlqy_core::tr!("{} · 数量 {}", it.category.label(), it.quantity),
        MUTED_JADE,
    )];
    if it.pet_spring_remaining_secs > 0 {
        lines.push((
            xlqy_core::tr!(
                "灵泉：{}",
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
    let hint = if it.name == xlqy_core::tr!("秘境卷轴") || it.name == xlqy_core::tr!("天兽令") {
        xlqy_core::tr!("左键使用 · 右键更多操作")
    } else if it.category == V3ItemCategory::PetsMounts {
        xlqy_core::tr!("左键出战 · 右键摆摊")
    } else {
        xlqy_core::tr!("右键上架摆摊")
    };
    lines.push((hint.to_string(), GOLD_DIM));
    HoverCard {
        anchor,
        title: it.name.clone(),
        title_color: category_tag_color(it.category),
        lines,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    item_menu_open: bool,
    carrying: bool,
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

    // Refresh authoritative V3 state when inventory opens.
    if !v3.inventory_sync_open {
        v3.inventory_sync_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let money = view.gold.max(0) as u64;
    let v3_equips = live.as_ref().map(|st| st.equips.as_slice()).unwrap_or(&[]);
    let v3_items = live.as_ref().map(|st| st.items.as_slice()).unwrap_or(&[]);

    if !v3.filter_synced {
        if let Some(st) = live.as_ref() {
            v3.filter_min_tier = st.filter_min_tier.min(4);
            v3.filter_min_affixes = st.filter_min_affixes.min(4);
            v3.filter_min_gold_affixes = st.filter_min_gold_affixes.min(3);
            v3.filter_synced = true;
        }
    }

    // 1. Classic 309×376 panel-inventory artwork (fallback dark-jade frame in headless tests).
    let panel_rect = frame.rect(
        layout::PANEL.0,
        layout::PANEL.1,
        layout::PANEL.2,
        layout::PANEL.3,
    );
    ui.painter()
        .rect_filled(panel_rect, CornerRadius::same((4.0 * s) as u8), JADE_EXT_BG);
    widgets::image(
        ui,
        frame,
        assets.image("panel-inventory"),
        "inventory.panel",
        "panel-inventory",
        layout::PANEL,
    );
    widgets::image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.Inventory.close",
        "button-close",
        layout::CLOSE,
        UiEvent::CloseWindow(WindowId::Inventory),
    );

    // 2. Classic 6 attribute values next to the artwork's labels.
    for (index, rect) in layout::ATTRIBUTES.into_iter().enumerate() {
        widgets::text(
            ui,
            frame,
            &format!("inventory.attribute.{index}"),
            rect,
            &view.attributes[index].to_string(),
            TEXT,
        );
    }

    // 3. Redesigned footer strip: wide recessed money capsule on the left +
    //    compact Vending / Lock buttons on the right (zero overflow at any scale).
    let footer_bg_rect = frame.rect(
        layout::FOOTER_BACKING.0,
        layout::FOOTER_BACKING.1,
        layout::FOOTER_BACKING.2,
        layout::FOOTER_BACKING.3,
    );
    ui.painter()
        .rect_filled(footer_bg_rect, CornerRadius::same(2), JADE_EXT_BG);

    let gold_box_rect = frame.rect(
        layout::GOLD_BOX.0,
        layout::GOLD_BOX.1,
        layout::GOLD_BOX.2,
        layout::GOLD_BOX.3,
    );
    let gold_resp = frame.interact(ui, "inventory.gold.hover", gold_box_rect);
    let gold_hovered = pointer_in(ui, &gold_resp, gold_box_rect);
    let gold_r = (3.5 * frame.plane.scale).clamp(2.0, 5.0) as u8;
    ui.painter().rect_filled(
        gold_box_rect,
        CornerRadius::same(gold_r),
        Color32::from_rgba_premultiplied(8, 16, 20, 248),
    );
    ui.painter().rect_stroke(
        gold_box_rect,
        CornerRadius::same(gold_r),
        Stroke::new(1.0, if gold_hovered { GOLD_BRIGHT } else { BRONZE_EDGE }),
        StrokeKind::Inside,
    );

    widgets::image(
        ui,
        frame,
        assets.image("icon-gold"),
        "inventory.gold-icon",
        "icon-gold",
        layout::GOLD_ICON,
    );
    let gold_text_rect = frame.rect(
        layout::GOLD_TEXT.0,
        layout::GOLD_TEXT.1,
        layout::GOLD_TEXT.2,
        layout::GOLD_TEXT.3,
    );
    let gold_str = format_compact_money_zh(money);
    let gold_col = money_color(money);
    let mut font_pt = 10.0_f32;
    let measured_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(gold_str.clone(), glass::font(frame, font_pt), gold_col)
            .size()
            .x
    });
    if measured_w > gold_text_rect.width() && measured_w > 1.0 {
        font_pt = (font_pt * (gold_text_rect.width() / measured_w)).clamp(7.0, 10.0);
    }
    let clipped_painter = ui.painter().with_clip_rect(gold_text_rect);
    clipped_painter.text(
        Pos2::new(gold_text_rect.right() - 2.0 * frame.plane.scale, gold_text_rect.center().y),
        Align2::RIGHT_CENTER,
        &gold_str,
        glass::font(frame, font_pt),
        gold_col,
    );
    frame.record(
        "inventory.gold",
        PARENT,
        UiNodeKind::Text,
        layout::GOLD_TEXT,
        vec![glass::text_trace(&gold_str, "inventory.gold", font_pt, gold_col)],
        None,
    );
    if gold_hovered {
        let exact_line = xlqy_core::tr!("{} 钱", format_money_commas(money));
        let mut lines = vec![(exact_line, GOLD_BRIGHT)];
        if money >= 10_000 {
            lines.push((
                xlqy_core::tr!("（{} 钱）", format_money_zh(money)),
                MUTED_JADE,
            ));
        }
        hovered_card = Some(HoverCard {
            anchor: layout::GOLD_BOX,
            title: xlqy_core::tr!("携带金钱").to_string(),
            title_color: GOLD_BRIGHT,
            lines,
        });
    }

    // 4. Classic bottom-bar Vending & Lock buttons.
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
        "",
        "",
        &mut hovered_card,
    ) {
        frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
    }
    let lock_label = if world.item_locked {
        xlqy_core::tr!("已加锁")
    } else {
        xlqy_core::tr!("加锁")
    };
    if text_button(
        ui,
        frame,
        "inventory.lock",
        layout::LOCK,
        lock_label,
        9.4,
        false,
        world.item_locked,
        true,
        "",
        "",
        &mut hovered_card,
    ) {
        frame.events.push(UiEvent::InventoryLockToggle {
            locked: world.item_locked,
        });
    }

    // 5. Classic 10 paper-doll equipment slots (36×36, matching 1:1 with the bag grid).
    for (x, y, equip_slot) in layout::EQUIPMENT {
        let cell_src = (x, y, layout::EQUIP_SLOT_SIZE, layout::EQUIP_SLOT_SIZE);
        let item_val = view
            .equip
            .get(equip_slot.to_idx() as usize)
            .and_then(|cell| cell.item.as_ref());
        let slot_ref = SlotRef::Equip(equip_slot);
        let tip = native_slot(
            ui,
            frame,
            &format!("inventory.equip.{}", equip_slot.to_idx()),
            cell_src,
            item_val,
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
            true,
        );
        hovered_tooltip = tip.or(hovered_tooltip);
    }

    // 6. Seamless bottom extension (y=394..444): single-row 8-pill filter strip + compact toolbar.
    let ext_rect = frame.rect(
        layout::EXTENSION.0,
        layout::EXTENSION.1,
        layout::EXTENSION.2,
        layout::EXTENSION.3,
    );
    let ext_cr = CornerRadius {
        nw: 0,
        ne: 0,
        sw: (5.0 * s) as u8,
        se: (5.0 * s) as u8,
    };
    ui.painter().rect_filled(ext_rect, ext_cr, JADE_EXT_BG);
    ui.painter().rect_stroke(
        ext_rect,
        ext_cr,
        Stroke::new(1.0 * s, BRONZE_EDGE),
        StrokeKind::Inside,
    );

    // Row 1: 8-pill filter strip (全部 / 装备 / 材料 / 丹药 / 宝石 / 卷轴 / 宠骑 / 任务) — NO 外观!
    for (idx, cat) in V3ItemCategory::ALL_TABS.into_iter().enumerate() {
        let pill_src = layout::filter_pill(idx);
        if text_button(
            ui,
            frame,
            &format!("inventory.cat.{idx}"),
            pill_src,
            cat.short_label(),
            8.4,
            false,
            v3.item_category == cat,
            true,
            "",
            "",
            &mut hovered_card,
        ) {
            v3.item_category = cat;
            v3.item_bag_page = 0;
        }
    }

    // 7. Build unified, deterministically auto-sorted entry list (V3 equips + native bag + V3 stacks).
    let kw_lower = v3.item_keyword.trim().to_lowercase();
    let cat_filter = v3.item_category;
    let mut entries: Vec<UnifiedEntry<'_>> = Vec::new();

    // 7a. V3 Equipment entries (category == Equipment)
    if cat_filter == V3ItemCategory::All || cat_filter == V3ItemCategory::Equipment {
        let mut sorted_v3_eq: Vec<&UiEquipEntry> = v3_equips
            .iter()
            .filter(|e| {
                kw_lower.is_empty()
                    || e.name.to_lowercase().contains(&kw_lower)
                    || e.affixes
                        .iter()
                        .any(|a| a.label.to_lowercase().contains(&kw_lower))
            })
            .collect();
        sorted_v3_eq.sort_by(|a, b| {
            b.tier
                .cmp(&a.tier)
                .then_with(|| b.gold_count().cmp(&a.gold_count()))
                .then_with(|| b.affixes.len().cmp(&a.affixes.len()))
                .then_with(|| b.enchant_label.is_some().cmp(&a.enchant_label.is_some()))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.item_uid.cmp(&b.item_uid))
        });
        for eq in sorted_v3_eq {
            entries.push(UnifiedEntry::V3Equip(eq));
        }
    }

    // 7b. Native bag items (equipment, consumables, scrolls, materials, etc.)
    let mut native_rows: Vec<(usize, V3ItemCategory, xlqy_core::ItemView)> = world
        .bag
        .iter()
        .filter(|inst| {
            let carried_away = view
                .bag
                .iter()
                .find(|c| c.index == inst.i)
                .is_some_and(|c| c.item.is_none());
            if carried_away {
                return false;
            }
            let cat = bag_item_category(world, inst);
            (cat_filter == V3ItemCategory::All || cat == cat_filter)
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
    native_rows.sort_by(|(idx_a, cat_a, a), (idx_b, cat_b, b)| {
        category_sort_rank(*cat_a)
            .cmp(&category_sort_rank(*cat_b))
            .then_with(|| b.enchant.cmp(&a.enchant))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| idx_a.cmp(idx_b))
    });
    for (slot_idx, category, item_view) in native_rows {
        entries.push(UnifiedEntry::NativeBag {
            slot_idx,
            category,
            item_view,
        });
    }

    // 7c. V3 stack items (excluding synthetic native-bag mirrors uid >= 900_000 and starter pack)
    let mut stack_rows: Vec<&UiStackEntry> = v3_items
        .iter()
        .filter(|it| {
            it.name != STARTER_PACK_NAME
                && it.item_uid < 900_000
                && (cat_filter == V3ItemCategory::All || it.category == cat_filter)
                && (kw_lower.is_empty() || it.name.to_lowercase().contains(&kw_lower))
        })
        .collect();
    stack_rows.sort_by(|a, b| {
        category_sort_rank(a.category)
            .cmp(&category_sort_rank(b.category))
            .then_with(|| b.quantity.cmp(&a.quantity))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.item_uid.cmp(&b.item_uid))
    });
    for st in stack_rows {
        entries.push(UnifiedEntry::V3Stack(st));
    }

    // Re-sort all unified entries together by category rank so equipment sits
    // together, scrolls together, potions together, materials together, etc.
    entries.sort_by(|a, b| {
        let rank = |e: &UnifiedEntry<'_>| match e {
            UnifiedEntry::V3Equip(_) => (0u8, 0u8),
            UnifiedEntry::NativeBag { category, .. } => (category_sort_rank(*category), 1u8),
            UnifiedEntry::V3Stack(st) => (category_sort_rank(st.category), 2u8),
        };
        rank(a).cmp(&rank(b))
    });

    // 8. Unified 8×5 (40 slots/page) classic-scale grid.
    let total_pages = entries.len().div_ceil(GRID_SLOTS).max(1);
    v3.item_bag_page = v3.item_bag_page.min(total_pages.saturating_sub(1));
    let page_start = v3.item_bag_page * GRID_SLOTS;
    let first_free_native = (0..NATIVE_BAG_SLOTS)
        .find(|idx| !world.bag.iter().any(|inst| inst.i as usize == *idx))
        .unwrap_or(0);

    for local in 0..GRID_SLOTS {
        let global = page_start + local;
        let cell_src = layout::bag(local);
        match entries.get(global) {
            Some(UnifiedEntry::NativeBag {
                slot_idx,
                item_view,
                ..
            }) => {
                let slot_ref = SlotRef::Bag(*slot_idx as u32);
                let tip = native_slot(
                    ui,
                    frame,
                    &format!("inventory.bag.{slot_idx}"),
                    cell_src,
                    Some(item_view),
                    slot_ref,
                    world,
                    xlqy_core::slot_occupant(world, slot_ref),
                    view.shop_service.as_ref(),
                    false,
                );
                hovered_tooltip = tip.or(hovered_tooltip);
            }
            Some(UnifiedEntry::V3Equip(eq)) => {
                draw_v3_equip_cell(
                    ui,
                    frame,
                    world,
                    v3,
                    local,
                    cell_src,
                    eq,
                    carrying,
                    first_free_native,
                    &mut hovered_card,
                );
            }
            Some(UnifiedEntry::V3Stack(st)) => {
                draw_v3_stack_cell(
                    ui,
                    frame,
                    world,
                    v3,
                    local,
                    cell_src,
                    st,
                    carrying,
                    first_free_native,
                    &mut hovered_card,
                );
            }
            None => {
                // Clean empty slot on panel-inventory artwork; ALWAYS clickable
                // so unequipping worn gear or returning QuickItem bar items lands here!
                let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
                let empty_id = format!("inventory.bag.empty.{local}");
                let resp = frame.interact(ui, &empty_id, rect);
                if pointer_in(ui, &resp, rect) && carrying {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same((2.0 * s) as u8),
                        Stroke::new(1.1, GOLD_BRIGHT),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    let slot_ref = SlotRef::Bag(first_free_native as u32);
                    frame.events.push(UiEvent::SlotClicked {
                        slot: slot_ref,
                        occupant: xlqy_core::slot_occupant(world, slot_ref),
                    });
                }
                frame.record(
                    &empty_id,
                    PARENT,
                    UiNodeKind::Button,
                    cell_src,
                    Vec::new(),
                    Some("empty_bag_drop_target"),
                );
            }
        }
    }

    // 9. Bottom extension Row 2: Pager + Search + 修理 / 滤装 / 回收.
    let active_page = v3.item_bag_page;
    if text_button(
        ui,
        frame,
        "inventory.previous",
        layout::PREV,
        "<",
        9.0,
        false,
        false,
        active_page > 0,
        "",
        "",
        &mut hovered_card,
    ) {
        v3.item_bag_page = active_page.saturating_sub(1);
        frame
            .events
            .push(UiEvent::BagPage((v3.item_bag_page.min(4)) as u32));
    }
    let page_txt = format!("{}/{}", active_page + 1, total_pages);
    glass::text(
        ui,
        frame,
        layout::PAGE,
        (&page_txt, 8.8, GOLD_DIM),
        Align2::CENTER_CENTER,
    );
    if text_button(
        ui,
        frame,
        "inventory.next",
        layout::NEXT,
        ">",
        9.0,
        false,
        false,
        active_page + 1 < total_pages,
        "",
        "",
        &mut hovered_card,
    ) {
        v3.item_bag_page = (active_page + 1).min(total_pages.saturating_sub(1));
        frame
            .events
            .push(UiEvent::BagPage((v3.item_bag_page.min(4)) as u32));
    }

    let search_rect = frame.rect(
        layout::SEARCH.0,
        layout::SEARCH.1,
        layout::SEARCH.2,
        layout::SEARCH.3,
    );
    ui.painter()
        .rect_filled(search_rect, 3.0 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.0 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            Pos2::new(search_rect.left() + 4.0 * s, search_rect.top() + 1.0 * s),
            Pos2::new(search_rect.right() - 3.0 * s, search_rect.bottom() - 1.0 * s),
        )),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.item_keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text(xlqy_core::tr!("搜索")),
            );
        },
    );

    if text_button(
        ui,
        frame,
        "inventory.repair",
        layout::REPAIR,
        xlqy_core::tr!("修理"),
        8.8,
        false,
        false,
        true,
        xlqy_core::tr!("修理装备"),
        xlqy_core::tr!("花费金钱修理身上与背包破损装备"),
        &mut hovered_card,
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
        "inventory.equip.filter_toggle",
        layout::FILTER,
        xlqy_core::tr!("滤装"),
        8.8,
        false,
        v3.equip_filter_open,
        true,
        xlqy_core::tr!("滤装规则"),
        xlqy_core::tr!("设置装备保留与自动回收条件"),
        &mut hovered_card,
    ) {
        v3.equip_filter_open = !v3.equip_filter_open;
    }

    if text_button(
        ui,
        frame,
        "inventory.equip.recycle_all",
        layout::RECYCLE,
        xlqy_core::tr!("回收"),
        8.8,
        true,
        false,
        true,
        xlqy_core::tr!("一键回收"),
        xlqy_core::tr!("按滤装规则回收未保留装备"),
        &mut hovered_card,
    ) {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
    }

    // 10. Floating hover tooltip rendered last above all cells & buttons.
    if !item_menu_open && v3.v3_bag_menu.is_none() {
        if let Some((anchor, tooltip)) = hovered_tooltip {
            item_tooltip(ui, frame, anchor, &tooltip, "inventory", PARENT);
        } else if let Some(card) = hovered_card {
            icons::paint_hover_card(ui, frame, &card, PARENT);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_v3_equip_cell(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    v3: &mut V3HudState,
    local: usize,
    cell_src: SourceRect,
    eq: &UiEquipEntry,
    carrying: bool,
    first_free_native: usize,
    hover_out: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
    let slot_id = format!("inventory.equip.slot.{local}");
    let resp = frame.interact(ui, &slot_id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_equip(eq);
    let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(eq.item_uid);
    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);

    crate::screen_ui::slot_aura::paint_slot_aura_back(
        ui, rect, cr_px, s, aura_tier, aura_flags, aura_phase,
    );
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(
            if hovered { 1.3 } else { 0.9 },
            if hovered {
                GOLD_BRIGHT
            } else {
                tier_border_color(eq.tier)
            },
        ),
        StrokeKind::Inside,
    );

    let inner = rect.shrink(1.0 * s);
    let icon_asset = if let Some(sprite_id) = find_item_sprite_by_name(world, &eq.name) {
        egui::Image::from_uri(crate::asset_url(sprite_id))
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
        ui, rect, cr_px, s, aura_tier, aura_flags, aura_phase,
    );

    let (_, tier_fg, _) = tier_style(eq.tier);
    ui.painter().text(
        Pos2::new(rect.left() + 2.0 * s, rect.top() + 1.0 * s),
        Align2::LEFT_TOP,
        tier_short_crest(eq.tier),
        glass::font(frame, 7.6),
        tier_fg,
    );
    let gold_cnt = eq.gold_count();
    if gold_cnt > 0 {
        ui.painter().text(
            Pos2::new(rect.right() - 1.5 * s, rect.top() + 1.0 * s),
            Align2::RIGHT_TOP,
            format!("★{gold_cnt}"),
            glass::font(frame, 7.2),
            GOLD_BRIGHT,
        );
    }
    if eq.enchant_label.is_some() {
        ui.painter().text(
            Pos2::new(rect.right() - 1.5 * s, rect.bottom() - 1.0 * s),
            Align2::RIGHT_BOTTOM,
            xlqy_core::tr!("附"),
            glass::font(frame, 7.4),
            CYAN_ENCHANT,
        );
    }

    if resp.clicked() {
        if carrying {
            let slot_ref = SlotRef::Bag(first_free_native as u32);
            frame.events.push(UiEvent::SlotClicked {
                slot: slot_ref,
                occupant: xlqy_core::slot_occupant(world, slot_ref),
            });
        } else {
            v3.selected_equip_uid = Some(eq.item_uid);
        }
    }
    if resp.secondary_clicked() {
        let pos = resp
            .hover_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()))
            .unwrap_or(rect.center());
        let ax = ((pos.x - frame.plane.origin.x) / frame.plane.scale).clamp(6.0, 720.0);
        let ay = ((pos.y - frame.plane.origin.y) / frame.plane.scale).clamp(20.0, 440.0);
        v3.v3_bag_menu = Some(V3BagContextMenu {
            x: ax,
            y: ay,
            target: V3BagMenuTarget::V3Equip {
                item_uid: eq.item_uid,
                name: eq.name.clone(),
                tier: eq.tier,
            },
        });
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
            glass::text_trace(&eq.name, &slot_id, 7.6, tier_fg),
        ],
        Some("v3_equip_tile"),
    );
    if hovered {
        *hover_out = Some(build_v3_equip_hover_card(cell_src, eq));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_v3_stack_cell(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    v3: &mut V3HudState,
    local: usize,
    cell_src: SourceRect,
    it: &UiStackEntry,
    carrying: bool,
    first_free_native: usize,
    hover_out: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
    let slot_id = format!("inventory.v3_stack.{local}");
    let resp = frame.interact(ui, &slot_id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let cat_col = category_tag_color(it.category);
    let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_stack(it);
    let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(it.item_uid);
    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);

    crate::screen_ui::slot_aura::paint_slot_aura_back(
        ui, rect, cr_px, s, aura_tier, aura_flags, aura_phase,
    );
    if hovered {
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(1.2, GOLD_BRIGHT),
            StrokeKind::Inside,
        );
    }

    let inner = rect.shrink(1.0 * s);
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
            rect.center(),
            Align2::CENTER_CENTER,
            &short_nm,
            glass::font(frame, 8.2),
            cat_col,
        );
    }
    crate::screen_ui::slot_aura::paint_slot_aura_front(
        ui, rect, cr_px, s, aura_tier, aura_flags, aura_phase,
    );

    if it.quantity > 1 {
        let q_str = compact_qty(it.quantity);
        ui.painter().text(
            Pos2::new(rect.right() - 1.5 * s, rect.bottom() - 1.0 * s),
            Align2::RIGHT_BOTTOM,
            &q_str,
            glass::font(frame, 7.6),
            GOLD_BRIGHT,
        );
    }
    if it.pet_spring_remaining_secs > 0 {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 3.5 * s, rect.top() + 3.5 * s),
            2.2 * s,
            EMERALD_ACCENT,
        );
    }

    if resp.clicked() {
        if carrying {
            let slot_ref = SlotRef::Bag(first_free_native as u32);
            frame.events.push(UiEvent::SlotClicked {
                slot: slot_ref,
                occupant: xlqy_core::slot_occupant(world, slot_ref),
            });
        } else if it.name == xlqy_core::tr!("秘境卷轴") {
            v3.open_secret_realm();
        } else if it.name == xlqy_core::tr!("天兽令") {
            v3.open_gacha();
        } else if it.category == V3ItemCategory::PetsMounts {
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::SummonV3Pet(it.item_uid)));
        }
    } else if resp.secondary_clicked() {
        let pos = resp
            .hover_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()))
            .unwrap_or(rect.center());
        let ax = ((pos.x - frame.plane.origin.x) / frame.plane.scale).clamp(6.0, 720.0);
        let ay = ((pos.y - frame.plane.origin.y) / frame.plane.scale).clamp(20.0, 460.0);
        v3.v3_bag_menu = Some(V3BagContextMenu {
            x: ax,
            y: ay,
            target: V3BagMenuTarget::V3Stack {
                item_uid: it.item_uid,
                name: it.name.clone(),
                category: it.category,
            },
        });
    }

    frame.record(
        &slot_id,
        PARENT,
        UiNodeKind::Button,
        cell_src,
        vec![glass::text_trace(&it.name, &slot_id, 7.6, cat_col)],
        Some("v3_stack_tile"),
    );
    if hovered {
        *hover_out = Some(build_v3_stack_hover_card(cell_src, it));
    }
}

/// Right-click context menu for V3 equipment (`升品 / 附魔 / 摆摊 / 回收`) and
/// V3 stack items (`使用` or `出战` / `摆摊`).
pub fn draw_v3_bag_menu(
    context: &egui::Context,
    plane: SourcePlane,
    v3: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(menu) = v3.v3_bag_menu.clone() else {
        return;
    };
    enum Action {
        Upgrade(u64),
        Enchant(u64),
        StallEquip(u64),
        Recycle(u64),
        OpenSecretRealm,
        OpenGacha,
        SummonPet(u64),
        StallStack(String),
    }

    let mut rows: Vec<(&'static str, bool, Action)> = Vec::new();
    match &menu.target {
        V3BagMenuTarget::V3Equip { item_uid, tier, .. } => {
            rows.push((xlqy_core::tr!("升品"), *tier < 4, Action::Upgrade(*item_uid)));
            rows.push((xlqy_core::tr!("附魔"), true, Action::Enchant(*item_uid)));
            rows.push((xlqy_core::tr!("摆摊"), true, Action::StallEquip(*item_uid)));
            rows.push((xlqy_core::tr!("回收"), true, Action::Recycle(*item_uid)));
        }
        V3BagMenuTarget::V3Stack {
            item_uid,
            name,
            category,
        } => {
            if name == xlqy_core::tr!("秘境卷轴") {
                rows.push((xlqy_core::tr!("使用"), true, Action::OpenSecretRealm));
            } else if name == xlqy_core::tr!("天兽令") {
                rows.push((xlqy_core::tr!("使用"), true, Action::OpenGacha));
            } else if *category == V3ItemCategory::PetsMounts {
                rows.push((xlqy_core::tr!("出战"), true, Action::SummonPet(*item_uid)));
            }
            rows.push((xlqy_core::tr!("摆摊"), true, Action::StallStack(name.clone())));
        }
    }

    const WIDTH: f32 = 66.0;
    const ROW_X: f32 = 4.0;
    const ROW_Y: f32 = 4.0;
    const ROW_W: f32 = 58.0;
    const ROW_H: f32 = 22.0;
    let height = (rows.len().max(1) as f32 * ROW_H + 8.0).max(30.0);
    let source = (menu.x.clamp(4.0, 796.0 - WIDTH), menu.y.clamp(18.0, 592.0 - height), WIDTH, height);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let mut close_menu = false;
    let mut trigger_secret = false;
    let mut trigger_gacha = false;

    egui::Area::new("xlqy.screen.inventory.v3-bag-menu".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(context.viewport_rect().min)
        .show(context, |ui| {
            ui.set_min_size(context.viewport_rect().size());
            let s = frame.plane.scale;
            let rect = frame.rect(source.0, source.1, source.2, source.3);
            frame.interactive_rects.push(rect);
            fx::paint_drop_shadow(ui.painter(), rect, 4.0 * s, 4.0 * s);
            ui.painter().rect_filled(
                rect,
                4.0 * s,
                Color32::from_rgba_premultiplied(12, 22, 26, 244),
            );
            ui.painter().rect_stroke(
                rect,
                4.0 * s,
                Stroke::new(1.0 * s, BRONZE_EDGE),
                StrokeKind::Inside,
            );
            frame.record(
                "inventory.v3-menu",
                "ui.screen-tree",
                UiNodeKind::Panel,
                source,
                Vec::new(),
                Some("v3_bag_context_menu"),
            );
            for (idx, (label, enabled, action)) in rows.into_iter().enumerate() {
                let row_src = (
                    source.0 + ROW_X,
                    source.1 + ROW_Y + idx as f32 * ROW_H,
                    ROW_W,
                    ROW_H,
                );
                let phys = frame.rect(row_src.0, row_src.1, row_src.2, row_src.3);
                let id = format!("inventory.v3-menu.action.{idx}");
                let resp = frame.interact(ui, &id, phys);
                if enabled && resp.hovered() {
                    ui.painter().rect_filled(
                        phys,
                        CornerRadius::same((3.0 * s) as u8),
                        JADE_BTN_HOVER,
                    );
                }
                let color = if !enabled {
                    FAINT_JADE
                } else if resp.hovered() {
                    GOLD_BRIGHT
                } else {
                    IVORY_INK
                };
                ui.painter().text(
                    phys.center(),
                    Align2::CENTER_CENTER,
                    label,
                    glass::font(&frame, 9.8),
                    color,
                );
                frame.record(
                    &id,
                    "inventory.v3-menu",
                    UiNodeKind::Button,
                    row_src,
                    vec![glass::text_trace(label, &id, 9.8, color)],
                    Some(if enabled { "typed_ui_event" } else { "disabled" }),
                );
                if enabled && resp.clicked() {
                    match action {
                        Action::Upgrade(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::TierUpgrade(uid))),
                        Action::Enchant(uid) => frame.events.push(UiEvent::V3Action(
                            V3ActionRequest::TempEnchant24h {
                                item_uid: uid,
                                enchant_id: "breaker".into(),
                            },
                        )),
                        Action::StallEquip(uid) => {
                            frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
                            frame
                                .events
                                .push(UiEvent::V3Action(V3ActionRequest::ListEquipToStall(uid)));
                        }
                        Action::Recycle(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::RecycleSingleEquip(uid))),
                        Action::OpenSecretRealm => trigger_secret = true,
                        Action::OpenGacha => trigger_gacha = true,
                        Action::SummonPet(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::SummonV3Pet(uid))),
                        Action::StallStack(name) => {
                            frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
                            frame.events.push(UiEvent::V3Action(
                                V3ActionRequest::ListStackToStall {
                                    item_name: name,
                                    quantity: 0,
                                },
                            ));
                        }
                    }
                    close_menu = true;
                }
            }
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .latest_pos()
                        .is_some_and(|pos| !rect.contains(pos))
            });
            if clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close_menu = true;
            }
        });

    if close_menu {
        v3.v3_bag_menu = None;
    }
    if trigger_secret {
        v3.open_secret_realm();
    }
    if trigger_gacha {
        v3.open_gacha();
    }
}

#[allow(clippy::too_many_arguments)]
fn native_slot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    value: Option<&xlqy_core::ItemView>,
    slot: SlotRef,
    world: &xlqy_core::WorldSnapshot,
    occupant: Option<xlqy_core::ItemRef>,
    shop_service: Option<&xlqy_core::ShopServiceContext>,
    transparent_empty: bool,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &response, rect);

    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);
    let slot_aura = value.map(crate::screen_ui::slot_aura::classify_item_view);
    let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(
        id.bytes()
            .fold(0x811C_9DC5u64, |a, b| a.wrapping_mul(31) ^ u64::from(b)),
    );
    if !transparent_empty && value.is_some() {
        // Subtle backing only when an item sits in the cell; keeps panel-inventory artwork clean.
        if let Some((tier, flags)) = slot_aura {
            crate::screen_ui::slot_aura::paint_slot_aura_back(
                ui, rect, cr_px, s, tier, flags, aura_phase,
            );
        }
    } else if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_back(
            ui, rect, cr_px, s, tier, flags, aura_phase,
        );
    }
    if hovered {
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(1.2, GOLD_BRIGHT),
            StrokeKind::Inside,
        );
    }

    let inner = rect.shrink(0.5 * s);
    let painted_item = value.and_then(|value| item::paint(ui, frame.plane, inner, value));
    if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_front(
            ui, rect, cr_px, s, tier, flags, aura_phase,
        );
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

/// Classical dark-jade & burnished-bronze context menu for native bag / equip slots.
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
    ui.painter().rect_filled(
        rect,
        5.0 * s,
        Color32::from_rgba_premultiplied(12, 22, 26, 242),
    );
    ui.painter().rect_stroke(
        rect,
        5.0 * s,
        Stroke::new(1.1 * s, BRONZE_EDGE),
        StrokeKind::Inside,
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
            ui.painter().rect_filled(
                physical,
                CornerRadius::same((3.0 * s) as u8),
                JADE_BTN_HOVER,
            );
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
            tip_ui.painter().rect_filled(
                rect,
                4.0 * s,
                Color32::from_rgba_premultiplied(10, 18, 22, 246),
            );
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
