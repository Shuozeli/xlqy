//! Client-local persistence for `Option.cpp` checkboxes, screen mode, the
//! 画面缩放 world zoom and the 界面缩放 UI scale the player chose. The text form
//! is `xlqy_core::system_settings::prefs`; this module stores it.
//!
//! - Browser / Electron WASM: `localStorage["xlqy.options"]`
//! - Native desktop: `${XDG_CONFIG_HOME:-$HOME/.config}/xlqy-client/options.ini`

use xlqy_core::system_settings::{UiScale, WorldZoom};
use xlqy_core::UiModel;
pub(crate) use xlqy_core::system_settings::prefs::{current, decode, encode, Prefs};

const STORAGE_KEY: &str = "xlqy.options";

pub(crate) fn load_into(model: &mut UiModel) {
    if let Some(raw) = read_raw() {
        xlqy_core::system_settings::prefs::apply(model, decode(&raw));
    }
    // A page/test override applies to this run only: it is never saved, and
    // a later save keeps the stored choice (or "follow the default").
    if let Some(zoom) =
        crate::runtime_config::page_flags::world_zoom_override().and_then(WorldZoom::from_percent)
    {
        model.settings.world_zoom = zoom;
    }
    if let Some(scale) =
        crate::runtime_config::page_flags::ui_scale_override().and_then(UiScale::from_percent)
    {
        model.settings.ui_scale = scale;
    }
}

pub(crate) fn save(prefs: &Prefs) {
    write_raw(&encode(prefs));
}

#[cfg(target_arch = "wasm32")]
fn read_raw() -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()
        .flatten()?
        .get_item(STORAGE_KEY)
        .ok()
        .flatten()
}

#[cfg(target_arch = "wasm32")]
fn write_raw(raw: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(STORAGE_KEY, raw);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_path() -> Option<std::path::PathBuf> {
    let _ = STORAGE_KEY;
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(xdg).join("xlqy-client/options.ini"));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| std::path::PathBuf::from(home).join(".config/xlqy-client/options.ini"))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_raw() -> Option<String> {
    let path = native_path()?;
    std::fs::read_to_string(path).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write_raw(raw: &str) {
    let Some(path) = native_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, raw);
}

#[cfg(test)]
#[path = "options_pref_tests.rs"]
mod tests;
