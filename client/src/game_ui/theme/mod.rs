pub const LOGICAL_WIDTH: f32 = 800.0;
pub const LOGICAL_HEIGHT: f32 = 600.0;

/// Keep the original text unchanged. The source bitmap font advances ASCII at
/// roughly half the width of a CJK glyph; converting ASCII to Unicode
/// full-width forms doubles numeric fields and makes them overlap adjacent
/// source rows and columns. Parley uses the registered family and its built-in
/// Latin fallback for glyphs absent from the compact CJK face.
pub fn display_text(value: impl AsRef<str>) -> String {
    value.as_ref().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_text_preserves_half_width_ascii_metrics() {
        assert_eq!(display_text("Lv.90 12/34"), "Lv.90 12/34");
        assert_eq!(display_text("道家"), "道家");
    }
}
