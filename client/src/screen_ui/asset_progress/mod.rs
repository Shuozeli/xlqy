//! The in-game asset loading bar (web build and the Electron shell's remote
//! asset mode): a thin bar and one line of text at the top edge of the
//! source plane while the asset stream downloads packs, shards or files
//! (`package_assets::stream::progress`). It is painted on a non-interactive
//! layer and claims no input rectangle, so it never blocks the world or a
//! window; it is hidden when the stream is idle. Builds that read every file
//! locally (native, bundled Electron) never show it.

mod model;
#[cfg(test)]
mod tests;
mod view;

use bevy::prelude::*;
use bevy_egui::EguiContexts;

use super::root::{ScreenUiRuntime, SourcePlane};

/// Runs after the screen frame so the bar sits above windows and fades.
pub fn draw_system(mut contexts: EguiContexts, runtime: Res<ScreenUiRuntime>) -> Result {
    let Some(progress) = crate::runtime::asset_loading::current() else {
        return Ok(());
    };
    let context = contexts.ctx_mut()?;
    let plane = runtime
        .source_plane
        .unwrap_or_else(|| SourcePlane::from_viewport(context.viewport_rect()));
    view::draw(context, plane, &model::project(&progress));
    Ok(())
}
