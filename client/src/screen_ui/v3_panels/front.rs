//! Which window lies in front: a 3.0 sheet or the window opened last.
//!
//! The window opened last is raised in every frame, so that the HUD never
//! covers it. The sheets are not in that list: without this, a sheet opened
//! from the bag stayed under the bag, and a click on the part of the sheet
//! that the bag covers went to the bag.

use bevy_egui::egui;
use xlqy_core::WindowId;

use super::V3HudState;

const SHEETS: usize = 8;

#[derive(Default)]
pub struct Front {
    windows: Vec<WindowId>,
    open: [bool; SHEETS],
    top: Option<usize>,
    raise: bool,
}

fn layer(sheet: usize) -> egui::LayerId {
    const AREAS: [&str; SHEETS] = [
        "xlqy.v3.sheet.sky_board",
        "xlqy.v3.sheet.secret_realm",
        "xlqy.v3.sheet.gacha",
        "xlqy.v3.sheet.tower",
        "xlqy.v3.sheet.titles",
        "xlqy.v3.sheet.alchemy_filter",
        "xlqy.v3.sheet.map_guide",
        "xlqy.v3.sheet.equip_filter",
    ];
    egui::LayerId::new(egui::Order::Foreground, egui::Id::new(AREAS[sheet]))
}

const WORKSHOP: usize = 5;

impl V3HudState {
    fn open_sheets(&self) -> [bool; SHEETS] {
        [
            self.sky_board_open,
            self.secret_realm_open,
            self.gacha_open,
            self.tower_ranking_open,
            self.titles_open,
            self.alchemy_open,
            self.map_guide_open,
            self.equip_filter_open,
        ]
    }

    /// The workshop was asked for: it comes to the front even if it is open.
    pub(super) fn raise_workshop(&mut self) {
        self.front.raise = true;
    }

    /// Raise the one owner that lies in front. egui keeps the old order of
    /// two layers that are raised in one frame, so only one is.
    pub fn raise_front(&mut self, context: &egui::Context, windows: &[WindowId]) {
        let pressed = context
            .input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()))
            .flatten()
            .and_then(|position| context.layer_id_at(position));
        match self.front_sheet(windows, pressed) {
            Some(sheet) => context.move_to_top(layer(sheet)),
            None => crate::screen_ui::window_stack::apply(context, windows),
        }
    }

    fn front_sheet(&mut self, windows: &[WindowId], pressed: Option<egui::LayerId>) -> Option<usize> {
        let open = self.open_sheets();
        let front = &mut self.front;
        let window = windows.last().copied();
        // A window that is newly the last one was opened or picked, unless it
        // is only what is left after another was closed; a sheet stays then.
        if window != front.windows.last().copied() && windows.len() >= front.windows.len() {
            front.top = None;
        }
        if let Some(layer_pressed) = pressed {
            if window.is_some_and(|w| crate::screen_ui::window_stack::window_layer_id(w) == layer_pressed) {
                front.top = None;
            }
            if let Some(sheet) = (0..SHEETS).find(|&sheet| open[sheet] && layer(sheet) == layer_pressed) {
                front.top = Some(sheet);
            }
        }
        if let Some(opened) = (0..SHEETS).find(|&sheet| open[sheet] && !front.open[sheet]) {
            front.top = Some(opened);
        }
        if std::mem::take(&mut front.raise) && open[WORKSHOP] {
            front.top = Some(WORKSHOP);
        }
        front.top = front.top.filter(|&sheet| open[sheet]);
        front.open = open;
        front.windows = windows.to_vec();
        front.top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_the_workshop_open_over_the_bag() -> V3HudState {
        let mut state = V3HudState::default();
        assert_eq!(state.front_sheet(&[WindowId::Inventory], None), None);
        state.open_workshop(3);
        assert_eq!(state.front_sheet(&[WindowId::Inventory], None), Some(WORKSHOP));
        state
    }

    #[test]
    fn a_sheet_opened_from_the_bag_stays_in_front_of_it() {
        // Arrange
        let mut state = with_the_workshop_open_over_the_bag();

        // Act
        let later = state.front_sheet(&[WindowId::Inventory], None);

        // Assert
        assert_eq!(later, Some(WORKSHOP));
    }

    #[test]
    fn a_window_opened_after_the_sheet_covers_it() {
        // Arrange
        let mut state = with_the_workshop_open_over_the_bag();

        // Act
        let later = state.front_sheet(&[WindowId::Inventory, WindowId::Character], None);

        // Assert
        assert_eq!(later, None);
    }

    #[test]
    fn the_sheet_stays_in_front_when_another_window_closes() {
        // Arrange
        let mut state = V3HudState::default();
        state.front_sheet(&[WindowId::Inventory, WindowId::Character], None);
        state.open_workshop(3);
        state.front_sheet(&[WindowId::Inventory, WindowId::Character], None);

        // Act
        let later = state.front_sheet(&[WindowId::Inventory], None);

        // Assert
        assert_eq!(later, Some(WORKSHOP));
    }

    #[test]
    fn the_pressed_one_of_two_comes_to_the_front() {
        // Arrange
        let mut state = with_the_workshop_open_over_the_bag();
        let bag = crate::screen_ui::window_stack::window_layer_id(WindowId::Inventory);

        // Act
        let on_the_bag = state.front_sheet(&[WindowId::Inventory], Some(bag));
        let on_the_sheet = state.front_sheet(&[WindowId::Inventory], Some(layer(WORKSHOP)));

        // Assert
        assert_eq!((on_the_bag, on_the_sheet), (None, Some(WORKSHOP)));
    }

    #[test]
    fn asking_for_the_open_workshop_again_brings_it_back() {
        // Arrange
        let mut state = with_the_workshop_open_over_the_bag();
        let bag = crate::screen_ui::window_stack::window_layer_id(WindowId::Inventory);
        assert_eq!(state.front_sheet(&[WindowId::Inventory], Some(bag)), None);

        // Act
        state.open_workshop_equip(crate::screen_ui::v3_panels::WorkshopTarget::Equip(7));

        // Assert
        assert_eq!(state.front_sheet(&[WindowId::Inventory], None), Some(WORKSHOP));
    }

    #[test]
    fn a_closed_sheet_leaves_the_front_to_the_window() {
        // Arrange
        let mut state = with_the_workshop_open_over_the_bag();
        state.alchemy_open = false;

        // Act
        let later = state.front_sheet(&[WindowId::Inventory], None);

        // Assert
        assert_eq!(later, None);
    }
}
