//! Sub-tabs 2 (`坐骑幻化`), 3 (`宠物幻化`), and 4 (`典藏限定`) for 「外观衣橱」.

use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::i18n::display_name;
use xlqy_core::v3_ui::{
    aura_tint_rgb_u8, format_money_zh, mounts_for_profession, wardrobe_pets, V3ActionRequest,
    WardrobeUiState,
};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use super::{draw_option_tile, PARENT, WINDOW};

pub(super) fn draw_mount_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    wardrobe: &WardrobeUiState,
    gold: u64,
) {
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;
    let fee = format_money_zh(wardrobe.mount_price);
    let hdr = xlqy_core::tr!("本职业坐骑幻化（{} 钱/次 · 100%保留真实速度与阶数）", fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &hdr, 9.5, theme::GOLD_TITLE);
    y += 20.0;

    let mut items: Vec<(u8, String)> = vec![(0, xlqy_core::tr!("恢复跟随坐骑").to_owned())];
    for (id, name) in mounts_for_profession(&world.char.prof) {
        items.push((id, format!("{id}. {}", display_name(name))));
    }
    for (idx, (id, label)) in items.into_iter().enumerate() {
        let col = (idx % 2) as f32;
        let row = (idx / 2) as f32;
        let src = (rx + col * 202.0, y + row * 42.0, 196.0, 36.0);
        let active = wardrobe.mount_override == id;
        let sub = if active {
            xlqy_core::tr!("当前使用中").to_owned()
        } else if id == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{} 钱 / 次", fee)
        };
        let can_pay = id == 0 || active || gold >= wardrobe.mount_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.mount.{id}"),
            src,
            &label,
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "mount:{id}"
            ))));
        }
    }
}

pub(super) fn draw_pet_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &mut V3HudState,
    wardrobe: &WardrobeUiState,
    gold: u64,
) {
    let rx = WINDOW.0 + 236.0;
    let y0 = WINDOW.1 + 84.0;
    let std_fee = format_money_zh(wardrobe.pet_standard_price);
    let myth_fee = format_money_zh(wardrobe.pet_mythic_price);
    let hdr = xlqy_core::tr!(
        "宠物幻化：普通 {} 钱 / 神兽 {} 钱（保留16★属性与神兽被动）",
        std_fee,
        myth_fee
    );
    glass::label(ui, frame, (rx, y0, 400.0, 14.0), &hdr, 8.8, theme::GOLD_TITLE);

    // Filter row + Free reset button
    let filters: [(u8, &str, &str); 4] = [
        (0, "v3.wardrobe.pet.f0", xlqy_core::tr!("全部138")),
        (2, "v3.wardrobe.pet.f2", xlqy_core::tr!("神兽14")),
        (1, "v3.wardrobe.pet.f1", xlqy_core::tr!("珍稀30")),
        (3, "v3.wardrobe.pet.f3", xlqy_core::tr!("野生94")),
    ];
    let fy = y0 + 18.0;
    for (i, (fid, nid, label)) in filters.into_iter().enumerate() {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            nid,
            (rx + (i as f32) * 74.0, fy, 70.0, 20.0),
            label,
            state.wardrobe_pet_filter == fid,
            true,
        ) {
            state.wardrobe_pet_filter = fid;
            state.wardrobe_pet_page = 0;
        }
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.pet.reset",
        (rx + 304.0, fy, 96.0, 20.0),
        xlqy_core::tr!("恢复原貌(免费)"),
        wardrobe.pet_skin_override.is_empty(),
        true,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(
            "pet:".into(),
        )));
    }

    let filtered: Vec<_> = wardrobe_pets()
        .iter()
        .filter(|p| match state.wardrobe_pet_filter {
            2 => p.tier == 2,
            1 => p.tier == 1,
            3 => p.tier == 0,
            _ => true,
        })
        .collect();
    const PER_PAGE: usize = 16;
    let total_pages = filtered.len().div_ceil(PER_PAGE).max(1);
    if state.wardrobe_pet_page >= total_pages {
        state.wardrobe_pet_page = total_pages - 1;
    }
    let start = state.wardrobe_pet_page * PER_PAGE;
    let slice = &filtered[start..(start + PER_PAGE).min(filtered.len())];

    let gy = fy + 26.0;
    for (idx, pet) in slice.iter().enumerate() {
        let col = (idx % 2) as f32;
        let row = (idx / 2) as f32;
        let src = (rx + col * 202.0, gy + row * 34.0, 196.0, 30.0);
        let active = wardrobe.pet_skin_override == pet.name;
        let is_mythic = pet.tier == 2;
        let price = if is_mythic {
            wardrobe.pet_mythic_price
        } else {
            wardrobe.pet_standard_price
        };
        let title = if is_mythic {
            format!("★ {}", display_name(pet.name))
        } else if pet.tier == 1 {
            format!("◆ {}", display_name(pet.name))
        } else {
            display_name(pet.name).to_owned()
        };
        let sub = if active {
            xlqy_core::tr!("当前幻化中").to_owned()
        } else if is_mythic {
            xlqy_core::tr!("传世神兽 · {}钱", myth_fee)
        } else {
            xlqy_core::tr!("{}钱", std_fee)
        };
        let can_pay = active || gold >= price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.pet.item.{idx}"),
            src,
            &title,
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "pet:{}",
                pet.name
            ))));
        }
    }

    // Pagination footer
    let py = gy + 8.0 * 34.0 + 4.0;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.pet.prev",
        (rx, py, 72.0, 20.0),
        xlqy_core::tr!("◀ 上一页"),
        false,
        state.wardrobe_pet_page > 0,
    ) {
        state.wardrobe_pet_page = state.wardrobe_pet_page.saturating_sub(1);
    }
    let page_txt = xlqy_core::tr!("第 {} / {} 页", state.wardrobe_pet_page + 1, total_pages);
    glass::text(
        ui,
        frame,
        (rx + 80.0, py, 240.0, 20.0),
        (&page_txt, 9.0, theme::LABEL_2),
        egui::Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.pet.next",
        (rx + 328.0, py, 72.0, 20.0),
        xlqy_core::tr!("下一页 ▶"),
        false,
        state.wardrobe_pet_page + 1 < total_pages,
    ) {
        state.wardrobe_pet_page += 1;
    }
}

pub(super) fn draw_exclusive_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    wardrobe: &WardrobeUiState,
    gold: u64,
) {
    let s = frame.plane.scale;
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;

    let banner: SourceRect = (rx, y, 400.0, 26.0);
    let br = frame.rect(banner.0, banner.1, banner.2, banner.3);
    ui.painter().rect_filled(
        br,
        CornerRadius::same((7.0 * s) as u8),
        Color32::from_rgba_unmultiplied(166, 98, 255, 34),
    );
    ui.painter().rect_stroke(
        br,
        CornerRadius::same((7.0 * s) as u8),
        Stroke::new(0.8 * s, theme::IOS_PURPLE),
        StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        banner,
        (
            xlqy_core::tr!("典藏限定 · 纯金币永久收藏 · 游戏永久免费（解锁后免费切换）"),
            8.9,
            theme::GOLD_BRIGHT,
        ),
        egui::Align2::CENTER_CENTER,
    );
    y += 34.0;

    for excl in &wardrobe.exclusives {
        let card: SourceRect = (rx, y, 400.0, 86.0);
        let cr = frame.rect(card.0, card.1, card.2, card.3);
        let [er, eg, eb] = aura_tint_rgb_u8(excl.aura_tint_id);
        let active = wardrobe.aura_tint == excl.aura_tint_id;
        fx::paint_glass_surface(
            ui.painter(),
            cr,
            9.0 * s,
            theme::WELL_BG,
            if active {
                theme::GOLD_BRIGHT
            } else {
                Color32::from_rgba_unmultiplied(er, eg, eb, 150)
            },
            Color32::TRANSPARENT,
            0.94,
        );
        let orb = Pos2::new(cr.left() + 30.0 * s, cr.center().y);
        ui.painter()
            .circle_filled(orb, 16.0 * s, Color32::from_rgba_unmultiplied(er, eg, eb, 90));
        ui.painter()
            .circle_filled(orb, 10.0 * s, Color32::from_rgb(er, eg, eb));
        ui.painter()
            .circle_stroke(orb, 16.0 * s, Stroke::new(1.2 * s, Color32::WHITE));

        let title = format!("★ {}", excl.name);
        glass::label(
            ui,
            frame,
            (card.0 + 56.0, card.1 + 10.0, 220.0, 16.0),
            &title,
            10.8,
            Color32::from_rgb(er, eg, eb),
        );
        glass::label(
            ui,
            frame,
            (card.0 + 56.0, card.1 + 30.0, 232.0, 28.0),
            &excl.description,
            8.2,
            theme::LABEL_2,
        );
        let status = if active {
            xlqy_core::tr!("当前穿戴中（已永久收藏）").to_owned()
        } else if excl.owned {
            xlqy_core::tr!("已永久收藏 · 免费切换").to_owned()
        } else {
            xlqy_core::tr!("纯金币永久收藏：{} 钱", format_money_zh(excl.price_money))
        };
        glass::label(
            ui,
            frame,
            (card.0 + 56.0, card.1 + 62.0, 230.0, 14.0),
            &status,
            8.5,
            if excl.owned { theme::IOS_GREEN } else { theme::GOLD_BRIGHT },
        );

        let btn_src: SourceRect = (card.0 + 294.0, card.1 + 30.0, 94.0, 26.0);
        if excl.owned {
            if glass_pill_button(
                ui,
                frame,
                PARENT,
                &format!("v3.wardrobe.excl.wear.{}", excl.id),
                btn_src,
                if active {
                    xlqy_core::tr!("已穿戴")
                } else {
                    xlqy_core::tr!("免费穿戴")
                },
                active,
                !active,
            ) {
                frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                    "exclusive:{}",
                    excl.id
                ))));
            }
        } else {
            let can_buy = gold >= excl.price_money;
            if glass_pill_button(
                ui,
                frame,
                PARENT,
                &format!("v3.wardrobe.excl.buy.{}", excl.id),
                btn_src,
                xlqy_core::tr!("金币收藏"),
                false,
                can_buy,
            ) {
                frame.events.push(UiEvent::V3Action(V3ActionRequest::UnlockCosmetic(
                    excl.id.clone(),
                )));
            }
        }
        y += 96.0;
    }
}
