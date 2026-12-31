//! XLQY 3.0 墨玉描金 (Obsidian-Jade & Burnished-Gold) Player Stall UI
//! (`WindowId::VendingSeller` & `WindowId::VendingBuyer`).

use crate::screen_ui::guide_link;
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

mod foot;
mod slots;
use foot::draw_foot;
use slots::{draw_slots, paint_hint};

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

            draw_heading(ui, &mut frame, &parent, id, world, seller, buyer);
            let hovered = draw_slots(ui, &mut frame, &parent, world, seller, buyer);
            draw_foot(ui, &mut frame, &parent, seller, buyer);

            paint_hint(ui, &mut frame, &parent, hovered);
        });
}

/// The title, the state of the stall and what is on it in one line.
fn draw_heading(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: WindowId,
    world: &xlqy_core::WorldSnapshot,
    seller: Option<&xlqy_core::VendingSellerView>,
    buyer: Option<&xlqy_core::VendingBuyerView>,
) {
    let s = frame.plane.scale;
    let seal_c = frame.rect(WINDOW.0 + 22.0, WINDOW.1 + 19.0, 1.0, 1.0).min;
    ui.painter().circle_filled(seal_c, 10.5 * s, WELL_BG);
    ui.painter()
        .circle_stroke(seal_c, 10.5 * s, Stroke::new(1.1 * s, GOLD_BRIGHT));
    ui.painter().text(
        seal_c,
        Align2::CENTER_CENTER,
        xlqy_core::tr!("摊"),
        glass::font(frame, 9.6),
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
        frame,
        (WINDOW.0 + 38.0, WINDOW.1 + 8.0, 136.0, 22.0),
        (&title, 11.4, GOLD_BRIGHT),
        Align2::LEFT_CENTER,
    );
    let title_src = (WINDOW.0 + 38.0, WINDOW.1 + 8.0, 144.0, 22.0);
    let topic = xlqy_core::guide_links::GuideTopic::Trading;
    guide_link::after_title(ui, frame, parent, topic, title_src, (&title, 11.4));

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
        glass::font(frame, 8.2),
        badge_fg,
    );

    if paint_close_button(ui, frame, "vending.close", parent, CLOSE) {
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
            frame,
            (SUMMARY_BAR.0 + 7.0, SUMMARY_BAR.1, 175.0, SUMMARY_BAR.3),
            (&left_txt, 8.6, left_col),
            Align2::LEFT_CENTER,
        );
        glass::text(
            ui,
            frame,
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
            frame,
            (SUMMARY_BAR.0 + 7.0, SUMMARY_BAR.1, 130.0, SUMMARY_BAR.3),
            (&left_txt, 8.6, MUTED_JADE),
            Align2::LEFT_CENTER,
        );
        glass::text(
            ui,
            frame,
            (SUMMARY_BAR.0 + 138.0, SUMMARY_BAR.1, SUMMARY_BAR.2 - 145.0, SUMMARY_BAR.3),
            (&right_txt, 8.6, money_color(buyer_gold)),
            Align2::RIGHT_CENTER,
        );
    }
}

#[cfg(test)]
mod tests;
