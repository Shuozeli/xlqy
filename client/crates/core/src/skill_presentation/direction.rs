/// Direct port of `KmObj::GetImgDir` for source magic assets. The thresholds
/// intentionally include the selected client's `/ 2` isometric adjustment.
pub fn source_magic_direction(dx: i32, dy: i32, directions: usize) -> usize {
    if directions < 16 {
        return 0;
    }
    if dx == 0 {
        return if dy >= 0 { 0 } else { 8 };
    }
    if dy == 0 {
        return if dx >= 0 { 12 } else { 4 };
    }
    let tangent = (dy.saturating_mul(1_000) / dx).unsigned_abs();
    if tangent > 5_027 / 2 {
        return if dy > 0 { 0 } else { 8 };
    }
    if tangent > 1_497 / 2 {
        return match (dx > 0, dy > 0) {
            (true, true) => 15,
            (true, false) => 9,
            (false, true) => 1,
            (false, false) => 7,
        };
    }
    if tangent > 668 / 2 {
        return match (dx > 0, dy > 0) {
            (true, true) => 14,
            (true, false) => 10,
            (false, true) => 2,
            (false, false) => 6,
        };
    }
    if tangent > 199 / 2 {
        return match (dx > 0, dy > 0) {
            (true, true) => 13,
            (true, false) => 11,
            (false, true) => 3,
            (false, false) => 5,
        };
    }
    if dx > 0 {
        12
    } else {
        4
    }
}
