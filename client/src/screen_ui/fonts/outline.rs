//! The source's text outline for every egui string.
//!
//! `KmDotFont::DrawText(x, y, text, color, TRUE)` — 333 of the 334 source
//! calls — first paints `DrawFontOutLine` in black: the four edge
//! neighbours of each dot opaque and the four diagonals at alpha 16/32,
//! then the dots themselves. egui text has no outline, so after each egui
//! pass every light-coloured text shape gets those eight black copies,
//! offset by one dot (the font size / 12), directly beneath it.
//!
//! Dark text (all channels below 128) stays unoutlined: that is the VCL
//! assistant dialog's black-on-grey Windows text, which never had one.

use std::sync::Arc;

use bevy::prelude::*;
use bevy_egui::{egui, EguiFullOutput, EguiPostUpdateSet};
use egui::epaint::{ClippedShape, Shape, TextShape};

pub struct TextOutlinePlugin;

impl Plugin for TextOutlinePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            outline_text
                .after(EguiPostUpdateSet::EndPass)
                .before(EguiPostUpdateSet::ProcessOutput),
        );
    }
}

/// `(dx, dy, alpha)` of `DrawFontOutLine`'s eight neighbour pixels.
pub const NEIGHBOURS: [(f32, f32, u8); 8] = [
    (-1.0, 0.0, 255),
    (0.0, -1.0, 255),
    (1.0, 0.0, 255),
    (0.0, 1.0, 255),
    (-1.0, -1.0, 128),
    (-1.0, 1.0, 128),
    (1.0, -1.0, 128),
    (1.0, 1.0, 128),
];

fn outline_text(mut outputs: Query<&mut EguiFullOutput>) {
    for mut output in &mut outputs {
        if let Some(full) = output.0.as_mut() {
            full.shapes = outline(std::mem::take(&mut full.shapes));
        }
    }
}

/// `shapes` with each light text shape preceded by its black outline.
pub fn outline(shapes: Vec<ClippedShape>) -> Vec<ClippedShape> {
    let mut result = Vec::with_capacity(shapes.len());
    for ClippedShape { clip_rect, shape } in shapes {
        push(&mut result, clip_rect, shape);
    }
    result
}

fn push(result: &mut Vec<ClippedShape>, clip_rect: egui::Rect, shape: Shape) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                push(result, clip_rect, shape);
            }
        }
        Shape::Text(text) => {
            for copy in outline_copies(&text) {
                result.push(ClippedShape {
                    clip_rect,
                    shape: Shape::Text(copy),
                });
            }
            result.push(ClippedShape {
                clip_rect,
                shape: Shape::Text(text),
            });
        }
        shape => result.push(ClippedShape { clip_rect, shape }),
    }
}

/// The text colours a shape paints its glyphs with.
fn glyph_colors(text: &TextShape) -> Vec<egui::Color32> {
    if let Some(color) = text.override_text_color {
        return vec![color];
    }
    text.galley
        .job
        .sections
        .iter()
        .map(|section| match section.format.color {
            egui::Color32::PLACEHOLDER => text.fallback_color,
            color => color,
        })
        .collect()
}

fn outline_copies(text: &TextShape) -> Vec<TextShape> {
    let colors = glyph_colors(text);
    let light = colors.iter().any(|color| {
        let [r, g, b, _] = color.to_srgba_unmultiplied();
        r.max(g).max(b) >= 128
    });
    let alpha = colors.iter().map(|color| color.a()).max().unwrap_or(0);
    if !light || alpha == 0 || text.galley.is_empty() {
        return Vec::new();
    }
    let size = text
        .galley
        .job
        .sections
        .first()
        .map_or(crate::source_font::SIZE, |section| {
            section.format.font_id.size
        });
    let dot = size / crate::source_font::SIZE;
    let galley = glyphs_only(&text.galley);
    NEIGHBOURS
        .iter()
        .map(|&(dx, dy, weight)| {
            let mut copy = text.clone();
            copy.galley = galley.clone();
            copy.pos += egui::vec2(dx, dy) * dot;
            copy.underline = egui::Stroke::NONE;
            let shade = (u16::from(weight) * u16::from(alpha) / 255) as u8;
            copy.override_text_color = Some(egui::Color32::from_black_alpha(shade));
            copy
        })
        .collect()
}

/// The galley without selection/background quads, so the outline only
/// shadows glyphs (a `TextEdit` selection must not grow a black rim).
fn glyphs_only(galley: &Arc<egui::Galley>) -> Arc<egui::Galley> {
    let only_glyphs = galley.rows.iter().all(|row| {
        let visuals = &row.row.visuals;
        visuals.glyph_vertex_range == (0..visuals.mesh.vertices.len())
    });
    if only_glyphs {
        return galley.clone();
    }
    let mut stripped = (**galley).clone();
    for placed in &mut stripped.rows {
        let mut row = (*placed.row).clone();
        let range = row.visuals.glyph_vertex_range.clone();
        let mesh = &mut row.visuals.mesh;
        let start = range.start as u32;
        let indices = mesh
            .indices
            .chunks(3)
            .filter(|triangle| {
                triangle
                    .iter()
                    .all(|index| range.contains(&(*index as usize)))
            })
            .flatten()
            .map(|index| index - start)
            .collect();
        mesh.vertices = mesh.vertices[range.clone()].to_vec();
        mesh.indices = indices;
        row.visuals.glyph_vertex_range = 0..mesh.vertices.len();
        placed.row = Arc::new(row);
    }
    stripped.num_vertices = stripped
        .rows
        .iter()
        .map(|row| row.row.visuals.mesh.vertices.len())
        .sum();
    stripped.num_indices = stripped
        .rows
        .iter()
        .map(|row| row.row.visuals.mesh.indices.len())
        .sum();
    Arc::new(stripped)
}

#[cfg(test)]
mod tests;
