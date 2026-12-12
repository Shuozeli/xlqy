//! A fingerprint of everything `frame_urls` reads except the clock.
//!
//! The clock only rotates where each current clip starts, so two frames with
//! the same key plan the same URLs (in a possibly different order). Once every
//! planned URL is admitted, a different order changes nothing, so the caller
//! can skip rebuilding the plan (about a thousand formatted frame URLs a
//! frame in a monster-dense map).
use super::plan::{actions, frame_plan_actors, ViewOrigin};
use crate::game_render::actors::remote_entity_action;
use crate::ui::Entity;
use std::hash::{DefaultHasher, Hash, Hasher};
use xlqy_core::{Sprite, SpriteAction};

pub(crate) fn frame_plan_key(
    entities: &[Entity],
    origin: impl Into<ViewOrigin>,
    summons: &[&Sprite],
) -> u64 {
    let origin = origin.into();
    // DefaultHasher::new() is SipHash with fixed keys: stable within a run.
    let mut hasher = DefaultHasher::new();
    let actors = frame_plan_actors(entities, origin);
    actors.len().hash(&mut hasher);
    for entity in actors {
        entity.id.hash(&mut hasher);
        origin.sees(entity).hash(&mut hasher);
        remote_entity_action(entity).hash(&mut hasher);
        actions(entity).len().hash(&mut hasher);
        entity.direction.hash(&mut hasher);
        hash_optional_sprite(entity.sprite.as_ref(), &mut hasher);
    }
    summons.len().hash(&mut hasher);
    for sprite in summons {
        hash_sprite(sprite, &mut hasher);
    }
    hasher.finish()
}

fn hash_optional_sprite(sprite: Option<&Sprite>, hasher: &mut DefaultHasher) {
    sprite.is_some().hash(hasher);
    if let Some(sprite) = sprite {
        hash_sprite(sprite, hasher);
    }
}

fn hash_f32s(values: &[f32], hasher: &mut DefaultHasher) {
    values.len().hash(hasher);
    for value in values {
        value.to_bits().hash(hasher);
    }
}

fn hash_sprite(sprite: &Sprite, hasher: &mut DefaultHasher) {
    let Sprite {
        frame_base,
        fw,
        fh,
        dirs,
        frames,
        cx,
        cy,
        frame_ms,
        extra,
        actions,
        first_frame_offset_y_by_direction,
        sheet_width,
        sheet_height,
        cell_width,
        cell_height,
        corpse_fades,
    } = sprite;
    frame_base.hash(hasher);
    hash_f32s(&[*fw, *fh, *cx, *cy], hasher);
    (dirs, frames, frame_ms).hash(hasher);
    extra.hash(hasher);
    hash_f32s(first_frame_offset_y_by_direction, hasher);
    (sheet_width, sheet_height, cell_width, cell_height, corpse_fades).hash(hasher);
    actions.len().hash(hasher);
    for action in actions {
        hash_action(action, hasher);
    }
}

fn hash_action(action: &SpriteAction, hasher: &mut DefaultHasher) {
    let SpriteAction {
        name,
        frames,
        frame_ms,
        frame_base,
        fw,
        fh,
        cx,
        cy,
        dirs,
        first_frame_offset_y_by_direction,
        sheet_width,
        sheet_height,
        cell_width,
        cell_height,
    } = action;
    (name, frames, frame_ms, frame_base, dirs).hash(hasher);
    hash_f32s(&[*fw, *fh, *cx, *cy], hasher);
    hash_f32s(first_frame_offset_y_by_direction, hasher);
    (sheet_width, sheet_height, cell_width, cell_height).hash(hasher);
}
