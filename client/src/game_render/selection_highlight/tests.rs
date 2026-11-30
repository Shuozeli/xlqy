use super::*;
use crate::screen_ui::root::ScreenUiRuntime;

fn srgb_encode(linear: f32) -> f32 {
    let linear = linear.clamp(0.0, 1.0);
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// A world with two textured actor sprites drawn this frame.
fn world_with_actors(selected: Option<&str>) -> (World, Entity, Entity) {
    let mut world = World::new();
    let textured = || Sprite {
        image: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(7), default()),
        ..default()
    };
    let monster = world.spawn(textured()).id();
    let npc = world.spawn(textured()).id();
    let mut registry = super::super::WorldVisualRegistry::default();
    for (id, entity) in [("enemy/1", monster), ("npc/1", npc)] {
        registry.entities.insert(sprite_key(id), entity);
        registry.live.insert(sprite_key(id));
    }
    world.insert_resource(registry);
    let mut runtime = ScreenUiRuntime::default();
    runtime.selected_object = selected.map(str::to_owned);
    world.insert_resource(runtime);
    (world, monster, npc)
}

#[test]
fn the_lit_tint_reproduces_the_source_360_over_255_brighten() {
    // Arrange
    let source = |channel: f32| (channel * 360.0 / 255.0).min(255.0);

    // Act
    let gain = lit_color(Color::WHITE).unwrap().to_linear().red;

    // Assert
    for channel in [40.0_f32, 100.0, 150.0, 180.0, 220.0] {
        let lit = srgb_encode(srgb_decode(channel / 255.0) * gain) * 255.0;
        assert!((lit - source(channel)).abs() <= 5.0, "{channel}: {lit}");
    }
}

#[test]
fn the_lit_tint_saturates_bright_channels_like_the_source_clamp() {
    // Arrange
    let gain = linear_gain();

    // Act
    let lit = srgb_encode(srgb_decode(200.0 / 255.0) * gain) * 255.0;

    // Assert
    assert_eq!(lit.round(), 255.0);
}

#[test]
fn a_translucent_actor_is_not_lit_because_drawtrans_ignores_m_blend() {
    // Arrange
    let fading = Color::WHITE.with_alpha(0.5);

    // Act
    let lit = lit_color(fading);

    // Assert
    assert_eq!(lit, None);
}

#[test]
fn only_the_selected_actor_sprite_is_lit() {
    // Arrange
    let (mut world, monster, npc) = world_with_actors(Some("enemy/1"));

    // Act
    apply(&mut world);

    // Assert
    let gain = linear_gain();
    let lit = world.get::<Sprite>(monster).unwrap().color.to_linear();
    assert_eq!(lit, LinearRgba::new(gain, gain, gain, 1.0));
    assert_eq!(world.get::<Sprite>(npc).unwrap().color, Color::WHITE);
}

#[test]
fn no_actor_is_lit_without_a_selection() {
    // Arrange
    let (mut world, monster, npc) = world_with_actors(None);

    // Act
    apply(&mut world);

    // Assert
    assert_eq!(world.get::<Sprite>(monster).unwrap().color, Color::WHITE);
    assert_eq!(world.get::<Sprite>(npc).unwrap().color, Color::WHITE);
}

#[test]
fn a_selected_actor_not_drawn_this_frame_is_left_alone() {
    // Arrange
    let (mut world, monster, _) = world_with_actors(Some("enemy/1"));
    world
        .resource_mut::<super::super::WorldVisualRegistry>()
        .live
        .remove(&sprite_key("enemy/1"));

    // Act
    apply(&mut world);

    // Assert
    assert_eq!(world.get::<Sprite>(monster).unwrap().color, Color::WHITE);
}

#[test]
fn re_applying_each_frame_does_not_compound_the_brighten() {
    // Arrange
    let (mut world, monster, _) = world_with_actors(Some("enemy/1"));
    apply(&mut world);

    // Act
    apply(&mut world);

    // Assert
    let gain = linear_gain();
    let lit = world.get::<Sprite>(monster).unwrap().color.to_linear();
    assert_eq!(lit, LinearRgba::new(gain, gain, gain, 1.0));
}

#[test]
fn selected_actor_cloth_effect_is_lit_alongside_body_sprite() {
    let (mut world, monster, _) = world_with_actors(Some("enemy/1"));
    let aura = world
        .spawn(Sprite {
            image: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(9), default()),
            ..default()
        })
        .id();
    {
        let mut registry = world.resource_mut::<super::super::WorldVisualRegistry>();
        let key = cloth_effect_key("enemy/1");
        registry.entities.insert(key.clone(), aura);
        registry.live.insert(key);
    }

    apply(&mut world);

    let gain = linear_gain();
    assert_eq!(
        world.get::<Sprite>(monster).unwrap().color.to_linear(),
        LinearRgba::new(gain, gain, gain, 1.0)
    );
    assert_eq!(
        world.get::<Sprite>(aura).unwrap().color.to_linear(),
        LinearRgba::new(gain, gain, gain, 1.0)
    );
}
