//! Image presentation policy for the bundled desktop client.
//!
//! egui paints a rotating spinner over every image whose texture is still
//! `Pending`. That was web-era streaming feedback; the desktop app decodes
//! bundled files in a frame or two, and the source client never animated a
//! placeholder over an unloaded bitmap. A pending image therefore draws
//! nothing until it is ready. Missing or failed images still report their
//! asset state through the UI trace, so integrity checks are unchanged.

use bevy_egui::egui;

/// Turn off pending-image spinners on every egui theme of `context`.
pub fn install(context: &egui::Context) {
    context.all_styles_mut(|style| style.visuals.image_loading_spinners = false);
}

/// Apply the same policy to visuals a surface installs for itself.
pub fn without_spinners(mut visuals: egui::Visuals) -> egui::Visuals {
    visuals.image_loading_spinners = false;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_disables_spinners_for_dark_and_light_themes() {
        // Arrange
        let context = egui::Context::default();

        // Act
        install(&context);

        // Assert
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let spinners = context.style_of(theme).visuals.image_loading_spinners;
            assert!(!spinners, "{theme:?} still paints image spinners");
        }
    }

    #[test]
    fn surface_visuals_keep_spinners_disabled() {
        // Arrange
        let light = egui::Visuals::light();

        // Act
        let visuals = without_spinners(light);

        // Assert
        assert!(!visuals.image_loading_spinners);
    }
}
