//! 系统设置 on the phone: which of the shared options mean something here, and
//! the choices this device remembers besides `options.ini`.

use std::path::Path;

use serde_json::{json, Value};
use xlqy_core::i18n::Locale;
use xlqy_core::system_settings::UiScale;

use crate::ui::{self, SystemOption};

/// Options the phone does not offer. A window covers the stick and the world,
/// so nobody can walk with one open; the phone has no error reports at all;
/// the rest change nothing on the desktop either (kept there as the original
/// has them).
const NOT_ON_PHONE: [SystemOption; 7] = [
    SystemOption::CloseWindowsOnMove,
    SystemOption::ErrorReports,
    SystemOption::TradeEnabled,
    SystemOption::AutoMedicine,
    SystemOption::GoldAcquisitionTip,
    SystemOption::TransparentMask,
    SystemOption::TransparentMap,
];

/// 界面缩放 on the phone. Its windows and HUD already fill the screen at 100%,
/// so there is no larger step; 70% makes the keys smaller than a fingertip.
const UI_SCALES: [UiScale; 3] = [UiScale::Eighty, UiScale::Ninety, UiScale::Full];

/// The option buttons; `idx` counts in `SystemOption::ALL` (`toggle_opt`).
pub(crate) fn option_rows(model: &ui::UiModel) -> Vec<Value> {
    SystemOption::ALL
        .iter()
        .enumerate()
        .filter(|(_, option)| !NOT_ON_PHONE.contains(option))
        .map(|(idx, option)| {
            json!({
                "idx": idx,
                "label": option.label(),
                "checked": model.system_options[option.index()],
            })
        })
        .collect()
}

/// What the HUD and the chat page follow.
pub(crate) fn look(model: &ui::UiModel) -> Value {
    let on = |option: SystemOption| model.system_options[option.index()];
    json!({
        "minimap": on(SystemOption::MinimapVisible),
        "minimapCoords": on(SystemOption::MinimapCoordinates),
        "minimapNpcs": on(SystemOption::MinimapNpcs),
        "chatBackground": on(SystemOption::ChatBackground),
        "singleLineChat": on(SystemOption::SingleLineChat),
    })
}

pub(crate) fn ui_scales() -> Vec<u8> {
    UI_SCALES.iter().map(|scale| scale.percent()).collect()
}

/// The step behind a 界面缩放 button.
pub(crate) fn ui_scale(percent: i32) -> Option<UiScale> {
    UI_SCALES
        .into_iter()
        .find(|scale| i32::from(scale.percent()) == percent)
}

const LOCALE_FILE: &str = "locale.txt";

/// The language chosen on this device. Nothing chosen is Chinese, not the
/// system language as on the desktop: most windows of the phone have no
/// English text yet.
pub(crate) fn remembered_locale(files_dir: Option<&Path>) -> Locale {
    files_dir
        .and_then(|dir| std::fs::read_to_string(dir.join(LOCALE_FILE)).ok())
        .and_then(|code| Locale::from_code(code.trim()))
        .unwrap_or(Locale::ZhCn)
}

pub(crate) fn remember_locale(files_dir: Option<&Path>, locale: Locale) {
    let Some(dir) = files_dir else { return };
    if let Err(error) = std::fs::write(dir.join(LOCALE_FILE), locale.code()) {
        crate::client_log::record(&format!("language not saved: {error}"));
    }
}

#[cfg(test)]
#[path = "phone_settings_tests.rs"]
mod tests;
