//! XLQY 3.0 「仙坛灵宝 · 外观衣橱」 panel (Desktop/Web Bevy egui).
//!
//! Coordinates the Live Preview Stage (`stage.rs`), Gear & Aura tabs
//! (`tabs_gear.rs`), and Mount / Pet / Gold-Only Exclusive tabs
//! (`tabs_companions.rs`).

mod preview;
mod preview_paint;
mod stage;
mod tabs_companions;
mod tabs_gear;

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::V3LiveState;
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{glass_pill_button, paint_modal_header, V3HudState};

/// Centered inside the 800×600 source plane, matching `titles_ui::WINDOW`.
pub const WINDOW: SourceRect = (74.0, 26.0, 652.0, 496.0);
pub(super) const PARENT: &str = "window.V3Wardrobe";

#[allow(clippy::too_many_arguments)]
pub fn draw_wardrobe_sheet(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: &WorldSnapshot,
    state: &mut V3HudState,
    live: Option<&V3LiveState>,
    server_msg: Option<&(bool, String)>,
    now: f64,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    ctx.request_repaint();

    let wp = plane.place_window(WINDOW);
    let rect = wp.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
    let wardrobe = live
        .and_then(|s| s.wardrobe.clone())
        .unwrap_or_default();
    state.wardrobe_draft.sync_from_equipped(&wardrobe);
    state.wardrobe_hovered_pet = None;
    let gold = world.char.gold.max(0) as u64;

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.wardrobe"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let _ = frame.interact(ui, PARENT, rect);
            frame.record(
                PARENT,
                "ui.screen-tree",
                UiNodeKind::Window,
                WINDOW,
                Vec::new(),
                None,
            );
            glass::paint_sheet(ui, &frame, WINDOW);
            paint_modal_header(
                ui,
                &mut frame,
                PARENT,
                WINDOW,
                xlqy_core::tr!("仙坛灵宝 · 外观衣橱"),
                xlqy_core::tr!("按次纯「钱」幻化 · 恢复默认免费 · 典藏永久收藏"),
                theme::IOS_PURPLE,
                theme::IOS_ORANGE,
                "v3.wardrobe.close",
                &mut state.wardrobe_open,
                None,
            );

            // Unified Altar/Titles/Wardrobe header switcher pills
            if glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.altar.switch.gacha",
                (WINDOW.0 + WINDOW.2 - 190.0, WINDOW.1 + 14.0, 72.0, 22.0),
                xlqy_core::tr!("万兽仙坛"),
                false,
                true,
            ) {
                state.open_altar_tab(0);
            }
            if glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.altar.switch.titles",
                (WINDOW.0 + WINDOW.2 - 114.0, WINDOW.1 + 14.0, 68.0, 22.0),
                xlqy_core::tr!("称号殿"),
                false,
                true,
            ) {
                state.open_altar_tab(1);
            }

            // Right column: 5 sub-tab pills (drawn before stage so pet hover updates live!)
            let tabs: [(u8, &str, &str); 5] = [
                (0, "v3.wardrobe.tab.gear", xlqy_core::tr!("时装武器")),
                (1, "v3.wardrobe.tab.aura", xlqy_core::tr!("光环染色")),
                (2, "v3.wardrobe.tab.mount", xlqy_core::tr!("坐骑幻化")),
                (3, "v3.wardrobe.tab.pet", xlqy_core::tr!("宠物幻化")),
                (4, "v3.wardrobe.tab.exclusive", xlqy_core::tr!("典藏限定")),
            ];
            let rx = WINDOW.0 + 236.0;
            let ty = WINDOW.1 + 52.0;
            for (idx, (tab_id, node_id, label)) in tabs.into_iter().enumerate() {
                let x = rx + (idx as f32) * 80.0;
                if glass_pill_button(
                    ui,
                    &mut frame,
                    PARENT,
                    node_id,
                    (x, ty, 76.0, 22.0),
                    label,
                    state.wardrobe_tab == tab_id,
                    true,
                ) {
                    state.wardrobe_tab = tab_id;
                }
            }

            match state.wardrobe_tab {
                0 => tabs_gear::draw_gear_tab(ui, &mut frame, &mut state.wardrobe_draft, &wardrobe),
                1 => tabs_gear::draw_aura_tab(ui, &mut frame, &mut state.wardrobe_draft, &wardrobe),
                2 => tabs_companions::draw_mount_tab(
                    ui,
                    &mut frame,
                    world,
                    &mut state.wardrobe_draft,
                    &wardrobe,
                ),
                3 => tabs_companions::draw_pet_tab(ui, &mut frame, state, &wardrobe),
                _ => tabs_companions::draw_exclusive_tab(
                    ui,
                    &mut frame,
                    &mut state.wardrobe_draft,
                    &wardrobe,
                ),
            }

            // Left column: Live animated preview stage & confirm controls
            stage::draw_stage(ui, &mut frame, world, state, &wardrobe, gold, now);

            if let Some((ok, msg)) = server_msg {
                if !msg.is_empty() {
                    let s = frame.plane.scale;
                    let bar: SourceRect =
                        (WINDOW.0 + 236.0, WINDOW.1 + WINDOW.3 - 28.0, 400.0, 18.0);
                    let r = frame.rect(bar.0, bar.1, bar.2, bar.3);
                    let col = if *ok { theme::IOS_GREEN } else { theme::IOS_ORANGE };
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same((6.0 * s) as u8),
                        Color32::from_rgba_unmultiplied(18, 24, 34, 185),
                    );
                    ui.painter().rect_stroke(
                        r,
                        CornerRadius::same((6.0 * s) as u8),
                        Stroke::new(0.8 * s, col),
                        StrokeKind::Inside,
                    );
                    glass::text(ui, &frame, bar, (msg.as_str(), 8.8, col), Align2::CENTER_CENTER);
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_option_tile(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    title: &str,
    subtitle: &str,
    equipped: bool,
    previewed: bool,
    swatch: Option<[u8; 3]>,
) -> (bool, bool) {
    let s = frame.plane.scale;
    let r = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, r);
    let bg = if previewed && !equipped {
        theme::rgba(190, 126, 255, 48)
    } else if equipped {
        theme::rgba(246, 200, 96, 46)
    } else if resp.hovered() {
        theme::rgba(255, 255, 255, 24)
    } else {
        theme::WELL_BG
    };
    let border = if previewed && !equipped {
        Color32::from_rgb(220, 168, 255)
    } else if equipped {
        theme::GOLD_BRIGHT
    } else if resp.hovered() {
        theme::GLASS_SPECULAR
    } else {
        theme::GLASS_EDGE
    };
    ui.painter()
        .rect_filled(r, CornerRadius::same((7.0 * s) as u8), bg);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same((7.0 * s) as u8),
        Stroke::new(if previewed || equipped { 1.2 * s } else { 0.8 * s }, border),
        StrokeKind::Inside,
    );
    if let Some([cr, cg, cb]) = swatch {
        let dot_center = egui::Pos2::new(r.left() + 11.0 * s, r.center().y);
        ui.painter()
            .circle_filled(dot_center, 5.2 * s, Color32::from_rgb(cr, cg, cb));
        ui.painter().circle_stroke(
            dot_center,
            5.2 * s,
            Stroke::new(0.8 * s, Color32::WHITE),
        );
    }
    let text_x = if swatch.is_some() { src.0 + 20.0 } else { src.0 + 6.0 };
    let text_w = (src.2 - (text_x - src.0) - 4.0).max(20.0);
    let fg = if previewed && !equipped {
        Color32::from_rgb(238, 206, 255)
    } else if equipped {
        theme::GOLD_BRIGHT
    } else {
        theme::LABEL
    };
    glass::label(ui, frame, (text_x, src.1 + 3.0, text_w, 13.0), title, 9.2, fg);
    if !subtitle.is_empty() {
        let sub_fg = if previewed && !equipped {
            Color32::from_rgb(232, 186, 255)
        } else if equipped {
            theme::IOS_GREEN
        } else {
            theme::LABEL_2
        };
        glass::label(
            ui,
            frame,
            (text_x, src.1 + 16.0, text_w, 11.0),
            subtitle,
            7.8,
            sub_fg,
        );
    }
    frame.record(id, PARENT, UiNodeKind::Button, src, Vec::new(), None);
    (resp.clicked(), resp.hovered())
}
