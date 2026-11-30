//! Source selection highlight (`m_Blend = 1`).
//!
//! `KmGame::SelectObject` (GameClient/Src/GameMain.cpp:2236-2274) sets
//! `m_Blend = 1` on the object under the mouse and resets it to 0 when the
//! mouse leaves (`if (m_Blend == 1) m_Blend = 0`). `KmObj::DrawImage`
//! (blade2/src/KmObj.cpp:91-148) passes `m_Blend` to `KmImgFile::DrawAlpha`,
//! which indexes the sprite's sixth-of-palette table
//! (blade/src/KmImgFile.cpp:185-212). Palette 1 is built by
//! `GmSetAlphaValue(360, 360, 360)` + `GmPal24To16Blend`
//! (KmImgFile.cpp:111-113, blade/src/GmColor.cpp:118-136):
//! `channel = min(channel * 360 / 255, 255)` for every palette colour. It is a
//! steady brighten (no pulse or outline) of every body layer: monster, NPC,
//! ground item, corpse, and each `GpImgOrder` layer of a player or rider
//! (`m_Blend` reaches all of them), while the shadow layer always uses 0. A
//! translucent actor (`m_Alpha > 0`) is drawn with `DrawTrans`, which ignores
//! `m_Blend`, so it is never lit.
//!
//! Every actor here is one composited sprite (rider+mount and multi-layer
//! players included), so lighting that sprite lights the actor as one. The
//! Bevy sprite shader multiplies the linear texel by the instance colour and
//! the 8-bit sRGB target clamps the result, so a linear gain of
//! `(360/255)^2.2` reproduces the sRGB `* 360/255` with saturation (mean error
//! 1.5/255, worst 4.8/255 in the darkest shades) without a custom material.

use bevy::prelude::*;

/// Source `GmSetAlphaValue(360, 360, 360)` over the `/ 255` blend divisor.
pub const SOURCE_BRIGHTEN: f32 = 360.0 / 255.0;

/// Linear-space instance gain matching the source sRGB-space brighten.
pub fn linear_gain() -> f32 {
    SOURCE_BRIGHTEN.powf(2.2)
}

/// The lit tint for an actor sprite drawn this frame with `color`, or `None`
/// when the source would not light it (a translucent `DrawTrans` actor).
pub fn lit_color(color: Color) -> Option<Color> {
    let alpha = color.alpha();
    (alpha >= 1.0).then(|| {
        let gain = linear_gain();
        Color::LinearRgba(LinearRgba::new(gain, gain, gain, alpha))
    })
}

/// Visual key of the sprite that carries an actor's body.
pub fn sprite_key(entity_id: &str) -> String {
    format!("actor.{entity_id}.sprite")
}

/// Visual key of a player's clothes glow (`m_Image[5]`), which also receives
/// `m_Blend` in `KmObj::DrawImage` (`KmObj.cpp:154`).
pub fn cloth_effect_key(entity_id: &str) -> String {
    format!("actor.{entity_id}.cloth_effect")
}

/// Queue the highlight after this frame's actor upserts. A lit sprite is
/// invalidated in the registry, so its next upsert re-inserts the default
/// white tint: only the actor still selected is lit and a hover exit clears
/// on the next frame.
pub fn queue(commands: &mut Commands) {
    commands.queue(apply);
}

fn brighten_key(world: &mut World, key: &str) {
    let Some(entity) = world
        .get_resource::<super::WorldVisualRegistry>()
        .filter(|registry| registry.live.contains(key))
        .and_then(|registry| registry.entities.get(key).copied())
    else {
        return;
    };
    let Some(mut sprite) = world.get_mut::<Sprite>(entity) else {
        return;
    };
    // A colour placeholder (no texture yet) has no source image to light.
    if sprite.image == Handle::default() {
        return;
    }
    if let Some(color) = lit_color(sprite.color) {
        sprite.color = color;
        // The lit tint is not part of the upserted bundle: the next frame's
        // upsert must restore the plain tint once the hover moves on.
        if let Some(mut registry) = world.get_resource_mut::<super::WorldVisualRegistry>() {
            registry.invalidate(key);
        }
    }
}

/// The screen-space owner of `KmGame::m_SelObj`: the cursor/selection UI
/// writes the hovered entity id there and the world renderer only reads it.
/// This is the renderer's one entry point to that state.
pub(crate) type SelectionSource = crate::screen_ui::root::ScreenUiRuntime;

pub(crate) fn apply(world: &mut World) {
    let Some(id) = world
        .get_resource::<SelectionSource>()
        .and_then(|runtime| runtime.selected_object.clone())
    else {
        return;
    };
    brighten_key(world, &sprite_key(&id));
    brighten_key(world, &cloth_effect_key(&id));
}

#[cfg(test)]
mod tests;
