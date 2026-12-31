//! 附近的人: who stands around, with the menu a name has everywhere.
use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::{nearby_players, UiEvent, UiModel, WorldSnapshot};
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};

const ROW: f32 = 22.0;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, world: &WorldSnapshot, model: &UiModel, source: SourceRect) {
    let area = frame.rect(source.0, source.1, source.2, source.3);
    let words = model.chat_window.search.trim().to_lowercase();
    let mut people = nearby_players(world);
    people.retain(|player| player.name.to_lowercase().contains(&words));
    if people.is_empty() {
        glass::text(
            ui,
            frame,
            source,
            (xlqy_core::tr!("附近没有人"), 11.0, theme::LABEL_3),
            Align2::CENTER_CENTER,
        );
        return;
    }
    let shown = (source.3 / ROW) as usize;
    let offset = super::list_offset(ui, "chat.popup.people.offset", area, people.len(), shown);
    for (row, player) in people.iter().skip(offset).take(shown).enumerate() {
        let id = format!("chat.popup.person.{}", offset + row);
        let place = (source.0, source.1 + row as f32 * ROW, source.2, ROW - 2.0);
        let rect = frame.rect(place.0, place.1, place.2, place.3);
        let response = frame.interact(ui, &id, rect);
        let fill = if response.hovered() { theme::CARD_HOVER } else { theme::CARD_BG };
        ui.painter()
            .rect_filled(rect, CornerRadius::same((5.0 * frame.plane.scale) as u8), fill);
        let name = (place.0 + 8.0, place.1, place.2 - 150.0, place.3);
        glass::text(ui, frame, name, (&player.name, 11.0, theme::LABEL), Align2::LEFT_CENTER);
        let about = xlqy_core::tr!("{}级 {}", player.level, xlqy_core::i18n::display_name(&player.prof));
        let about_place = (place.0 + place.2 - 140.0, place.1, 84.0, place.3);
        glass::text(ui, frame, about_place, (&about, 10.0, theme::LABEL_2), Align2::LEFT_CENTER);
        if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.clicked()) {
            let at = frame.plane.place_chat_log().source_point(pointer);
            frame.events.push(UiEvent::ChatPlayerMenuOpened {
                name: player.name.clone(),
                x: at.0.round() as i16,
                y: at.1.round() as i16,
            });
        }
        let paint = vec![
            glass::text_trace(&player.name, "chat.popup.person", 11.0, theme::LABEL),
            glass::text_trace(&about, "chat.popup.person.about", 10.0, theme::LABEL_2),
        ];
        frame.record(&id, PARENT, UiNodeKind::Button, place, paint, Some("typed_ui_event"));
        let whisper = (place.0 + place.2 - 48.0, place.1 + 2.0, 42.0, place.3 - 4.0);
        if super::input::button(ui, frame, &format!("{id}.whisper"), whisper, xlqy_core::tr!("私聊"), true) {
            super::talk_to(frame, &player.name);
        }
    }
}
