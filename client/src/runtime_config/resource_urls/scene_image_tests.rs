use super::static_image_url;

#[test]
fn seven_star_tile_used_as_scene_sprite_keeps_the_tile_directory() {
    // Arrange
    let source = "/png/source/tile/七星洞/0085_f000.png";
    // Act
    let url = static_image_url("https://play.example.com/beta", source);
    // Assert
    assert_eq!(
        url,
        "https://play.example.com/beta/assets/tiles/七星洞/0085_f000.png"
    );
}

#[test]
fn wulingyuan_tile_used_as_scene_sprite_keeps_the_tile_directory() {
    // Arrange
    let source = "png/source/tile/武陵源/1096_f000.png";
    // Act
    let url = static_image_url("", source);
    // Assert
    assert_eq!(url, "/assets/tiles/武陵源/1096_f000.png");
}

#[test]
fn existing_image_magic_asset_and_absolute_paths_keep_their_identity() {
    // Arrange
    let cases = [
        (
            "/png/source/image/动画/荷花/003_f000.png",
            "https://static.test/beta/assets/img/动画/荷花/003_f000.png",
        ),
        (
            "/png/source/magic/儒家/001_f000.png",
            "https://static.test/beta/assets/png/source/magic/儒家/001_f000.png",
        ),
        (
            "assets/tiles/杭州城/0002_f000.png",
            "https://static.test/beta/assets/tiles/杭州城/0002_f000.png",
        ),
        ("https://cdn.test/image.png", "https://cdn.test/image.png"),
        ("http://cdn.test/image.png", "http://cdn.test/image.png"),
    ];
    // Act
    let actual: Vec<_> = cases
        .iter()
        .map(|(source, _)| static_image_url("https://static.test/beta", source))
        .collect();
    // Assert
    assert_eq!(actual, cases.map(|(_, expected)| expected));
}

#[test]
fn renderer_and_prefetch_share_the_runtime_mapping() {
    // Arrange
    let main = include_str!("../asset_urls.rs");
    let renderer = include_str!("../../game_render/map/mod.rs");
    let prefetch = include_str!("../../game_render/map/prefetch/plan.rs");
    // Act
    let connected = main
        .contains("runtime_config::static_image_url(static_asset_base(), reference)")
        && renderer.contains("crate::static_asset_url(reference)")
        && prefetch.contains("crate::static_asset_url(");
    // Assert
    assert!(connected);
}
