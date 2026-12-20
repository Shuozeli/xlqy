//! Tab 3 of 「灵气滤鼎 · 丹器工坊」: 0-money pure-material equipment repair
//! and Category-C per-character daily output cap tracker.

use bevy_egui::egui::{self, Align2};
use xlqy_core::v3_ui::{V3ActionRequest, V3LiveState};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::glass_pill_button;

use super::catalog::repair_tiers;
use super::{item_count, PARENT, WINDOW};

pub(super) fn draw_repair_and_caps_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    live: Option<&V3LiveState>,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;

    // Top CTA card: 0-money one-click pure-material repair
    let top_card: SourceRect = (wx + 18.0, wy + 84.0, ww - 36.0, 46.0);
    fx::paint_ios_card(
        ui.painter(),
        frame.rect(top_card.0, top_card.1, top_card.2, top_card.3),
        9.0 * s,
        false,
    );
    glass::label(
        ui,
        frame,
        (top_card.0 + 12.0, top_card.1 + 7.0, 390.0, 15.0),
        xlqy_core::tr!("装备纯材料维修（0 钱消耗 · 温和损耗永不爆毁）"),
        10.2,
        theme::GOLD_BRIGHT,
    );
    glass::label(
        ui,
        frame,
        (top_card.0 + 12.0, top_card.1 + 25.0, 420.0, 14.0),
        xlqy_core::tr!("优先消耗对应品阶「修器包」，未带修器包自动扣除等价散料与灵砂"),
        8.4,
        theme::LABEL_2,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.repair.all",
        (top_card.0 + top_card.2 - 146.0, top_card.1 + 10.0, 134.0, 26.0),
        xlqy_core::tr!("一键材料全修 (0钱)"),
        true,
        true,
    ) {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::MaterialRepair("all".into())));
    }

    // 5 Tier Material Repair Rows
    let tiers = repair_tiers();
    for (i, t) in tiers.into_iter().enumerate() {
        let ry = wy + 136.0 + (i as f32) * 34.0;
        let row: SourceRect = (wx + 18.0, ry, ww - 36.0, 30.0);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(row.0, row.1, row.2, row.3),
            6.0 * s,
            false,
        );
        let kit_have = item_count(live, t.kit_item);
        glass::label(ui, frame, (row.0 + 10.0, row.1 + 7.0, 82.0, 16.0), t.tier_label, 9.4, theme::GOLD_BRIGHT);
        let kit_txt = xlqy_core::tr!("{}（有 {}）", t.kit_item, kit_have);
        glass::label(ui, frame, (row.0 + 94.0, row.1 + 7.0, 144.0, 16.0), &kit_txt, 8.8, theme::IOS_GREEN);
        let raw_txt = xlqy_core::tr!("或散料：{}", t.raw_summary);
        glass::label(ui, frame, (row.0 + 240.0, row.1 + 7.0, 280.0, 16.0), &raw_txt, 8.2, theme::LABEL_2);
        let btn_id = format!("v3.repair.tier.{}", t.tier);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &btn_id,
            (row.0 + row.2 - 74.0, row.1 + 4.0, 66.0, 22.0),
            xlqy_core::tr!("精修"),
            kit_have > 0,
            true,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::MaterialRepair(
                format!("tier:{}", t.tier),
            )));
        }
    }

    // Bottom Section: Category-C Per-Character Daily Core Asset Output Caps
    let cap_top = wy + 312.0;
    glass::label(
        ui,
        frame,
        (wx + 18.0, cap_top, ww - 36.0, 15.0),
        xlqy_core::tr!("C 类核心战力资产 · 单角色每日产出上限（次日 00:00 重置 · 产出 100% 可自由摆摊）"),
        9.4,
        theme::GOLD_TITLE,
    );
    let default_caps: [(&str, u32, u32); 5] = [
        (xlqy_core::tr!("强化宝石(野外)"), 0, 8),
        (xlqy_core::tr!("神器碎片(回收)"), 0, 12),
        (xlqy_core::tr!("天兽令(常规)"), 0, 6),
        (xlqy_core::tr!("强化幸运/灵符"), 0, 4),
        (xlqy_core::tr!("坐骑升级/炼神符"), 0, 3),
    ];
    let rows: Vec<(String, u32, u32)> = live
        .filter(|st| !st.daily_caps.is_empty())
        .map(|st| {
            st.daily_caps
                .iter()
                .map(|c| (c.label.clone(), c.used, c.limit))
                .collect()
        })
        .unwrap_or_else(|| {
            default_caps
                .into_iter()
                .map(|(l, u, m)| (l.to_string(), u, m))
                .collect()
        });

    let cw = (ww - 36.0 - 10.0) * 0.5;
    for (i, (label, used, limit)) in rows.into_iter().take(5).enumerate() {
        let col = i % 2;
        let row = i / 2;
        let cx = wx + 18.0 + (col as f32) * (cw + 10.0);
        let cy = cap_top + 20.0 + (row as f32) * 39.0;
        let box_s: SourceRect = (cx, cy, cw, 34.0);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(box_s.0, box_s.1, box_s.2, box_s.3),
            6.0 * s,
            false,
        );
        glass::label(ui, frame, (box_s.0 + 10.0, box_s.1 + 4.0, cw - 70.0, 14.0), &label, 8.8, theme::LABEL);
        let ratio_txt = format!("{used} / {limit}");
        let col_bar = if used >= limit { theme::IOS_ORANGE } else { theme::IOS_GREEN };
        glass::text(ui, frame, (box_s.0 + cw - 62.0, box_s.1 + 4.0, 52.0, 14.0), (&ratio_txt, 8.8, col_bar), Align2::RIGHT_CENTER);
        let ratio = (used as f32) / (limit.max(1) as f32);
        fx::paint_ios_bar(
            ui.painter(),
            frame.rect(box_s.0 + 10.0, box_s.1 + 22.0, cw - 20.0, 6.0),
            ratio,
            col_bar,
        );
    }
}
