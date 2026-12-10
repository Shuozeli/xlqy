use super::MountSpriteDescriptor;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, WIPOffset};

pub(crate) fn encode<'a>(
    b: &mut FlatBufferBuilder<'a>,
    sprite: Option<&MountSpriteDescriptor>,
) -> WIPOffset<p::S2cMountAppearance<'a>> {
    let sprite = sprite.map(|s| encode_descriptor(b, s));
    p::S2cMountAppearance::create(b, &p::S2cMountAppearanceArgs { sprite })
}

/// One `MountAppearance` table, shared by the owner refresh and the
/// per-player `NpcView.mount_appearance` composite.
pub(crate) fn encode_descriptor<'a>(
    b: &mut FlatBufferBuilder<'a>,
    s: &MountSpriteDescriptor,
) -> WIPOffset<p::MountAppearance<'a>> {
    let frame_base = b.create_string(&s.frame_base);
    let stand_offsets = b.create_vector(&s.stand_first_frame_offset_y_by_direction);
    let run_offsets = b.create_vector(&s.run_first_frame_offset_y_by_direction);
    p::MountAppearance::create(
        b,
        &p::MountAppearanceArgs {
            frame_base: Some(frame_base),
            frame_width: s.frame_width,
            frame_height: s.frame_height,
            directions: s.directions,
            frames_per_direction: s.frames_per_direction,
            center_x: s.center_x,
            center_y: s.center_y,
            cloth_appearance: s.cloth_appearance,
            weapon_appearance: s.weapon_appearance,
            stand_frame_ms: s.stand_frame_ms,
            run_frame_ms: s.run_frame_ms,
            stand_first_frame_offset_y_by_direction: Some(stand_offsets),
            run_first_frame_offset_y_by_direction: Some(run_offsets),
        },
    )
}

pub(crate) fn decode(s: p::MountAppearance<'_>) -> MountSpriteDescriptor {
    MountSpriteDescriptor {
        frame_base: s.frame_base().unwrap_or_default().into(),
        frame_width: s.frame_width(),
        frame_height: s.frame_height(),
        directions: s.directions(),
        frames_per_direction: s.frames_per_direction(),
        center_x: s.center_x(),
        center_y: s.center_y(),
        cloth_appearance: s.cloth_appearance(),
        weapon_appearance: s.weapon_appearance(),
        stand_frame_ms: s.stand_frame_ms(),
        run_frame_ms: s.run_frame_ms(),
        stand_first_frame_offset_y_by_direction: s
            .stand_first_frame_offset_y_by_direction()
            .map(|offsets| offsets.iter().collect())
            .unwrap_or_default(),
        run_first_frame_offset_y_by_direction: s
            .run_first_frame_offset_y_by_direction()
            .map(|offsets| offsets.iter().collect())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        encode::{decode_s2c, encode_s2c},
        models::S2cMsg,
    };

    #[test]
    fn mount_appearance_round_trip_preserves_composite_and_clear() {
        // Arrange
        let cases = [
            None,
            Some(MountSpriteDescriptor {
                frame_base: "mount/法师-9-女".into(),
                frame_width: 515,
                frame_height: 490,
                directions: 8,
                frames_per_direction: 10,
                center_x: 258,
                center_y: 361,
                cloth_appearance: 2,
                weapon_appearance: 7,
                stand_frame_ms: 160,
                run_frame_ms: 90,
                stand_first_frame_offset_y_by_direction: vec![
                    137, 137, 138, 138, 138, 138, 138, 137,
                ],
                run_first_frame_offset_y_by_direction: vec![142, 141, 139, 138, 137, 139, 141, 142],
            }),
        ];
        for sprite in cases {
            // Act
            let decoded = decode_s2c(&encode_s2c(&S2cMsg::MountAppearance {
                sprite: sprite.clone(),
            }))
            .unwrap();
            // Assert
            let S2cMsg::MountAppearance { sprite: actual } = decoded else {
                panic!("wrong union member")
            };
            assert_eq!(actual, sprite);
        }
    }
}
