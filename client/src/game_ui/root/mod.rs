pub fn logical_scale(width: f32, height: f32) -> f32 {
    (width / super::theme::LOGICAL_WIDTH)
        .min(height / super::theme::LOGICAL_HEIGHT)
        .max(0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_canvas_is_uniformly_letterboxed() {
        assert_eq!(logical_scale(800.0, 600.0), 1.0);
        assert_eq!(logical_scale(1600.0, 900.0), 1.5);
        assert_eq!(logical_scale(390.0, 844.0), 0.4875);
    }
}
