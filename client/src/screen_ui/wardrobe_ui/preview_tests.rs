use super::*;
use xlqy_core::world::{Sprite, SpriteAction};

#[test]
fn compose_player_mount_and_pet_preview_uris() {
    // Player cloth + weapon + weapon glow
    let player_uri = compose_player_preview_uri("warrior-male", 4, 2, 7, 5, 4).unwrap();
    assert!(player_uri.starts_with("xlqy://generated/player/warrior-male/0/4/2/7/5"));

    // Mount + rider with previewed cloth & weapon
    let mount_uri = compose_mount_preview_uri("taoist", "female", 3, 5, 1, 9, 4, 3).unwrap();
    assert!(mount_uri.starts_with("xlqy://generated/mount/taoist/3/female/stand/5/1/9/4"));

    // Pet sprite resolved via world.entity_visuals
    let mut world = WorldSnapshot::default();
    let pet_chr = "/char/动物/110.chr";
    std::sync::Arc::make_mut(&mut world.entity_visuals).insert(
        entity_visual_key("pet", pet_chr),
        Sprite {
            frame_base: "sprite/pets/pet110".into(),
            fw: 160.0,
            fh: 160.0,
            dirs: 8,
            frames: 8,
            frame_ms: 150,
            actions: vec![SpriteAction {
                name: "站立".into(),
                frames: 8,
                frame_ms: 150,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let pet_uri = compose_pet_preview_uri(&world, pet_chr, 4, 300, true).unwrap();
    assert_eq!(pet_uri, "xlqy://generated/sprite/pets/pet110/4/2/160/160/8/8.png");

    // 105.chr falls back to 110.chr automatically
    let fallback_uri =
        compose_pet_preview_uri(&world, "/char/动物/105.chr", 4, 0, false).unwrap();
    assert_eq!(fallback_uri, "xlqy://generated/sprite/pets/pet110/4/0/160/160/8/8.png");
}

#[test]
fn effective_preview_look_applies_draft_overrides_and_aura_dye_visibility() {
    let mut world = WorldSnapshot::default();
    world.char.sprite = Some(Sprite {
        frame_base: "player/mage-female".into(),
        extra: "cloth=2&weapon=3".into(),
        ..Default::default()
    });
    let mut draft = WardrobePreviewDraft::default();
    draft.cloth_override = 8;
    draft.weapon_override = COSMETIC_HIDE;
    draft.aura_tint = 5;

    let look_gear = effective_preview_look(&world, &draft, 0);
    assert_eq!(look_gear.cloth, 8);
    assert_eq!(look_gear.weapon, 0);
    assert_eq!(look_gear.cloth_class, 0);

    // Tab 1 (Aura dye): promotes cloth_class to 4 when tint > 0 so dye preview is visible
    let look_aura = effective_preview_look(&world, &draft, 1);
    assert_eq!(look_aura.cloth_class, 4);
    assert_eq!(look_aura.aura_tint, 5);
}
