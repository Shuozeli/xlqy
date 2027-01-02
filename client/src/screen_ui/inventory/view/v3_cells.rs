//! The 3.0 equipment and stack cells of the bag grid, with their hover cards.

use super::*;
use crate::runtime_config::asset_urls::asset_url;

mod hover;
pub(crate) use hover::{build_v3_equip_hover_card, build_v3_stack_hover_card};

pub(super) fn tier_short_crest(tier: u8) -> &'static str {
    match tier {
        0 => xlqy_core::tr!("凡"),
        1 => xlqy_core::tr!("法"),
        2 => xlqy_core::tr!("宝"),
        3 => xlqy_core::tr!("仙"),
        _ => xlqy_core::tr!("神"),
    }
}

pub(super) fn tier_border_color(tier: u8) -> Color32 {
    match tier {
        0 => Color32::from_rgb(138, 150, 154),
        1 => Color32::from_rgb(86, 198, 134),
        2 => Color32::from_rgb(86, 164, 240),
        3 => Color32::from_rgb(196, 118, 244),
        _ => Color32::from_rgb(246, 194, 82),
    }
}

pub(super) fn category_tag_color(cat: V3ItemCategory) -> Color32 {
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

pub(super) fn compact_qty(qty: u64) -> String {
    if qty >= 10_000 {
        format!("{}w", qty / 10_000)
    } else if qty >= 1_000 {
        format!("{:.1}k", qty as f64 / 1000.0)
    } else {
        qty.to_string()
    }
}

pub(super) fn clean_enchant_label(raw: &str) -> &str {
    raw.trim_start_matches("24h ")
        .trim_start_matches("24h")
        .trim()
}

pub(super) fn short_item_badge(name: &str) -> String {
    name.chars().take(2).collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_v3_equip_cell(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    v3: &mut V3HudState,
    local: usize,
    cell_src: SourceRect,
    eq: &UiEquipEntry,
    carrying: bool,
    first_free_native: Option<usize>,
    hover_out: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
    let slot_id = format!("inventory.equip.slot.{local}");
    let resp = frame.interact(ui, &slot_id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_equip(eq);
    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);

    crate::screen_ui::slot_aura::paint_slot_aura_back(
        ui, rect, cr_px, s, aura_tier, aura_flags,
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
        egui::Image::from_uri(asset_url(sprite_id))
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(inner.size())
            .paint_at(ui, inner);
        sprite_id.to_owned()
    } else {
        let ic = InvIcon::for_v3_place(eq.slot_kind);
        icons::paint(ui, inner, ic, Color32::WHITE);
        ic.uri().to_owned()
    };
    crate::screen_ui::slot_aura::paint_slot_aura_front(
        ui, rect, cr_px, s, aura_tier, aura_flags,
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
            grid::click_ordinary_place(frame, world, carrying, first_free_native);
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
        frame.events.push(UiEvent::CloseItemMenu);
        v3.v3_bag_menu = Some(V3BagContextMenu {
            x: ax,
            y: ay,
            target: V3BagMenuTarget::V3Equip {
                item_uid: eq.item_uid,
                name: eq.name.clone(),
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
            glass::text_trace(&xlqy_core::i18n::display_name(&eq.name), &slot_id, 7.6, tier_fg),
        ],
        Some("v3_equip_tile"),
    );
    if hovered {
        *hover_out = Some(build_v3_equip_hover_card(cell_src, world, eq));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_v3_stack_cell(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    v3: &mut V3HudState,
    local: usize,
    cell_src: SourceRect,
    it: &UiStackEntry,
    carrying: bool,
    first_free_native: Option<usize>,
    hover_out: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
    let slot_id = format!("inventory.v3_stack.{local}");
    let resp = frame.interact(ui, &slot_id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let cat_col = category_tag_color(it.category);
    let (aura_tier, aura_flags) = crate::screen_ui::slot_aura::classify_v3_stack(it);
    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);

    crate::screen_ui::slot_aura::paint_slot_aura_back(
        ui, rect, cr_px, s, aura_tier, aura_flags,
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
        sp.paint(ui, inner);
    } else if let Some(sprite_id) = find_item_sprite_by_name(world, &it.name) {
        egui::Image::from_uri(asset_url(sprite_id))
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
        ui, rect, cr_px, s, aura_tier, aura_flags,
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

    if resp.clicked() {
        if carrying {
            grid::click_ordinary_place(frame, world, carrying, first_free_native);
        } else if it.name == "秘境卷轴" {
            v3.open_secret_realm();
        } else if it.name == "天兽令" {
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
        frame.events.push(UiEvent::CloseItemMenu);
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
        vec![glass::text_trace(&xlqy_core::i18n::display_name(&it.name), &slot_id, 7.6, cat_col)],
        Some("v3_stack_tile"),
    );
    if hovered {
        *hover_out = Some(build_v3_stack_hover_card(cell_src, it));
    }
}
