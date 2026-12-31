use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::Anchor;

use super::geometry::Crop;
use super::systems::{apply_crops, crop_in_place, is_cropped_path, ImageCrops};

fn frame(width: u32, height: u32, opaque: &[(u32, u32)]) -> Image {
    let mut data = vec![0u8; (width * height * 4) as usize];
    for &(x, y) in opaque {
        data[((y * width + x) * 4 + 3) as usize] = 255;
    }
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Three distinct image handles: cropped, plain (uncropped) and spare.
struct Handles {
    cropped: Handle<Image>,
    plain: Handle<Image>,
    spare: Handle<Image>,
}

/// An app running only `apply_crops`, with `crop` recorded for `cropped`.
fn app_with_crop(crop: Crop) -> (App, Handles) {
    let mut app = App::new();
    let mut images = Assets::<Image>::default();
    let handles = Handles {
        cropped: images.add(frame(4, 4, &[])),
        plain: images.add(frame(4, 4, &[])),
        spare: images.add(frame(4, 4, &[])),
    };
    let mut crops = ImageCrops::default();
    crops.insert(handles.cropped.id(), crop);
    app.insert_resource(crops).add_systems(Update, apply_crops);
    (app, handles)
}

fn canvas_sprite(image: Handle<Image>) -> (Sprite, Anchor) {
    (
        Sprite {
            image,
            custom_size: Some(Vec2::new(320.0, 240.0)),
            ..default()
        },
        Anchor(Vec2::new(0.0, -0.25)),
    )
}

fn placement(app: &mut App, entity: Entity) -> (Option<Vec2>, Vec2) {
    let world = app.world();
    (
        world.get::<Sprite>(entity).unwrap().custom_size,
        world.get::<Anchor>(entity).unwrap().0,
    )
}

const ACTOR: Crop = Crop {
    x: 140,
    y: 60,
    width: 40,
    height: 100,
    full_width: 320,
    full_height: 240,
};

#[test]
fn frame_directories_are_cropped_and_sheets_tiles_and_ui_are_not() {
    // Arrange
    let paths = [
        "xlqy://static/assets/skills/abc_f000.png",
        "xlqy://static/assets/img/树木/樟树/001_f000.png",
        "xlqy://generated/player/warrior-male/0/1/1/0.png",
        "xlqy://static/assets/npcs/sheets/abc.png",
        "xlqy://static/assets/tiles/abc.png",
        "xlqy://static/assets/ui/click-marker/f0.png",
        "xlqy://static/assets/hd/img/树木/樟树/001_f000.webp",
        "xlqy://static/assets/hd/skills/abc_f000.webp",
        "xlqy://static/assets/hd/tiles/abc.webp",
    ];

    // Act
    let cropped: Vec<bool> = paths.iter().map(|path| is_cropped_path(path)).collect();

    // Assert
    assert_eq!(
        cropped,
        [true, true, true, false, false, false, true, true, false]
    );
}

#[test]
fn a_frame_is_cut_to_its_visible_box_with_a_transparent_border() {
    // Arrange
    let mut image = frame(10, 8, &[(4, 3), (6, 5)]);

    // Act
    let crop = crop_in_place(&mut image);

    // Assert
    assert_eq!(
        crop,
        Some(Crop {
            x: 3,
            y: 2,
            width: 5,
            height: 5,
            full_width: 10,
            full_height: 8
        })
    );
    assert_eq!(
        image.texture_descriptor.size,
        Extent3d {
            width: 5,
            height: 5,
            depth_or_array_layers: 1
        }
    );
    assert_eq!(image.data.as_ref().map(Vec::len), Some(5 * 5 * 4));
}

#[test]
fn a_frame_visible_to_its_edges_is_left_whole() {
    // Arrange
    let mut image = frame(3, 3, &[(0, 0), (2, 2)]);

    // Act
    let crop = crop_in_place(&mut image);

    // Assert
    assert_eq!((crop, image.texture_descriptor.size.width), (None, 3));
}

#[test]
fn a_sprite_on_a_cropped_image_is_submitted_once_and_then_left_alone() {
    // Arrange
    let (mut app, handles) = app_with_crop(ACTOR);
    let entity = app.world_mut().spawn(canvas_sprite(handles.cropped)).id();

    // Act
    app.update();
    let first = placement(&mut app, entity);
    app.update();

    // Assert: 40 x 100 drawn at 1:1, and stable on the next frame.
    assert_eq!(first.0, Some(Vec2::new(40.0, 100.0)));
    assert_eq!(placement(&mut app, entity), first);
}

#[test]
fn swapping_only_the_image_does_not_crop_the_cropped_size_again() {
    // Arrange: the draw site changes the frame image but not the size.
    let (mut app, handles) = app_with_crop(ACTOR);
    let entity = app.world_mut().spawn(canvas_sprite(handles.cropped)).id();
    app.update();
    app.update();
    let next = Crop { width: 20, ..ACTOR };
    app.world_mut()
        .resource_mut::<ImageCrops>()
        .insert(handles.spare.id(), next);

    // Act
    app.world_mut().get_mut::<Sprite>(entity).unwrap().image = handles.spare;
    app.update();

    // Assert: the new crop is applied to the 320 x 240 source size.
    assert_eq!(placement(&mut app, entity).0, Some(Vec2::new(20.0, 100.0)));
}

#[test]
fn switching_to_an_uncropped_image_restores_the_source_placement() {
    // Arrange
    let (mut app, handles) = app_with_crop(ACTOR);
    let entity = app.world_mut().spawn(canvas_sprite(handles.cropped)).id();
    app.update();
    app.update();

    // Act
    app.world_mut().get_mut::<Sprite>(entity).unwrap().image = handles.plain;
    app.update();

    // Assert
    assert_eq!(
        placement(&mut app, entity),
        (Some(Vec2::new(320.0, 240.0)), Vec2::new(0.0, -0.25))
    );
}
