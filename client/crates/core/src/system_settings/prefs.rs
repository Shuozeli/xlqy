//! The stored form of the 系统设置 choices, shared by every client. Each client
//! keeps the text in its own place.
//!
//! Uses simple `key=value` lines (matching the original `Option.ini` format,
//! never JSON). Invalid or unknown entries fall back to defaults cleanly.
//!
//! Versions (design doc decision 35):
//! - unversioned (v1, 2026-11-22..25): every save wrote `world_zoom=<n>`,
//!   so `world_zoom=80` (the old default) cannot tell an untouched player from
//!   one who picked 80%. It is read as untouched and follows the current
//!   default; any other stored step is the player's choice and is kept.
//! - `version=2`: `world_zoom=<n>` is written only when the player picked a
//!   step; absent means "follow the default". `ui_scale=<n>` (decision 37)
//!   is an optional v2 line with the same rule: absent is the 100% default,
//!   an unknown step keeps the default. Older v2 readers ignore the line, so
//!   adding it needs no version bump. `frame_cap=<fps>` (帧率上限: 30 or 60)
//!   follows the same rule: absent or any other value follows the default.
//!   So does `art=<original|enlarged>` (界面图片).
//! - any other `version=` value fails closed: the whole file is ignored and
//!   every setting keeps its default (nothing is guessed from it).

use super::{ArtSet, FrameCap, UiScale, WorldZoom};
use crate::model::{ScreenMode, SystemOption, UiModel};

/// Everything the 系统设置 window persists per device; the zoom, the UI
/// scale, the frame cap and the pictures are the player's choices (`None`:
/// never chosen).
pub type Prefs = (
    [bool; 26],
    ScreenMode,
    Option<WorldZoom>,
    Option<UiScale>,
    Option<FrameCap>,
    Option<ArtSet>,
);

const VERSION: &str = "2";
/// The default before decision 35; an unversioned file stored it for every
/// player who changed any setting.
const LEGACY_DEFAULT_ZOOM: WorldZoom = WorldZoom::Eighty;

/// The persisted form of `model`'s current settings.
pub fn current(model: &UiModel) -> Prefs {
    (
        model.system_options,
        model.screen_mode,
        model.settings.chosen_world_zoom(),
        model.settings.chosen_ui_scale(),
        model.settings.chosen_frame_cap(),
        model.settings.chosen_art(),
    )
}

pub fn encode((options, screen_mode, zoom, ui_scale, frame_cap, art): &Prefs) -> String {
    let mut out = format!("version={VERSION}\n");
    for option in SystemOption::ALL {
        let value = u8::from(options[option.index()]);
        out.push_str(&format!("opt.{}={value}\n", option.index()));
    }
    let mode = match screen_mode {
        ScreenMode::Windowed => "windowed",
        ScreenMode::Fullscreen => "fullscreen",
    };
    out.push_str(&format!("screen_mode={mode}\n"));
    if let Some(zoom) = zoom {
        out.push_str(&format!("world_zoom={}\n", zoom.percent()));
    }
    if let Some(scale) = ui_scale {
        out.push_str(&format!("ui_scale={}\n", scale.percent()));
    }
    if let Some(cap) = frame_cap {
        out.push_str(&format!("frame_cap={}\n", cap.fps()));
    }
    if let Some(art) = art {
        out.push_str(&format!("art={}\n", art.name()));
    }
    out
}

pub fn decode(raw: &str) -> Prefs {
    let defaults = UiModel::default();
    let mut options = defaults.system_options;
    let mut screen_mode = defaults.screen_mode;
    let mut zoom = None;
    let mut ui_scale = None;
    let mut frame_cap = None;
    let mut art = None;
    let entries = || raw.lines().filter_map(|line| line.trim().split_once('='));
    let version = entries().find(|(key, _)| *key == "version").map(|(_, value)| value.trim());
    let legacy = match version {
        None => true,
        Some(VERSION) => false,
        Some(_) => return (options, screen_mode, None, None, None, None),
    };
    for (key, value) in entries() {
        if let Some(index) = key
            .strip_prefix("opt.")
            .and_then(|rest| rest.parse::<usize>().ok())
            .filter(|index| *index < options.len())
        {
            match value.trim() {
                "0" | "false" => options[index] = false,
                "1" | "true" => options[index] = true,
                _ => {}
            }
        } else if key == "screen_mode" {
            match value.trim() {
                "windowed" => screen_mode = ScreenMode::Windowed,
                "fullscreen" => screen_mode = ScreenMode::Fullscreen,
                _ => {}
            }
        } else if key == "world_zoom" {
            // An unknown step keeps the default rather than guessing a scale.
            zoom = value
                .trim()
                .parse()
                .ok()
                .and_then(WorldZoom::from_percent)
                .filter(|step| !(legacy && *step == LEGACY_DEFAULT_ZOOM));
        } else if key == "ui_scale" {
            // Never written before v2; an unknown step keeps 100%.
            ui_scale = value.trim().parse().ok().and_then(UiScale::from_percent);
        } else if key == "frame_cap" {
            // An unknown rate keeps the default.
            frame_cap = value.trim().parse().ok().and_then(FrameCap::from_fps);
        } else if key == "art" {
            // An unknown set keeps the default.
            art = ArtSet::from_name(value.trim());
        }
    }
    (options, screen_mode, zoom, ui_scale, frame_cap, art)
}

/// Put stored choices into `model`.
pub fn apply(model: &mut UiModel, (options, mode, zoom, ui_scale, frame_cap, art): Prefs) {
    model.system_options = options;
    model.screen_mode = mode;
    model.settings.restore_world_zoom(zoom);
    model.settings.restore_ui_scale(ui_scale);
    model.settings.restore_frame_cap(frame_cap);
    model.settings.restore_art(art);
}
