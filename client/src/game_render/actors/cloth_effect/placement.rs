//! Where and which source clothes-aura frame to draw for one actor.

use bevy::math::{Rect, Vec2};

use crate::package_assets::frames::{parse_equipment_appearance, player};
use crate::ui;

/// Source `m_Z` of a mounted rider (`m_Z = (m_Mount < 256) ? 0 : 60`,
/// KmNpc.cpp:2100); the aura rises with the rider.
const MOUNTED_Z: f32 = 60.0;

/// One aura frame: its strip sheet, the crop inside it, the image centre
/// (sprite anchor) and the source-pixel offset of that centre below the
/// actor's ground point (negative is up).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AuraPlacement {
    pub sheet: &'static str,
    pub rect: Rect,
    pub center: Vec2,
    pub drop_y: f32,
    pub aura_tint: u8,
}

/// `KmObj::DrawImage` paints `m_Image[5]` only for player bodies, after every
/// body layer (KmObj.cpp:144-155). Its counter advances once per body frame
/// tick (`m_Interval`) and wraps at 15 (KmObj.cpp:441-457), so the frame is
/// the elapsed body ticks of the current action modulo the strip length.
pub(crate) fn placement(
    descriptor: &ui::Sprite,
    action: Option<&str>,
    seconds: f64,
) -> Option<AuraPlacement> {
    let mounted = is_source(&descriptor.frame_base, "mount/");
    if !mounted && !is_source(&descriptor.frame_base, "player/") {
        return None;
    }
    let appearance = parse_equipment_appearance(&descriptor.extra)?;
    let class = appearance.cloth_class;
    let action = action.unwrap_or(if mounted { "骑站" } else { "站立" });
    let (_, frame_ms) = super::super::pose_clock::clip_timing(descriptor, action);
    let ticks = (seconds.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let frame = player::cloth_effect_frame(class, ticks)?;
    let min = Vec2::new(frame.x as f32, frame.y as f32);
    let drop_y = if mounted {
        -MOUNTED_Z
    } else if action == "打坐" {
        player::SITTING_DROP
    } else {
        0.0
    };
    Some(AuraPlacement {
        sheet: frame.sheet,
        rect: Rect::from_corners(
            min,
            min + Vec2::new(frame.width as f32, frame.height as f32),
        ),
        center: Vec2::new(frame.center_x as f32, frame.center_y as f32),
        drop_y,
        aura_tint: appearance.aura_tint,
    })
}

fn is_source(frame_base: &str, prefix: &str) -> bool {
    frame_base.trim_start_matches('/').starts_with(prefix)
}
