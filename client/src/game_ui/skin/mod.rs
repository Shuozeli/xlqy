use bevy::prelude::*;
use bevy::sprite::Text2dShadow;
use bevy::text::{FontSmoothing, LineHeight};

/// World-space actor labels still use Bevy text. Screen-space fonts are owned
/// by egui in `screen_ui`. Both draw the source `KmDotFont` glyphs
/// ([`crate::source_font::DOT_FONT`]); overhead names are `KmObj::DrawName`
/// text, which the source outlines in black like every `DrawText` string.
#[derive(Resource, Default)]
pub struct UiSkin {
    pub font: Handle<Font>,
    /// GBK symbol fallback; cosmic-text falls back to any loaded face.
    pub symbols: Handle<Font>,
    /// GBK hanzi outside GB2312 (the dot table covers GB2312 only).
    pub hanzi: Handle<Font>,
}

pub fn load(mut skin: ResMut<UiSkin>, mut fonts: ResMut<Assets<Font>>) {
    skin.font = fonts.add(Font::from_bytes(crate::source_font::DOT_FONT.to_vec()));
    skin.symbols = fonts.add(Font::from_bytes(crate::screen_ui::fonts::SYMBOLS.to_vec()));
    skin.hanzi = fonts.add(Font::from_bytes(
        crate::screen_ui::fonts::HANZI_FALLBACK.to_vec(),
    ));
}

/// One source dot for a label drawn at `size` pixels.
pub fn dot(size: f32) -> f32 {
    size / crate::source_font::SIZE
}

pub fn apply_font(
    mut commands: Commands,
    skin: Res<UiSkin>,
    mut text: Query<(Entity, &mut TextFont, &mut LineHeight, Option<&TextColor>), Added<TextFont>>,
    mut recoloured: Query<(&TextColor, &mut Text2dShadow), Changed<TextColor>>,
) {
    if skin.font == Handle::default() {
        return;
    }
    for (entity, mut text_font, mut line_height, color) in &mut text {
        text_font.font = bevy::text::FontSource::Family(crate::source_font::FAMILY.into());
        // Whole dots, no smoothing: the source blits the 12 px dot table.
        text_font.font_smoothing = FontSmoothing::None;
        let FontSize::Px(size) = text_font.font_size else {
            continue;
        };
        *line_height = LineHeight::Px(size);
        let alpha = color.map_or(1.0, |color| color.0.alpha());
        commands.entity(entity).insert(shadow(size, alpha));
    }
    for (color, mut text_shadow) in &mut recoloured {
        text_shadow.color = Color::BLACK.with_alpha(color.0.alpha());
    }
}

/// `DrawFontOutLine`'s black rim as Bevy's single text shadow: one dot
/// down-right, fading with the label.
pub fn shadow(size: f32, alpha: f32) -> Text2dShadow {
    Text2dShadow {
        offset: Vec2::new(dot(size), -dot(size)),
        color: Color::BLACK.with_alpha(alpha),
    }
}

#[cfg(test)]
mod tests;
