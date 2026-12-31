use super::*;

#[test]
fn every_built_in_skill_effect_can_be_read() {
    // Arrange
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/ui_skills.json"));

    // Act
    let manifest: Result<SkillArtManifest, _> = serde_json::from_slice(bytes);

    // Assert
    assert_eq!(
        manifest.map(|_| ()).map_err(|error| error.to_string()),
        Ok(())
    );
}

#[test]
fn a_flying_skill_sounds_at_its_start_and_a_standing_one_where_it_lands() {
    // Arrange
    let stage = |sound: Option<&str>| {
        Some(SkillArtStage {
            frames: vec!["picture".into()],
            sound: sound.map(str::to_owned),
            ..Default::default()
        })
    };
    let flying = SkillArt {
        move_code: 1,
        stages: SkillArtStages {
            cast: stage(Some("cast")),
            fly: stage(None),
            explode: stage(None),
        },
        ..Default::default()
    };
    let standing = SkillArt {
        stages: SkillArtStages {
            cast: stage(Some("cast")),
            fly: None,
            explode: stage(None),
        },
        ..Default::default()
    };

    // Act
    let sounds = [&flying, &standing].map(|art| {
        [SkillVisualStage::Fly, SkillVisualStage::Explode].map(|stage| art.stage_sound(stage))
    });

    // Assert
    assert_eq!(sounds, [[Some("cast"), None], [None, Some("cast")]]);
}
