//! Top-right in-map timed secret-realm countdown pill (`灵材秘境 剩余 HH:MM:SS [续时]`).

use bevy_egui::egui::{self, Align2, Color32, Stroke};
use xlqy_testkit::UiNodeKind;

use super::HudFrame;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass;
use crate::screen_ui::v3_panels::V3HudState;

const PILL_WIDTH: f32 = 176.0;
const PILL_HEIGHT: f32 = 22.0;

/// Draw the timed secret-realm countdown pill right below the minimap when the
/// player is currently inside an active timed realm. Returns vertical space used.
pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    current_map: &str,
    top_y: f32,
    now_secs: f64,
    v3: &mut V3HudState,
) -> f32 {
    if v3.timed_realm_map.is_empty() || v3.timed_realm_map != current_map {
        return 0.0;
    }
    let rem = v3.live_timed_realm_remaining(now_secs);
    let accent = if rem < 60 {
        Color32::from_rgb(235, 77, 75)
    } else if rem < 300 {
        Color32::from_rgb(245, 166, 35)
    } else {
        theme::IOS_TEAL
    };
    let x = 800.0 - PILL_WIDTH - 4.0;
    let src = (x, top_y, PILL_WIDTH, PILL_HEIGHT);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let s = frame.plane.scale;
    ui.painter().rect(
        rect,
        6.0 * s,
        Color32::from_rgba_unmultiplied(18, 24, 30, 220),
        Stroke::new(1.0, accent),
        egui::StrokeKind::Inside,
    );
    frame.record(
        "hud.timed_realm",
        "ui.screen-tree",
        UiNodeKind::Panel,
        src,
        Vec::new(),
        None,
    );
    let hms = xlqy_core::v3_ui::format_hms_countdown(rem);
    let text = xlqy_core::tr!("{} 剩余 {}", xlqy_core::i18n::display_name(current_map), hms);
    glass::text(
        ui,
        frame,
        (x + 6.0, top_y, PILL_WIDTH - 44.0, PILL_HEIGHT),
        (&text, 9.4, accent),
        Align2::LEFT_CENTER,
    );

    let btn_src = (x + PILL_WIDTH - 36.0, top_y + 2.0, 32.0, PILL_HEIGHT - 4.0);
    let btn_rect = frame.rect(btn_src.0, btn_src.1, btn_src.2, btn_src.3);
    let resp = frame.interact(ui, "hud.timed_realm.renew", btn_rect);
    ui.painter().rect(
        btn_rect,
        4.0 * s,
        accent,
        Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        btn_src,
        (xlqy_core::tr!("续时"), 9.0, Color32::from_rgb(16, 20, 24)),
        Align2::CENTER_CENTER,
    );
    frame.record(
        "hud.timed_realm.renew",
        "hud.timed_realm",
        UiNodeKind::Button,
        btn_src,
        Vec::new(),
        None,
    );
    if resp.clicked() {
        v3.open_secret_realm();
    }
    PILL_HEIGHT + 4.0
}
