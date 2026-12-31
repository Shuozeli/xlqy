use crate::screen_ui::guide_link;
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::widgets::{centered_text, image, image_button, selectable, text};
use super::{assets, layout, model};
use crate::{
    screen_ui::frame::ScreenFrame,
    ui,
};

pub(super) const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
const MUTED: egui::Color32 = egui::Color32::from_rgb(135, 135, 135);

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &ui::GuildView) {
    frame.record(
        "window.Guild",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.Guild", None, Some(layout::WINDOW));
    frame.interactive_rects.push(frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    ));
    image(
        ui,
        frame,
        "guild.panel",
        "window.Guild",
        assets::guild_uri("panel", 0),
        "guild-panel",
        layout::PANEL,
        [480, 376],
    );
    image_button(
        ui,
        frame,
        "window.Guild.close",
        assets::guild_uri,
        "close",
        layout::CLOSE,
        layout::CLOSE,
        [15, 15],
        ui::UiEvent::CloseWindow(ui::WindowId::Guild),
    );
    guide_link::beside_close(ui, frame, "window.Guild", xlqy_core::guide_links::GuideTopic::Guild, layout::CLOSE);
    for (id, rect) in [
        ("guild.summary", (500.0, 82.0, 111.0, 126.0)),
        ("guild.messages", layout::NOTICES),
        ("guild.members", layout::MEMBERS),
    ] {
        frame.record(
            id,
            "window.Guild",
            UiNodeKind::Container,
            rect,
            Vec::new(),
            None,
        );
        frame.resolve_geometry(id, None, Some(rect));
    }

    if data.joined {
        let values = model::summary(data);
        for (index, (key, y, width)) in layout::SUMMARY.into_iter().enumerate() {
            let color = if key == "name" {
                egui::Color32::from_rgb(0, 250, 250)
            } else {
                TEXT
            };
            text(
                ui,
                frame,
                &format!("guild.{key}"),
                (524.0, y, width, 12.0),
                &values[index],
                color,
                "guild.value",
            );
        }
    }

    let notice_scroll_id = egui::Id::new("guild.notices.scroll");
    let max_notice_scroll = data.notices.len().saturating_sub(6);
    let mut notice_scroll = ui
        .ctx()
        .data_mut(|d| d.get_temp::<usize>(notice_scroll_id).unwrap_or(0))
        .min(max_notice_scroll);
    let notice_area = frame.rect(layout::NOTICES.0, layout::NOTICES.1, 281.0, 6.0 * 16.0);
    let notice_wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|p| notice_area.contains(*p))
            .map(|_| i.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if notice_wheel > 0.0 {
        notice_scroll = notice_scroll.saturating_sub(1);
    } else if notice_wheel < 0.0 {
        notice_scroll = (notice_scroll + 1).min(max_notice_scroll);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(notice_scroll_id, notice_scroll));
    for (visible_idx, (index, notice)) in data
        .notices
        .iter()
        .enumerate()
        .skip(notice_scroll)
        .take(6)
        .enumerate()
    {
        let rect = (
            layout::NOTICES.0,
            layout::NOTICES.1 + visible_idx as f32 * 16.0,
            281.0,
            16.0,
        );
        let id = format!("guild.notice.{index}");
        selectable(
            ui,
            frame,
            &id,
            rect,
            index == data.selected_notice,
            ui::UiEvent::SelectGuildNotice(index),
        );
        text(
            ui,
            frame,
            &id,
            rect,
            // Menpai.cpp:264-274 lists the notice text only.
            &notice.text,
            TEXT,
            "guild.notice",
        );
    }
    // Menpai.cpp has no in-window result line: refusals are system-log
    // lines (xlqy-wire result_feedback).
    let member_scroll_id = egui::Id::new("guild.members.scroll");
    let max_member_scroll = data.members.len().saturating_sub(9);
    let mut member_scroll = ui
        .ctx()
        .data_mut(|d| d.get_temp::<usize>(member_scroll_id).unwrap_or(0))
        .min(max_member_scroll);
    let member_area = frame.rect(layout::MEMBERS.0, layout::MEMBERS.1, 441.0, 9.0 * 14.0);
    let member_wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|p| member_area.contains(*p))
            .map(|_| i.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if member_wheel > 0.0 {
        member_scroll = member_scroll.saturating_sub(1);
    } else if member_wheel < 0.0 {
        member_scroll = (member_scroll + 1).min(max_member_scroll);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(member_scroll_id, member_scroll));
    for (visible_idx, (index, member)) in data
        .members
        .iter()
        .enumerate()
        .skip(member_scroll)
        .take(9)
        .enumerate()
    {
        let y = layout::MEMBERS.1 + visible_idx as f32 * 14.0;
        let row = (layout::MEMBERS.0, y, 441.0, 14.0);
        let id = format!("guild.member.{index}");
        selectable(
            ui,
            frame,
            &id,
            row,
            index == data.selected_member,
            ui::UiEvent::SelectGuildMember(index),
        );
        let color = if member.online { TEXT } else { MUTED };
        let name = match data.member_presence.get(index).copied().flatten() {
            Some(presence) => format!("{} {presence}", member.name),
            None => member.name.clone(),
        };
        for (field, value, x, width) in [
            ("name", name, 170.0, 135.0),
            ("rank", member.rank.clone(), 305.0, 150.0),
            ("title", member.title.clone(), 455.0, 105.0),
            ("contribution", member.contribution.to_string(), 560.0, 51.0),
        ] {
            text(
                ui,
                frame,
                &format!("guild.member.{index}.{field}"),
                (x, y, width, 14.0),
                &value,
                color,
                "guild.member",
            );
        }
    }
    for (index, ((label, action), rect)) in
        model::ACTIONS.into_iter().zip(layout::ACTIONS).enumerate()
    {
        image_button(
            ui,
            frame,
            &format!("guild.action.{index}"),
            assets::guild_uri,
            "action",
            rect,
            (rect.0, rect.1, 97.0, 19.0),
            [97, 19],
            ui::UiEvent::GuildAction(action),
        );
        centered_text(ui, frame, rect, xlqy_core::i18n::tr_ui(label));
    }
}
