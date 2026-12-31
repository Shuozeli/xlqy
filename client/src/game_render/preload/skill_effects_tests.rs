use super::*;
use serde_json::json;

fn sets(manifest: serde_json::Value) -> HashMap<String, SkillEffectSet> {
    crate::presentation::skill_effect_sets(&manifest)
}

#[test]
fn effect_set_lists_every_stage_frame_once_with_its_canvas_bytes() {
    // Arrange
    let manifest = json!({"presentations": {"s": {"stages": {
        "cast": {"w": 100, "h": 50, "frames": ["a.png", "b.png"]},
        "explode": {"w": 10, "h": 10, "frames": ["c.png", "a.png"]},
    }}}});

    // Act
    let set = sets(manifest).remove("s").unwrap();

    // Assert
    assert_eq!(set.frames, vec!["a.png", "b.png", "c.png"]);
    assert_eq!(set.bytes, 2 * 100 * 50 * 4 + 10 * 10 * 4);
}

#[test]
fn undeclared_stage_canvas_counts_as_320_by_240() {
    // Arrange
    let manifest = json!({"presentations": {"s": {"stages": {"fly": {"frames": ["f.png"]}}}}});

    // Act
    let set = sets(manifest).remove("s").unwrap();

    // Assert
    assert_eq!(set.bytes, 320 * 240 * 4);
}

#[test]
fn effect_set_keeps_declared_cast_and_explode_sounds() {
    // Arrange
    let manifest = json!({"presentations": {"s": {"sounds": {"cast": null, "explode": "x.wav"}}}});

    // Act
    let set = sets(manifest).remove("s").unwrap();

    // Assert
    assert_eq!(set.sounds, vec!["x.wav".to_owned()]);
}

#[test]
fn malformed_manifest_declares_no_sets() {
    // Arrange
    let manifest = json!({"presentations": ["not", "a", "map"]});

    // Act
    let declared = sets(manifest);

    // Assert
    assert!(declared.is_empty());
}

#[test]
fn bar_preload_skips_empty_slots_unknown_and_oversized_sets() {
    // Arrange
    let mut declared = HashMap::new();
    let set = |bytes| SkillEffectSet {
        frames: vec!["f.png".into()],
        bytes,
        sounds: Vec::new(),
    };
    declared.insert("small".to_owned(), set(1024));
    declared.insert("huge".to_owned(), set(BAR_PRELOAD_MAX_SET + 1));
    let bar = [
        "small".to_owned(),
        "huge".to_owned(),
        String::new(),
        "unknown".to_owned(),
    ];

    // Act
    let pinned = bar_preload_ids(&bar, &declared, |set| set.bytes);

    // Assert
    assert_eq!(pinned, HashSet::from(["small".to_owned()]));
}

#[test]
fn unmanaged_skill_visuals_stay_drawable() {
    // Arrange
    let skill = "test/unmanaged-effect";

    // Act
    let drawable = drawable(skill);

    // Assert
    assert!(drawable);
}

#[test]
fn loading_skill_visuals_wait_until_the_set_is_ready() {
    // Arrange
    let skill = "test/loading-effect";
    READY.lock().unwrap().insert(skill.into(), false);

    // Act
    let drawable = drawable(skill);

    // Assert
    assert!(!drawable);
}

#[test]
fn ready_skill_visuals_draw() {
    // Arrange
    let skill = "test/ready-effect";
    READY.lock().unwrap().insert(skill.into(), true);

    // Act
    let drawable = drawable(skill);

    // Assert
    assert!(drawable);
}

#[test]
fn measured_first_cast_set_fits_the_bar_preload_bound() {
    // Arrange: 道家/咒术/005 (天降怒雷) is the measured first cast.
    let manifests = crate::presentation::embedded_manifests("http://assets.example");

    // Act
    let declared = crate::presentation::skill_effect_sets(&manifests.skills);

    // Assert
    let set = &declared["道家/咒术/005"];
    assert_eq!(set.frames.len(), 19);
    assert!(set.bytes <= BAR_PRELOAD_MAX_SET);
}

#[test]
fn largest_set_fits_the_effect_budget_but_not_the_bar_preload() {
    // Arrange: 逆天刀 is the largest declared effect set.
    let manifests = crate::presentation::embedded_manifests("http://assets.example");

    // Act
    let declared = crate::presentation::skill_effect_sets(&manifests.skills);

    // Assert
    let largest = declared.values().map(|set| set.bytes).max().unwrap();
    assert!(largest <= EFFECT_SET_BUDGET);
    assert!(largest > BAR_PRELOAD_MAX_SET);
}

fn presentation(kind: xlqy_core::SkillPresentationKind, skill_id: &str) -> xlqy_core::SkillPresentation {
    xlqy_core::SkillPresentation {
        kind,
        cast_id: format!("cast/{skill_id}"),
        geometry_seed: String::new(),
        actor_id: "entity/npc/狼妖".into(),
        target_id: "entity/player/少侠".into(),
        skill_id: skill_id.into(),
        level: 1,
        actor_x: 0,
        actor_y: 0,
        target_x: 0,
        target_y: 0,
        direction: 0,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "杭州城".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

#[test]
fn released_monster_casts_request_their_set_before_retirement() {
    // Arrange: an explode-only monster spell has no active visual until Retired.
    let applied = [
        presentation(xlqy_core::SkillPresentationKind::Released, "怪物/惊天龙鸣"),
        presentation(xlqy_core::SkillPresentationKind::Preparing, "怪物/电光火石"),
    ];

    // Act
    let requested = requested_effect_ids(
        ["道家/符术/001"].into_iter(),
        ["道家/剑术/009"].into_iter(),
        &applied,
    );

    // Assert
    assert_eq!(
        requested,
        ["道家/符术/001", "道家/剑术/009", "怪物/惊天龙鸣"]
            .into_iter()
            .map(str::to_owned)
            .collect::<HashSet<_>>()
    );
}

fn look(set: ArtSet) -> art_set::Look {
    art_set::Look { set, blocks: false }
}

#[test]
fn other_pictures_drop_the_loaded_sets_but_not_the_declarations() {
    // Arrange
    let mut loaded = SkillEffectSets {
        declarations: Some(HashMap::new()),
        art: look(ArtSet::Original),
        bar: Some(Default::default()),
        ..Default::default()
    };
    loaded.sets.insert("s".into(), Vec::new());

    // Act
    loaded.follow_art(look(ArtSet::Enlarged));

    // Assert
    assert!(loaded.sets.is_empty() && loaded.bar.is_none());
    assert!(loaded.declarations.is_some());
    assert_eq!(loaded.art, look(ArtSet::Enlarged));
}
