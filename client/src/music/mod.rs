//! Background music, as the original `KmGame::PlayMusic`
//! (GameClient/Src/GameMain.cpp:2796-2820): the title track on the login
//! screens, the current map's `Music.ini` track in game, the next track when
//! one finishes (GM_MUSIC_END -> PlayMusic), and silence when 音乐开关 is off.

mod player;
mod track;

pub use track::{MusicCommand, MusicDirector};

use bevy::prelude::*;

include!(concat!(env!("OUT_DIR"), "/music_tracks.rs"));

/// The track `Music.ini` names for `map`, if any.
pub fn map_track(map: &str) -> Option<&'static str> {
    MAP_TRACKS
        .iter()
        .find(|(name, _)| *name == map)
        .map(|(_, track)| *track)
}

#[derive(Resource, Default)]
pub struct Music(MusicDirector);

pub fn music_system(
    session: Res<crate::SessionFlow>,
    ui_model: Res<crate::ui::UiRes>,
    mut music: ResMut<Music>,
    idle: Option<Res<crate::runtime::window_idle::WindowIdle>>,
) {
    // A minimised window is silent: hold the track, and choose the next one
    // (new map, login screen, 音乐开关) once the window is back.
    if idle.is_some_and(|idle| idle.silent()) {
        player::hold();
        return;
    }
    let enabled = ui_model.0.system_options[crate::ui::SystemOption::Music.index()];
    let in_game = session.0.in_game_world();
    let map = if in_game {
        crate::FBS_WORLD
            .lock()
            .ok()
            .and_then(|world| world.as_ref().map(|world| world.char.map.clone()))
            .unwrap_or_default()
    } else {
        String::new()
    };
    match music.0.step(enabled, in_game, &map, player::ended()) {
        MusicCommand::Play(track) => {
            player::play(&crate::static_asset_url(&format!(
                "assets/audio/music/{track}"
            )));
        }
        MusicCommand::Stop => player::stop(),
        MusicCommand::Keep => {}
    }
    player::resume();
}

#[cfg(test)]
mod tests;
