//! Source clothes aura `\hero\特效\衣服\%03d.img` (KmNpc.cpp:2022-2025).
//!
//! The aura has no direction and its own loop counter: `KmObj::NextFrame`
//! (KmObj.cpp:441-457) advances `m_EffectFrame` once per body frame tick and
//! wraps it at the image's frame count. `KmObj::DrawImage` (KmObj.cpp:144-155)
//! draws it after every body layer at `Y - m_Z`, 40 px lower while sitting.

use super::{ClothEffect, CLOTH_EFFECTS};

/// Sitting draws the aura this much lower (`if (m_State == NPC_SIT) Y += 40`).
pub const SITTING_DROP: f32 = 40.0;

/// One clothes-aura frame inside its strip sheet, plus the image centre that
/// is placed on the actor's ground point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClothEffectFrame {
    pub sheet: &'static str,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub center_x: i64,
    pub center_y: i64,
}

/// The aura frame for a clothes item class at a body tick count, or `None`
/// for class 0 (凡) and undeclared classes.
pub fn cloth_effect_frame(class: u8, body_ticks: u64) -> Option<ClothEffectFrame> {
    frame_in(CLOTH_EFFECTS, class, body_ticks)
}

fn frame_in(effects: &[ClothEffect], class: u8, body_ticks: u64) -> Option<ClothEffectFrame> {
    let effect = effects
        .iter()
        .find(|effect| effect.class == u32::from(class))?;
    let frame = u32::try_from(body_ticks % u64::from(effect.frame_count.max(1))).ok()?;
    Some(ClothEffectFrame {
        sheet: effect.sheet,
        x: frame.checked_mul(effect.frame_width)?,
        y: 0,
        width: effect.frame_width,
        height: effect.frame_height,
        center_x: effect.center_x,
        center_y: effect.center_y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EFFECTS: &[ClothEffect] = &[ClothEffect {
        class: 4,
        sheet: "player/effects/clothes-004.png",
        frame_width: 300,
        frame_height: 400,
        frame_count: 15,
        center_x: 149,
        center_y: 299,
    }];

    #[test]
    fn aura_frame_wraps_at_fifteen_ticks_independently_of_the_body() {
        // Arrange
        let ticks = 15 + 7;

        // Act
        let frame = frame_in(EFFECTS, 4, ticks).unwrap();

        // Assert
        assert_eq!(
            (frame.x, frame.y, frame.width, frame.height),
            (7 * 300, 0, 300, 400)
        );
        assert_eq!((frame.center_x, frame.center_y), (149, 299));
    }

    #[test]
    fn ordinary_clothes_class_has_no_aura() {
        // Arrange
        let ordinary = 0;

        // Act
        let frame = frame_in(EFFECTS, ordinary, 3);

        // Assert
        assert_eq!(frame, None);
    }

    #[test]
    fn every_source_clothes_class_declares_a_fifteen_frame_strip() {
        // Arrange
        let classes = 1..=4_u8;

        // Act
        let frames: Vec<_> = classes.map(|class| cloth_effect_frame(class, 16)).collect();

        // Assert
        for (index, frame) in frames.into_iter().enumerate() {
            let frame = frame.unwrap();
            assert_eq!(
                frame.sheet,
                format!("player/effects/clothes-{:03}.png", index + 1)
            );
            assert_eq!((frame.x, frame.width, frame.height), (300, 300, 400));
        }
    }
}
