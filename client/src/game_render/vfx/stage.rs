//! Source stage geometry: the image direction row, frames per row and the
//! `KmImgFile` centre-point anchor of one effect stage.
use bevy::{prelude::*, sprite::Anchor};

use super::StageGeometry;

/// Image direction row and frames per row. After `MagicBlow` the explode
/// image is one direction of every frame (`m_DirNum = 1`, `m_Dir = 0`).
#[cfg(test)]
pub(super) fn stage_rows(
    visual: &xlqy_core::SkillVisualInstance,
    stage: &StageGeometry,
    frame_total: usize,
) -> (usize, usize) {
    stage_rows_with_direction(
        visual,
        stage,
        frame_total,
        visual.direction_dx,
        visual.direction_dy,
    )
}

pub(super) fn stage_rows_with_direction(
    visual: &xlqy_core::SkillVisualInstance,
    stage: &StageGeometry,
    frame_total: usize,
    direction_dx: i32,
    direction_dy: i32,
) -> (usize, usize) {
    if visual.single_direction {
        return (0, frame_total);
    }
    let per_direction = stage
        .frames_per_direction
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0 && *n <= frame_total)
        .unwrap_or(frame_total);
    let directions = stage
        .directions
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(1)
        .max(1);
    let direction = if directions >= 16 {
        xlqy_core::source_magic_direction(direction_dx, direction_dy, directions)
    } else if directions >= 8 {
        usize::from(visual.direction).min(directions - 1)
    } else {
        0
    };
    (direction, per_direction)
}

/// KmImgFile::DrawAlpha places a frame at `X - m_nCenterX`, `Y - m_nCenterY`:
/// the image's centre point, not its middle, sits on the effect's point.
pub(super) fn source_anchor(stage: &StageGeometry) -> Anchor {
    let width = stage.width.unwrap_or(0.0) as f32;
    let height = stage.height.unwrap_or(0.0) as f32;
    let (Some(cx), Some(cy)) = (stage.center_x, stage.center_y) else {
        return Anchor::CENTER;
    };
    if width <= 0.0 || height <= 0.0 {
        return Anchor::CENTER;
    }
    Anchor(Vec2::new(cx as f32 / width - 0.5, 0.5 - cy as f32 / height))
}
