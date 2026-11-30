use super::{INSPECTION_PANEL, INSPECTION_WINDOW};

#[test]
fn inspection_hit_window_does_not_stretch_the_source_panel() {
    assert_eq!(INSPECTION_WINDOW, (0.0, 18.0, 320.0, 400.0));
    assert_eq!(INSPECTION_PANEL, (0.0, 18.0, 309.0, 376.0));
    assert_ne!(INSPECTION_WINDOW, INSPECTION_PANEL);
}
