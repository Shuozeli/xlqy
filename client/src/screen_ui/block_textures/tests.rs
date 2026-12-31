use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::{AssetSourceBuilder, AssetSourceId};
use bevy::asset::{AssetApp, AssetPlugin};

use super::*;

const HERO: &str = "hero.png";

/// A game with one picture of 4x4 behind its asset server.
fn game() -> App {
    let dir = Dir::default();
    let frame = image::RgbaImage::from_raw(4, 4, vec![9; 64]).unwrap();
    dir.insert_asset(std::path::Path::new(HERO), crate::package_assets::frames::raw::encode(frame));
    let mut app = App::new();
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: dir.clone() })),
    );
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_resource::<EguiUserTextures>()
        .add_plugins((crate::runtime_config::frame_image_loader::FrameImagePlugin, BlockTexturesPlugin));
    app.finish();
    app.cleanup();
    app
}

/// What the loader says about `address` once it is no longer waiting.
fn settled(app: &mut App, address: &str) -> TextureLoadResult {
    let textures = app.world().resource::<BlockTextures>().clone();
    let context = egui::Context::default();
    for _ in 0..500 {
        let answer = textures.picture(&context, address.to_owned());
        if !matches!(answer, Ok(TexturePoll::Pending { .. })) {
            return answer;
        }
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{address} never settled");
}

fn known(app: &App) -> Option<egui::TextureId> {
    let (id, _) = app.world().resource::<Assets<Image>>().iter().next()?;
    app.world().resource::<EguiUserTextures>().image_id(id)
}

#[test]
fn a_picture_is_drawn_from_the_card_in_its_full_size() {
    // Arrange
    let mut app = game();

    // Act
    let answer = settled(&mut app, HERO);

    // Assert
    let Ok(TexturePoll::Ready { texture }) = answer else {
        panic!("not ready")
    };
    assert_eq!(texture.size, egui::vec2(4.0, 4.0));
    assert_eq!(known(&app), Some(texture.id));
}

#[test]
fn a_forgotten_picture_leaves_the_card() {
    // Arrange
    let mut app = game();
    settled(&mut app, HERO).unwrap();

    // Act
    app.world().resource::<BlockTextures>().forget_at(HERO);
    for _ in 0..5 {
        app.update();
    }

    // Assert
    assert_eq!(app.world().resource::<Assets<Image>>().len(), 0);
}

#[test]
fn a_picture_that_cannot_be_loaded_is_left_to_the_other_loaders() {
    // Arrange
    let mut app = game();

    // Act
    let answer = settled(&mut app, "missing.png");

    // Assert
    assert!(matches!(answer, Err(LoadError::NotSupported)));
}

#[test]
fn only_the_heroes_of_the_character_creation_are_drawn_from_blocks() {
    // Act
    let found = [
        "ui/character-creation/heroes/mage-male_standing_f000.png",
        "ui/items/panel-inventory_f000.png",
    ]
    .map(|path| art_set::window_blocks(&format!("xlqy://static/assets/{path}")));

    // Assert
    let blocks = "xlqy://static/assets/bc/ui/character-creation/heroes/mage-male_standing_f000.xbp";
    assert!(found[0].as_deref().is_none_or(|address| address == blocks), "{found:?}");
    assert_eq!(found[1], None);
}
