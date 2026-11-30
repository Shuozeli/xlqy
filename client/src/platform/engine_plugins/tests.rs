use super::*;

#[test]
fn native_log_filter_is_the_engine_default() {
    // Arrange
    let expected = DEFAULT_FILTER;

    // Act
    let filter = log_filter();

    // Assert
    assert_eq!(filter, expected);
}

#[test]
fn texture_uploads_are_budgeted_per_frame() {
    // Arrange
    let expected = Some(UPLOAD_BYTES_PER_FRAME);

    // Act
    let budget = upload_budget();

    // Assert
    assert_eq!(budget.max_bytes, expected);
}

#[test]
fn world_images_filter_linearly_to_prevent_scroll_shimmer() {
    // Arrange
    let expected = (ImageFilterMode::Linear, ImageFilterMode::Linear);

    // Act
    let sampler = pixel_art_sampler();

    // Assert
    assert_eq!((sampler.mag_filter, sampler.min_filter), expected);
}
