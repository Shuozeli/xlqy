//! The lower part of the stall window.

use super::*;

/// The sign, the tax line and the buttons.
pub(super) fn draw_foot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    seller: Option<&xlqy_core::VendingSellerView>,
    buyer: Option<&xlqy_core::VendingBuyerView>,
) {
    let s = frame.plane.scale;
    let window = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
    let div_y = frame.rect(WINDOW.0, WINDOW.1 + 363.0, 1.0, 1.0).min.y;
    ui.painter().line_segment(
        [
            Pos2::new(window.left() + 12.0 * s, div_y),
            Pos2::new(window.right() - 12.0 * s, div_y),
        ],
        Stroke::new(0.85 * s, BRONZE_SOFT),
    );

    let advertisement = seller
        .map(|v| v.advertisement.as_str())
        .or_else(|| buyer.map(|v| v.advertisement.as_str()))
        .unwrap_or("");
    let ad_label_txt = xlqy_core::tr!("招牌");
    glass::text(ui, frame, AD_LABEL, (ad_label_txt, 9.2, GOLD_DIM), Align2::LEFT_CENTER);
    frame.record(
        "vending.advertisement-label",
        parent,
        UiNodeKind::Text,
        AD_LABEL,
        vec![glass::text_trace(ad_label_txt, "vending.advertisement-label", 9.2, GOLD_DIM)],
        None,
    );

    let ad_rect = frame.rect(AD.0, AD.1, AD.2, AD.3);
    let ad_resp = frame.interact(ui, "vending.advertisement", ad_rect);
    let ad_hovered = seller.is_some() && ad_resp.hovered();
    ui.painter().rect_filled(
        ad_rect,
        CornerRadius::same((4.0 * s) as u8),
        if ad_hovered { WELL_HOVER } else { WELL_BG },
    );
    ui.painter().rect_stroke(
        ad_rect,
        CornerRadius::same((4.0 * s) as u8),
        Stroke::new(0.9 * s, if ad_hovered { GOLD_BRIGHT } else { BRONZE_EDGE }),
        StrokeKind::Inside,
    );
    let (ad_shown, ad_col) = if advertisement.trim().is_empty() {
        (
            if seller.is_some() {
                xlqy_core::tr!("点击设置摊位招牌...")
            } else {
                xlqy_core::tr!("暂无摊位招牌")
            },
            FAINT_JADE,
        )
    } else {
        (advertisement, IVORY_INK)
    };
    glass::text(
        ui,
        frame,
        (AD.0 + 7.0, AD.1, AD.2 - 14.0, AD.3),
        (ad_shown, 9.2, ad_col),
        Align2::LEFT_CENTER,
    );
    frame.record(
        "vending.advertisement",
        parent,
        UiNodeKind::Button,
        AD,
        vec![glass::text_trace(ad_shown, "vending.advertisement", 9.2, ad_col)],
        Some("typed_ui_event"),
    );
    if seller.is_some() && ad_resp.clicked() {
        frame
            .events
            .push(UiEvent::VendingAdvertisementInputRequested);
    }

    let tax_rect = frame.rect(TAX_BAR.0, TAX_BAR.1, TAX_BAR.2, TAX_BAR.3);
    ui.painter().rect_filled(
        tax_rect,
        CornerRadius::same((4.0 * s) as u8),
        Color32::from_rgba_unmultiplied(40, 34, 20, 175),
    );
    ui.painter().rect_stroke(
        tax_rect,
        CornerRadius::same((4.0 * s) as u8),
        Stroke::new(0.75 * s, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    let tax_hint = if seller.is_some() {
        xlqy_core::tr!("免税交易 · 附魔余时自动保留")
    } else {
        xlqy_core::tr!("免税直购 · 悬停查看详情")
    };
    glass::text(ui, frame, TAX_BAR, (tax_hint, 8.1, GOLD_DIM), Align2::CENTER_CENTER);

    let (msg_rect, msg_label) = if seller.is_some() {
        (SELLER_MESSAGE, xlqy_core::tr!("留言"))
    } else {
        (BUYER_MESSAGE, xlqy_core::tr!("给摊主留言"))
    };
    if paint_styled_button(
        ui,
        frame,
        "vending.message",
        parent,
        msg_rect,
        msg_label,
        ButtonVariant::SecondaryJade,
    ) {
        let seller_id = seller
            .map(|view| view.seller_id.clone())
            .or_else(|| buyer.map(|view| view.seller_id.clone()))
            .unwrap_or_default();
        frame
            .events
            .push(UiEvent::VendingMessagesRequested { seller_id });
    }
    if let Some(view) = seller {
        let (toggle_lbl, variant) = if view.on_sale {
            (xlqy_core::tr!("收摊"), ButtonVariant::DangerCrimson)
        } else {
            (xlqy_core::tr!("摆摊"), ButtonVariant::PrimaryGold)
        };
        if paint_styled_button(
            ui,
            frame,
            "vending.toggle",
            parent,
            TOGGLE,
            toggle_lbl,
            variant,
        ) {
            frame.events.push(UiEvent::VendingToggleRequested {
                on_sale: view.on_sale,
            });
        }
    }
}
