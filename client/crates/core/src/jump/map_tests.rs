//! Reproduce the routes against the shipped collision data, without artwork.

use super::{check_jump, JumpPose, JumpRefusal, JumpRequest};
use crate::navigation::source_path::{find_source_path, ObstacleClass, SourceObstacleGrid};
use std::path::Path;

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../tools/test_fixtures/jump_routes.rs"
));

#[test]
fn island_routes_reject_water_and_can_still_reach_the_original_bank() {
    use ObstacleClass::*;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/maps/obstacles");
    assert_eq!(ROUTES.len(), 31);
    assert_eq!(ROUTES.iter().filter(|r| r.5 != r.6).count(), 12);
    for &(name, file, cols, rows, from, bank, aim) in ROUTES {
        let bytes = std::fs::read(root.join(file)).unwrap();
        assert_eq!(bytes.len(), 2 * cols * rows);
        let cells = bytes
            .chunks_exact(2)
            .map(|p| match u16::from_le_bytes([p[0], p[1]]) {
                0 => Passable,
                65534 => LowObstacle,
                65535 => MapObstacle,
                other => panic!("{name} invalid cell {other}"),
            })
            .collect();
        let grid = SourceObstacleGrid::from_classes(cols, rows, cells).unwrap();
        let obstacle = |x: i32, y: i32| {
            grid.cell(x.div_euclid(64) as isize, y.div_euclid(32) as isize)
                .unwrap_or(MapObstacle)
        };
        let jump = |(x, y): Point| {
            check_jump(
                &JumpRequest {
                    from: (from.0.into(), from.1.into()),
                    dest: (x.into(), y.into()),
                    pose: JumpPose::StandOrRun,
                    cooling_down: false,
                    mounted: false,
                    rooted: false,
                    stunned: false,
                    thew: 100,
                },
                obstacle,
            )
        };
        assert!(
            find_source_path(&grid, from, bank, false).is_none(),
            "{name}"
        );
        assert!(
            find_source_path(&grid, from, bank, true).is_some(),
            "{name}"
        );
        if bank != aim {
            assert_eq!(jump(bank).unwrap_err(), JumpRefusal::Blocked, "{name}");
        }
        let (x, y) = jump(aim)
            .unwrap_or_else(|e| panic!("{name} {e:?}"))
            .landing();
        assert_eq!(obstacle(x, y), Passable, "{name}");
        assert_eq!(
            (x as u16 / 64, y as u16 / 32),
            (bank.0 / 64, bank.1 / 32),
            "{name}"
        );
    }
}
