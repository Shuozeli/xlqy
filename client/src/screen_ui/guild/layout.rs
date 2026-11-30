pub const WINDOW: (f32, f32, f32, f32) = (150.0, 50.0, 480.0, 376.0);
pub const PANEL: (f32, f32, f32, f32) = WINDOW;
pub const CLOSE: (f32, f32, f32, f32) = (610.0, 61.0, 15.0, 15.0);
pub const NOTICES: (f32, f32, f32, f32) = (170.0, 105.0, 281.0, 106.0);
pub const MEMBERS: (f32, f32, f32, f32) = (170.0, 230.0, 441.0, 127.0);

pub const SUMMARY: [(&str, f32, f32); 7] = [
    ("name", 89.0, 64.0),
    ("master", 107.0, 96.0),
    ("level", 125.0, 96.0),
    ("exp", 143.0, 96.0),
    ("fame", 161.0, 96.0),
    ("money", 178.0, 96.0),
    ("count", 196.0, 96.0),
];

pub const ACTIONS: [(f32, f32, f32, f32); 8] = [
    (175.0, 366.0, 98.0, 20.0),
    (288.0, 366.0, 98.0, 20.0),
    (401.0, 366.0, 98.0, 20.0),
    (514.0, 366.0, 98.0, 20.0),
    (175.0, 390.0, 98.0, 20.0),
    (288.0, 390.0, 98.0, 20.0),
    (401.0, 390.0, 98.0, 20.0),
    (514.0, 390.0, 98.0, 20.0),
];

pub const MESSAGE_TIP: (f32, f32, f32, f32) = (504.0, 463.0, 296.0, 76.0);
pub const MESSAGE_TEXT: (f32, f32, f32, f32) = (519.0, 486.0, 280.0, 14.0);
pub const MESSAGE_ACCEPT: (f32, f32, f32, f32) = (630.0, 508.0, 74.0, 20.0);
pub const MESSAGE_REJECT: (f32, f32, f32, f32) = (714.0, 508.0, 74.0, 20.0);

// `InputBox.cpp`: the same source modal is used by vending price/quantity
// input, including its panel and character-button geometry.
pub const MODAL: (f32, f32, f32, f32) = (300.0, 250.0, 201.0, 109.0);
pub const MODAL_PROMPT: (f32, f32, f32, f32) = (315.0, 262.0, 200.0, 12.0);
pub const MODAL_INPUT: (f32, f32, f32, f32) = (343.0, 284.0, 108.0, 13.0);
pub const MODAL_CONFIRM: (f32, f32, f32, f32) = (325.0, 317.0, 74.0, 20.0);
pub const MODAL_CANCEL: (f32, f32, f32, f32) = (402.0, 317.0, 74.0, 20.0);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_panel_geometry_is_fixed() {
        assert_eq!(WINDOW, (150.0, 50.0, 480.0, 376.0));
        assert_eq!(ACTIONS.len(), 8);
        assert!(ACTIONS.iter().all(|rect| rect.2 == 98.0 && rect.3 == 20.0));
    }

    #[test]
    fn original_input_modal_geometry_is_fixed() {
        // Arrange / Act: source geometry is represented by the layout constants.

        // Assert
        assert_eq!(MODAL, (300.0, 250.0, 201.0, 109.0));
        assert_eq!(MODAL_PROMPT, (315.0, 262.0, 200.0, 12.0));
        assert_eq!(MODAL_INPUT, (343.0, 284.0, 108.0, 13.0));
        assert_eq!(MODAL_CONFIRM, (325.0, 317.0, 74.0, 20.0));
        assert_eq!(MODAL_CANCEL, (402.0, 317.0, 74.0, 20.0));
    }
}
