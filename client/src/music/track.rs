/// What the audio player should do this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicCommand {
    Play(&'static str),
    Stop,
    Keep,
}

/// Mirrors when the original calls `PlayMusic`: at startup, on EnterGame and
/// LeaveGame, when the current track ends, and when 音乐开关 is switched on.
/// A map change alone does not restart music; the new map's track starts
/// when the current one finishes (RecvSpcEnterMap only calls LoadMap).
#[derive(Debug, Default)]
pub struct MusicDirector {
    playing: Option<&'static str>,
    in_game: bool,
}

impl MusicDirector {
    pub fn step(&mut self, enabled: bool, in_game: bool, map: &str, ended: bool) -> MusicCommand {
        if !enabled {
            self.in_game = in_game;
            return match self.playing.take() {
                Some(_) => MusicCommand::Stop,
                None => MusicCommand::Keep,
            };
        }
        let scene_changed = in_game != self.in_game;
        self.in_game = in_game;
        let desired = if in_game {
            match super::map_track(map) {
                Some(track) => track,
                // Map not loaded yet or not in Music.ini: keep what plays.
                None => return MusicCommand::Keep,
            }
        } else {
            super::TITLE_TRACK
        };
        if self.playing.is_none() || scene_changed || ended {
            self.playing = Some(desired);
            return MusicCommand::Play(desired);
        }
        MusicCommand::Keep
    }
}
