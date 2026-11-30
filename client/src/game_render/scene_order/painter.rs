//! Source painter ordering (`KmMapDraw::InsertObj`).

use super::quad::{source_quad_compare, SourceQuad};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WorldDrawableKind {
    Object(usize),
    Entity(usize),
    Portal(usize),
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WorldDrawable {
    pub(crate) quad: SourceQuad,
    pub(crate) kind: WorldDrawableKind,
}

/// Reproduce `KmMapDraw::InsertObj`, retaining submission order for ties.
pub(crate) fn source_painter_order(
    drawables: impl IntoIterator<Item = WorldDrawable>,
) -> Vec<WorldDrawable> {
    let mut ordered: Vec<WorldDrawable> = Vec::new();
    for incoming in drawables {
        let position = ordered
            .iter()
            .position(|existing| source_quad_compare(&existing.quad, &incoming.quad) == 2)
            .unwrap_or(ordered.len());
        ordered.insert(position, incoming);
    }
    ordered
}
