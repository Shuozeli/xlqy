use super::craft_sound::{craft_start_sounds, CRAFT_START_SOUND};

#[test]
fn a_new_operation_start_plays_the_identify_sound_once() {
    // Arrange
    let mut last = Some(3);

    // Act
    let first = craft_start_sounds(&mut last, Some(4));
    let repeated = craft_start_sounds(&mut last, Some(4));

    // Assert
    assert!(first);
    assert!(!repeated);
}

#[test]
fn no_operation_start_plays_nothing() {
    // Arrange
    let mut last = None;

    // Act
    let started = craft_start_sounds(&mut last, None);

    // Assert
    assert!(!started);
}

#[test]
fn the_first_start_after_a_cleared_world_still_sounds() {
    // Arrange: serial 1 was heard, then the world reset (reconnect).
    let mut last = Some(1);
    craft_start_sounds(&mut last, None);

    // Act
    let started = craft_start_sounds(&mut last, Some(1));

    // Assert
    assert!(started);
}

#[test]
fn the_start_sound_is_the_exported_source_identify_wav() {
    // Arrange
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../../assets/ui/items/manifest.json"))
            .expect("items UI manifest");

    // Act
    let identify = manifest["sounds"]
        .as_array()
        .expect("items manifest sounds")
        .iter()
        .find(|sound| sound["id"] == "identify")
        .expect("identify sound");

    // Assert: `\Sound\物件\鉴定.wav`, exported under this static URL.
    assert_eq!(
        identify["source_path"],
        "originalxlqy2/extracted_big/sound/sound/物件/鉴定.wav"
    );
    assert_eq!(identify["url"], "/static/ui/items/identify.wav");
    assert_eq!(CRAFT_START_SOUND, "assets/ui/items/identify.wav");
}
