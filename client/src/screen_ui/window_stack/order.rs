use bevy_egui::egui;
use xlqy_core::WindowId;

pub(crate) fn apply(context: &egui::Context, windows: &[WindowId]) {
    // egui collects move_to_top requests in a set, then stable-sorts on the
    // requested flag. Raising every window preserves the OLD relative order.
    // The typed UI reducer puts the most recently opened window last; raise
    // that owner alone. Its popup sublayers remain attached to it.
    if let Some(window) = windows.last() {
        context.move_to_top(super::window_layer_id(*window));
    }
}
