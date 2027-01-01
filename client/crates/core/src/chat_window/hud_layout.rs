//! Keep the original HUD geometry and the compact geometry independent.
//! Each side-panel state remembers which to show. Visibility itself is transient.
use super::{ChatWindow, HudChatPlace, MAX_ROWS, MIN_ROWS};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mode {
    pub compact: bool,
    pub folded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HudLayouts {
    pub side_open: bool,
    modes: [Mode; 2],
    compact: HudChatPlace,
    rows: u8,
}

impl Default for HudLayouts {
    fn default() -> Self {
        Self {
            side_open: false,
            modes: [
                Mode::default(),
                Mode {
                    compact: true,
                    folded: false,
                },
            ],
            compact: HudChatPlace::compact(),
            rows: MIN_ROWS,
        }
    }
}

impl HudChatPlace {
    pub fn compact() -> Self {
        Self {
            width: 360.0,
            chat_rows: 4,
            ..Self::default()
        }
    }
}

impl HudLayouts {
    pub fn active_mut(&mut self) -> &mut Mode {
        &mut self.modes[usize::from(self.side_open)]
    }

    pub fn reset_choices(&mut self) {
        *self = Self {
            side_open: self.side_open,
            ..Self::default()
        };
    }

    pub(super) fn encode_compact(&self) -> String {
        format!("{},{}", self.compact.encode(), self.rows)
    }

    pub(super) fn restore_compact(&mut self, value: &str) {
        let Some((place, rows)) = value.rsplit_once(',') else {
            return;
        };
        if let (Some(place), Ok(rows)) = (HudChatPlace::decode(place), rows.parse::<u8>()) {
            self.rows = rows.clamp(MIN_ROWS, MAX_ROWS);
            self.compact = place;
        }
    }

    pub(super) fn encode_modes(&self) -> String {
        self.modes
            .iter()
            .flat_map(|m| [m.compact, m.folded])
            .map(|on| if on { '1' } else { '0' })
            .collect()
    }

    pub(super) fn restore_modes(&mut self, value: &str) {
        if value.len() == 4 && value.bytes().all(|b| matches!(b, b'0' | b'1')) {
            for (mode, pair) in self.modes.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
                mode.compact = pair[0] == b'1';
                mode.folded = pair[1] == b'1';
            }
        }
    }
}

impl ChatWindow {
    pub fn side_open(&self) -> bool {
        self.hud.side_open
    }

    pub fn hud_compact(&self) -> bool {
        self.hud.modes[usize::from(self.side_open())].compact
    }

    pub fn hud_folded(&self) -> bool {
        self.hud.modes[usize::from(self.side_open())].folded
    }

    pub fn active_hud_place(&self) -> HudChatPlace {
        if self.hud_compact() {
            self.hud.compact
        } else {
            self.hud_place
        }
    }

    pub fn hud_rows(&self) -> u8 {
        if self.hud_compact() {
            self.hud.rows
        } else {
            self.system_box.rows()
        }
    }

    pub(crate) fn set_hud_place(&mut self, place: HudChatPlace) {
        // Save the requested position. The renderer fits it to the *visible*
        // system rows and UI scale, which can change after loading preferences.
        let place = place.clamped(0);
        if self.hud_compact() {
            self.hud.compact = place;
        } else {
            self.hud_place = place;
        }
    }

    pub(crate) fn set_hud_rows(&mut self, rows: u8) {
        if self.hud_compact() {
            self.hud.rows = rows.clamp(MIN_ROWS, MAX_ROWS);
        } else {
            self.system_box.set_rows(rows);
        }
    }
}
