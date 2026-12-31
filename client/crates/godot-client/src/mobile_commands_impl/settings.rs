//! Ranking, player log and settings.

use super::{Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let model = &mut *context.model;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "ranking_open" => {
            ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::TopTen));
            if let Some(cat) = u8::try_from(cmd.a)
                .ok()
                .and_then(xlqy_core::ranking::RankingCategory::from_source)
            {
                ui_events.push(ui::UiEvent::Ranking(
                    xlqy_core::ranking::RankingEvent::SelectCategory(cat),
                ));
            }
        }
        // A row: its name becomes the whisper target, as on the desktop.
        "ranking_row" => {
            if let Ok(row) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::Ranking(
                    xlqy_core::ranking::RankingEvent::SelectRow(row),
                ));
            }
        }
        // The end of the list: the shared window asks for the older page.
        "log_more" => {
            let read = model.player_log.log().entries().len();
            ui_events.push(ui::UiEvent::PlayerLog(
                xlqy_core::player_log::PlayerLogEvent::Scroll(read),
            ));
        }
        "log_open" => {
            ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::PlayerLog));
        }
        "log_filter" => {
            if let Ok(cat_u8) = u8::try_from(cmd.a) {
                let cat = xlqy_core::player_log::LogCategory::from_wire(cat_u8);
                ui_events.push(ui::UiEvent::PlayerLog(
                    xlqy_core::player_log::PlayerLogEvent::SelectFilter(cat),
                ));
            }
        }
        "set_pk" => {
            if let Ok(idx) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::Select(idx)));
            }
        }
        "set_locale" => {
            let locale = if cmd.arg == "en" {
                xlqy_core::i18n::Locale::En
            } else {
                xlqy_core::i18n::Locale::ZhCn
            };
            xlqy_core::i18n::set_ui_locale(locale);
            ui_events.push(ui::UiEvent::SetLocale(locale));
        }
        "open_guide" => {
            let topic = xlqy_core::guide_links::GuideTopic::from_id(&cmd.arg);
            ui_events.extend(topic.map(ui::UiEvent::OpenGuide));
        }
        "set_ui_scale" => {
            if let Some(scale) = crate::phone_settings::ui_scale(cmd.a) {
                ui_events.push(ui::UiEvent::SystemSettings(
                    xlqy_core::system_settings::SystemSettingsEvent::SetUiScale(scale),
                ));
            }
        }
        "set_zoom" => {
            use xlqy_core::system_settings::{SystemSettingsEvent, WorldZoom};
            let zoom = match cmd.a {
                100 => Some(WorldZoom::Full),
                90 => Some(WorldZoom::Ninety),
                80 => Some(WorldZoom::Eighty),
                70 => Some(WorldZoom::Seventy),
                60 => Some(WorldZoom::Sixty),
                50 => Some(WorldZoom::Fifty),
                _ => None,
            };
            if let Some(z) = zoom {
                ui_events.push(ui::UiEvent::SystemSettings(
                    SystemSettingsEvent::SetWorldZoom(z),
                ));
            }
        }
        "set_frame_cap" => {
            use xlqy_core::system_settings::{FrameCap, SystemSettingsEvent};
            if let Some(cap) = u8::try_from(cmd.a).ok().and_then(FrameCap::from_fps) {
                ui_events.push(ui::UiEvent::SystemSettings(
                    SystemSettingsEvent::SetFrameCap(cap),
                ));
            }
        }
        "settings_reset" => {
            ui_events.push(ui::UiEvent::SystemSettings(
                xlqy_core::system_settings::SystemSettingsEvent::ResetDefaults,
            ));
        }
        "toggle_opt" => {
            if let Some(opt) = usize::try_from(cmd.a)
                .ok()
                .and_then(|idx| ui::SystemOption::ALL.get(idx).copied())
            {
                ui_events.push(ui::UiEvent::ToggleSystemOption(opt));
            }
        }
        "logout" => {
            let choice = match cmd.arg.as_str() {
                "quit" => ui::ExitChoice::Quit,
                _ => ui::ExitChoice::ReturnToLogin,
            };
            ui_events.push(ui::UiEvent::ExitChoice(choice));
        }
        _ => return Some(cmd),
    }
    None
}
