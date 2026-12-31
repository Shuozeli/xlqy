//! XLQY 3.0 「灵气滤鼎 · 丹器工坊」 UI (Seawater-Filter instant purification,
//! 6-track player alchemy/talisman/repair-kit crafting, 0-money pure-material
//! equipment repair, and Category-C per-character daily output cap tracker).

mod equip_tab;
mod forge_cast;
mod pet_mount_tab;
mod repair_tab;
mod tabs;
#[cfg(test)]
mod tests;

use crate::screen_ui::guide_link;
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke};
use xlqy_core::v3_ui::{V3ActionRequest, V3LiveState};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

pub const WINDOW: SourceRect = (74.0, 32.0, 652.0, 496.0);
const PARENT: &str = "window.V3AlchemyFilter";

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub fn draw(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    player_money: u64,
    server_feedback: Option<(bool, &str)>,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let now = ctx.input(|i| i.time);
    draw_with_world(
        ctx,
        plane,
        None,
        live,
        player_money,
        server_feedback,
        now,
        state,
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_with_world(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    player_money: u64,
    server_feedback: Option<(bool, &str)>,
    now: f64,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    forge_cast::tick_forge_cast(ctx, world, state, now, events);

    let wp = plane.place_window(WINDOW);
    let rect = wp.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.alchemy_filter"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            draw_inside_with_world(ui, &mut frame, world, live, player_money, server_feedback, now, state);
        });
}

#[cfg(test)]
pub(crate) fn draw_inside(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    live: Option<&V3LiveState>,
    player_money: u64,
    server_feedback: Option<(bool, &str)>,
    state: &mut V3HudState,
) {
    let now = ui.ctx().input(|i| i.time);
    draw_inside_with_world(ui, frame, None, live, player_money, server_feedback, now, state);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_inside_with_world(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    player_money: u64,
    server_feedback: Option<(bool, &str)>,
    now: f64,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    let _ = frame.interact(ui, PARENT, stage_rect);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), None);

    glass::paint_sheet(ui, frame, WINDOW);

    // Header
    glass::label(
        ui,
        frame,
        (wx + 18.0, wy + 10.0, 260.0, 17.0),
        xlqy_core::tr!("神兵丹器工坊"),
        13.5,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (wx + 18.0, wy + 28.0, 440.0, 13.0),
        xlqy_core::tr!("装备读条强化与加成 · 宠骑任选养成 · 炼丹制符 · 滤鼎提纯 · 装备修理"),
        8.6,
        theme::LABEL_2,
    );

    let title_src = (wx + 18.0, wy + 10.0, 260.0, 17.0);
    let topic = xlqy_core::guide_links::topic_of_workshop(state.alchemy_tab, state.workshop_equip_subtab);
    guide_link::after_title(ui, frame, PARENT, topic, title_src, (xlqy_core::tr!("神兵丹器工坊"), 13.5));

    // Right header: current money readout + close button
    let money_txt = xlqy_core::tr!("{} 钱", xlqy_core::v3_ui::format_money_zh(player_money));
    glass::text(
        ui,
        frame,
        (wx + ww - 180.0, wy + 12.0, 136.0, 20.0),
        (&money_txt, 10.2, theme::GOLD_BRIGHT),
        Align2::RIGHT_CENTER,
    );

    let close_src: SourceRect = (wx + ww - 34.0, wy + 12.0, 22.0, 22.0);
    let close_rect = frame.rect(close_src.0, close_src.1, close_src.2, close_src.3);
    let cresp = frame.interact(ui, "v3.alchemy.close", close_rect);
    ui.painter().circle_filled(
        close_rect.center(),
        11.0 * s,
        if cresp.hovered() {
            theme::rgba(214, 176, 98, 66)
        } else {
            theme::PILL_NEUTRAL
        },
    );
    ui.painter().circle_stroke(
        close_rect.center(),
        11.0 * s,
        Stroke::new(0.85, theme::GLASS_EDGE),
    );
    theme::paint_close_x(ui.painter(), close_rect.center(), 3.6 * s, theme::GOLD_TITLE);
    if cresp.clicked() {
        state.alchemy_open = false;
    }
    frame.record("v3.alchemy.close", PARENT, UiNodeKind::Button, close_src, Vec::new(), None);

    // 5 Unified Top Navigation Tabs (preserving tab codes 0/1/2 for existing tests!)
    let tab_y = wy + 46.0;
    let tab_defs: [(u8, &str, &str); 5] = [
        (3, "v3.alchemy.tab.equip", xlqy_core::tr!("装备强化")),
        (4, "v3.alchemy.tab.pet_mount", xlqy_core::tr!("宠骑养成")),
        (1, "v3.alchemy.tab.craft", xlqy_core::tr!("炼丹制符")),
        (0, "v3.alchemy.tab.filter", xlqy_core::tr!("灵气滤鼎")),
        (2, "v3.alchemy.tab.repair", xlqy_core::tr!("修理与额度")),
    ];
    let tab_w = (ww - 36.0 - 24.0) / 5.0;
    for (pos, (tab_code, id, lbl)) in tab_defs.into_iter().enumerate() {
        let tx = wx + 18.0 + pos as f32 * (tab_w + 6.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            id,
            (tx, tab_y, tab_w, 24.0),
            lbl,
            state.alchemy_tab == tab_code,
            true,
        ) {
            state.alchemy_tab = tab_code;
            state.forge.stop();
            frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
        }
    }

    // Separator
    let sep = frame.rect(wx + 16.0, wy + 76.0, ww - 32.0, 1.0);
    ui.painter().line_segment(
        [Pos2::new(sep.left(), sep.top()), Pos2::new(sep.right(), sep.top())],
        Stroke::new(0.85, theme::SEPARATOR),
    );

    // Body content
    match state.alchemy_tab {
        3 => equip_tab::draw_equip_tab(ui, frame, world, live, now, state),
        4 => pet_mount_tab::draw_pet_mount_tab(ui, frame, world, live, now, state),
        0 => tabs::draw_filter_tab(ui, frame, world, live, state),
        1 => tabs::draw_alchemy_tab(ui, frame, world, live, state),
        _ => repair_tab::draw_repair_and_caps_tab(ui, frame, live),
    }

    // Bottom live server feedback strip
    let fb_src: SourceRect = (wx + 16.0, wy + wh - 28.0, ww - 32.0, 20.0);
    let fb_rect = frame.rect(fb_src.0, fb_src.1, fb_src.2, fb_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        fb_rect,
        6.0 * s,
        theme::WELL_BG,
        theme::CARD_EDGE,
        Color32::TRANSPARENT,
        0.8,
    );
    let (fb_txt, fb_col) = match server_feedback {
        Some((ok, msg)) => (msg, if ok { theme::IOS_GREEN } else { theme::IOS_ORANGE }),
        None => (
            xlqy_core::tr!("催化液与炼丹真火可在藏珍阁购买"),
            theme::LABEL_2,
        ),
    };
    glass::label(
        ui,
        frame,
        (fb_src.0 + 10.0, fb_src.1 + 3.0, fb_src.2 - 20.0, 14.0),
        fb_txt,
        8.4,
        fb_col,
    );
}

pub(super) fn badge_pill(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    src: SourceRect,
    label: &str,
    fg: Color32,
    bg: Color32,
) {
    let s = frame.plane.scale;
    let r = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter()
        .rect_filled(r, CornerRadius::same((4.0 * s) as u8), bg);
    glass::text(ui, frame, src, (label, 8.0, fg), Align2::CENTER_CENTER);
}
