//! i18n Phase 1: the 仙侣助手 window rendered in English, tab by tab.
//!
//! Every label the Chinese render shows that has an English entry must be
//! shown in English, and English text that is wider than its slot is
//! reported (layout pass P1.6; measured with the song12 glyph table).

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane, source_text};
use bevy_egui::egui;
use xlqy_core::i18n::{tr, with_ui_locale, Locale};
use xlqy_core::{AssistantModel, AssistantTab};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

fn render(tab: AssistantTab) -> UiRenderTree {
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.window.position = [182, 117];
    model.runtime.selected_tab = tab;
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut interactive,
                &mut events,
                &mut trace,
            );
            super::window::draw(&ctx, &mut frame, &Default::default(), &data, &server);
        },
    );
    trace
}

/// `(node id, text, node width in px)` of every painted text.
fn texts(trace: &UiRenderTree) -> Vec<(String, String, f32)> {
    trace
        .nodes
        .iter()
        .flat_map(|node| {
            let width = node.rect.as_ref().map_or(0.0, |r| r.width as f32 / 100.0);
            node.paint.iter().filter_map(move |paint| match paint {
                UiPaintTrace::Text { value, .. } => Some((node.id.clone(), value.clone(), width)),
                _ => None,
            })
        })
        .collect()
}

fn has_cjk(text: &str) -> bool {
    xlqy_core::i18n::text::contains_cjk(text)
}

#[test]
fn every_assistant_tab_shows_translated_labels_in_english() {
    // Arrange
    let tabs = AssistantTab::ALL;

    // Act
    let renders: Vec<(Vec<_>, Vec<_>)> = tabs
        .iter()
        .map(|&tab| {
            let chinese = with_ui_locale(Locale::ZhCn, || texts(&render(tab)));
            let english = with_ui_locale(Locale::En, || texts(&render(tab)));
            (chinese, english)
        })
        .collect();

    // Assert
    let mut translated = 0;
    let mut missing = Vec::new();
    for (tab, (chinese, english)) in tabs.iter().zip(&renders) {
        for (_, text, _) in chinese {
            let expected = tr(Locale::En, text);
            if expected != text.as_str() {
                translated += 1;
                if !english.iter().any(|(_, value, _)| value == expected) {
                    missing.push(format!("{tab:?}: {text} should show as {expected}"));
                }
            }
        }
        let chinese_cjk = chinese.iter().filter(|(_, t, _)| has_cjk(t)).count();
        let english_cjk = english.iter().filter(|(_, t, _)| has_cjk(t)).count();
        assert!(english_cjk <= chinese_cjk, "{tab:?}");
    }
    assert!(translated > 20, "only {translated} labels have English entries");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn chinese_assistant_render_is_unchanged_by_the_english_tables() {
    // Arrange
    let tab = AssistantTab::Basic;

    // Act
    let default_render = texts(&render(tab));
    let chinese = with_ui_locale(Locale::ZhCn, || texts(&render(tab)));

    // Assert
    assert_eq!(default_render, chinese);
}

#[test]
fn english_assistant_labels_overflow_report() {
    // Arrange
    let tabs = AssistantTab::ALL;

    // Act
    let overflows: Vec<String> = tabs
        .iter()
        .flat_map(|&tab| with_ui_locale(Locale::En, || texts(&render(tab))))
        .filter(|(_, text, width)| *width >= 12.0 && source_text::width(text) > *width + 0.5)
        .map(|(id, text, width)| format!("{id}: {text:?} {} > {width}", source_text::width(&text)))
        .collect();

    // Assert: every English label fits its slot (10 were fitted on 2026-11-19).
    assert!(overflows.is_empty(), "{}", overflows.join("\n"));
}
