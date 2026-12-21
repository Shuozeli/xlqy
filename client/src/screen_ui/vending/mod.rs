//! XLQY 3.0 墨玉描金 (Obsidian-Jade & Burnished-Gold) Player Stall UI
//! (`WindowId::VendingSeller` & `WindowId::VendingBuyer`).

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::{ItemView, SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::{
    assets::ScreenAssets,
    frame::ScreenFrame,
    glass,
    inventory,
    root::SourcePlane,
    v3_panels::{money_color, money_label_text},
};

mod chrome;
mod messages;
use chrome::{
    compact_slot_price, paint_close_button, paint_obsidian_panel, paint_styled_button,
    ButtonVariant, BRONZE_EDGE, BRONZE_SOFT, CRIMSON_ACCENT, EMERALD_ACCENT, FAINT_JADE,
    GOLD_BRIGHT, GOLD_DIM, IVORY_INK, MUTED_JADE, WELL_BG, WELL_HOVER,
};
pub use messages::draw as draw_messages;

pub const WINDOW: (f32, f32, f32, f32) = (8.0, 22.0, 310.0, 496.0);
const CLOSE: (f32, f32, f32, f32) = (WINDOW.0 + WINDOW.2 - 28.0, WINDOW.1 + 9.0, 20.0, 20.0);
const SUMMARY_BAR: (f32, f32, f32, f32) = (WINDOW.0 + 10.0, WINDOW.1 + 43.0, WINDOW.2 - 20.0, 21.0);
const AD_LABEL: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 372.0, 34.0, 24.0);
const AD: (f32, f32, f32, f32) = (WINDOW.0 + 48.0, WINDOW.1 + 372.0, WINDOW.2 - 60.0, 24.0);
const TAX_BAR: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 404.0, WINDOW.2 - 24.0, 22.0);
const SELLER_MESSAGE: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 438.0, 118.0, 30.0);
const TOGGLE: (f32, f32, f32, f32) = (WINDOW.0 + 138.0, WINDOW.1 + 438.0, 160.0, 30.0);
const BUYER_MESSAGE: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 438.0, WINDOW.2 - 24.0, 30.0);

fn slot(index: usize) -> (f32, f32, f32, f32) {
    (
        WINDOW.0 + 12.0 + (index % 8) as f32 * 36.0,
        WINDOW.1 + 70.0 + (index / 8) as f32 * 36.0,
        34.0,
        34.0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_seller(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::VendingSellerView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw(
        context,
        plane,
        assets,
        world,
        Some(view),
        None,
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_buyer(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::VendingBuyerView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw(
        context,
        plane,
        assets,
        world,
        None,
        Some(view),
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    _assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    seller: Option<&xlqy_core::VendingSellerView>,
    buyer: Option<&xlqy_core::VendingBuyerView>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let plane = plane.place_window(WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let id = if seller.is_some() {
        WindowId::VendingSeller
    } else {
        WindowId::VendingBuyer
    };
    let parent = format!("window.{id:?}");
    egui::Area::new(format!("xlqy.screen.vending.{id:?}").into())
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).min)
        .show(context, |ui| {
            ui.set_min_size(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).size());
            let s = frame.plane.scale;
            let window = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
            frame.claim_surface(ui, &parent, window);
            frame.record(
                parent.clone(),
                "ui.screen-tree",
                UiNodeKind::Window,
                WINDOW,
                Vec::new(),
                Some("screen_input_capture"),
            );

            paint_obsidian_panel(ui, &frame, WINDOW);

            let seal_c = frame.rect(WINDOW.0 + 22.0, WINDOW.1 + 19.0, 1.0, 1.0).min;
            ui.painter().circle_filled(seal_c, 10.5 * s, WELL_BG);
            ui.painter()
                .circle_stroke(seal_c, 10.5 * s, Stroke::new(1.1 * s, GOLD_BRIGHT));
            ui.painter().text(
                seal_c,
                Align2::CENTER_CENTER,
                xlqy_core::tr!("摊"),
                glass::font(&frame, 9.6),
                GOLD_BRIGHT,
            );

            let title = if seller.is_some() {
                xlqy_core::tr!("我的摊位").to_string()
            } else if let Some(b) = buyer.filter(|b| !b.seller_name.is_empty()) {
                xlqy_core::tr!("{} 的摊位", b.seller_name)
            } else {
                xlqy_core::tr!("玩家摊位").to_string()
            };
            glass::text(
                ui,
                &frame,
                (WINDOW.0 + 38.0, WINDOW.1 + 8.0, 136.0, 22.0),
                (&title, 11.4, GOLD_BRIGHT),
                Align2::LEFT_CENTER,
            );

            let (badge_txt, badge_bg, badge_fg) = if let Some(sv) = seller {
                if sv.on_sale {
                    (
                        xlqy_core::tr!("摆摊中 · 0%税"),
                        Color32::from_rgba_unmultiplied(28, 76, 56, 220),
                        EMERALD_ACCENT,
                    )
                } else {
                    (
                        xlqy_core::tr!("筹备中 · 0%税"),
                        Color32::from_rgba_unmultiplied(44, 52, 58, 210),
                        GOLD_DIM,
                    )
                }
            } else {
                (
                    xlqy_core::tr!("0%交易税"),
                    Color32::from_rgba_unmultiplied(64, 50, 24, 215),
                    GOLD_BRIGHT,
                )
            };
            let pill_rect = frame.rect(WINDOW.0 + 184.0, WINDOW.1 + 10.0, 90.0, 18.0);
            let pill_cr = CornerRadius::same((9.0 * s) as u8);
            ui.painter().rect_filled(pill_rect, pill_cr, badge_bg);
            ui.painter().rect_stroke(
                pill_rect,
                pill_cr,
                Stroke::new(0.8 * s, badge_fg.linear_multiply(0.75)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                badge_txt,
                glass::font(&frame, 8.2),
                badge_fg,
            );

            if paint_close_button(ui, &mut frame, "vending.close", &parent, CLOSE) {
                frame.events.push(UiEvent::CloseWindow(id));
            }

            let sum_rect = frame.rect(SUMMARY_BAR.0, SUMMARY_BAR.1, SUMMARY_BAR.2, SUMMARY_BAR.3);
            ui.painter()
                .rect_filled(sum_rect, CornerRadius::same((3.5 * s) as u8), WELL_BG);
            ui.painter().rect_stroke(
                sum_rect,
                CornerRadius::same((3.5 * s) as u8),
                Stroke::new(0.75 * s, BRONZE_SOFT),
                StrokeKind::Inside,
            );
            if seller.is_some() {
                let count = world.sale.len();
                let total_val: u64 = world
                    .sale
                    .iter()
                    .map(|it| (it.sale_price.max(0) as u64).saturating_mul(it.qty.max(1) as u64))
                    .fold(0u64, |acc, v| acc.saturating_add(v));
                let left_txt = if count == 0 {
                    xlqy_core::tr!("已上架 0 件").to_string()
                } else {
                    xlqy_core::tr!("已上架 {} 件 · {}", count, money_label_text(total_val))
                };
                let left_col = if total_val > 0 { money_color(total_val) } else { MUTED_JADE };
                glass::text(
                    ui,
                    &frame,
                    (SUMMARY_BAR.0 + 7.0, SUMMARY_BAR.1, 175.0, SUMMARY_BAR.3),
                    (&left_txt, 8.6, left_col),
                    Align2::LEFT_CENTER,
                );
                glass::text(
                    ui,
                    &frame,
                    (SUMMARY_BAR.0 + 182.0, SUMMARY_BAR.1, SUMMARY_BAR.2 - 189.0, SUMMARY_BAR.3),
                    (xlqy_core::tr!("左键放取 · 右键标价"), 8.0, FAINT_JADE),
                    Align2::RIGHT_CENTER,
                );
            } else {
                let listings = world.vending.as_ref().map_or(0, |v| v.listings.len());
                let buyer_gold = world.char.gold.max(0) as u64;
                let left_txt = xlqy_core::tr!("在售 {} 件 · 点击购买", listings);
                let right_txt = xlqy_core::tr!("余额 {}", money_label_text(buyer_gold));
                glass::text(
                    ui,
                    &frame,
                    (SUMMARY_BAR.0 + 7.0, SUMMARY_BAR.1, 130.0, SUMMARY_BAR.3),
                    (&left_txt, 8.6, MUTED_JADE),
                    Align2::LEFT_CENTER,
                );
                glass::text(
                    ui,
                    &frame,
                    (SUMMARY_BAR.0 + 138.0, SUMMARY_BAR.1, SUMMARY_BAR.2 - 145.0, SUMMARY_BAR.3),
                    (&right_txt, 8.6, money_color(buyer_gold)),
                    Align2::RIGHT_CENTER,
                );
            }

            let mut hovered = None;
            let cell_cr = CornerRadius::same((3.5 * s) as u8);
            for index in 0..64 {
                let source = slot(index);
                let rect = frame.rect(source.0, source.1, source.2, source.3);
                let response = frame.interact(ui, &format!("vending.slot.{index}"), rect);
                let (instance, item, price) = if seller.is_some() {
                    let instance = world.sale.iter().find(|item| item.i == index as i64);
                    (
                        instance,
                        instance.map(|item| ItemView::from_instance(item, &world.item_defs)),
                        instance.map_or(0, |item| item.sale_price.max(0) as u64),
                    )
                } else {
                    let listing = world.vending.as_ref().and_then(|v| {
                        v.listings
                            .iter()
                            .find(|listing| usize::from(listing.slot) == index)
                    });
                    (
                        listing.map(|listing| &listing.item),
                        listing.map(|listing| {
                            ItemView::from_instance(&listing.item, &world.item_defs)
                        }),
                        listing.map_or(0, |listing| listing.unit_price),
                    )
                };

                let is_hovered = response.hovered();
                let occupied = item.is_some();
                let stall_aura = item.as_ref().map(crate::screen_ui::slot_aura::classify_item_view);
                let aura_phase = crate::screen_ui::slot_aura::phase_from_seed(index as u64 + 101);
                let cell_cr_px = 3.5 * s;
                ui.painter().rect_filled(
                    rect,
                    cell_cr,
                    if is_hovered { WELL_HOVER } else { WELL_BG },
                );
                if let Some((tier, flags)) = stall_aura {
                    crate::screen_ui::slot_aura::paint_slot_aura_back(
                        ui, rect, cell_cr_px, s, tier, flags, aura_phase,
                    );
                }
                ui.painter().rect_stroke(
                    rect,
                    cell_cr,
                    Stroke::new(
                        if is_hovered { 1.15 * s } else { 0.75 * s },
                        if is_hovered {
                            GOLD_BRIGHT
                        } else if occupied {
                            BRONZE_EDGE
                        } else {
                            BRONZE_SOFT
                        },
                    ),
                    StrokeKind::Inside,
                );

                if let Some(item) = item.as_ref() {
                    // Paint icon & stack count cleanly in the upper 23px zone above the 10.5px price bar
                    // so quantity badges never collide with Chinese 亿/万/千 price tags.
                    inventory::paint_item(
                        ui,
                        frame.plane,
                        frame.rect(source.0 + 4.0, source.1 + 1.0, 26.0, 22.0),
                        item,
                    );
                    let tag_h = 10.5 * s;
                    let tag_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 1.0 * s, rect.bottom() - tag_h),
                        Pos2::new(rect.right() - 1.0 * s, rect.bottom() - 0.5 * s),
                    );
                    ui.painter().rect_filled(
                        tag_rect,
                        CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: (3.0 * s) as u8,
                            se: (3.0 * s) as u8,
                        },
                        Color32::from_black_alpha(185),
                    );
                    let (tag_txt, tag_col) = if price > 0 {
                        (compact_slot_price(price), money_color(price))
                    } else {
                        (xlqy_core::tr!("未标价").to_string(), CRIMSON_ACCENT)
                    };
                    ui.painter().text(
                        tag_rect.center(),
                        Align2::CENTER_CENTER,
                        &tag_txt,
                        glass::font(&frame, 7.2),
                        tag_col,
                    );
                    if let Some((tier, flags)) = stall_aura {
                        crate::screen_ui::slot_aura::paint_slot_aura_front(
                            ui, rect, cell_cr_px, s, tier, flags, aura_phase,
                        );
                    }
                }

                if is_hovered {
                    if let Some(instance) = instance {
                        hovered =
                            xlqy_core::item_instance_tooltip(world, instance).map(|mut tip| {
                                tip.sale_price = price as i64;
                                (source, tip)
                            });
                    }
                }
                if response.clicked() {
                    if seller.is_some() {
                        frame.events.push(UiEvent::SlotClicked {
                            slot: SlotRef::Sale(index as u32),
                            occupant: xlqy_core::slot_occupant(world, SlotRef::Sale(index as u32)),
                        });
                    } else if let (Some(view), Some(instance)) = (buyer, instance) {
                        frame.events.push(UiEvent::VendingBuyRequested {
                            seller_id: view.seller_id.clone(),
                            slot: index as u8,
                            available: instance.qty.max(1) as u16,
                            expected_unit_price: price,
                        });
                    }
                }
                if response.secondary_clicked() && seller.is_some() && instance.is_some() {
                    frame
                        .events
                        .push(UiEvent::VendingPriceInputRequested { slot: index as u8 });
                }
                frame.record(
                    format!("vending.slot.{index}"),
                    &parent,
                    UiNodeKind::Button,
                    source,
                    Vec::new(),
                    Some("typed_ui_event"),
                );
            }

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
            glass::text(ui, &frame, AD_LABEL, (ad_label_txt, 9.2, GOLD_DIM), Align2::LEFT_CENTER);
            frame.record(
                "vending.advertisement-label",
                &parent,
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
                &frame,
                (AD.0 + 7.0, AD.1, AD.2 - 14.0, AD.3),
                (ad_shown, 9.2, ad_col),
                Align2::LEFT_CENTER,
            );
            frame.record(
                "vending.advertisement",
                &parent,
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
            glass::text(ui, &frame, TAX_BAR, (tax_hint, 8.1, GOLD_DIM), Align2::CENTER_CENTER);

            let (msg_rect, msg_label) = if seller.is_some() {
                (SELLER_MESSAGE, xlqy_core::tr!("留言"))
            } else {
                (BUYER_MESSAGE, xlqy_core::tr!("给摊主留言"))
            };
            if paint_styled_button(
                ui,
                &mut frame,
                "vending.message",
                &parent,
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
                    &mut frame,
                    "vending.toggle",
                    &parent,
                    TOGGLE,
                    toggle_lbl,
                    variant,
                ) {
                    frame.events.push(UiEvent::VendingToggleRequested {
                        on_sale: view.on_sale,
                    });
                }
            }

            if let Some((anchor, tooltip)) = hovered {
                inventory::paint_item_tooltip(ui, &mut frame, anchor, &tooltip, "vending", &parent);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_slot_price_formats_chinese_units_cleanly() {
        assert_eq!(compact_slot_price(150_000_000), "1.5亿");
        assert_eq!(compact_slot_price(200_000_000), "2亿");
        assert_eq!(compact_slot_price(500_000), "50万");
        assert_eq!(compact_slot_price(15_000), "1.5万");
        assert_eq!(compact_slot_price(8_000), "8千");
        assert_eq!(compact_slot_price(500), "500");
    }

    #[test]
    fn seller_and_buyer_vending_windows_align_beside_inventory_with_zero_overlap() {
        assert!(
            WINDOW.0 + WINDOW.2 < crate::screen_ui::inventory::layout::WINDOW.0,
            "vending right edge {} must clear inventory left {}",
            WINDOW.0 + WINDOW.2,
            crate::screen_ui::inventory::layout::WINDOW.0
        );
        assert!(
            crate::screen_ui::inventory::layout::WINDOW.0 - (WINDOW.0 + WINDOW.2) >= 150.0,
            "center character viewport must stay clear between vending and inventory"
        );

        let ctx = egui::Context::default();
        let plane = SourcePlane::from_viewport(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        ));
        let assets = ScreenAssets::default();
        let mut world = xlqy_core::WorldSnapshot::default();
        world.sale.push(xlqy_core::ItemInstance {
            i: 0,
            definition_id: "sword-1".into(),
            name: "金鳞刀".into(),
            qty: 1,
            sale_price: 150_000_000,
            ..Default::default()
        });
        let seller = xlqy_core::VendingSellerView {
            seller_id: "p1".into(),
            advertisement: "零税极品店".into(),
            on_sale: true,
        };
        let mut interactive = Vec::new();
        let mut events = Vec::new();
        let mut trace = UiRenderTree::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |_ui| {
            draw_seller(
                &ctx,
                plane,
                &assets,
                &world,
                &seller,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        });
        for id in [
            "window.VendingSeller",
            "vending.close",
            "vending.slot.0",
            "vending.slot.63",
            "vending.advertisement",
            "vending.message",
            "vending.toggle",
        ] {
            assert!(trace.nodes.iter().any(|n| n.id == id), "missing {id}");
        }
        let btns: Vec<_> = trace
            .nodes
            .iter()
            .filter(|n| n.kind == UiNodeKind::Button && n.rect.is_some())
            .collect();
        for i in 0..btns.len() {
            for j in (i + 1)..btns.len() {
                let a = btns[i].rect.unwrap();
                let b = btns[j].rect.unwrap();
                let overlap = a.x < b.x + b.width
                    && a.x + a.width > b.x
                    && a.y < b.y + b.height
                    && a.y + a.height > b.y;
                assert!(
                    !overlap,
                    "vending buttons {} and {} overlap: {:?} vs {:?}",
                    btns[i].id,
                    btns[j].id,
                    a,
                    b
                );
            }
        }
    }
}
