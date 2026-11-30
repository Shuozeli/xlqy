//! Mounted overhead labels follow the rider, as source `KmObj::DrawName`
//! (blade2/src/KmObj.cpp:217-221) and `KmMpc::DrawMenpai` (KmMpc.cpp:159):
//! `Y = m_Y - 20 - m_Z - m_Image[0]->CenterY + Frame->OffsetY`.
use super::overlay_frame_top;
use crate::ui;
use bevy::prelude::Vec2;

/// 道士/女 on a 640x480 mount (CenterY 232): composite center_y 292 (232 + 60).
fn mounted_composite() -> ui::Sprite {
    let rider_label_offsets = |source: [f32; 8]| {
        // composite center_y - m_Z(60) - 衣服 CenterY(160) + source OffsetY.
        source.map(|offset| 292.0 - 60.0 - 160.0 + offset).to_vec()
    };
    ui::Sprite {
        frame_base: "mount/道士-1-女".into(),
        fw: 640.0,
        fh: 540.0,
        dirs: 8,
        frames: 10,
        cx: 314.0,
        cy: 292.0,
        actions: vec![
            ui::SpriteAction {
                name: "骑站".into(),
                frames: 10,
                frame_ms: 160,
                first_frame_offset_y_by_direction: rider_label_offsets([
                    79.0, 78.0, 76.0, 76.0, 76.0, 78.0, 79.0, 80.0,
                ]),
                ..Default::default()
            },
            ui::SpriteAction {
                name: "骑行".into(),
                frames: 10,
                frame_ms: 90,
                first_frame_offset_y_by_direction: rider_label_offsets([
                    90.0, 87.0, 84.0, 81.0, 81.0, 84.0, 88.0, 90.0,
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn a_mounted_name_sits_above_the_rider_not_at_the_composite_canvas_top() {
    // Arrange
    let sprite = mounted_composite();
    let feet = Vec2::new(1000.0, 1000.0);

    // Act
    let stand = overlay_frame_top(feet, Some(&sprite), 0, Some("骑站"));
    let run = overlay_frame_top(feet, Some(&sprite), 3, Some("骑行"));

    // Assert: y - m_Z - CenterY + OffsetY of the rider 衣服 frame.
    assert_eq!(stand, 1000.0 - 60.0 - 160.0 + 79.0);
    assert_eq!(run, 1000.0 - 60.0 - 160.0 + 81.0);
}

#[test]
fn the_mounted_name_and_guild_rows_stay_inside_the_800x600_viewport() {
    // Arrange: the local player is drawn at the logical screen centre (y=300).
    let sprite = mounted_composite();
    let feet = Vec2::new(0.0, 300.0);

    // Act
    let tops = (0..8)
        .map(|direction| overlay_frame_top(feet, Some(&sprite), direction, Some("骑站")))
        .collect::<Vec<_>>();

    // Assert: name row (top - 20) and 帮派 row (top - 32) are on screen;
    // the old canvas-top anchor (300 - 292 - 32 = -24) was not.
    for top in tops {
        assert!(top - 32.0 >= 0.0, "guild row {} is off-screen", top - 32.0);
        assert!(top - 20.0 < 300.0);
    }
}
