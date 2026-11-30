use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::equipment_inlay::{EquipmentInlayRowView, EquipmentInlayUiEvent};
use xlqy_core::equipment_progression::RefineTier;
use xlqy_core::equipment_refine::EquipmentRefineUiEvent;
use xlqy_core::equipment_workshop::{
    EquipmentWorkshopUiEvent, MaterialSource, WorkshopView,
};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};

use super::{draw_banner, draw_source_pill, WINDOW};

fn tier_color(tier: Option<RefineTier>) -> Color32 {
    match tier {
        None => theme::LABEL_3,
        Some(RefineTier::White) => theme::LABEL,
        Some(RefineTier::Blue) => theme::IOS_BLUE,
        Some(RefineTier::Purple) => Color32::from_rgb(206, 138, 255),
        Some(RefineTier::Gold) => theme::IOS_ORANGE,
    }
}

pub(super) fn draw_refine(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &WorkshopView,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let (x, y, w, h) = src;
    let Some(rf) = view.refine.as_ref() else {
        fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 80.0), 10.0 * s, false);
        glass::text(
            ui,
            frame,
            (x, y, w, 80.0),
            (xlqy_core::tr!("正在读取洗练信息…"), 10.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };

    // 1. Refine lines (2 for 仙器, 3 for 神器) — side-by-side current vs candidate
    let lines_h = 148.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, lines_h), 10.0 * s, false);
    if rf.rows.is_empty() {
        glass::text(
            ui,
            frame,
            (x + 12.0, y, w - 24.0, lines_h),
            (
                xlqy_core::tr!("仅仙器（2条）与神器（3条）装备/坐骑可洗练"),
                10.5,
                theme::LABEL_2,
            ),
            Align2::CENTER_CENTER,
        );
    } else {
        glass::text(
            ui,
            frame,
            (x + 68.0, y + 6.0, 170.0, 16.0),
            (xlqy_core::tr!("当前属性"), 9.0, theme::LABEL_3),
            Align2::LEFT_CENTER,
        );
        glass::text(
            ui,
            frame,
            (x + 250.0, y + 6.0, w - 260.0, 16.0),
            (xlqy_core::tr!("本次洗出（保留后替换）"), 9.0, theme::LABEL_3),
            Align2::LEFT_CENTER,
        );
        for (i, line) in rf.rows.iter().take(3).enumerate() {
            let ry = y + 26.0 + i as f32 * 38.0;
            let lock_label = if line.locked {
                xlqy_core::tr!("已锁")
            } else {
                xlqy_core::tr!("锁定")
            };
            let lock_style = if line.locked { Capsule::Primary } else { Capsule::Neutral };
            glass::capsule_button(
                ui,
                frame,
                Place {
                    parent: WINDOW,
                    id: &format!("workshop.refine.lock.{}", line.index),
                    src: (x + 10.0, ry + 4.0, 48.0, 22.0),
                },
                (lock_label, "workshop.refine.lock", lock_style),
                line.lockable,
                UiEvent::EquipmentRefine(EquipmentRefineUiEvent::SetLocks(line.toggled_mask)),
            );
            let cur_rect = frame.rect(x + 66.0, ry + 2.0, 174.0, 26.0);
            ui.painter()
                .rect_filled(cur_rect, egui::CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
            glass::text(
                ui,
                frame,
                (x + 74.0, ry + 2.0, 158.0, 26.0),
                (&line.current, 10.0, tier_color(line.current_tier)),
                Align2::LEFT_CENTER,
            );
            let cand_rect = frame.rect(x + 248.0, ry + 2.0, w - 258.0, 26.0);
            ui.painter()
                .rect_filled(cand_rect, egui::CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
            let cand_txt = if line.candidate.is_empty() {
                xlqy_core::tr!("—").to_string()
            } else {
                line.candidate.clone()
            };
            glass::text(
                ui,
                frame,
                (x + 256.0, ry + 2.0, w - 274.0, 26.0),
                (&cand_txt, 10.0, tier_color(line.candidate_tier)),
                Align2::LEFT_CENTER,
            );
        }
    }

    // 2. Cost + pity card
    let info_y = y + lines_h + 6.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, info_y, w, 60.0), 10.0 * s, false);
    if !rf.cost_line.is_empty() {
        glass::text(
            ui,
            frame,
            (x + 12.0, info_y + 8.0, w - 88.0, 18.0),
            (&rf.cost_line, 10.0, theme::LABEL),
            Align2::LEFT_CENTER,
        );
        let src_info = MaterialSource::refine_stone();
        draw_source_pill(
            ui,
            frame,
            "workshop.refine.source",
            (x + w - 70.0, info_y + 7.0, 58.0, 20.0),
            src_info.tab,
        );
    }
    if !rf.pity_line.is_empty() {
        glass::text(
            ui,
            frame,
            (x + 12.0, info_y + 34.0, w - 24.0, 18.0),
            (&rf.pity_line, 9.2, theme::IOS_ORANGE),
            Align2::LEFT_CENTER,
        );
    }

    // 3. Message banner
    let msg_y = info_y + 66.0;
    if !rf.message.is_empty() {
        let is_err = !rf.roll_enabled && !rf.choice_enabled;
        draw_banner(ui, frame, (x, msg_y, w, 24.0), &rf.message, is_err, "workshop.refine.msg");
    }

    // 4. Bottom actions
    let btn_y = y + h - 32.0;
    if rf.choice_enabled {
        glass::capsule_button(
            ui,
            frame,
            Place {
                parent: WINDOW,
                id: "workshop.refine.keep",
                src: (x + w - 224.0, btn_y, 114.0, 28.0),
            },
            (xlqy_core::tr!("保留新属性"), "workshop.refine.keep", Capsule::Primary),
            true,
            UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Keep),
        );
        glass::capsule_button(
            ui,
            frame,
            Place {
                parent: WINDOW,
                id: "workshop.refine.discard",
                src: (x + w - 100.0, btn_y, 100.0, 28.0),
            },
            (xlqy_core::tr!("放弃"), "workshop.refine.discard", Capsule::Neutral),
            true,
            UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Discard),
        );
    } else {
        glass::capsule_button(
            ui,
            frame,
            Place {
                parent: WINDOW,
                id: "workshop.refine.roll",
                src: (x + w - 136.0, btn_y, 136.0, 28.0),
            },
            (xlqy_core::tr!("开始洗练"), "workshop.refine.roll", Capsule::Primary),
            rf.roll_enabled,
            UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Roll(rf.lock_mask)),
        );
    }
}

pub(super) fn draw_inlay(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &WorkshopView,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let (x, y, w, h) = src;
    let Some(inlay) = view.inlay.as_ref() else {
        fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 80.0), 10.0 * s, false);
        glass::text(
            ui,
            frame,
            (x, y, w, 80.0),
            (xlqy_core::tr!("正在读取宝石镶嵌列表…"), 10.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };

    // Filter bar + material source shortcut
    let bar_h = 26.0;
    let filter_label = if view.only_owned_gems {
        xlqy_core::tr!("✓ 仅看我有宝石的")
    } else {
        xlqy_core::tr!("仅看我有宝石的")
    };
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.inlay.filter",
            src: (x, y, 128.0, 22.0),
        },
        (
            filter_label,
            "workshop.inlay.filter",
            if view.only_owned_gems { Capsule::Primary } else { Capsule::Neutral },
        ),
        true,
        UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::ToggleOnlyOwnedGems),
    );
    glass::text(
        ui,
        frame,
        (x + 136.0, y, w - 210.0, 22.0),
        (xlqy_core::tr!("同属性可无限叠加，升级/锻造均保留"), 9.0, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );
    let src_info = MaterialSource::inlay_gem();
    draw_source_pill(
        ui,
        frame,
        "workshop.inlay.source",
        (x + w - 64.0, y, 64.0, 22.0),
        src_info.tab,
    );

    let mut list_top = y + bar_h + 4.0;
    if !inlay.message.is_empty() {
        draw_banner(
            ui,
            frame,
            (x, list_top, w, 22.0),
            &inlay.message,
            inlay.is_error,
            "workshop.inlay.msg",
        );
        list_top += 26.0;
    }

    let list_src: SourceRect = (x, list_top, w, (y + h - list_top).max(60.0));
    let list_rect = frame.rect(list_src.0, list_src.1, list_src.2, list_src.3);
    let visible_rows: Vec<&EquipmentInlayRowView> = inlay
        .rows
        .iter()
        .filter(|r| !view.only_owned_gems || r.gems_available > 0 || r.stacks > 0)
        .collect();

    if visible_rows.is_empty() {
        fx::paint_ios_card(ui.painter(), list_rect, 10.0 * s, false);
        glass::text(
            ui,
            frame,
            list_src,
            (
                xlqy_core::tr!("背包暂无对应属性宝石，可点右上「去获取」刷日常/宝箱"),
                10.0,
                theme::LABEL_3,
            ),
            Align2::CENTER_CENTER,
        );
        return;
    }

    ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        egui::ScrollArea::vertical()
            .id_salt("workshop-inlay-list")
            .max_height(list_rect.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0 * s;
                let width = ui.available_width() - 6.0 * s;
                for row in visible_rows {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, 28.0 * s), egui::Sense::hover());
                    draw_inlay_row(ui, frame, row, rect);
                }
            });
    });
}

fn draw_inlay_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    row: &EquipmentInlayRowView,
    rect: egui::Rect,
) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), rect, 7.0 * s, false);
    let (x, y, w, h) = frame.plane.source_rect(rect);
    let layer = if row.stacks > 0 {
        (xlqy_core::tr!("+{} ({}层)", row.total_bonus, row.stacks), theme::IOS_BLUE)
    } else {
        (xlqy_core::tr!("0层").to_string(), theme::LABEL_3)
    };
    let enough = row.gems_available >= row.next_cost;
    let gem_ink = if enough { theme::IOS_GREEN } else { theme::IOS_RED };
    let gems = format!("{} {}/{}", row.gem, row.gems_available, row.next_cost);
    let next = xlqy_core::tr!("下层+{}", row.next_bonus);
    glass::text(ui, frame, (x + 8.0, y, 76.0, h), (&row.stat_label, 9.8, theme::LABEL), Align2::LEFT_CENTER);
    glass::text(ui, frame, (x + 86.0, y, 76.0, h), (&layer.0, 9.2, layer.1), Align2::LEFT_CENTER);
    glass::text(ui, frame, (x + 164.0, y, 60.0, h), (&next, 9.0, theme::LABEL_2), Align2::LEFT_CENTER);
    glass::text(ui, frame, (x + 226.0, y, w - 294.0, h), (&gems, 9.0, gem_ink), Align2::LEFT_CENTER);
    let btn_src: SourceRect = (x + w - 64.0, y + 3.0, 58.0, h - 6.0);
    let btn_screen = frame.rect(btn_src.0, btn_src.1, btn_src.2, btn_src.3);
    let label = if row.can_inlay {
        xlqy_core::tr!("镶嵌")
    } else if enough {
        xlqy_core::tr!("不可用")
    } else {
        xlqy_core::tr!("不足")
    };
    if ui.clip_rect().contains_rect(btn_screen) {
        let id = format!("workshop.inlay.row.{}", row.stat.wire());
        glass::capsule_button(
            ui,
            frame,
            Place { parent: WINDOW, id: &id, src: btn_src },
            (label, "workshop.inlay.action", Capsule::Primary),
            row.can_inlay,
            UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Inlay(row.stat)),
        );
    }
}
