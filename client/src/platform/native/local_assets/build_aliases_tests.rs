use super::{
    merge_item_pictures, merge_skill_aliases, require_item_pictures, resolved_url, ITEM_PICTURES,
};
use std::collections::BTreeMap;

#[test]
fn resolved_icon_precedes_source_animation_fallback() {
    // Arrange
    let skill = serde_json::json!({
        "icon": {"status": "resolved", "url": "/static/skills/icon.png"},
        "images": {"fly": {"status": "resolved", "frames": [{"url": "/static/skills/fly.png"}]}}
    });

    // Act
    let selected = resolved_url(&skill).unwrap();

    // Assert
    assert_eq!(selected, Some("/static/skills/icon.png"));
}

#[test]
fn unresolved_icon_uses_first_resolved_stage_and_bad_versions_fail() {
    // Arrange
    let skill = serde_json::json!({
        "icon": {"status": "unresolved"},
        "images": {
            "fly": {"status": "unresolved"},
            "cast": {"status": "resolved", "frames": [{"url": "/static/skills/cast.png"}]}
        }
    });
    let invalid_manifest = serde_json::json!({"schema_version": 9, "skills": []});

    // Act
    let selected = resolved_url(&skill).unwrap();
    let invalid = merge_skill_aliases(
        std::path::Path::new("missing"),
        &invalid_manifest,
        &mut BTreeMap::new(),
    );

    // Assert
    assert_eq!(selected, Some("/static/skills/cast.png"));
    assert!(invalid.is_err());
}

#[test]
fn observed_monster_skills_and_system_flags_become_status_icon_aliases() {
    // Arrange
    let root = std::env::temp_dir().join(format!("xlqy-status-aliases-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("skills")).unwrap();
    std::fs::write(root.join("skills/monster.png"), b"png").unwrap();
    std::fs::write(root.join("skills/flag.png"), b"png").unwrap();
    let manifest = serde_json::json!({
        "schema_version": 8,
        "skills": [],
        "observed_skills": [
            {"id": "怪物/寒冰掌", "icon": {"status": "resolved", "url": "/static/skills/monster.png"}}
        ],
        "ui": {"status": {"system": [
            {"effect_id": "source-flag/0", "status": "resolved",
             "frames": [{"url": "/static/skills/flag.png"}]}
        ]}}
    });
    let mut entries = BTreeMap::new();

    // Act
    let added = merge_skill_aliases(&root, &manifest, &mut entries).unwrap();

    // Assert
    assert_eq!(added, 2);
    assert_eq!(entries["怪物/寒冰掌"], "skills/monster.png");
    assert_eq!(entries["source-flag/0"], "skills/flag.png");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_item_picture_in_the_art_folder_needs_no_registry_entry() {
    // Arrange
    let root = std::env::temp_dir().join(format!("xlqy-item-pictures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("items/v3")).unwrap();
    for name in [
        "0123456789abcdef.png",
        "fedcba9876543210.png",
        "manifest.png",
        "v3/gem.png",
    ] {
        std::fs::write(root.join("items").join(name), b"png").unwrap();
    }
    let named = (
        "item-visual/fedcba9876543210".to_owned(),
        "items/other.png".to_owned(),
    );
    let mut entries = BTreeMap::from([named.clone()]);

    // Act
    let merged = merge_item_pictures(&root, &mut entries);

    // Assert
    std::fs::remove_dir_all(&root).unwrap();
    let found = (
        "item-visual/0123456789abcdef".into(),
        "items/0123456789abcdef.png".into(),
    );
    assert_eq!(merged, Ok(()));
    assert_eq!(entries, BTreeMap::from([found, named]));
}

#[test]
fn a_build_stops_when_the_art_folder_lacks_an_item_picture() {
    // Arrange: every picture of the list but the one of 齐天大圣.
    let root = std::env::temp_dir().join(format!("xlqy-item-list-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("items")).unwrap();
    let dasheng = root.join("items/258b6e034e0494e9.png");
    for number in ITEM_PICTURES.lines() {
        std::fs::write(root.join(format!("items/{number}.png")), b"png").unwrap();
    }
    let mut entries = BTreeMap::new();
    merge_item_pictures(&root, &mut entries).unwrap();

    // Act
    let complete = require_item_pictures(&root, &entries);
    std::fs::remove_file(&dasheng).unwrap();
    let lacking = require_item_pictures(&root, &entries);

    // Assert
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(complete, Ok(()));
    let error = lacking.unwrap_err();
    assert!(error.starts_with("1 original item pictures"), "{error}");
    assert!(error.ends_with(": 258b6e034e0494e9"), "{error}");
}
