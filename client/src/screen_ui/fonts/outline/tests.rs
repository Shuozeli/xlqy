use super::*;

fn text_shape(color: egui::Color32, size: f32) -> (egui::Context, ClippedShape) {
    let context = egui::Context::default();
    context.set_fonts(crate::screen_ui::fonts::definitions());
    let _ = context.run_ui(egui::RawInput::default(), |_| {});
    let galley = context.fonts_mut(|fonts| {
        fonts.layout_no_wrap("云A".into(), egui::FontId::proportional(size), color)
    });
    let shape = Shape::galley(egui::pos2(10.0, 20.0), galley, color);
    let clip_rect = egui::Rect::EVERYTHING;
    (context, ClippedShape { clip_rect, shape })
}

fn texts(shapes: &[ClippedShape]) -> Vec<&TextShape> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn light_text_is_drawn_over_the_eight_black_outline_copies() {
    // Arrange
    let (_context, shape) = text_shape(egui::Color32::WHITE, 12.0);

    // Act
    let shapes = outline(vec![shape]);

    // Assert
    let texts = texts(&shapes);
    assert_eq!(texts.len(), 9);
    for (copy, (dx, dy, alpha)) in texts.iter().zip(NEIGHBOURS) {
        assert_eq!(copy.pos, egui::pos2(10.0 + dx, 20.0 + dy));
        assert_eq!(
            copy.override_text_color,
            Some(egui::Color32::from_black_alpha(alpha))
        );
    }
    assert_eq!(texts[8].pos, egui::pos2(10.0, 20.0));
    assert_eq!(texts[8].override_text_color, None);
}

#[test]
fn outline_offsets_are_one_dot_at_the_text_scale() {
    // Arrange
    let (_context, shape) = text_shape(egui::Color32::YELLOW, 24.0);

    // Act
    let shapes = outline(vec![shape]);

    // Assert
    assert_eq!(texts(&shapes)[0].pos, egui::pos2(8.0, 20.0));
}

#[test]
fn dark_dialog_text_keeps_no_outline() {
    // Arrange
    let (_context, shape) = text_shape(egui::Color32::BLACK, 12.0);

    // Act
    let shapes = outline(vec![shape]);

    // Assert
    assert_eq!(texts(&shapes).len(), 1);
}

#[test]
fn outline_fades_with_translucent_text() {
    // Arrange
    let color = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 102);
    let (_context, shape) = text_shape(color, 12.0);

    // Act
    let shapes = outline(vec![shape]);

    // Assert
    let first = texts(&shapes)[0].override_text_color.unwrap();
    assert_eq!(first.a(), 102);
}

#[test]
fn nested_shape_lists_are_flattened_and_non_text_shapes_kept() {
    // Arrange
    let (_context, text) = text_shape(egui::Color32::WHITE, 12.0);
    let rect = Shape::rect_filled(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(4.0)),
        0.0,
        egui::Color32::RED,
    );
    let nested = ClippedShape {
        clip_rect: text.clip_rect,
        shape: Shape::Vec(vec![rect, text.shape]),
    };

    // Act
    let shapes = outline(vec![nested]);

    // Assert
    assert_eq!(shapes.len(), 10);
    assert!(matches!(shapes[0].shape, Shape::Rect(_)));
}

#[test]
fn selection_backgrounds_are_not_outlined() {
    // Arrange
    let (_context, shape) = text_shape(egui::Color32::WHITE, 12.0);
    let Shape::Text(mut text) = shape.shape else {
        unreachable!()
    };
    let mut galley = (*text.galley).clone();
    let mut row = (*galley.rows[0].row).clone();
    let glyph_vertices = row.visuals.mesh.vertices.len();
    let background = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(24.0, 12.0));
    let mut selection = egui::Mesh::default();
    selection.add_colored_rect(background, egui::Color32::BLUE);
    selection.append(row.visuals.mesh.clone());
    row.visuals.mesh = selection;
    row.visuals.glyph_vertex_range = 4..4 + glyph_vertices;
    galley.rows[0].row = Arc::new(row);
    text.galley = Arc::new(galley);

    // Act
    let shapes = outline(vec![ClippedShape {
        clip_rect: shape.clip_rect,
        shape: Shape::Text(text),
    }]);

    // Assert
    let copy = texts(&shapes)[0];
    assert_eq!(
        copy.galley.rows[0].row.visuals.mesh.vertices.len(),
        glyph_vertices
    );
    assert_eq!(
        copy.galley.rows[0].row.visuals.glyph_vertex_range,
        0..glyph_vertices
    );
    assert_eq!(
        texts(&shapes)[8].galley.rows[0]
            .row
            .visuals
            .mesh
            .vertices
            .len(),
        glyph_vertices + 4
    );
}
