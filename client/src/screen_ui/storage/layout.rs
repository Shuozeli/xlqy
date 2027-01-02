pub const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 320.0, 400.0);
pub const PANEL: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
pub const CLOSE: (f32, f32, f32, f32) = (289.0, 28.0, 15.0, 15.0);
pub const GOLD_PANEL: (f32, f32, f32, f32) = (105.0, 362.0, 96.0, 19.0);
pub const GOLD_ICON: (f32, f32, f32, f32) = (107.0, 364.0, 16.0, 15.0);
pub const GOLD_TEXT: (f32, f32, f32, f32) = (129.0, 365.0, 60.0, 13.0);
pub const DEPOSIT: (f32, f32, f32, f32) = (25.0, 361.0, 74.0, 20.0);
pub const WITHDRAW: (f32, f32, f32, f32) = (209.0, 361.0, 74.0, 20.0);

pub fn slot(index: usize) -> (f32, f32, f32, f32) {
    let column = index % 8;
    let row = index / 8;
    (
        7.0 + column as f32 * 37.0,
        106.0 + row as f32 * 37.0,
        35.0,
        35.0,
    )
}
