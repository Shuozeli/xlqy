//! Value comparison of world-visual bundles.
//!
//! `WorldVisualRegistry::upsert` re-inserted every visual's bundle each
//! frame, marking ~200 visuals changed even while nothing moved (sprite
//! re-extraction, transform propagation, text relayout). The registry keeps
//! the last inserted bundle and skips an equal one. Equality is plain field
//! comparison (image handles compare by asset id); formatting or reflecting
//! the bundle every frame cost more than the insert it saved.

use bevy::prelude::*;

/// Field-wise equality of a visual's components.
pub trait SameVisual: Clone + Send + Sync + 'static {
    fn same_visual(&self, other: &Self) -> bool;
}

macro_rules! same_by_eq {
    ($($ty:ty),* $(,)?) => {
        $(impl SameVisual for $ty {
            fn same_visual(&self, other: &Self) -> bool {
                self == other
            }
        })*
    };
}

same_by_eq!(
    Transform,
    Name,
    TextFont,
    TextColor,
    bevy::sprite::Anchor,
    Visibility,
    super::actor_frame_intent::ActorFrameIntent,
);

impl SameVisual for Text2d {
    fn same_visual(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl SameVisual for Mesh2d {
    fn same_visual(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<M: bevy::sprite_render::Material2d> SameVisual for bevy::sprite_render::MeshMaterial2d<M> {
    fn same_visual(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl SameVisual for TextLayout {
    fn same_visual(&self, other: &Self) -> bool {
        self.justify == other.justify && self.linebreak == other.linebreak
    }
}

impl SameVisual for Sprite {
    fn same_visual(&self, other: &Self) -> bool {
        self.image == other.image
            && self.texture_atlas == other.texture_atlas
            && self.color == other.color
            && self.flip_x == other.flip_x
            && self.flip_y == other.flip_y
            && self.custom_size == other.custom_size
            && self.rect == other.rect
            && self.image_mode == other.image_mode
    }
}

macro_rules! same_tuple {
    ($($name:ident $index:tt),+) => {
        impl<$($name: SameVisual),+> SameVisual for ($($name,)+) {
            fn same_visual(&self, other: &Self) -> bool {
                $(self.$index.same_visual(&other.$index))&&+
            }
        }
    };
}

same_tuple!(A 0);
same_tuple!(A 0, B 1);
same_tuple!(A 0, B 1, C 2);
same_tuple!(A 0, B 1, C 2, D 3);
same_tuple!(A 0, B 1, C 2, D 3, E 4);
same_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
same_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
same_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

#[cfg(test)]
mod tests {
    use super::SameVisual;
    use bevy::prelude::*;

    #[test]
    fn identical_bundles_are_the_same_visual() {
        // Arrange
        let bundle = || {
            (
                Sprite::from_color(Color::WHITE, Vec2::splat(8.0)),
                Transform::from_xyz(1.0, 2.0, 3.0),
            )
        };

        // Act
        let same = bundle().same_visual(&bundle());

        // Assert
        assert!(same);
    }

    #[test]
    fn a_moved_visual_is_not_the_same() {
        // Arrange
        let at = |x: f32| (Name::new("actor"), Transform::from_xyz(x, 0.0, 0.0));

        // Act
        let same = at(10.0).same_visual(&at(10.5));

        // Assert
        assert!(!same);
    }

    #[test]
    fn a_retinted_sprite_is_not_the_same() {
        // Arrange
        let white = Sprite::from_color(Color::WHITE, Vec2::splat(8.0));
        let mut lit = white.clone();
        lit.color = Color::srgb(1.4, 1.4, 1.4);

        // Act
        let same = white.same_visual(&lit);

        // Assert
        assert!(!same);
    }
}
