use crate::stage_clear::StageCleared;

/// What reaches the player: a stage clear from the server, or a session
/// change that stops the previous character's show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FireworksEvent {
    Cleared(StageCleared),
    Reset,
}

/// The last stage clear and when its show started (HUD clock seconds).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FireworksPlayer {
    playing: Option<(StageCleared, f64)>,
}

/// The show at one moment: what plays and for how many seconds it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show<'a> {
    pub cleared: &'a StageCleared,
    pub elapsed: f32,
}

impl FireworksPlayer {
    /// Apply events in arrival order at `now` (HUD clock seconds). A clear
    /// starts its show from the beginning, replacing one still playing (new
    /// title, and the finale when `finished`); a reset stops the show.
    pub fn receive(&mut self, events: impl IntoIterator<Item = FireworksEvent>, now: f64) {
        for event in events {
            self.playing = match event {
                FireworksEvent::Cleared(cleared) => Some((cleared, now)),
                FireworksEvent::Reset => None,
            };
        }
    }

    /// The last clear received and the HUD clock second its show started.
    pub fn last(&self) -> Option<(&StageCleared, f64)> {
        self.playing.as_ref().map(|(cleared, started)| (cleared, *started))
    }

    /// The show at `now`; `None` with nothing received, before its start and
    /// once its `duration_ms` has passed.
    pub fn show(&self, now: f64) -> Option<Show<'_>> {
        let (cleared, started) = self.last()?;
        let elapsed = now - started;
        let length = f64::from(cleared.duration_ms()) / 1_000.0;
        (0.0..length)
            .contains(&elapsed)
            .then_some(Show { cleared, elapsed: elapsed as f32 })
    }
}
