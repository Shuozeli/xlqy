use super::*;

#[test]
fn registry_ids_and_maps_resolve_to_package_files_on_the_static_origin() {
    // Arrange
    let base = "https://play.example.com/beta";
    // Act
    let item = asset_url(base, "00WxFt");
    let map = map_url(base, "杭州城").expect("杭州城 is a packaged typed map");
    // Assert
    assert_eq!(
        item,
        "https://play.example.com/beta/assets/ui/items/icon-gold_f001.png"
    );
    assert!(map.starts_with("https://play.example.com/beta/assets/maps/"));
    assert!(map.ends_with(".fbs"));
}

#[test]
fn unknown_registry_id_and_map_fail_closed_without_a_server_route() {
    // Arrange
    let base = "https://play.example.com";
    // Act
    let item = asset_url(base, "not-a-registry-id");
    let map = map_url(base, "不存在的地图");
    let v3_icon = asset_url(base, "items/v3/secret_realm_scroll.png");
    let unsafe_v3 = asset_url(base, "items/v3/../escape.png");
    // Assert
    assert_eq!(item, "xlqy://invalid/unknown-asset/not-a-registry-id");
    assert!(map.is_none());
    assert_eq!(
        v3_icon,
        "https://play.example.com/assets/items/v3/secret_realm_scroll.png"
    );
    assert_eq!(
        unsafe_v3,
        "xlqy://invalid/unknown-asset/items/v3/../escape.png"
    );
}

#[test]
fn browser_adapters_use_the_static_origin_not_the_logic_server() {
    // Arrange
    let main = include_str!("../asset_urls.rs");
    let web = include_str!("../../platform/web/mod.rs");
    let web_map = include_str!("../../platform/web/package_source/map.rs");
    let web_stream = include_str!("../../platform/web/package_source/stream.rs");
    // Act
    let item_connected = main.contains("runtime_config::asset_url(static_asset_base(), id)");
    // Typed map frames are package files read through the asset stream,
    // which fetches only from the static origin.
    let map_connected = web_map.contains("crate::package_assets::map_file(&name)")
        && web_map.contains("stream::file(relative)")
        && web_stream.contains("crate::runtime_config::asset_urls::static_origin()");
    // Assert
    assert!(item_connected && map_connected);
    assert!(!web.contains("/map/"));
}

#[test]
fn logic_and_static_endpoints_stay_separate() {
    // Arrange
    let input = crate::runtime_config::RuntimeInputs {
        page_origin: "https://play.example.com".into(),
        page_hostname: "play.example.com".into(),
        page_protocol: "https:".into(),
        server_hostname: None,
        server_port: None,
        ws_url: Some("wss://game-beta.example.com/ws".into()),
        server_http_base: Some("https://game-beta.example.com".into()),
        static_asset_base: Some("https://play.example.com/".into()),
    };
    // Act
    let config = crate::runtime_config::resolve(input);
    // Assert
    assert_eq!(config.static_asset_base, "https://play.example.com");
    assert_eq!(config.server_http_base, "https://game-beta.example.com");
}
