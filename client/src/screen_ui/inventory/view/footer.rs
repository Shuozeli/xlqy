//! The money box and the stall and lock buttons under the bag.

use super::*;

/// Report both totals independently of the mixed grid's page and filters.
pub(super) fn draw_places(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    used: usize,
    vault_equips: Option<usize>,
) {
    let color = if used >= NATIVE_BAG_SLOTS { FULL_BAG } else { MUTED_JADE };
    let number = format!("{used}/{NATIVE_BAG_SLOTS}");
    let vault = match vault_equips {
        Some(count) => xlqy_core::tr!("百宝囊不占普通背包格 · 装备 {} 件", count),
        None => xlqy_core::tr!("正在同步百宝囊").to_owned(),
    };
    let lines = [
        ("inventory.places.name", layout::PLACES_NAME, xlqy_core::tr!("普通背包"), color),
        ("inventory.places", layout::PLACES, number.as_str(), color),
        ("inventory.vault", layout::VAULT, vault.as_str(), GOLD_DIM),
    ];
    for (id, place, value, tone) in lines {
        glass::text(ui, frame, place, (value, 9.0, tone), Align2::CENTER_CENTER);
        let paint = vec![glass::text_trace(value, id, 9.0, tone)];
        frame.record(id, PARENT, UiNodeKind::Text, place, paint, None);
    }
}

pub(super) fn draw_footer(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    money: u64,
    hovered_card: &mut Option<HoverCard>,
) {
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
        *hovered_card = Some(HoverCard {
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
        hovered_card,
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
        hovered_card,
    ) {
        frame.events.push(UiEvent::InventoryLockToggle {
            locked: world.item_locked,
        });
    }
}
