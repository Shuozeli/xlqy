use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::{Sprite, SpriteAction};

pub(crate) fn sprite(source: p::MountAppearance<'_>) -> Result<Sprite, String> {
    let base = source.frame_base().unwrap_or_default();
    if !base.starts_with("mount/")
        || base.contains("..")
        || source.frame_width() == 0
        || source.frame_height() == 0
        || source.directions() != 8
        || source.frames_per_direction() != 10
        || source.stand_frame_ms() == 0
        || source.run_frame_ms() == 0
        || [
            source.stand_first_frame_offset_y_by_direction(),
            source.run_first_frame_offset_y_by_direction(),
        ]
        .into_iter()
        .flatten()
        .any(|offsets| offsets.len() != 8)
    {
        return Err("invalid mount appearance descriptor".into());
    }
    Ok(Sprite {
        frame_base: base.into(),
        fw: source.frame_width() as f32,
        fh: source.frame_height() as f32,
        cx: source.center_x() as f32,
        cy: source.center_y() as f32,
        dirs: i64::from(source.directions()),
        frames: i64::from(source.frames_per_direction()),
        frame_ms: i64::from(source.stand_frame_ms()),
        extra: format!(
            "cloth={}&weapon={}",
            (source.cloth_appearance() & 0xff).max(1),
            source.weapon_appearance() & 0xff
        ),
        actions: [
            (
                "骑站",
                source.stand_frame_ms(),
                source.stand_first_frame_offset_y_by_direction(),
            ),
            (
                "骑行",
                source.run_frame_ms(),
                source.run_first_frame_offset_y_by_direction(),
            ),
        ]
        .into_iter()
        .map(|(name, ms, label_offsets)| SpriteAction {
            name: name.into(),
            frames: i64::from(source.frames_per_direction()),
            frame_ms: i64::from(ms),
            // Rider 衣服 OffsetY in composite coordinates (KmObj::DrawName
            // anchors the name/帮派 labels to m_Image[0], not the mount).
            first_frame_offset_y_by_direction: label_offsets
                .map(|offsets| offsets.iter().map(|offset| offset as f32).collect())
                .unwrap_or_default(),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    })
}
