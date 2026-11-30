use super::{merge_skill_aliases, resolved_url};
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
