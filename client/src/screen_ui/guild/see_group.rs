//! Source `SeeGroup.cpp`: read-only inspection window for another player's
//! guild (`WorldSnapshot::inspected_guild`). It reuses the Menpai panel
//! `帮派界面.img` at `(150,50)` with its value, notice and member columns.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::{layout, widgets};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane, source_text};

pub(super) const RECT: (f32, f32, f32, f32) = layout::WINDOW;
const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
/// SeeGroup.cpp `m_Message (20,55,281,106)` and `m_Member (20,181,441,125)`
/// with 14-pixel lines; member columns 135/150/145 (name, 职位, 称号).
const NOTICES: (f32, f32) = (170.0, 105.0);
const NOTICE_ROWS: usize = 7;
const MEMBERS: (f32, f32) = (170.0, 231.0);
const MEMBER_ROWS: usize = 8;
const MEMBER_COLUMNS: [(f32, f32); 3] = [(170.0, 135.0), (305.0, 150.0), (455.0, 145.0)];

/// SeeGroup.cpp 加入 `(115,328,98,20)` and 邀请 `(274,328,98,20)` on the
/// panel at `(150,50)`, as absolute source-plane rectangles.
pub(super) const BUTTONS: [(&str, (f32, f32, f32, f32), &str, bool); 2] = [
    ("window.SeeGroup.apply", (265.0, 378.0, 98.0, 20.0), "加入", false),
    ("window.SeeGroup.invite", (424.0, 378.0, 98.0, 20.0), "邀请", true),
];

/// SendSeeGroup (SeeGroup.cpp:191-195): a player of the viewer's own guild
/// opens the viewer's Menpai window instead of SeeGroup.
pub fn is_own_guild(inspected: &xlqy_core::GuildSnap, own_guild: &str) -> bool {
    !own_guild.is_empty() && inspected.name == own_guild
}

/// One 帮派按钮.img button; returns `true` when clicked.
fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
) -> bool {
    let hit = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, hit);
    let uri = super::assets::guild_uri("action", usize::from(response.is_pointer_button_down_on()));
    super::assets::paint(ui, uri, frame.rect(rect.0, rect.1, 97.0, 19.0));
    let x = rect.0 + ((rect.2 - source_text::width(label)) * 0.5).max(0.0);
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 4.0, 1.0, 1.0).min,
        &[(label, TEXT)],
    );
    frame.record(
        id,
        "window.SeeGroup",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
    response.clicked()
}

/// One `KmLabel` value or list cell, clipped to its column.
fn label(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, rect.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(&value, color)],
    );
    frame.record(
        id,
        "window.SeeGroup",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "see-group.value".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}

/// SeeGroup.cpp Update: the seven raw values as `SetValue` prints them.
pub(super) fn summary(guild: &xlqy_core::GuildSnap) -> [String; 7] {
    [
        guild.name.clone(),
        guild.master.clone(),
        guild.level.to_string(),
        guild.exp.to_string(),
        guild.fame.to_string(),
        guild.money.to_string(),
        guild.member_count.to_string(),
    ]
}

fn close_button(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>) -> bool {
    let close = layout::CLOSE;
    let rect = frame.rect(close.0, close.1, close.2, close.3);
    let response = frame.interact(ui, "window.SeeGroup.close", rect);
    let uri = super::assets::guild_uri("close", usize::from(response.is_pointer_button_down_on()));
    super::assets::paint(ui, uri, rect);
    frame.record(
        "window.SeeGroup.close",
        "window.SeeGroup",
        UiNodeKind::Button,
        close,
        Vec::new(),
        Some("typed_ui_event"),
    );
    response.clicked()
}

fn draw_content(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, guild: &xlqy_core::GuildSnap) {
    let values = summary(guild);
    for (index, (key, y, width)) in layout::SUMMARY.into_iter().enumerate() {
        let color = if key == "name" {
            egui::Color32::from_rgb(0, 250, 250)
        } else {
            TEXT
        };
        let id = format!("window.SeeGroup.{key}");
        label(ui, frame, &id, (524.0, y, width, 12.0), &values[index], color);
    }
    for (index, notice) in guild.notices.iter().take(NOTICE_ROWS).enumerate() {
        let rect = (NOTICES.0, NOTICES.1 + index as f32 * 14.0, 281.0, 14.0);
        let id = format!("window.SeeGroup.notice.{index}");
        label(ui, frame, &id, rect, &notice.text, TEXT);
    }
    for (index, member) in guild.members.iter().take(MEMBER_ROWS).enumerate() {
        let y = MEMBERS.1 + index as f32 * 14.0;
        let cells = [&member.name, &member.rank, &member.title];
        for (column, ((x, width), value)) in MEMBER_COLUMNS.into_iter().zip(cells).enumerate() {
            let id = format!("window.SeeGroup.member.{index}.{column}");
            label(ui, frame, &id, (x, y, width, 14.0), value, TEXT);
        }
    }
}

/// PopMenu 帮派 result: the viewer's own guild opens Menpai (and dismisses
/// the inspection), any other guild draws SeeGroup. Returns `true` when the
/// inspection should be dismissed.
pub fn show(
    context: &egui::Context,
    plane: SourcePlane,
    (guild, own_guild): (&xlqy_core::GuildSnap, &str),
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut xlqy_testkit::UiRenderTree,
) -> bool {
    if is_own_guild(guild, own_guild) {
        events.push(crate::ui::UiEvent::OpenWindow(crate::ui::WindowId::Guild));
        return true;
    }
    draw(context, plane, guild, interactive_rects, events, trace)
}

/// Returns `true` when the user clicked the close button.
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    guild: &xlqy_core::GuildSnap,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut xlqy_testkit::UiRenderTree,
) -> bool {
    let mut closed = false;
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(RECT);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let panel = frame.rect(RECT.0, RECT.1, RECT.2, RECT.3);
    egui::Area::new("xlqy.screen.see_group".into())
        .order(egui::Order::Foreground)
        .fixed_pos(panel.min)
        .show(context, |ui| {
            ui.set_min_size(panel.size());
            ui.set_max_size(panel.size());
            frame.interactive_rects.push(panel);
            frame.record(
                "window.SeeGroup",
                "ui.screen-tree",
                UiNodeKind::Window,
                RECT,
                Vec::new(),
                Some("screen_input_capture"),
            );
            widgets::image(
                ui,
                &mut frame,
                "window.SeeGroup.panel",
                "window.SeeGroup",
                super::assets::guild_uri("panel", 0),
                "guild-panel",
                RECT,
                [480, 376],
            );
            closed |= close_button(ui, &mut frame);
            // SeeGroup.cpp:94-101: the only recruitment entry points. Both
            // address the inspected player and then hide the window.
            for (id, rect, text, invite) in BUTTONS {
                if button(ui, &mut frame, id, rect, xlqy_core::i18n::tr_ui(text)) {
                    frame
                        .events
                        .push(crate::ui::UiEvent::SeeGroupAction { invite });
                    closed = true;
                }
            }
            draw_content(ui, &mut frame, guild);
        });
    closed
}
