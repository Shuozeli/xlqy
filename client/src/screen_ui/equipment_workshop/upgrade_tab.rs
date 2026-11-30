use bevy_egui::egui::{self, Align2};
use xlqy_core::equipment_upgrade::{EquipmentUpgradeMode, EquipmentUpgradeUiEvent};
use xlqy_core::equipment_workshop::{MaterialSource, WorkshopTab, WorkshopView};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

use super::{draw_banner, draw_source_pill, WINDOW};

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &WorkshopView,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let (x, y, w, h) = src;
    let is_forge = view.active_tab == WorkshopTab::Forge;
    let Some(up) = view.upgrade.as_ref() else {
        fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 80.0), 10.0 * s, false);
        glass::text(
            ui,
            frame,
            (x, y, w, 80.0),
            (xlqy_core::tr!("正在读取欧冶子打造预览…"), 10.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };

    // 1. Before → After card + inheritance guarantee
    let hero_h = if is_forge { 76.0 } else { 62.0 };
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, hero_h), 10.0 * s, false);
    let target_line = if up.target_name.is_empty() {
        if is_forge {
            xlqy_core::tr!("仅仙器装备/坐骑可锻造为神器（已是神器可直接强化或洗练）").to_string()
        } else {
            xlqy_core::tr!("当前装备暂无下一阶升级目标（最高 90 级）").to_string()
        }
    } else {
        format!("{}  →  {}", up.current_name, up.target_name)
    };
    glass::text(
        ui,
        frame,
        (x + 12.0, y + 8.0, w - 24.0, 18.0),
        (&target_line, 11.0, if up.target_name.is_empty() { theme::LABEL_2 } else { theme::IOS_ORANGE }),
        Align2::LEFT_CENTER,
    );
    glass::text(
        ui,
        frame,
        (x + 12.0, y + 32.0, w - 24.0, 18.0),
        (
            xlqy_core::tr!("✓ 100% 保留强化星级   ✓ 保留品质   ✓ 保留洗练词条   ✓ 保留全部宝石"),
            9.2,
            theme::IOS_GREEN,
        ),
        Align2::LEFT_CENTER,
    );
    if is_forge {
        glass::text(
            ui,
            frame,
            (x + 12.0, y + 52.0, w - 24.0, 16.0),
            (
                xlqy_core::tr!("锻造为神器后：强化上限 7★→16★，洗练槽位 2条→3条，并重铸神器附加属性"),
                8.8,
                theme::IOS_BLUE,
            ),
            Align2::LEFT_CENTER,
        );
    }

    // 2. Stat comparison grid (2 columns)
    let stats_y = y + hero_h + 6.0;
    let stats_h = 84.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, stats_y, w, stats_h), 10.0 * s, false);
    if up.rows.is_empty() {
        let empty_hint = if is_forge {
            xlqy_core::tr!("锻造神器将按神器词条表重新生成附加属性，并大幅提升基础攻防")
        } else {
            xlqy_core::tr!("选择可升级装备后显示升级前后属性对比")
        };
        glass::text(
            ui,
            frame,
            (x + 12.0, stats_y, w - 24.0, stats_h),
            (empty_hint, 9.8, theme::LABEL_3),
            Align2::CENTER_CENTER,
        );
    } else {
        let col_w = (w - 28.0) * 0.5;
        for (i, row) in up.rows.iter().take(8).enumerate() {
            let col = i % 2;
            let r = i / 2;
            let rx = x + 12.0 + col as f32 * (col_w + 4.0);
            let ry = stats_y + 8.0 + r as f32 * 18.0;
            let delta = row.after - row.before;
            let txt = if delta > 0 {
                format!("{} {} → {} (+{})", row.label, row.before, row.after, delta)
            } else {
                format!("{} {} → {}", row.label, row.before, row.after)
            };
            let ink = if delta > 0 { theme::IOS_GREEN } else { theme::LABEL };
            glass::text(ui, frame, (rx, ry, col_w, 16.0), (&txt, 9.6, ink), Align2::LEFT_CENTER);
        }
    }

    // 3. Cost card + clickable material source pills
    let cost_y = stats_y + stats_h + 6.0;
    let cost_h = 86.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, cost_y, w, cost_h), 10.0 * s, false);
    if up.cost_lines.is_empty() {
        glass::text(
            ui,
            frame,
            (x + 12.0, cost_y, w - 24.0, cost_h),
            (xlqy_core::tr!("暂无所需消耗明细"), 9.5, theme::LABEL_3),
            Align2::CENTER_CENTER,
        );
    } else {
        for (idx, line) in up.cost_lines.iter().take(4).enumerate() {
            let ry = cost_y + 6.0 + idx as f32 * 19.0;
            glass::text(
                ui,
                frame,
                (x + 12.0, ry, w - 88.0, 17.0),
                (line, 9.5, theme::LABEL),
                Align2::LEFT_CENTER,
            );
            if idx <= 1 {
                let src_info = MaterialSource::for_material(line);
                draw_source_pill(
                    ui,
                    frame,
                    &format!("workshop.upgrade.source.{idx}"),
                    (x + w - 70.0, ry - 1.0, 58.0, 18.0),
                    src_info.tab,
                );
            }
        }
    }

    // 4. Message banner + primary confirm button
    let msg_y = cost_y + cost_h + 6.0;
    if !up.message.is_empty() {
        let last_ok = world
            .equipment_upgrade
            .last_result
            .as_ref()
            .is_some_and(|r| r.ok);
        let is_err = !up.confirm_enabled && !last_ok;
        draw_banner(ui, frame, (x, msg_y, w, 24.0), &up.message, is_err, "workshop.upgrade.msg");
    }

    let btn_y = y + h - 32.0;
    let mode = if is_forge {
        EquipmentUpgradeMode::ForgeArtifact
    } else {
        EquipmentUpgradeMode::Upgrade
    };
    let cta = if is_forge {
        xlqy_core::tr!("确认锻造神器")
    } else {
        xlqy_core::tr!("确认升级装备")
    };
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.upgrade.confirm",
            src: (x + w - 148.0, btn_y, 148.0, 28.0),
        },
        (cta, "workshop.upgrade.confirm", Capsule::Primary),
        up.confirm_enabled,
        UiEvent::EquipmentUpgrade(EquipmentUpgradeUiEvent::Confirm {
            target_template_id: up.target_template_id.clone(),
            mode,
        }),
    );
}
