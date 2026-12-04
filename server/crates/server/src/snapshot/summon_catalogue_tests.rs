use super::*;
use std::path::Path;

#[test]
fn catalogue_summon_identity_matches_actual_creation_for_every_source_level() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let tasks = crate::task_ir::TaskIrCatalogue::load(&data).unwrap();
    // Act
    let bytes = encode_catalogue(
        &Default::default(),
        &skills,
        &Default::default(),
        &Default::default(),
        &tasks,
        super::sprite_catalogue::test_catalogue(),
    );
    // Assert: all source skill rows, not only one hard-coded earth summon.
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&bytes).unwrap();
    let catalogue = wrapper.msg_as_s2c_catalogue().unwrap();
    let mut summons = 0;
    for definition in catalogue.skill_defs().unwrap() {
        let skill = skills.get_by_id(definition.skill_id().unwrap()).unwrap();
        let levels = catalogue_skill_levels(skill);
        let encoded = definition.levels().unwrap();
        assert_eq!(encoded.len(), levels.len());
        for (index, (row, level)) in encoded.iter().zip(levels).enumerate() {
            let intent = crate::summons::resolve_player_skill_intent(
                "catalogue-test",
                80,
                "杭州城",
                7000,
                8000,
                3,
                skill,
                level,
                (index + 1) as u8,
            )
            .ok();
            assert_eq!(
                row.summon_chr(),
                intent
                    .as_ref()
                    .map(|value| value.template.chr_file.as_str()),
                "{} level {}",
                skill.id,
                index + 1
            );
            summons += usize::from(intent.is_some());
        }
    }
    assert!(summons >= 5, "source summon coverage must not be vacuous");
}

#[test]
fn unknown_source_summon_index_is_not_advertised_as_a_visual() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let skill = skills.get_by_id("道家/咒术/001").unwrap();
    let mut level = skill.levels[0].clone();
    level.summon = 999;
    // Act
    let chr = crate::summons::player_skill_chr(skill, &level);
    // Assert
    assert!(chr.is_none());
}

#[test]
fn every_advertised_player_summon_has_a_source_backed_renderable_visual() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let templates = crate::world::load_npc_templates(&data)
        .expect("production NPC templates")
        .into_iter()
        .map(|(id, template)| (id, std::sync::Arc::new(template)))
        .collect();
    let visuals = entity_visual_catalogue(
        super::sprite_catalogue::test_catalogue(),
        &templates,
        &skills,
        &Default::default(),
    );
    let mut advertised = Vec::new();
    for skill in skills.by_id.values() {
        for level in &skill.levels {
            if let Some(chr_file) = crate::summons::player_skill_chr(skill, level) {
                advertised.push((skill.id.as_str(), chr_file));
            }
        }
    }

    // Act
    let resolved = advertised
        .iter()
        .map(|(skill_id, chr_file)| {
            (
                *skill_id,
                chr_file.as_str(),
                visuals.get(&(
                    xlqy3_shared::models::EntityKind::Summon as u8,
                    sprite_chr_key(chr_file)
                        .strip_prefix("chr:")
                        .expect("normalized summon CHR")
                        .to_string(),
                )),
            )
        })
        .collect::<Vec<_>>();

    // Assert
    assert!(
        resolved.len() >= 5,
        "summon visual coverage must not be vacuous"
    );
    for (skill_id, chr_file, descriptor) in resolved {
        let descriptor = descriptor
            .unwrap_or_else(|| panic!("{skill_id} advertises missing summon visual {chr_file}"));
        assert!(!descriptor.id.is_empty(), "{chr_file} has no idle sheet");
        for action in ["站立", "跑步", "攻击", "死亡"] {
            assert!(
                descriptor.actions.iter().any(|value| value.name == action),
                "{chr_file} is missing {action}"
            );
        }
    }
}
