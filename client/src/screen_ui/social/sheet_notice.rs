//! The text 用户资料 shows until the page that was asked for is there.

use bevy_egui::egui;
use xlqy_core::TeamInspectionKind;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::view::TEXT;
use crate::screen_ui::{frame::ScreenFrame, source_text};

const LINE: f32 = 16.0;

/// The free part of each window's picture: x, y and width.
fn place(kind: &TeamInspectionKind) -> (f32, f32, f32) {
    match kind {
        TeamInspectionKind::Unspecified => (313.0, 270.0, 280.0),
        TeamInspectionKind::Equipment => (30.0, 60.0, 250.0),
        _ => (30.0, 190.0, 250.0),
    }
}

/// `text` in lines of at most `width` source pixels.
fn lines(text: &str, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for letter in text.chars() {
        let mut longer = lines.last().cloned().unwrap_or_default();
        longer.push(letter);
        if letter != ' ' && source_text::width(&longer) > width {
            // English breaks between words, Chinese anywhere.
            let next = match longer.rfind(' ') {
                Some(space) if letter.is_ascii() => longer.split_off(space + 1),
                _ => letter.to_string(),
            };
            if let Some(line) = lines.last_mut() {
                line.truncate(line.len() + letter.len_utf8() - next.len());
            }
            lines.push(next);
        } else if let Some(line) = lines.last_mut() {
            *line = longer;
        }
    }
    lines
}

pub(super) fn draw(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    text: &str,
    kind: &TeamInspectionKind,
) {
    let (x, y, width) = place(kind);
    let lines = lines(text, width);
    let height = lines.len() as f32 * LINE;
    ui.painter().rect_filled(
        frame.rect(x - 8.0, y - 6.0, width + 16.0, height + 12.0),
        2.0,
        egui::Color32::from_rgba_unmultiplied(5, 20, 23, 235),
    );
    for (index, line) in lines.iter().enumerate() {
        let top = y + index as f32 * LINE;
        source_text::paint(
            ui,
            frame.plane,
            frame.rect(x, top, width, LINE).min,
            &[(line, TEXT)],
        );
    }
    frame.record(
        "userdata.notice",
        "window.UserData",
        UiNodeKind::Text,
        (x, y, width, height),
        vec![UiPaintTrace::Text {
            value: text.to_owned(),
            role: "userdata.notice".into(),
            font_size_centi: 1200,
            color: "#e5ddbc".into(),
        }],
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_ui::{assets::ScreenAssets, root::SourcePlane};
    use xlqy_core::{
        dispatch_with_world, player_sheet::SheetPage, UiEvent, UiModel, WindowId, WorldSnapshot,
    };
    use xlqy_testkit::UiRenderTree;

    #[test]
    fn every_page_is_drawn_with_the_text_and_a_close_button_while_it_waits() {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        for page in SheetPage::ALL {
            // Arrange
            let (mut model, mut world) = (UiModel::default(), WorldSnapshot::default());
            world.friends.push(xlqy_core::FriendRow {
                name: "路人乙".into(),
                ..Default::default()
            });
            world.userdata.name = "路人甲".into();
            let ask = UiEvent::SeePlayer(page, "路人乙".into());
            dispatch_with_world(&mut model, ask, &mut world);
            let state = xlqy_core::build_view(&model, &world);
            let (mut trace, mut events) = (UiRenderTree::default(), Vec::new());

            // Act
            let _ = egui::Context::default().run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| {
                    let mut interactive = Vec::new();
                    super::super::view::draw(
                        ui,
                        &mut ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace),
                        &ScreenAssets::default(),
                        WindowId::UserData,
                        &state,
                        &world,
                    );
                },
            );

            // Assert
            let drawn = format!("{:?}", trace.nodes);
            assert!(drawn.contains("正在读取路人乙"), "{page:?}: {drawn}");
            assert!(drawn.contains("window.UserData.close"), "{page:?}");
            assert!(!drawn.contains("路人甲"), "{page:?}: {drawn}");
        }
    }

    #[test]
    fn a_long_text_is_broken_into_lines_and_keeps_every_letter() {
        for text in [
            "看不到一个名字很长的玩家的装备：对方不在这张地图，或者已经下线。",
            "Cannot show the equipment of this player: not on this map, or no longer in the game.",
        ] {
            // Act
            let lines = lines(text, 200.0);

            // Assert
            assert!(lines.len() > 1);
            assert_eq!(lines.concat(), text);
            assert!(
                lines
                    .iter()
                    .all(|line| source_text::width(line.trim_end()) <= 200.0),
                "{lines:?}"
            );
        }
    }
}
