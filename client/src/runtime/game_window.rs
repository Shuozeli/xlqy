//! The game's window: the page's canvas, or the native desktop window.

use bevy::prelude::*;

#[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
pub(crate) fn describe(visible: bool) -> Window {
    let mut window = Window {
        title: "仙侣奇缘 · Bevy".into(),
        canvas: Some("#game".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        visible,
        ..default()
    };
    #[cfg(not(target_arch = "wasm32"))]
    crate::net::desktop_shell::prepare_window(&mut window);
    #[cfg(all(feature = "stage", not(target_arch = "wasm32")))]
    if let Some((width, height)) = crate::net::stage::size() {
        window.resolution = bevy::window::WindowResolution::new(width, height)
            .with_scale_factor_override(1.0);
    }
    window
}
