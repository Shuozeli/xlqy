//! Gem inlay.

use xlqy_core::v3_ui::{inlay_cost, inlay_gems};

use super::*;

pub(super) fn draw_inlay_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    state: &mut V3HudState,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((kind, idx)) = selected.wire_slot() else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("请选择身上或背包的装备进行单属性宝石无限叠加镶嵌"), 9.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(item) = world.and_then(|w| selected.item(w)) else {
        return;
    };

    glass::label(
        ui,
        frame,
        (x, y + 2.0, w - 110.0, 16.0),
        &xlqy_core::tr!("{} · 单属性宝石无限叠加（不限孔数）", xlqy_core::i18n::display_name(&item.name)),
        9.8,
        theme::GOLD_TITLE,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.inlay.only_owned",
        (x + w - 102.0, y, 102.0, 20.0),
        if state.workshop_inlay_only_owned {
            xlqy_core::tr!("✓ 仅看已有宝石")
        } else {
            xlqy_core::tr!("仅看已有宝石")
        },
        state.workshop_inlay_only_owned,
        true,
    ) {
        state.workshop_inlay_only_owned = !state.workshop_inlay_only_owned;
    }

    let _ = live;
    // Two columns, so that every gem of the rules has a place.
    let column = (w - 8.0) * 0.5;
    let mut shown = 0usize;
    for gem in inlay_gems() {
        let have = count_item(world, gem.name);
        if state.workshop_inlay_only_owned && have == 0 {
            continue;
        }
        let stacks = item
            .inlay_stacks
            .iter()
            .find(|st| st.stat as usize == gem.stat)
            .map(|st| u32::from(st.count))
            .unwrap_or(0);
        let cost = inlay_cost(gem.first_cost, stacks);
        let ok = have >= u64::from(cost);
        let rx = x + (shown % 2) as f32 * (column + 8.0);
        let ry = y + 24.0 + (shown / 2) as f32 * 31.0;
        fx::paint_ios_card(ui.painter(), frame.rect(rx, ry, column, 28.0), 6.0 * s, false);
        glass::label(
            ui,
            frame,
            (rx + 7.0, ry + 2.0, column - 56.0, 13.0),
            &xlqy_core::tr!("{} ({}层)", xlqy_core::i18n::display_name(gem.name), stacks),
            8.8,
            theme::LABEL,
        );
        glass::label(
            ui,
            frame,
            (rx + 7.0, ry + 15.0, 80.0, 12.0),
            &gem.effect,
            8.0,
            theme::IOS_GREEN,
        );
        glass::label(
            ui,
            frame,
            (rx + 89.0, ry + 15.0, column - 138.0, 12.0),
            &xlqy_core::tr!("需{}/有{}", cost, have),
            8.0,
            if ok { theme::IOS_TEAL } else { theme::LABEL_2 },
        );
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.workshop.inlay.apply.{}", gem.stat),
            (rx + column - 47.0, ry + 4.0, 42.0, 20.0),
            xlqy_core::tr!("镶嵌"),
            ok,
            ok,
        ) {
            frame.events.push(UiEvent::ActivityHub(
                ActivityHubEvent::OpenAmbassadorPage(format!(
                    "workshop:inlay:{kind}:{idx}:{}",
                    gem.stat
                )),
            ));
        }
        shown += 1;
    }
    if shown == 0 {
        glass::text(
            ui,
            frame,
            (x, y + 60.0, w, 40.0),
            (xlqy_core::tr!("背包暂无对应属性宝石（日常委托、签到、通天塔与回收高阶装备产出）"), 9.2, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    }
}
