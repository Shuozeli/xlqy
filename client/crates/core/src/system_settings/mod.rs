//! 系统设置 client-local settings beyond the `Option.cpp` checkboxes: the
//! 画面缩放 world zoom, the 界面缩放 UI scale, the redesigned window's selected
//! section, and the single 恢复默认 reset. Never server-owned; persisted per
//! device.

use crate::model::{SystemOption, UiModel};

pub mod prefs;

/// 画面缩放: how large the world camera draws the 800x600 source view. Only
/// the world (map, actors, effects, overhead labels) zooms; the HUD, windows,
/// minimap and cursor keep the source plane's scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorldZoom {
    Full,
    Ninety,
    Eighty,
    /// The default for every player who never picked a step (design doc
    /// decision 35: the owner asked for 70% on 2026-11-25; it was 80%).
    #[default]
    Seventy,
    Sixty,
    /// The widest view: 1600x1200 world pixels, four times the 100% area.
    Fifty,
}

impl WorldZoom {
    pub const ALL: [Self; 6] =
        [Self::Full, Self::Ninety, Self::Eighty, Self::Seventy, Self::Sixty, Self::Fifty];

    pub const fn percent(self) -> u8 {
        match self {
            Self::Full => 100,
            Self::Ninety => 90,
            Self::Eighty => 80,
            Self::Seventy => 70,
            Self::Sixty => 60,
            Self::Fifty => 50,
        }
    }

    /// World-to-screen factor: 0.8 draws the world at 80% and shows 1/0.8 of it.
    pub fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.0
    }

    /// Persisted `world_zoom=<percent>`; any other value is refused.
    pub fn from_percent(percent: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|zoom| zoom.percent() == percent)
    }
}

/// 界面缩放: how large the source UI layer (HUD, windows, modals, cursor and
/// tooltips) is drawn, independent of the 画面缩放 world zoom. Edge-anchored
/// HUD parts keep their edge and centred windows stay centred, so a smaller
/// UI leaves more of the screen to the world (design doc decision 37).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UiScale {
    Seventy,
    Eighty,
    Ninety,
    /// The source size: nothing changes for a player who never picks a step.
    #[default]
    Full,
    OneTen,
    OneTwenty,
}

impl UiScale {
    pub const ALL: [Self; 6] =
        [Self::Seventy, Self::Eighty, Self::Ninety, Self::Full, Self::OneTen, Self::OneTwenty];

    pub const fn percent(self) -> u8 {
        match self {
            Self::Seventy => 70,
            Self::Eighty => 80,
            Self::Ninety => 90,
            Self::Full => 100,
            Self::OneTen => 110,
            Self::OneTwenty => 120,
        }
    }

    /// Source-plane pixels per UI pixel: 0.8 draws the UI at 80%.
    pub fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.0
    }

    /// Persisted `ui_scale=<percent>`; any other value is refused.
    pub fn from_percent(percent: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|scale| scale.percent() == percent)
    }
}

/// 帧率上限: the most frames per second the game draws. The original drew
/// a fixed 25 frames a second; an even, lower rate looks smoother than a
/// rate that keeps missing refreshes, and it halves the work on 120-144 Hz
/// screens. The cap is applied on whole display refreshes (every second
/// refresh, ...), so frames stay evenly spaced. There is no uncapped
/// choice: the game never draws more than 60 frames a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FrameCap {
    #[default]
    Sixty,
    Thirty,
}

impl FrameCap {
    pub const ALL: [Self; 2] = [Self::Sixty, Self::Thirty];

    /// Frames per second (the persisted `frame_cap=<fps>`).
    pub const fn fps(self) -> u8 {
        match self {
            Self::Sixty => 60,
            Self::Thirty => 30,
        }
    }

    pub fn from_fps(fps: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|cap| cap.fps() == fps)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sixty => "60",
            Self::Thirty => "30",
        }
    }
}

/// 界面图片: which pictures windows, icons and the cursor show. Both sets have
/// the same places and sizes on screen; the enlarged one has more pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArtSet {
    #[default]
    Original,
    Enlarged,
}

impl ArtSet {
    pub const ALL: [Self; 2] = [Self::Original, Self::Enlarged];

    /// The stored form (`art=<name>`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Enlarged => "enlarged",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|set| set.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => crate::tr!("原版"),
            Self::Enlarged => crate::tr!("高清"),
        }
    }
}

/// Sections of the redesigned 系统设置 window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    #[default]
    Display,
    Sound,
    Game,
    Language,
}

impl SettingsSection {
    pub const ALL: [Self; 4] = [Self::Display, Self::Sound, Self::Game, Self::Language];

    pub fn label(self) -> &'static str {
        match self {
            Self::Display => crate::tr!("画面"),
            Self::Sound => crate::tr!("声音"),
            Self::Game => crate::tr!("游戏"),
            Self::Language => crate::tr!("语言"),
        }
    }

    /// The `Option.cpp` checkboxes this section shows. Every option belongs to
    /// exactly one section.
    pub const fn options(self) -> &'static [SystemOption] {
        use SystemOption as O;
        match self {
            Self::Display => &[
                O::SmoothScroll,
                O::TransparentMask,
                O::TransparentMap,
                O::HideNearbyPlayers,
                O::CharacterName,
                O::CharacterLife,
                O::GuildTitle,
                O::ItemName,
                O::OverheadChat,
                O::MinimapVisible,
                O::MinimapCoordinates,
                O::MinimapNpcs,
            ],
            Self::Sound => &[O::Sound, O::Music],
            Self::Game => &[
                O::TradeEnabled,
                O::StallAdvertisement,
                O::AutoMedicine,
                O::ConfirmItemSale,
                O::CloseWindowsOnMove,
                O::FriendPresenceTip,
                O::ItemAcquisitionTip,
                O::GoldAcquisitionTip,
                O::SystemLog,
                O::SingleLineChat,
                O::ChatBackground,
                O::ErrorReports,
            ],
            Self::Language => &[],
        }
    }
}

/// Client-local state of the 系统设置 window beyond the checkboxes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemSettings {
    /// The zoom in effect (the player's step, a run-only page override, or
    /// the default).
    pub world_zoom: WorldZoom,
    /// The step the player picked in 画面缩放. Only a chosen step is stored,
    /// so changing the default moves every untouched player.
    world_zoom_choice: Option<WorldZoom>,
    /// The UI scale in effect (the player's step, a run-only page override,
    /// or the 100% default).
    pub ui_scale: UiScale,
    /// The step the player picked in 界面缩放 (`None`: follow the default).
    ui_scale_choice: Option<UiScale>,
    /// The 帧率上限 in effect.
    pub frame_cap: FrameCap,
    /// The cap the player picked (`None`: follow the default).
    frame_cap_choice: Option<FrameCap>,
    /// The 界面图片 shown.
    pub art: ArtSet,
    /// The set the player picked (`None`: follow the default).
    art_choice: Option<ArtSet>,
    /// The set of a player who picked none: the enlarged one where the package
    /// is on the player's disk (owner, 2026-12-27).
    art_default: ArtSet,
    pub section: SettingsSection,
}

impl SystemSettings {
    /// The step the player picked, if any; `None` follows the default.
    pub fn chosen_world_zoom(&self) -> Option<WorldZoom> {
        self.world_zoom_choice
    }

    /// Apply a stored choice (`None`: never chosen, keep the default).
    pub fn restore_world_zoom(&mut self, chosen: Option<WorldZoom>) {
        self.world_zoom_choice = chosen;
        self.world_zoom = chosen.unwrap_or_default();
    }

    /// The 界面缩放 step the player picked, if any; `None` follows the default.
    pub fn chosen_ui_scale(&self) -> Option<UiScale> {
        self.ui_scale_choice
    }

    /// Apply a stored 界面缩放 choice (`None`: never chosen, keep 100%).
    pub fn restore_ui_scale(&mut self, chosen: Option<UiScale>) {
        self.ui_scale_choice = chosen;
        self.ui_scale = chosen.unwrap_or_default();
    }
}

impl SystemSettings {
    /// The 帧率上限 the player picked, if any; `None` follows the default.
    pub fn chosen_frame_cap(&self) -> Option<FrameCap> {
        self.frame_cap_choice
    }

    /// Apply a stored 帧率上限 choice (`None`: never chosen, keep the default).
    pub fn restore_frame_cap(&mut self, chosen: Option<FrameCap>) {
        self.frame_cap_choice = chosen;
        self.frame_cap = chosen.unwrap_or_default();
    }
}

impl SystemSettings {
    /// The 界面图片 the player picked, if any; `None` follows the default.
    pub fn chosen_art(&self) -> Option<ArtSet> {
        self.art_choice
    }

    /// Apply a stored 界面图片 choice (`None`: never chosen, keep the default).
    pub fn restore_art(&mut self, chosen: Option<ArtSet>) {
        self.art_choice = chosen;
        self.art = chosen.unwrap_or(self.art_default);
    }

    /// What a player who picked no 界面图片 sees on this client.
    pub fn set_default_art(&mut self, default: ArtSet) {
        self.art_default = default;
        self.restore_art(self.art_choice);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemSettingsEvent {
    SetWorldZoom(WorldZoom),
    SetUiScale(UiScale),
    SetFrameCap(FrameCap),
    SetArt(ArtSet),
    SelectSection(SettingsSection),
    /// 资源包 (web version on a computer): the page shows its import panel.
    OpenAssetPack,
    /// 恢复默认: every checkbox, the screen mode, the zoom, the UI scale, the
    /// frame cap, the pictures and the 【系】 box return to their defaults (`KmOption::Load` defaults the checkboxes and
    /// 全屏模式 = 1).
    /// The UI language is not an original option and stays as chosen.
    ResetDefaults,
}

pub(crate) fn reduce(model: &mut UiModel, event: SystemSettingsEvent) {
    match event {
        SystemSettingsEvent::SetWorldZoom(zoom) => model.settings.restore_world_zoom(Some(zoom)),
        SystemSettingsEvent::SetUiScale(scale) => model.settings.restore_ui_scale(Some(scale)),
        SystemSettingsEvent::SetFrameCap(cap) => model.settings.restore_frame_cap(Some(cap)),
        SystemSettingsEvent::SetArt(set) => model.settings.restore_art(Some(set)),
        SystemSettingsEvent::SelectSection(section) => model.settings.section = section,
        // The shell opens the page's panel (`screen_ui::system`).
        SystemSettingsEvent::OpenAssetPack => {}
        SystemSettingsEvent::ResetDefaults => {
            let defaults = UiModel::default();
            model.system_options = defaults.system_options;
            model.screen_mode = defaults.screen_mode;
            model.settings.restore_world_zoom(None);
            model.settings.restore_ui_scale(None);
            model.settings.restore_frame_cap(None);
            model.settings.restore_art(None);
            model.chat_window.system_box.reset_choices();
            model.chat_window.hud_place = crate::chat_window::HudChatPlace::default();
            model.chat_window.hud.reset_choices();
        }
    }
}

#[cfg(test)]
mod tests;
