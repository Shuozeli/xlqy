//! Star enhancing.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_enhance_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    selected: WorkshopTarget,
    now: f64,
    state: &mut V3HudState,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    if selected.wire_slot().is_none() {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("3.0词条装备请切至「24h附魔」页签；身上/背包原版装备可在此读条强化与自动冲星"), 9.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    }
    let Some(item) = world.and_then(|w| selected.item(w)) else {
        return;
    };
    let Some(step) = world.map(|w| enhance_preview_of(w, Some(item))) else {
        return;
    };
    let (cap, cur_star) = (step.star_cap, step.current_star);
    let (tlbl, tcol, _) = tier_style(item.item_class.clamp(0, 4) as u8);

    // Header summary card
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 66.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 10.0, y + 7.0, w - 20.0, 16.0),
        &xlqy_core::tr!("[{}] {} · 当前 {}★ / 上限 {}★", tlbl, xlqy_core::i18n::display_name(&item.name), cur_star, cap),
        10.8,
        tcol,
    );
    let rate_line = if cap == 0 {
        xlqy_core::tr!("凡器不可强化（法3★ / 宝5★ / 仙7★ / 神16★）").to_string()
    } else if cur_star >= cap {
        xlqy_core::tr!("已达该品阶强化上限 {}★（仙器/神器仅靠打怪与首领掉落）", cap)
    } else {
        let drop_s = match step.effective_fail_drop {
            0 => xlqy_core::tr!("不掉星").to_string(),
            drop => xlqy_core::tr!("失败掉 {}★", drop),
        };
        xlqy_core::tr!("成功率 {}%（基础{}%+幸运） · 风险：{} · 满200保底必成", step.effective_success_pct, step.base_success_pct, drop_s)
    };
    glass::label(ui, frame, (x + 10.0, y + 27.0, w - 20.0, 14.0), &rate_line, 9.2, theme::LABEL);
    let charm_line = xlqy_core::tr!(
        "背包自动生效：幸运符 {} · 强化保护 {} · 强化灵符 {}",
        step.luck_charms,
        step.protect_charms,
        step.spirit_charms
    );
    glass::label(ui, frame, (x + 10.0, y + 45.0, w - 20.0, 14.0), &charm_line, 8.6, theme::LABEL_2);

    // Cost card
    let cy = y + 74.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, cy, w, 46.0), 8.0 * s, false);
    let gem_ok = step.gems_available >= u32::from(step.gems_required);
    glass::label(
        ui,
        frame,
        (x + 10.0, cy + 7.0, w - 20.0, 15.0),
        &xlqy_core::tr!("本次消耗：强化宝石 {} 颗（背包现有 {} 颗）", step.gems_required, step.gems_available),
        9.6,
        if gem_ok { theme::IOS_GREEN } else { theme::IOS_RED },
    );
    glass::label(
        ui,
        frame,
        (x + 10.0, cy + 25.0, w - 20.0, 14.0),
        &xlqy_core::tr!(
            "另需 钱 {} · 元神 {}",
            format_money_zh(step.gold_required),
            format_money_zh(u64::from(step.numen_required.unsigned_abs()))
        ),
        8.8,
        if step.can_enhance || !gem_ok { theme::LABEL } else { theme::IOS_RED },
    );

    // Live Forge Cast Bar (读条)
    let cast_y = cy + 54.0;
    paint_forge_cast_bar(ui, frame, state, now, (x, cast_y, w, 24.0));

    // Action Card: Single Enhance (0.75s cast bar) + Continuous Auto-Enhance (0.40s/step)
    let act_y = cast_y + 32.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, act_y, w, 92.0), 8.0 * s, false);
    let casting = state.forge.cast.is_some();
    let can_enhance = step.can_enhance && !casting && !state.forge.running;

    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.enhance_once",
        (x + 10.0, act_y + 12.0, 128.0, 28.0),
        xlqy_core::tr!("读条强化一次"),
        can_enhance,
        can_enhance,
    ) {
        state.forge.start(selected, item, false, now);
    }

    // Target star stepper + Auto-Enhance toggle
    let max_t = cap.max(1);
    let target_star = state.forge.goal.clamp(1, max_t);
    state.forge.goal = target_star;
    glass::label(ui, frame, (x + 148.0, act_y + 18.0, 56.0, 16.0), xlqy_core::tr!("自动冲至"), 9.2, theme::LABEL_2);
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.target_minus",
        (x + 206.0, act_y + 14.0, 24.0, 24.0),
        "-",
        false,
        !state.forge.running && target_star > 1,
    ) {
        state.forge.goal = target_star.saturating_sub(1).max(1);
    }
    glass::text(
        ui,
        frame,
        (x + 232.0, act_y + 14.0, 38.0, 24.0),
        (&format!("{target_star}★"), 10.8, theme::IOS_ORANGE),
        Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.target_plus",
        (x + 272.0, act_y + 14.0, 24.0, 24.0),
        "+",
        false,
        !state.forge.running && target_star < max_t,
    ) {
        state.forge.goal = (target_star + 1).min(max_t);
    }

    if state.forge.running {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.equip.auto_stop",
            (x + w - 88.0, act_y + 12.0, 78.0, 28.0),
            xlqy_core::tr!("停止冲星"),
            true,
            true,
        ) {
            state.forge.stop();
        }
    } else {
        let can_auto = step.can_enhance && cur_star < target_star && !casting;
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.equip.auto_start",
            (x + w - 88.0, act_y + 12.0, 78.0, 28.0),
            xlqy_core::tr!("自动冲星"),
            can_auto,
            can_auto,
        ) {
            state.forge.start(selected, item, true, now);
        }
    }

    let hint = if let Some((_, ref msg)) = state.forge.notice {
        msg.clone()
    } else if state.forge.running {
        xlqy_core::tr!("自动冲星运行中：达目标星级、缺宝石或点击停止将立即中止").to_string()
    } else {
        xlqy_core::tr!("提示：无需跑杭州欧冶子，身上与背包装备均可在工坊直接强化").to_string()
    };
    glass::label(ui, frame, (x + 10.0, act_y + 52.0, w - 20.0, 32.0), &hint, 8.8, theme::IOS_GREEN);
}
