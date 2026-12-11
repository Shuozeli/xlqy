//! i18n Phase 0: the login catalogue carries a display-name table only for
//! non-Chinese sessions; identity names and Chinese bytes never change.

use super::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use xlqy3_shared::i18n::Locale;
use xlqy3_shared::models::NpcTemplate;

struct Fixture {
    items: crate::items::ItemCatalogue,
    tasks: crate::task_ir::TaskIrCatalogue,
    npcs: HashMap<String, Arc<NpcTemplate>>,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let npcs = ["陈老汉", "杂货店老板", "没有译名的老汉"]
            .into_iter()
            .map(|name| {
                let template = NpcTemplate {
                    template_id: format!("test/{name}"),
                    name: name.into(),
                    ..Default::default()
                };
                (template.template_id.clone(), Arc::new(template))
            })
            .collect();
        Fixture {
            items: crate::items::ItemCatalogue::load(&data).unwrap(),
            tasks: crate::task_ir::TaskIrCatalogue::load(&data).unwrap(),
            npcs,
        }
    })
}

fn encode(locale: Locale) -> Vec<u8> {
    let f = fixture();
    encode_catalogue_localized(
        &f.items,
        &Default::default(),
        &Default::default(),
        &f.npcs,
        &f.tasks,
        super::sprite_catalogue::test_catalogue(),
        locale,
    )
}

fn display_pairs(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(bytes).unwrap();
    let catalogue = wrapper.msg_as_s2c_catalogue().unwrap();
    catalogue.display_names().map(|pairs| {
        pairs
            .iter()
            .map(|pair| {
                (
                    pair.source().unwrap_or("").to_owned(),
                    pair.display().unwrap_or("").to_owned(),
                )
            })
            .collect()
    })
}

#[test]
fn chinese_catalogue_is_byte_identical_to_the_unlocalized_one() {
    // Arrange
    let f = fixture();
    let unlocalized = encode_catalogue(
        &f.items,
        &Default::default(),
        &Default::default(),
        &f.npcs,
        &f.tasks,
        super::sprite_catalogue::test_catalogue(),
    );

    // Act
    let chinese = encode(Locale::ZhCn);

    // Assert
    assert_eq!(chinese, unlocalized);
    assert_eq!(display_pairs(&chinese), None);
}

#[test]
fn english_catalogue_adds_item_and_npc_display_names() {
    // Arrange
    let locale = Locale::En;

    // Act
    let bytes = encode(locale);

    // Assert
    let pairs = display_pairs(&bytes).expect("English sessions get a name table");
    for expected in [
        ("金创药", "Wound Salve"),
        ("经验丹", "Experience Pill"),
        ("陈老汉", "Old Chen"),
        ("杂货店老板", "Grocer"),
    ] {
        assert!(
            pairs
                .iter()
                .any(|(s, d)| s == expected.0 && d == expected.1),
            "missing {expected:?}"
        );
    }
    assert!(pairs.iter().all(|(source, _)| source != "没有译名的老汉"));
}

#[test]
fn english_catalogue_keeps_chinese_identity_names() {
    // Arrange
    let locale = Locale::En;

    // Act
    let bytes = encode(locale);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&bytes).unwrap();
    let names: Vec<_> = wrapper
        .msg_as_s2c_catalogue()
        .unwrap()
        .item_defs()
        .unwrap()
        .iter()
        .map(|item| item.name().unwrap_or("").to_owned())
        .collect();
    assert!(names.iter().any(|name| name == "金创药"));
    assert!(names.iter().all(|name| name != "Wound Salve"));
}

// ---- Phase 1: descriptions and skill names ----

fn skills() -> &'static crate::skills::SkillCatalogue {
    static SKILLS: OnceLock<crate::skills::SkillCatalogue> = OnceLock::new();
    SKILLS.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::skills::SkillCatalogue::load_required(&data).unwrap()
    })
}

fn encode_with_skills(locale: Locale) -> Vec<u8> {
    let f = fixture();
    encode_catalogue_localized(
        &f.items,
        skills(),
        &Default::default(),
        &f.npcs,
        &f.tasks,
        super::sprite_catalogue::test_catalogue(),
        locale,
    )
}

fn item_descriptions(bytes: &[u8]) -> HashMap<String, String> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(bytes).unwrap();
    wrapper
        .msg_as_s2c_catalogue()
        .unwrap()
        .item_defs()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item.name().unwrap_or("").to_owned(),
                item.description().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

fn skill_descriptions(bytes: &[u8]) -> Vec<(String, String)> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(bytes).unwrap();
    wrapper
        .msg_as_s2c_catalogue()
        .unwrap()
        .skill_defs()
        .unwrap()
        .iter()
        .map(|skill| {
            (
                skill.name().unwrap_or("").to_owned(),
                skill.description().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

#[test]
fn chinese_catalogue_with_skills_keeps_source_descriptions() {
    // Arrange
    let f = fixture();
    let unlocalized = encode_catalogue(
        &f.items,
        skills(),
        &Default::default(),
        &f.npcs,
        &f.tasks,
        super::sprite_catalogue::test_catalogue(),
    );

    // Act
    let chinese = encode_with_skills(Locale::ZhCn);

    // Assert
    assert_eq!(chinese, unlocalized);
    let descriptions = item_descriptions(&chinese);
    for item in f.items.definitions() {
        assert_eq!(descriptions[&item.name], item.description);
    }
}

#[test]
fn english_catalogue_carries_translated_item_descriptions() {
    // Arrange
    let f = fixture();
    let translated: Vec<(String, &'static str)> = f
        .items
        .definitions()
        .filter(|item| !item.description.is_empty())
        .filter_map(|item| {
            xlqy3_shared::i18n::lookup(
                Locale::En,
                "items.description",
                &format!("item:{}", item.name),
            )
            .filter(|entry| entry.source == item.description)
            .map(|entry| (item.name.clone(), entry.target))
        })
        .collect();

    // Act
    let descriptions = item_descriptions(&encode_with_skills(Locale::En));

    // Assert
    assert!(
        !translated.is_empty(),
        "items.description has no compiled entries"
    );
    for (name, english) in translated {
        assert_eq!(descriptions[&name], english, "{name}");
    }
}

#[test]
fn english_catalogue_translates_skill_descriptions_and_names() {
    // Arrange
    let catalogue = skills();
    let expected: Vec<(String, &'static str)> = catalogue
        .by_id
        .values()
        .filter_map(|skill| {
            xlqy3_shared::i18n::lookup(Locale::En, "skills.description", &skill.description)
                .filter(|entry| entry.source == skill.description)
                .map(|entry| (skill.name.clone(), entry.target))
        })
        .collect();

    // Act
    let bytes = encode_with_skills(Locale::En);

    // Assert
    assert!(
        !expected.is_empty(),
        "skills.description has no compiled entries"
    );
    let shown = skill_descriptions(&bytes);
    for (name, english) in &expected {
        assert!(
            shown.iter().any(|(n, d)| n == name && d == english),
            "{name}: {english}"
        );
    }
    let pairs = display_pairs(&bytes).unwrap();
    let skill_pairs = catalogue
        .by_id
        .values()
        .filter(|skill| xlqy3_shared::i18n::display_name(Locale::En, &skill.name).is_some())
        .count();
    assert!(skill_pairs > 0);
    assert!(catalogue.by_id.values().all(|skill| {
        xlqy3_shared::i18n::display_name(Locale::En, &skill.name)
            .is_none_or(|display| pairs.iter().any(|(s, d)| s == &skill.name && d == display))
    }));
}
