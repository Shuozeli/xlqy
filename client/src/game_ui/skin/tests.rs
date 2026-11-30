use super::*;

#[test]
fn world_label_shadow_is_one_dot_down_right_in_black() {
    // Arrange
    let size = 24.0;

    // Act
    let shadow = shadow(size, 0.5);

    // Assert
    assert_eq!(shadow.offset, Vec2::new(2.0, -2.0));
    assert_eq!(shadow.color, Color::BLACK.with_alpha(0.5));
}

#[test]
fn world_labels_use_the_dot_font_without_smoothing_and_fade_their_shadow() {
    // Arrange
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Font>()
        .init_resource::<UiSkin>()
        .add_systems(Startup, load)
        .add_systems(Update, apply_font);
    app.update();
    let label = app
        .world_mut()
        .spawn((
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            LineHeight::default(),
            TextColor(Color::WHITE),
        ))
        .id();

    // Act
    app.update();
    app.world_mut().get_mut::<TextColor>(label).unwrap().0 = Color::WHITE.with_alpha(0.25);
    app.update();

    // Assert
    let entity = app.world().entity(label);
    let font = entity.get::<TextFont>().unwrap();
    assert_eq!(
        font.font,
        bevy::text::FontSource::Family(crate::source_font::FAMILY.into())
    );
    assert_eq!(font.font_smoothing, FontSmoothing::None);
    assert_eq!(*entity.get::<LineHeight>().unwrap(), LineHeight::Px(12.0));
    let shadow = entity.get::<Text2dShadow>().unwrap();
    assert_eq!(shadow.offset, Vec2::new(1.0, -1.0));
    assert_eq!(shadow.color.alpha(), 0.25);
}
