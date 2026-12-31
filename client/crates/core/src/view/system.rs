//! 系统设置 window projection (`Option.cpp` checkboxes, screen mode, 画面缩放,
//! 界面缩放, 帧率上限, 界面图片).

use crate::model::{ScreenMode, SystemOption, UiModel};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SystemOptionView {
    pub option: SystemOption,
    pub label: &'static str,
    pub checked: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SystemView {
    pub options: Vec<SystemOptionView>,
    pub screen_mode: ScreenMode,
    /// The current UI language (语言 / Language buttons).
    pub locale: crate::i18n::Locale,
    /// 画面缩放 and the window section shown.
    pub world_zoom: crate::system_settings::WorldZoom,
    /// 界面缩放, independent of the world zoom.
    pub ui_scale: crate::system_settings::UiScale,
    /// 帧率上限.
    pub frame_cap: crate::system_settings::FrameCap,
    /// 界面图片.
    pub art: crate::system_settings::ArtSet,
    /// The rows of the 【系】 box.
    pub system_box_rows: u8,
    pub section: crate::system_settings::SettingsSection,
}

pub(super) fn build_system(model: &UiModel) -> SystemView {
    SystemView {
        options: SystemOption::ALL
            .into_iter()
            .map(|option| SystemOptionView {
                option,
                label: option.label(),
                checked: model.system_options[option.index()],
            })
            .collect(),
        screen_mode: model.screen_mode,
        locale: crate::i18n::ui_locale(),
        world_zoom: model.settings.world_zoom,
        ui_scale: model.settings.ui_scale,
        frame_cap: model.settings.frame_cap,
        art: model.settings.art,
        system_box_rows: model.chat_window.system_box.rows(),
        section: model.settings.section,
    }
}
