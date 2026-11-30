//! Typed scene-object geometry accessors.

use xlqy_core::MapSceneObject;

pub(crate) fn scene_object_rect(object: &MapSceneObject) -> Option<(f32, f32, f32, f32)> {
    object.has_area().then_some((
        object.x1 as f32,
        object.y1 as f32,
        object.x2 as f32,
        object.y2 as f32,
    ))
}

pub(crate) fn scene_object_sprite(object: &MapSceneObject) -> Option<&str> {
    (!object.sprite.is_empty()).then_some(object.sprite.as_str())
}
