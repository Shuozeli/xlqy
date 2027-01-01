//! What the player chose for the window, as `key=value` lines. A line that is
//! missing or cannot be read leaves the default.
use crate::UiModel;

pub fn encode_choices(model: &UiModel) -> String {
    let window = &model.chat_window;
    let channels: String =
        model.chat_channel_enabled.iter().map(|on| if *on { '1' } else { '0' }).collect();
    let colors = model.chat_colors.map(|color| color.to_string()).join(",");
    format!(
        "text={}\noverview={channels}\nloot={}\ncolors={colors}\nrows={}\nhidden={}\npopup={}\nhud_chat={}\nhud_compact={}\nhud_modes={}\n",
        window.text_size(),
        u8::from(window.loot_in_overview),
        window.system_box.rows(),
        window.system_box.encode_hidden(),
        window.popup.encode(),
        window.hud_place.encode(),
        window.hud.encode_compact(),
        window.hud.encode_modes(),
    )
}

pub fn restore_choices(model: &mut UiModel, stored: &str) {
    for (key, value) in stored.lines().filter_map(|line| line.trim().split_once('=')) {
        match key {
            "text" => model.chat_window.set_text_size(value),
            "rows" => {
                if let Ok(rows) = value.parse() {
                    model.chat_window.system_box.set_rows(rows);
                }
            }
            "hidden" => model.chat_window.system_box.restore_hidden(value),
            "popup" => {
                if let Some(place) = super::PopupPlace::decode(value) {
                    model.chat_window.popup = place;
                }
            }
            "hud_chat" => {
                if let Some(place) = super::HudChatPlace::decode(value) {
                    model.chat_window.hud_place = place;
                }
            }
            "hud_compact" => model.chat_window.hud.restore_compact(value),
            "hud_modes" => model.chat_window.hud.restore_modes(value),
            "loot" => model.chat_window.loot_in_overview = value == "1",
            "overview" if value.len() == model.chat_channel_enabled.len() => {
                for (on, stored) in model.chat_channel_enabled.iter_mut().zip(value.chars()) {
                    *on = stored != '0';
                }
            }
            "colors" => {
                let colors: Vec<u8> = value.split(',').filter_map(|color| color.parse().ok()).collect();
                if let Ok(colors) = <[u8; 6]>::try_from(colors) {
                    if colors.iter().all(|color| *color <= 27) {
                        model.chat_colors = colors;
                    }
                }
            }
            _ => {}
        }
    }
    let sys_rows = model.chat_window.system_box.rows();
    model.chat_window.hud_place = model.chat_window.hud_place.clamped(sys_rows);
}
