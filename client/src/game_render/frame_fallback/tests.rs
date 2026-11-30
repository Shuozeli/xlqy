use super::FrameFallback;

const FIRST: &str = "http://game/sprite/run?d=2&f=0&fw=240&fh=180&cols=10&rows=8&a=跑步";
const IDENTITY: &str = "body=monster-7|fw=240|fh=180|equipment=none";

#[test]
fn pending_frame_in_the_same_clip_keeps_a_loaded_frame() {
    // Arrange
    let mut cache = FrameFallback::default();
    cache.select("npc", IDENTITY, 10, true);
    // Act
    let shown = cache.select("npc", IDENTITY, 11, false);
    // Assert
    assert_eq!(shown, 10);
}

#[test]
fn pending_living_action_or_direction_keeps_the_actor_visible() {
    // Arrange
    let mut cache = FrameFallback::default();
    cache.select("npc", IDENTITY, 10, true);
    // Act + Assert: network image preparation may trail a source pose change,
    // but an actor must not disappear while the replacement frame decodes.
    for url in [
        FIRST.replace("/run?", "/attack?"),
        FIRST.replace("d=2&", "d=6&"),
    ] {
        assert_eq!(cache.select("npc", IDENTITY, 11, false), 10, "{url}");
    }
}

#[test]
fn pending_atlas_keeps_the_loaded_image_and_its_matching_crop() {
    // Arrange: a compatibility frame has no atlas crop of its own.
    let mut cache = FrameFallback::default();
    cache.select("summon", IDENTITY, (10, None::<[u32; 4]>), true);

    // Act: the first atlas for the newly spawned actor is still decoding.
    let shown = cache.select("summon", IDENTITY, (20, Some([0, 0, 320, 240])), false);

    // Assert: never apply the pending atlas crop to the compatibility frame.
    assert_eq!(shown, (10, None));
}

#[test]
fn pending_different_source_geometry_or_equipment_never_reuses_an_old_actor() {
    for identity in [
        "body=monster-8|fw=240|fh=180|equipment=none",
        "body=monster-7|fw=241|fh=180|equipment=none",
        "body=monster-7|fw=240|fh=180|equipment=cloth-7",
    ] {
        // Arrange
        let mut cache = FrameFallback::default();
        cache.select("npc", IDENTITY, 10, true);
        // Act
        let shown = cache.select("npc", identity, 11, false);
        // Assert
        assert_eq!(shown, 11, "{identity}");
    }
}

#[test]
fn loaded_new_clip_replaces_previous_and_removed_actor_has_no_fallback() {
    // Arrange
    let mut cache = FrameFallback::default();
    cache.select("npc", IDENTITY, 10, true);
    // Act
    let loaded = cache.select("npc", IDENTITY, 20, true);
    cache.remove("npc");
    let removed = cache.select("npc", IDENTITY, 21, false);
    // Assert
    assert_eq!((loaded, removed), (20, 21));
}

#[test]
fn unrelated_icons_cannot_share_fallbacks() {
    for (before, after) in [("item/1", "item/2"), ("portrait/1", "portrait/2")] {
        // Arrange
        let mut cache = FrameFallback::default();
        cache.select("icon", before, 1, true);
        // Act
        let shown = cache.select("icon", after, 2, false);
        // Assert
        assert_eq!(shown, 2);
    }
}
