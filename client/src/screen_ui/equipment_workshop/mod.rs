//! Unified 欧冶子「神兵工坊」5-in-1 glass workbench (`screen_ui::glass`).
//!
//! Replaces the legacy 317×226 black `KmChoice` upgrade/refine popups with one
//! spacious, clear window containing:
//! - Left column: direct selector for worn equipment/mounts and bag equipment
//! - Top segmented bar: 强化 / 升级 / 锻造神器 / 洗练 / 镶嵌
//! - Right workspace: contextual preview, material sources, and controls
//! - Bottom resource bar: gold, numen, enhance gems, refine stones, shards

mod enhance_tab;
mod refine_inlay_tab;
mod selector;
#[cfg(test)]
mod tests;
mod upgrade_tab;

use bevy_egui::egui::{self, Align2, Color32, CornerRadius};
use xlqy_core::activity_hub::ActivityTab;
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::equipment_workshop::{EquipmentWorkshopUiEvent, WorkshopTab, WorkshopView};
use xlqy_core::{UiEvent, WorldSnapshot};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place, Segment, SourceRect};
use crate::screen_ui::inventory::paint_item_tooltip;
use crate::screen_ui::root::SourcePlane;

pub const WINDOW: &str = "equipment-workshop";
/// Centered 680×488 sheet in the 800×600 source plane.
pub const SHEET: SourceRect = (60.0, 48.0, 680.0, 488.0);
const PAD: f32 = 14.0;
const LEFT_W: f32 = 204.0;
const GAP: f32 = 12.0;

pub(super) fn class_color(item_class: i64) -> Color32 {
    match item_class {
        1 => theme::IOS_GREEN,
        2 => theme::IOS_BLUE,
        3 => Color32::from_rgb(206, 138, 255),
        4 => theme::IOS_ORANGE,
        _ => theme::LABEL_2,
    }
}

pub(super) fn draw_icon(ui: &egui::Ui, icon: &str, rect: egui::Rect) {
    if icon.is_empty() {
        return;
    }
    let uri = crate::runtime_config::asset_urls::asset_url(icon);
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

/// Compact `[去获取]` pill shown beside any short material.
pub(super) fn draw_source_pill(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    tab: ActivityTab,
) {
    let place = Place { parent: WINDOW, id, src };
    let ev = UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::JumpMaterialSource(tab));
    glass::capsule_button(
        ui,
        frame,
        place,
        (xlqy_core::tr!("去获取"), "workshop.source", Capsule::Neutral),
        true,
        ev,
    );
}

pub(super) fn draw_banner(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    src: SourceRect,
    text: &str,
    is_error: bool,
    id: &str,
) {
    if text.is_empty() {
        return;
    }
    let (fill, ink) = if is_error {
        (theme::IOS_RED_SOFT, theme::IOS_RED)
    } else {
        (theme::IOS_GREEN_SOFT, theme::IOS_GREEN)
    };
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter()
        .rect_filled(rect, CornerRadius::same((7.0 * frame.plane.scale) as u8), fill);
    glass::text(
        ui,
        frame,
        (src.0 + 10.0, src.1, src.2 - 20.0, src.3),
        (text, 9.5, ink),
        Align2::LEFT_CENTER,
    );
    frame.record(
        id,
        WINDOW,
        UiNodeKind::Text,
        src,
        vec![glass::text_trace(text, id, 9.5, ink)],
        None,
    );
}

fn hammer_glyph(painter: &egui::Painter, center: egui::Pos2, r: f32, ink: Color32) {
    theme::paint_shortcut_icon(painter, ActivityShortcut::Main, center, r, ink);
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    world: &WorldSnapshot,
    view: &WorkshopView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new(egui::Id::new("equipment-workshop-window"))
        .order(egui::Order::Tooltip)
        .fixed_pos(sheet.min)
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, world, view, sheet);
        });
}

fn draw_inside(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    view: &WorkshopView,
    sheet: egui::Rect,
) {
    let (wx, wy, ww, wh) = SHEET;
    frame.claim_surface(ui, WINDOW, sheet);
    frame.record(
        WINDOW,
        "ui.screen-tree",
        UiNodeKind::Window,
        SHEET,
        Vec::new(),
        Some("screen_input_capture"),
    );
    glass::paint_sheet(ui, frame, SHEET);

    // Header + help '?' button + circular '×' close button
    glass::header(
        ui,
        frame,
        glass::Header {
            parent: WINDOW,
            window: SHEET,
            icon: Some(hammer_glyph),
            title: xlqy_core::tr!("欧冶子 · 神兵工坊"),
            subtitle: (
                xlqy_core::tr!("强化星级、宝石镶嵌在装备升级中 100% 保留"),
                theme::IOS_GREEN,
            ),
            close_id: "workshop.close",
            close: UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::Close),
        },
    );
    let help_btn: SourceRect = (wx + ww - 84.0, wy + 14.0, 42.0, 22.0);
    let help_label = if view.show_help {
        xlqy_core::tr!("返回")
    } else {
        xlqy_core::tr!("说明")
    };
    glass::capsule_button(
        ui,
        frame,
        Place { parent: WINDOW, id: "workshop.help", src: help_btn },
        (help_label, "workshop.help", Capsule::Neutral),
        true,
        UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::ToggleHelp),
    );

    // Top segmented bar (hide retired Forge & Refine tabs in XLQY 3.0)
    let tab_src: SourceRect = (wx + PAD, wy + 48.0, ww - PAD * 2.0, 26.0);
    let segments = WorkshopTab::ALL
        .into_iter()
        .filter(|tab| !matches!(tab, WorkshopTab::Forge | WorkshopTab::Refine))
        .map(|tab| Segment {
            id: format!("workshop.tab.{}", tab.id()),
            label: tab.label(),
            selected: view.active_tab == tab,
            event: UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::SelectTab(tab)),
        })
        .collect();
    glass::segmented(ui, frame, (WINDOW, "workshop.tab"), tab_src, segments);

    // Body area between tab bar and bottom resource bar
    let body_y = wy + 82.0;
    let body_h = wh - 82.0 - 34.0;
    let left_src: SourceRect = (wx + PAD, body_y, LEFT_W, body_h);
    let right_x = wx + PAD + LEFT_W + GAP;
    let right_w = ww - PAD * 2.0 - LEFT_W - GAP;
    let right_src: SourceRect = (right_x, body_y, right_w, body_h);

    let hovered_tooltip = selector::draw(ui, frame, world, view, left_src);

    if view.show_help {
        draw_help_panel(ui, frame, right_src);
    } else if view.craft_cluttered {
        draw_cluttered_notice(ui, frame, right_src);
    } else {
        draw_workspace_header(ui, frame, view, (right_src.0, right_src.1, right_src.2, 46.0));
        let content_src: SourceRect = (right_src.0, right_src.1 + 52.0, right_src.2, right_src.3 - 52.0);
        match view.active_tab {
            WorkshopTab::Enhance => enhance_tab::draw(ui, frame, view, content_src),
            WorkshopTab::Upgrade | WorkshopTab::Forge => {
                upgrade_tab::draw(ui, frame, world, view, content_src)
            }
            WorkshopTab::Refine => refine_inlay_tab::draw_refine(ui, frame, view, content_src),
            WorkshopTab::Inlay => refine_inlay_tab::draw_inlay(ui, frame, view, content_src),
        }
    }

    draw_resource_bar(ui, frame, view, (wx + PAD, wy + wh - 28.0, ww - PAD * 2.0, 22.0));

    if let Some((anchor, tooltip)) = hovered_tooltip {
        paint_item_tooltip(ui, frame, anchor, &tooltip, "workshop", WINDOW);
    }
}

fn draw_workspace_header(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &WorkshopView,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, src.3), 10.0 * s, false);
    let Some(item) = view.selected_item.as_ref() else {
        glass::text(
            ui,
            frame,
            (src.0 + 12.0, src.1, src.2 - 24.0, src.3),
            (xlqy_core::tr!("请在左侧点击一件已穿戴或背包装备开始打造"), 10.5, theme::LABEL_2),
            Align2::LEFT_CENTER,
        );
        return;
    };
    let icon_rect = frame.rect(src.0 + 8.0, src.1 + 6.0, 34.0, 34.0);
    ui.painter().rect_filled(icon_rect, CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
    draw_icon(ui, &item.icon, icon_rect);
    let title = if item.star > 0 {
        format!("{}  +{}★", item.name, item.star)
    } else {
        item.name.clone()
    };
    let ink = class_color(item.item_class);
    glass::text(
        ui,
        frame,
        (src.0 + 50.0, src.1 + 6.0, src.2 - 120.0, 17.0),
        (&title, 12.0, ink),
        Align2::LEFT_CENTER,
    );
    let meta = if item.mount_tier > 0 {
        xlqy_core::tr!(
            "{}级 · {} · 坐骑{}阶 · 洗练{}条 · 宝石{}层",
            item.required_level,
            item.class_label,
            item.mount_tier,
            item.refine_count,
            item.inlay_total
        )
    } else {
        xlqy_core::tr!(
            "{}级 · {} · 洗练{}条 · 宝石{}层",
            item.required_level,
            item.class_label,
            item.refine_count,
            item.inlay_total
        )
    };
    glass::text(
        ui,
        frame,
        (src.0 + 50.0, src.1 + 24.0, src.2 - 120.0, 15.0),
        (&meta, 9.5, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );
    let tag_rect = frame.rect(src.0 + src.2 - 64.0, src.1 + 13.0, 54.0, 20.0);
    glass::paint_capsule(ui.painter(), tag_rect, 10.0 * s, theme::IOS_BLUE_SOFT);
    glass::text(
        ui,
        frame,
        (src.0 + src.2 - 64.0, src.1 + 13.0, 54.0, 20.0),
        (item.origin_label, 9.0, theme::IOS_BLUE),
        Align2::CENTER_CENTER,
    );
}

fn draw_cluttered_notice(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, src: SourceRect) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, 110.0), 10.0 * s, false);
    glass::paragraph(
        ui,
        frame,
        (src.0 + 14.0, src.1 + 16.0, src.2 - 28.0, 44.0),
        (
            xlqy_core::tr!("生活技能栏中已有多个或非装备物品，请先清空回背包后再使用神兵工坊。"),
            10.5,
            theme::IOS_ORANGE,
        ),
    );
    glass::capsule_button(
        ui,
        frame,
        Place {
            parent: WINDOW,
            id: "workshop.clear-craft",
            src: (src.0 + 14.0, src.1 + 68.0, 130.0, 26.0),
        },
        (xlqy_core::tr!("一键移回背包"), "workshop.clear", Capsule::Primary),
        true,
        UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::ClearCraftToBag),
    );
}

fn draw_help_panel(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, src: SourceRect) {
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, src.3), 10.0 * s, false);
    let tips = [
        xlqy_core::tr!("装备成长顺序：1.野外打怪与稀有首领掉落极品词条装备（神器纯靠掉落） → 2.强化升星（保留原版读条与自动冲星） → 3.镶嵌宝石与按需 24h 限时附魔。"),
        xlqy_core::tr!("强化上限按品阶解锁：法器 3★、宝器 5★、仙器 7★、神器 16★；失败绝不碎装并累计 200 点必成保底。"),
        xlqy_core::tr!("直接点选已穿戴装备即可操作，切换装备或关闭工坊会自动穿回原位。"),
        xlqy_core::tr!("宠物与装备共用同一套强化宝石升星流程，另外支持宠物升华、兽魂石提资质、灵泉露回血与坐骑灵羽升阶。"),
        xlqy_core::tr!("单件 24h 附魔消耗华东刷怪与采集材料，独立生效 24 小时，适合抢大首领与冲通天榜。"),
        xlqy_core::tr!("材料主要来源：华东挂机/采集（附魔材）、华中手打（强化宝石/极品装）、通天塔（强化宝石/天兽令）、灵兽谷/御风台（兽魂石/灵泉露/坐骑灵羽）。"),
    ];
    glass::text(
        ui,
        frame,
        (src.0 + 14.0, src.1 + 10.0, src.2 - 28.0, 18.0),
        (xlqy_core::tr!("神兵工坊 · 装备提升速查"), 12.0, theme::IOS_ORANGE),
        Align2::LEFT_CENTER,
    );
    for (idx, tip) in tips.iter().enumerate() {
        let y = src.1 + 36.0 + idx as f32 * 52.0;
        glass::paragraph(
            ui,
            frame,
            (src.0 + 14.0, y, src.2 - 28.0, 48.0),
            (tip, 10.0, theme::LABEL),
        );
    }
}

fn draw_resource_bar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &WorkshopView,
    src: SourceRect,
) {
    let r = view.resources;
    let money_zh = xlqy_core::v3_ui::format_money_zh(r.gold);
    let line = xlqy_core::tr!(
        "钱 {}  ·  元神 {}  ·  强化宝石 {}",
        money_zh,
        r.numen,
        r.enhance_gems
    );
    glass::text(ui, frame, src, (&line, 9.5, theme::LABEL_2), Align2::LEFT_CENTER);
}
