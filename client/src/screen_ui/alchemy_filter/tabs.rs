//! Tab renderers for 「灵气滤鼎 · 丹器工坊」:
//! 1. Seawater-Filter instant purification (`draw_filter_tab`)
//! 2. 6-Track player alchemy / talisman / repair-kit crafting (`draw_alchemy_tab`)

use bevy_egui::egui::{self, Align2};
use xlqy_core::v3_ui::{format_money_zh, V3ActionRequest, V3LiveState};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use xlqy_core::v3_ui::{alchemy_recipes, count_item, filter_recipes, shop_note, CATALYST_ITEM, DOUBLE_CHANCE_PCT};
use super::{badge_pill, PARENT, WINDOW};

pub(super) fn draw_filter_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;
    let cat_cnt = count_item(world, live, CATALYST_ITEM);

    // Family switcher + live catalyst count
    let families: [(u8, &str, &str); 4] = [
        (0, "v3.filter.fam.0", xlqy_core::tr!("采矿矿石")),
        (1, "v3.filter.fam.1", xlqy_core::tr!("采集药草")),
        (2, "v3.filter.fam.2", xlqy_core::tr!("剥取皮胆")),
        (3, "v3.filter.fam.3", xlqy_core::tr!("灵砂凝炼")),
    ];
    for (idx, id, lbl) in families {
        let fx_x = wx + 18.0 + f32::from(idx) * 78.0;
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            id,
            (fx_x, wy + 84.0, 72.0, 22.0),
            lbl,
            state.alchemy_family == idx,
            true,
        ) {
            state.alchemy_family = idx;
        }
    }
    let cat_lbl = xlqy_core::tr!("催化液库存：{} ({}%暴击双倍)", cat_cnt, DOUBLE_CHANCE_PCT);
    glass::text(
        ui,
        frame,
        (wx + 334.0, wy + 85.0, ww - 352.0, 20.0),
        (&cat_lbl, 8.8, theme::IOS_TEAL),
        Align2::RIGHT_CENTER,
    );

    // 4 Ladder Cards (T1->T2 .. T4->T5)
    let list = filter_recipes().filter(|r| r.family == state.alchemy_family);
    for (row, r) in list.enumerate() {
        let cy = wy + 114.0 + (row as f32) * 86.0;
        let card: SourceRect = (wx + 18.0, cy, ww - 36.0, 78.0);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(card.0, card.1, card.2, card.3),
            9.0 * s,
            false,
        );

        let have_in = count_item(world, live, r.input_item);
        let have_out = count_item(world, live, r.output_item);
        let have_sand = count_item(world, live, r.byproduct_sand);
        let can_1 = have_in >= r.input_count
            && cat_cnt >= r.catalyst_count
            && r.extra_item
                .map_or(true, |(ex, needed)| count_item(world, live, ex) >= needed);

        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + 8.0, 180.0, 16.0),
            r.label,
            11.0,
            theme::GOLD_BRIGHT,
        );
        badge_pill(
            ui,
            frame,
            (card.0 + 150.0, card.1 + 9.0, 82.0, 15.0),
            xlqy_core::tr!("即时提纯 · 双产出"),
            theme::IOS_GREEN,
            theme::IOS_GREEN_SOFT,
        );

        let cost_txt = if r.money_fee > 0 {
            xlqy_core::tr!(
                "投入：{} {} / {}  ·  凝炼费 {} 钱（0 催化液）",
                xlqy_core::i18n::display_name(r.input_item), have_in, r.input_count, format_money_zh(r.money_fee)
            )
        } else if let Some((ex, needed)) = r.extra_item {
            xlqy_core::tr!(
                "投入：{} {} / {}  ·  催化液 ×{}  ·  {} ×{}",
                xlqy_core::i18n::display_name(r.input_item), have_in, r.input_count, r.catalyst_count, xlqy_core::i18n::display_name(ex), needed
            )
        } else {
            xlqy_core::tr!(
                "投入：{} {} / {}  ·  滤鼎催化液 ×{}",
                xlqy_core::i18n::display_name(r.input_item), have_in, r.input_count, r.catalyst_count
            )
        };
        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + 31.0, 390.0, 15.0),
            &cost_txt,
            9.0,
            theme::LABEL,
        );

        let out_txt = if r.byproduct_count > 0 && !r.byproduct_sand.is_empty() {
            xlqy_core::tr!(
                "产出：{} ×{}（现有 {}）  +  必出副产 {} ×{}（现有 {}）",
                xlqy_core::i18n::display_name(r.output_item), r.output_count, have_out, xlqy_core::i18n::display_name(r.byproduct_sand), r.byproduct_count, have_sand
            )
        } else {
            xlqy_core::tr!(
                "产出：{} ×{}（现有 {}）  ·  {}% 触发双倍凝炼暴击",
                xlqy_core::i18n::display_name(r.output_item), r.output_count, have_out, DOUBLE_CHANCE_PCT
            )
        };
        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + 52.0, 410.0, 15.0),
            &out_txt,
            8.8,
            theme::IOS_TEAL,
        );

        // Action buttons: ×1 / ×10 / 全部
        let bx = card.0 + card.2 - 196.0;
        let by = card.1 + 25.0;
        let id1 = format!("v3.filter.run1.{}", r.id);
        let id10 = format!("v3.filter.run10.{}", r.id);
        let idall = format!("v3.filter.all.{}", r.id);
        if glass_pill_button(ui, frame, PARENT, &id1, (bx, by, 58.0, 26.0), xlqy_core::tr!("提纯×1"), can_1, true) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::FilterPurify {
                recipe_id: r.id.into(),
                batches: 1,
            }));
        }
        if glass_pill_button(ui, frame, PARENT, &id10, (bx + 64.0, by, 58.0, 26.0), xlqy_core::tr!("×10"), false, true) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::FilterPurify {
                recipe_id: r.id.into(),
                batches: 10,
            }));
        }
        if glass_pill_button(ui, frame, PARENT, &idall, (bx + 128.0, by, 58.0, 26.0), xlqy_core::tr!("全部"), false, true) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::FilterPurify {
                recipe_id: r.id.into(),
                batches: 0,
            }));
        }
    }
}

pub(super) fn draw_alchemy_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;

    let tracks: [(u8, &str, &str); 6] = [
        (0, "v3.alchemy.trk.0", xlqy_core::tr!("续航恢复")),
        (1, "v3.alchemy.trk.1", xlqy_core::tr!("刷宝效率")),
        (2, "v3.alchemy.trk.2", xlqy_core::tr!("战力爆发")),
        (3, "v3.alchemy.trk.3", xlqy_core::tr!("保命护体")),
        (4, "v3.alchemy.trk.4", xlqy_core::tr!("五行宠骑")),
        (5, "v3.alchemy.trk.5", xlqy_core::tr!("精工修器包")),
    ];
    let pw = (ww - 36.0 - 25.0) / 6.0;
    for (idx, id, lbl) in tracks {
        let px = wx + 18.0 + f32::from(idx) * (pw + 5.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            id,
            (px, wy + 84.0, pw, 22.0),
            lbl,
            state.alchemy_track == idx,
            true,
        ) {
            state.alchemy_track = idx;
        }
    }

    let recipes: Vec<_> = alchemy_recipes()
        .filter(|r| r.track == state.alchemy_track)
        .collect();
    let row_h = if recipes.len() <= 5 { 68.0 } else { 57.0 };
    let gap = 5.0;
    for (i, r) in recipes.into_iter().take(6).enumerate() {
        let cy = wy + 112.0 + (i as f32) * (row_h + gap);
        let card: SourceRect = (wx + 18.0, cy, ww - 36.0, row_h);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(card.0, card.1, card.2, card.3),
            8.0 * s,
            false,
        );

        let title = xlqy_core::tr!("T{} · {} ×{}", r.tier, xlqy_core::i18n::display_name(r.output_item), r.output_count);
        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + 5.0, 175.0, 15.0),
            &title,
            10.4,
            theme::GOLD_BRIGHT,
        );

        let (edge, fill) = if r.npc_price.is_some() {
            (theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT)
        } else {
            (theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT)
        };
        badge_pill(
            ui,
            frame,
            (card.0 + 186.0, card.1 + 5.0, 140.0, 15.0),
            &shop_note(r.npc_price),
            edge,
            fill,
        );

        // Not behind the materials: a line which is too long loses its end.
        if r.money_fee > 0 {
            glass::label(
                ui,
                frame,
                (card.0 + 334.0, card.1 + 5.0, 150.0, 15.0),
                xlqy_core::tr!("催化 {}钱", format_money_zh(r.money_fee)).as_str(),
                8.2,
                theme::IOS_TEAL,
            );
        }

        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + 23.0, 460.0, 14.0),
            &r.effect,
            8.6,
            theme::LABEL,
        );

        let parts: Vec<String> = r
            .ingredients
            .iter()
            .map(|(nm, cnt)| {
                let have = count_item(world, live, nm);
                format!("{} {have}/{cnt}", xlqy_core::i18n::display_name(nm))
            })
            .collect();
        let ing_line = parts.join(" · ");
        glass::label(
            ui,
            frame,
            (card.0 + 12.0, card.1 + row_h - 19.0, 460.0, 14.0),
            &ing_line,
            8.2,
            theme::IOS_TEAL,
        );

        let can_craft = r
            .ingredients
            .iter()
            .all(|(nm, cnt)| count_item(world, live, nm) >= *cnt);
        let bx = card.0 + card.2 - 126.0;
        let by = card.1 + (row_h - 24.0) * 0.5;
        let id1 = format!("v3.alchemy.craft1.{}", r.id);
        let id5 = format!("v3.alchemy.craft5.{}", r.id);
        if glass_pill_button(ui, frame, PARENT, &id1, (bx, by, 60.0, 24.0), xlqy_core::tr!("合成×1"), can_craft, true) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::AlchemyCraft {
                recipe_id: r.id.into(),
                batches: 1,
            }));
        }
        if glass_pill_button(ui, frame, PARENT, &id5, (bx + 65.0, by, 52.0, 24.0), xlqy_core::tr!("×5"), false, true) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::AlchemyCraft {
                recipe_id: r.id.into(),
                batches: 5,
            }));
        }
    }
}
