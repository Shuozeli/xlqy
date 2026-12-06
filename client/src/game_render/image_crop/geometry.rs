//! Where a cropped texture has to be drawn so that every visible pixel lands
//! where the full canvas would have put it (`X - CenterX + OffsetX` in
//! `KmImgFile::DrawAlpha`).

use bevy::math::{Rect, Vec2};

/// The kept box of a cropped image inside its source canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub full_width: u32,
    pub full_height: u32,
}

impl Crop {
    fn kept(&self) -> Rect {
        Rect::new(
            self.x as f32,
            self.y as f32,
            (self.x + self.width) as f32,
            (self.y + self.height) as f32,
        )
    }

    fn canvas(&self) -> Rect {
        Rect::new(0.0, 0.0, self.full_width as f32, self.full_height as f32)
    }
}

/// Sprite fields as a draw site sets them, in source canvas terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    /// `Sprite::custom_size`; `None` draws the region at its pixel size.
    pub size: Option<Vec2>,
    /// `Anchor`: x right, y up, -0.5..=0.5 across the drawn region.
    pub anchor: Vec2,
    /// `Sprite::rect` in texture pixels; `None` is the whole texture.
    pub rect: Option<Rect>,
}

/// The fields to submit for the cropped texture. `size` is `Some(ZERO)`
/// when the requested region holds no visible pixel.
pub(crate) fn cropped(crop: &Crop, authored: &Placement) -> Placement {
    let region = authored.rect.unwrap_or_else(|| crop.canvas());
    let region_size = region.size();
    if region_size.x <= 0.0 || region_size.y <= 0.0 {
        return hidden();
    }
    let drawn = authored.size.unwrap_or(region_size);
    let scale = drawn / region_size;
    // The anchor point in canvas pixels (y down).
    let pivot = Vec2::new(
        region.min.x + (authored.anchor.x + 0.5) * region_size.x,
        region.min.y + (0.5 - authored.anchor.y) * region_size.y,
    );
    let kept = crop.kept();
    let visible = region.intersect(kept);
    if visible.is_empty() {
        return hidden();
    }
    let rect = (visible != kept)
        .then(|| Rect::from_corners(visible.min - kept.min, visible.max - kept.min));
    let visible_size = visible.size();
    Placement {
        size: Some(visible_size * scale),
        anchor: Vec2::new(
            (pivot.x - visible.min.x) / visible_size.x - 0.5,
            0.5 - (pivot.y - visible.min.y) / visible_size.y,
        ),
        rect,
    }
}

fn hidden() -> Placement {
    Placement {
        size: Some(Vec2::ZERO),
        anchor: Vec2::ZERO,
        rect: None,
    }
}

/// The draw site's current intent: a field the site has not touched since
/// the last crop still shows the submitted value, so it keeps the recorded
/// source value; any other value is the site's new request.
pub(crate) fn authored_now(
    current: &Placement,
    authored: &Placement,
    submitted: &Placement,
) -> Placement {
    Placement {
        size: if current.size == submitted.size {
            authored.size
        } else {
            current.size
        },
        anchor: if current.anchor == submitted.anchor {
            authored.anchor
        } else {
            current.anchor
        },
        rect: if current.rect == submitted.rect {
            authored.rect
        } else {
            current.rect
        },
    }
}
