//! The 24-hour enchantments.

use xlqy_core::v3_ui::{
    enchant_effect_text, enchant_request, enchant_state, enchants, ENCHANT_COSTS,
};

use super::*;

pub(super) fn draw_enchant_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((tier, active)) = enchant_state(world, live, selected) else {
        return;
    };
    let active_txt = match &active {
        Some((label, secs)) => {
            xlqy_core::tr!(
                "当前附魔：{}（剩余 {}）",
                xlqy_core::i18n::display_stat_line(label),
                format_remaining_duration_zh(*secs)
            )
        }
        None => xlqy_core::tr!("当前无临时附魔 · 选择下方配方立即生效 24 小时").to_string(),
    };
    glass::label(
        ui,
        frame,
        (x, y + 2.0, w, 16.0),
        &active_txt,
        9.5,
        theme::IOS_TEAL,
    );

    let (counts, money) = ENCHANT_COSTS[tier];
    for (i, enchant) in enchants().iter().enumerate() {
        let ry = y + 26.0 + i as f32 * 56.0;
        fx::paint_ios_card(ui.painter(), frame.rect(x, ry, w, 50.0), 8.0 * s, false);
        glass::label(
            ui,
            frame,
            (x + 10.0, ry + 7.0, w - 100.0, 15.0),
            enchant.title,
            10.0,
            theme::GOLD_TITLE,
        );
        let owned = enchant
            .materials
            .map(|name| count_item(world, live, name));
        let cost = xlqy_core::tr!(
            "{}  ·  {} {}/{} · {} {}/{} · {}钱",
            enchant_effect_text(enchant.id, enchant.values[tier]),
            xlqy_core::i18n::display_name(enchant.materials[0]),
            owned[0],
            counts[0],
            xlqy_core::i18n::display_name(enchant.materials[1]),
            owned[1],
            counts[1],
            format_money_zh(money)
        );
        glass::label(
            ui,
            frame,
            (x + 10.0, ry + 25.0, w - 100.0, 14.0),
            &cost,
            8.8,
            theme::LABEL_2,
        );
        let ready = active.is_none() && owned[0] >= counts[0] && owned[1] >= counts[1];
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.workshop.enchant.apply.{}", enchant.id),
            (x + w - 82.0, ry + 13.0, 72.0, 24.0),
            xlqy_core::tr!("施加附魔"),
            ready,
            ready,
        ) {
            frame
                .events
                .push(UiEvent::V3Action(enchant_request(selected, enchant.id)));
        }
    }
}
