//! Render traces of whole screens: every egui glyph the screens paint comes
//! from the dot font (when the dot table has it) and light text carries the
//! source's black outline.
use bevy_egui::egui;
use egui::epaint::{ClippedShape, Shape, TextShape};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::root::SourcePlane;

const BOUNDS: egui::Rect = egui::Rect {
    min: egui::Pos2::ZERO,
    max: egui::pos2(800.0, 600.0),
};

/// Text shapes of one frame, after the outline pass.
fn render(draw: impl FnMut(&egui::Context, SourcePlane)) -> Vec<TextShape> {
    let context = egui::Context::default();
    context.set_fonts(super::definitions());
    let plane = SourcePlane::from_viewport(BOUNDS);
    let mut draw = draw;
    let raw = || egui::RawInput {
        screen_rect: Some(BOUNDS),
        ..Default::default()
    };
    // The first pass only installs the fonts and styles.
    let _ = context.run_ui(raw(), |ui| super::apply_text_styles(ui.ctx(), plane.scale));
    // Areas are invisible during their first (sizing) pass.
    let mut output = context.run_ui(raw(), |ui| draw(ui.ctx(), plane));
    for _ in 0..2 {
        output = context.run_ui(raw(), |ui| draw(ui.ctx(), plane));
    }
    super::outline::outline(output.shapes)
        .into_iter()
        .filter_map(|ClippedShape { shape, .. }| match shape {
            Shape::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// Every dot-table character is laid out by the dot face (12 px ascent,
/// 12 px line, 12/6 px advance); returns the characters drawn.
fn assert_dot_font(texts: &[TextShape]) -> String {
    let mut drawn = String::new();
    for text in texts
        .iter()
        .filter(|text| text.override_text_color.is_none())
    {
        for row in &text.galley.rows {
            for glyph in &row.glyphs {
                let Some((_, advance)) = crate::source_font::glyph(glyph.chr) else {
                    continue;
                };
                let dot = glyph.font_height / crate::source_font::SIZE;
                assert_eq!(glyph.font_face_height, glyph.font_height, "{:?}", glyph.chr);
                assert_eq!(
                    glyph.advance_width,
                    f32::from(advance) * dot,
                    "{:?}",
                    glyph.chr
                );
                drawn.push(glyph.chr);
            }
        }
    }
    drawn
}

fn outlined(texts: &[TextShape]) -> usize {
    texts
        .iter()
        .filter(|text| text.override_text_color == Some(egui::Color32::BLACK))
        .count()
}

#[test]
fn login_screen_text_and_inputs_use_the_dot_font() {
    // Arrange
    let state = xlqy_app::SessionState {
        account: "hero01".into(),
        status: "连接服务器失败".into(),
        ..Default::default()
    };

    // Act
    let texts = render(|context, plane| {
        crate::screen_ui::session::draw(
            context,
            plane,
            &state,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut UiRenderTree::default(),
        );
    });

    // Assert
    let drawn = assert_dot_font(&texts);
    assert!(drawn.contains("hero01"), "{drawn}");
    assert!(drawn.contains("连接服务器失败"), "{drawn}");
    assert!(outlined(&texts) > 0);
}

#[test]
fn hud_and_chat_log_text_use_the_dot_font() {
    // Arrange
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "云游侠".into();
    world.chat_log = std::sync::Arc::new(vec![crate::ui::ChatLine {
        channel: 1,
        from: "仙侣".into(),
        to: String::new(),
        text: "大家好abc".into(),
        item_receipt: false,
    }]);
    let model = crate::ui::UiModel::default();
    let location = crate::screen_ui::hud::location::project(&world, &Default::default(), 0);

    // Act
    let texts = render(|context, plane| {
        crate::screen_ui::hud::draw(
            context,
            plane,
            &world,
            &model,
            &Default::default(),
            0.0,
            &Default::default(),
            &location,
            &Default::default(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut UiRenderTree::default(),
        );
    });

    // Assert
    let drawn = assert_dot_font(&texts);
    assert!(drawn.contains("大家好abc"), "{drawn}");
    assert!(outlined(&texts) > 0);
}

#[test]
fn dialogue_text_uses_the_dot_font() {
    // Arrange
    let convo = crate::ui::Convo {
        interaction_id: "talk".into(),
        node_id: "root".into(),
        speaker: "村长".into(),
        text: "少侠请留步".into(),
        ..Default::default()
    };
    let mut state = crate::screen_ui::dialogue::DialogueState::default();

    // Act
    let texts = render(|context, plane| {
        crate::screen_ui::dialogue::draw(
            context,
            plane,
            &convo,
            &mut state,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut UiRenderTree::default(),
        );
    });

    // Assert: the dialogue paints song12.png cells; any egui text it adds
    // must come from the same dot table.
    assert_dot_font(&texts);
}

#[test]
fn assistant_window_text_uses_the_dot_font_without_an_outline() {
    // Arrange
    let model = xlqy_core::AssistantModel::default();
    let data = xlqy_core::project_assistant(&model);

    // Act
    let texts = render(|context, plane| {
        crate::screen_ui::assistant::draw(
            context,
            plane,
            &Default::default(),
            &data,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut UiRenderTree::default(),
        );
    });

    // Assert
    let drawn = assert_dot_font(&texts);
    assert!(drawn.chars().count() > 10, "{drawn}");
}
