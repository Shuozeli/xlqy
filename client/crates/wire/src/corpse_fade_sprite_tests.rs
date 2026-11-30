//! Source CHR `尸体=0` reaches the client sprite as `corpse_fades`.
use super::*;

fn decoded(corpse_fades: Option<bool>) -> Sprite {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let frame_base = b.create_string("sprite/npcs/14a0b83ae11386ea");
    let mut args = p::SnapSpriteArgs {
        frame_base: Some(frame_base),
        fw: 100.0,
        fh: 100.0,
        dirs: 1,
        frames: 1,
        ..Default::default()
    };
    if let Some(corpse_fades) = corpse_fades {
        args.corpse_fades = corpse_fades;
    }
    let root = p::SnapSprite::create(&mut b, &args);
    b.finish(root, None);
    let bytes = b.finished_data().to_vec();
    sprite(Some(flatbuffers::root::<p::SnapSprite>(&bytes).unwrap())).unwrap()
}

#[test]
fn an_opened_chest_sprite_keeps_the_source_fading_corpse_flag() {
    // Arrange / Act
    let chest = decoded(Some(true));

    // Assert
    assert!(chest.corpse_fades);
}

#[test]
fn an_older_sender_without_the_field_keeps_the_persistent_corpse_default() {
    // Arrange / Act
    let actor = decoded(None);

    // Assert
    assert!(!actor.corpse_fades);
}
