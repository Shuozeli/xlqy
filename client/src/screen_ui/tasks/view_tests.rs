use super::*;
use crate::screen_ui::tasks::detail_text::{parse_source_color_spans, wrap_colored_spans};

#[test]
fn source_color_tags_parse_into_colored_spans() {
    let spans = parse_source_color_spans("前往<color=255,0,0>杭州城</color>对话", TEXT);
    assert_eq!(
        spans,
        vec![
            ("前往".into(), TEXT),
            ("杭州城".into(), egui::Color32::from_rgb(255, 0, 0)),
            ("对话".into(), TEXT),
        ]
    );
}

#[test]
fn pixel_width_wrapping_packs_ascii_across_full_width() {
    let spans = vec![("abcdefghij".into(), TEXT)];
    let wrapped = wrap_colored_spans(&spans, 30.0);
    assert_eq!(wrapped.len(), 2);
    assert_eq!(wrapped[0], vec![("abcde".into(), TEXT)]);
    assert_eq!(wrapped[1], vec![("fghij".into(), TEXT)]);
}
