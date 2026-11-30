use bevy::render::render_resource::{
    TextureFormatFeatureFlags, TextureFormatFeatures, TextureUsages,
};

use super::*;

fn features(usages: TextureUsages, flags: TextureFormatFeatureFlags) -> TextureFormatFeatures {
    TextureFormatFeatures {
        allowed_usages: usages,
        flags,
    }
}

#[test]
fn renderable_blendable_float_target_takes_the_source_gamma_path() {
    // Arrange
    let support = features(
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
        TextureFormatFeatureFlags::BLENDABLE | TextureFormatFeatureFlags::FILTERABLE,
    );

    // Act
    let supported = target_supported(support);

    // Assert
    assert!(supported);
}

#[test]
fn float_target_without_render_attachment_falls_back() {
    // Arrange: WebGL2 without EXT_color_buffer_float can sample but not render.
    let support = features(
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        TextureFormatFeatureFlags::FILTERABLE,
    );

    // Act
    let supported = target_supported(support);

    // Assert
    assert!(!supported);
}

#[test]
fn float_target_without_blending_falls_back() {
    // Arrange
    let support = features(
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        TextureFormatFeatureFlags::FILTERABLE,
    );

    // Act
    let supported = target_supported(support);

    // Assert
    assert!(!supported);
}

#[test]
fn missing_adapter_falls_back() {
    // Arrange / Act
    let (path, detail) = decide(None);

    // Assert
    assert_eq!(path, WorldCompositing::LinearFallback);
    assert_eq!(detail, "no render adapter");
}

#[test]
fn path_labels_are_stable() {
    // Arrange / Act
    let labels = [
        WorldCompositing::SourceGamma.label(),
        WorldCompositing::LinearFallback.label(),
    ];

    // Assert
    assert_eq!(labels, ["source-gamma", "linear-fallback"]);
}
