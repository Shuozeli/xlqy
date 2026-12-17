use bevy_egui::egui::{self, Align2};
use xlqy_core::auto_enhance::{AutoEnhanceUiEvent, MAX_STAR};
use xlqy_core::equipment_workshop::{
    EquipmentWorkshopUiEvent, MaterialSource, WorkshopView,
};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

use super::{draw_banner, draw_source_pill, WINDOW};

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &WorkshopView,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let p = &view.enhance;
    let (x, y, w, _h) = src;

    // 1. Star progression + multiplier card
    let top_card: SourceRect = (x, y, w, 58.0);
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 58.0), 10.0 * s, false);
    if !p.has_item {
        glass::text(
            ui,
            frame,
            top_card,
            (&p.refusal_reason, 10.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    }
    let star_line = if p.current_star >= p.star_cap {
        xlqy_core::tr!(
            "当前 {}★（已达本品类上限 {}★，属性倍率 {}%）",
            p.current_star,
            p.star_cap,
            p.current_mult_pct
        )
    } else {
        xlqy_core::tr!(
            "星级提升：{}★ → {}★   （属性倍率 {}% → {}%，上限 {}★）",
            p.current_star,
            p.next_star,
            p.current_mult_pct,
            p.next_mult_pct,
            p.star_cap
        )
    };
    glass::text(
        ui,
        frame,
        (x + 12.0, y + 8.0, w - 24.0, 18.0),
        (&star_line, 11.0, theme::IOS_ORANGE),
        Align2::LEFT_CENTER,
    );
    let rate_line = if p.current_star >= p.star_cap {
        xlqy_core::tr!("仙器最高 7★；前往「锻造神器」页签可升级为神器并解锁 16★ 上限").to_string()
    } else {
        let drop_txt = if p.effective_fail_drop == 0 {
            xlqy_core::tr!("不掉星").to_string()
        } else if p.no_setback_star > 0 {
            xlqy_core::tr!(
                "失败掉 {}★（不低于 {}★）",
                p.effective_fail_drop,
                p.no_setback_star
            )
        } else {
            xlqy_core::tr!("失败掉 {}★", p.effective_fail_drop)
        };
        if p.sure_today {
            xlqy_core::tr!("成功率：100%（每日必成）  ·  风险：{}", drop_txt)
        } else if p.effective_success_pct > p.base_success_pct {
            xlqy_core::tr!(
                "成功率：{}%（基础{}% + 幸运加成）  ·  风险：{}",
                p.effective_success_pct,
                p.base_success_pct,
                drop_txt
            )
        } else {
            xlqy_core::tr!("成功率：{}%  ·  风险：{}", p.effective_success_pct, drop_txt)
        }
    };
    line(
        ui,
        frame,
        "workshop.enhance.rate",
        (x + 12.0, y + 32.0, w - 24.0, 18.0),
        (&rate_line, 9.8, theme::LABEL),
    );

    // 2. Pity progress + auto-charm status card
    let mid_y = y + 64.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, mid_y, w, 66.0), 10.0 * s, false);
    let pity_val = p.pity_points.unwrap_or(0);
    let pity_txt = match p.pity_points {
        Some(pts) if pts >= 200 => xlqy_core::tr!("强化保底：{}/200 — 下次强化必定成功！", pts),
        Some(pts) => xlqy_core::tr!("强化保底：{}/200（满 200 下次必成）", pts),
        None => xlqy_core::tr!("强化保底：失败自动累积基础成功率点数，满 200 下次必成").to_string(),
    };
    glass::text(
        ui,
        frame,
        (x + 12.0, mid_y + 7.0, w - 24.0, 16.0),
        (&pity_txt, 9.5, if pity_val >= 200 { theme::IOS_GREEN } else { theme::LABEL_2 }),
        Align2::LEFT_CENTER,
    );
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(x + 12.0, mid_y + 26.0, w - 24.0, 6.0),
        f32::from(pity_val) / 200.0,
        if pity_val >= 200 { theme::IOS_GREEN } else { theme::IOS_ORANGE },
    );
    let charms_txt = xlqy_core::tr!(
        "背包自动生效符纸：幸运符(+10%) {}  ·  强化保护(不掉星) {}  ·  灵符(少掉1★) {}",
        p.luck_charms,
        p.protect_charms,
        p.spirit_charms
    );
    glass::text(
        ui,
        frame,
        (x + 12.0, mid_y + 40.0, w - 24.0, 18.0),
        (&charms_txt, 9.0, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );

    // 3. Cost card with material source shortcut
    let cost_y = mid_y + 72.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, cost_y, w, 62.0), 10.0 * s, false);
    let gem_ok = p.gems_available >= u32::from(p.gems_required);
    let gem_line = xlqy_core::tr!(
        "强化宝石：需 {} 颗（背包现有 {} 颗）",
        p.gems_required,
        p.gems_available
    );
    glass::text(
        ui,
        frame,
        (x + 12.0, cost_y + 8.0, w - 92.0, 18.0),
        (&gem_line, 10.0, if gem_ok { theme::IOS_GREEN } else { theme::IOS_RED }),
        Align2::LEFT_CENTER,
    );
    if !gem_ok && p.gems_required > 0 {
        let src_info = MaterialSource::enhance_gem();
        draw_source_pill(
            ui,
            frame,
            "workshop.enhance.source-gem",
            (x + w - 74.0, cost_y + 7.0, 62.0, 20.0),
            src_info.tab,
        );
    }
    let money_ok = p.gold_available >= p.gold_required && p.numen_available >= p.numen_required;
    let money_line = xlqy_core::tr!(
        "仙币：{}（余 {}）   ·   元神：{}（余 {}）",
        p.gold_required,
        p.gold_available,
        p.numen_required,
        p.numen_available
    );
    glass::text(
        ui,
        frame,
        (x + 12.0, cost_y + 34.0, w - 24.0, 18.0),
        (&money_line, 9.5, if money_ok { theme::LABEL } else { theme::IOS_RED }),
        Align2::LEFT_CENTER,
    );

    // 4. Status / result banner
    let msg_y = cost_y + 68.0;
    if let Some((ok, text)) = p.notice.as_ref() {
        draw_banner(ui, frame, (x, msg_y, w, 24.0), text, !ok, "workshop.enhance.notice");
    } else if !p.refusal_reason.is_empty() {
        draw_banner(
            ui,
            frame,
            (x, msg_y, w, 24.0),
            &p.refusal_reason,
            true,
            "workshop.enhance.refusal",
        );
    } else if let Some(summary) = view.auto_enhance.summary.as_ref() {
        draw_banner(ui, frame, (x, msg_y, w, 24.0), summary, false, "workshop.enhance.summary");
    }

    // 5. Primary CTA + embedded continuous enhance controls (no detached floating panel!)
    let act_y = msg_y + 32.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, act_y, w, 74.0), 10.0 * s, false);
    let running = view.auto_enhance.run.is_some();
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.enhance.once",
            src: (x + 12.0, act_y + 10.0, 132.0, 28.0),
        },
        (xlqy_core::tr!("强化一次"), "workshop.enhance.once", Capsule::Primary),
        p.can_enhance && !running,
        UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::EnhanceOnce),
    );

    // Continuous enhance row right beside / below
    let target = view.auto_enhance.target_star.clamp(1, p.star_cap.max(1).min(MAX_STAR));
    glass::text(
        ui,
        frame,
        (x + 156.0, act_y + 10.0, 74.0, 28.0),
        (xlqy_core::tr!("连续强化至"), 9.5, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.enhance.minus",
            src: (x + 232.0, act_y + 12.0, 24.0, 24.0),
        },
        ("-", "workshop.enhance.minus", Capsule::Neutral),
        !running && target > 1,
        UiEvent::AutoEnhance(AutoEnhanceUiEvent::SetTarget(target.saturating_sub(1))),
    );
    let t_str = format!("{target}★");
    glass::text(
        ui,
        frame,
        (x + 258.0, act_y + 12.0, 38.0, 24.0),
        (&t_str, 11.0, theme::IOS_ORANGE),
        Align2::CENTER_CENTER,
    );
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.enhance.plus",
            src: (x + 298.0, act_y + 12.0, 24.0, 24.0),
        },
        ("+", "workshop.enhance.plus", Capsule::Neutral),
        !running && target < p.star_cap.max(1).min(MAX_STAR),
        UiEvent::AutoEnhance(AutoEnhanceUiEvent::SetTarget(
            target.saturating_add(1).min(p.star_cap.max(1).min(MAX_STAR)),
        )),
    );
    let (auto_label, auto_style, auto_enabled, auto_ev) = if running {
        (
            xlqy_core::tr!("停止"),
            Capsule::Neutral,
            true,
            UiEvent::AutoEnhance(AutoEnhanceUiEvent::Stop),
        )
    } else {
        (
            xlqy_core::tr!("自动冲星"),
            Capsule::Neutral,
            p.can_enhance && target > p.current_star,
            UiEvent::AutoEnhance(AutoEnhanceUiEvent::Start),
        )
    };
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.enhance.auto",
            src: (x + w - 96.0, act_y + 10.0, 84.0, 28.0),
        },
        (auto_label, "workshop.enhance.auto", auto_style),
        auto_enabled,
        auto_ev,
    );

    let sub_hint = if let Some(run) = view.auto_enhance.run.as_ref() {
        xlqy_core::tr!(
            "连续强化进行中：第 {} 次，当前 {}★，已消耗强化宝石 {} 颗",
            run.attempts,
            run.star,
            run.gems_used
        )
    } else if !p.sure_hint.is_empty() {
        p.sure_hint.clone()
    } else {
        xlqy_core::tr!("提示：所有强化星级在后续装备升级与锻造神器中 100% 保留").to_string()
    };
    let hint_ink = if p.sure_today { theme::IOS_GREEN } else { theme::LABEL_3 };
    line(
        ui,
        frame,
        "workshop.enhance.hint",
        (x + 12.0, act_y + 46.0, w - 24.0, 18.0),
        (&sub_hint, 9.0, hint_ink),
    );
}

/// One left-aligned line, recorded under `id` for the semantic UI trace.
fn line(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    (text, size, color): (&str, f32, egui::Color32),
) {
    glass::text(ui, frame, src, (text, size, color), Align2::LEFT_CENTER);
    let paint = vec![glass::text_trace(text, id, size, color)];
    frame.record(id, WINDOW, UiNodeKind::Text, src, paint, None);
}
