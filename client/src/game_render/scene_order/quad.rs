//! Source `KmQuad` footprints and their exact comparison rule.

use xlqy_core::MapSceneObject;

pub(crate) type SourceQuad = [[i32; 2]; 4];

pub(crate) fn source_quad_at(x: i32, y: i32) -> SourceQuad {
    [[x, y - 5], [x - 10, y], [x, y + 5], [x + 10, y]]
}

pub(crate) fn scene_object_quad(object: &MapSceneObject) -> Option<SourceQuad> {
    object
        .quad
        .iter()
        .any(|point| point.x != 0 || point.y != 0)
        .then(|| object.quad.map(|point| [point.x, point.y]))
}

/// Exact `KmQuad::Compare(existing, incoming)` used by the Canvas client.
/// Result 2 means the incoming drawable must be inserted before `existing`.
pub(crate) fn source_quad_compare(existing: &SourceQuad, incoming: &SourceQuad) -> u8 {
    let x01 = incoming[0][1] + (incoming[0][0] >> 1);
    let x02 = existing[0][1] + (existing[0][0] >> 1);
    let y11 = incoming[1][1] - (incoming[1][0] >> 1);
    let x22 = existing[2][1] + (existing[2][0] >> 1);
    let y31 = incoming[3][1] - (incoming[3][0] >> 1);
    let y32 = existing[3][1] - (existing[3][0] >> 1);

    if y11 < y32 && x01 < x22 {
        return 2;
    }
    if y31 > y32 && x01 > x02 {
        return 0;
    }

    let y12 = existing[1][1] - (existing[1][0] >> 1);
    let x21 = incoming[2][1] + (incoming[2][0] >> 1);
    if x21 < x02 && y31 < y12 {
        return 2;
    }
    if x01 > x02 && y31 > y32 {
        return 0;
    }
    1
}
