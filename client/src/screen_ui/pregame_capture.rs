//! Input capture while a pre-game screen owns the complete source plane.
use bevy_egui::egui;

use super::{root::SourcePlane, ScreenInputCapture};

pub(super) fn pregame_capture(
    source_plane: SourcePlane,
    keyboard: bool,
    interactive_rects: &mut Vec<egui::Rect>,
) -> ScreenInputCapture {
    // Pre-game screens claim the complete source plane, so their individual
    // hit rectangles have no work to do after this frame. Leaving them in the
    // reusable runtime vector made every 40 ms animation repaint append more
    // stale rectangles until the first in-game frame finally drained them.
    interactive_rects.clear();
    ScreenInputCapture {
        pointer: true,
        keyboard,
        wheel: false,
        pointer_rects: vec![source_plane.rect],
    }
}
