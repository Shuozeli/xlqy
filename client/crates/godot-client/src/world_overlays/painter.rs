//! What is drawn before what.

use xlqy_core::MapSceneObject;

// ── 4. Exact `KmMapDraw::InsertObj` (`KmQuad::Compare`) Painter Order ────────

pub type SourceQuad = [[i32; 2]; 4];

pub fn source_quad_at(x: i32, y: i32) -> SourceQuad {
    [[x, y - 5], [x - 10, y], [x, y + 5], [x + 10, y]]
}

pub fn scene_object_quad(object: &MapSceneObject) -> Option<SourceQuad> {
    object
        .quad
        .iter()
        .any(|point| point.x != 0 || point.y != 0)
        .then(|| object.quad.map(|point| [point.x, point.y]))
}

pub fn source_quad_compare(existing: &SourceQuad, incoming: &SourceQuad) -> u8 {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawableKind {
    SceneObj(usize),
    RemoteActor(usize),
    Portal(usize),
    LocalPlayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldDrawable {
    pub quad: SourceQuad,
    pub kind: DrawableKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectOwnerLayer {
    pub owner: DrawableKind,
    pub behind: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderedItem {
    World(DrawableKind),
    Vfx(usize),
}

pub fn source_painter_order(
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

pub fn layer_effects_into_order(
    ordered: Vec<WorldDrawable>,
    effects: impl IntoIterator<Item = (SourceQuad, Option<EffectOwnerLayer>)>,
) -> Vec<OrderedItem> {
    let mut painted: Vec<(
        SourceQuad,
        Option<DrawableKind>,
        Option<EffectOwnerLayer>,
        usize,
    )> = ordered
        .into_iter()
        .map(|d| (d.quad, Some(d.kind), None, 0))
        .collect();
    for (index, (quad, owner_layer)) in effects.into_iter().enumerate() {
        let position = owner_layer
            .and_then(|layer| {
                let owner_pos = painted
                    .iter()
                    .position(|(_, kind, _, _)| *kind == Some(layer.owner))?;
                if layer.behind {
                    Some(owner_pos)
                } else {
                    let mut after = owner_pos + 1;
                    while after < painted.len()
                        && painted[after].2.is_some_and(|existing| {
                            existing.owner == layer.owner && !existing.behind
                        })
                    {
                        after += 1;
                    }
                    Some(after)
                }
            })
            .unwrap_or_else(|| {
                painted
                    .iter()
                    .position(|(existing, _, _, _)| source_quad_compare(existing, &quad) == 2)
                    .unwrap_or(painted.len())
            });
        painted.insert(position, (quad, None, owner_layer, index));
    }
    painted
        .into_iter()
        .map(|(_, kind, _, vfx_idx)| match kind {
            Some(k) => OrderedItem::World(k),
            None => OrderedItem::Vfx(vfx_idx),
        })
        .collect()
}
