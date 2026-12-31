//! Menu.cpp `m_Server`: the top-left 88x12 label at (3,3) with the hint
//! 服务器/时间/网速. A click runs `KmMenu::Server()`, cycling `m_ShowWhat`
//! 0 → 1 → 2 → 0: the server-list entry name, the local `%d月%d日 %02d:%02d`
//! time, and `PING：%dms`. View 0 is the default, like the original.

pub(super) mod local_time;
#[cfg(test)]
mod tests;

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::{tooltip, HudFrame};
pub(crate) use local_time::LocalClock;

/// Menu.cpp GetServerName shows the selected server-list entry. The remake
/// has no server list, so view 0 shows a neutral label instead of inventing
/// a server name.
#[cfg(test)]
pub(crate) const SERVER_LABEL: &str = "仙侣奇缘";
const HINT: &str = "服务器/时间/网速";
const ID: &str = "hud.top.server";
const SOURCE_RECT: (f32, f32, f32, f32) = (3.0, 3.0, 88.0, 12.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ServerLabelView {
    #[default]
    Server,
    Time,
    Ping,
}

impl ServerLabelView {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Server => Self::Time,
            Self::Time => Self::Ping,
            Self::Ping => Self::Server,
        }
    }
}

pub(crate) fn time_text(clock: LocalClock) -> String {
    xlqy_core::tr!(
        "{}月{}日 {:02}:{:02}",
        clock.month, clock.day, clock.hour, clock.minute
    )
}

pub(crate) fn ping_text(ping_ms: Option<u32>) -> String {
    match ping_ms {
        Some(ms) => format!("PING：{ms}ms"),
        None => "PING：--".into(),
    }
}

pub(crate) fn label_text(
    view: ServerLabelView,
    clock: impl FnOnce() -> LocalClock,
    ping_ms: Option<u32>,
) -> String {
    match view {
        ServerLabelView::Server => xlqy_core::tr!("仙侣奇缘").into(),
        ServerLabelView::Time => time_text(clock()),
        ServerLabelView::Ping => ping_text(ping_ms),
    }
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    draw_with(
        ui,
        frame,
        crate::runtime::latency::latest_ms(),
        local_time::now,
    );
}

/// The view index is menu-local state, like `KmMenu::m_ShowWhat`: it lives
/// in egui memory for this context, not in the game model.
fn draw_with(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    ping_ms: Option<u32>,
    clock: impl FnOnce() -> LocalClock,
) {
    let memory = egui::Id::new("hud.top.server.view");
    let (x, y, width, height) = SOURCE_RECT;
    let rect = frame.rect(x, y, width, height);
    let response = frame.interact(ui, ID, rect);
    let mut view = ui
        .data(|data| data.get_temp::<ServerLabelView>(memory))
        .unwrap_or_default();
    if response.clicked() {
        view = view.next();
        ui.data_mut(|data| data.insert_temp(memory, view));
    }
    let value = label_text(view, clock, ping_ms);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::WHITE,
    );
    frame.record(
        ID,
        "hud.top",
        UiNodeKind::Text,
        SOURCE_RECT,
        vec![UiPaintTrace::Text {
            value,
            role: ID.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        Some("cycle_server_label"),
    );
    tooltip::show(ui, frame, ID, "hud.top", xlqy_core::i18n::tr_ui(HINT), &response, false);
}
