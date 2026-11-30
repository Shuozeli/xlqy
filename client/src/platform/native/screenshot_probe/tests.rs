use std::ffi::OsString;

use super::parse_path;

#[test]
fn screenshot_probe_is_off_without_an_explicit_path() {
    // Arrange
    let path = None;

    // Act
    let result = parse_path(path);

    // Assert
    assert_eq!(result.unwrap(), None);
}

#[test]
fn screenshot_probe_requires_an_absolute_png_path() {
    // Arrange
    let relative = Some(OsString::from("capture.png"));
    let non_png = Some(std::env::temp_dir().join("capture.jpg").into_os_string());
    let absolute = std::env::temp_dir().join("capture.png");

    // Act
    let relative_result = parse_path(relative);
    let non_png_result = parse_path(non_png);
    let absolute_result = parse_path(Some(absolute.clone().into_os_string()));

    // Assert
    assert!(relative_result.is_err());
    assert!(non_png_result.is_err());
    assert_eq!(absolute_result.unwrap(), Some(absolute));
}
