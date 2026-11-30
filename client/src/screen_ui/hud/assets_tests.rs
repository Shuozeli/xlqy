use super::runtime_uri;

#[test]
fn already_packaged_hud_image_is_not_prefixed_a_second_time() {
    // Arrange
    let uri = "xlqy://static/assets/ui/game-hud/main-panel_f000.png";

    // Act
    let resolved = runtime_uri(uri);

    // Assert
    assert_eq!(resolved, uri);
}

#[test]
fn cooldown_strip_matches_the_exported_skill_manifest() {
    // Arrange: test-only read of the offline export manifest.
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../assets/skills/manifest.json"
        ))
        .expect("skills manifest"),
    )
    .expect("manifest json");

    // Act
    let first = manifest["ui"]["cooldown"]["frames"][0]["url"]
        .as_str()
        .unwrap_or_default();

    // Assert
    assert_eq!(
        first,
        format!(
            "/static/{}_f000.png",
            super::COOLDOWN_STRIP.trim_start_matches("assets/")
        )
    );
}
