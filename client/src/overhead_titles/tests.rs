use super::*;
use xlqy_core::i18n::{with_ui_locale, Locale};

fn title_names() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/v3/titles.json");
    let titles = std::fs::read_to_string(path).expect("the titles");
    let titles: serde_json::Value = serde_json::from_str(&titles).expect("JSON");
    let titles = titles["titles"].as_array().expect("a list");
    titles
        .iter()
        .map(|t| t["name"].as_str().expect("a name").to_owned())
        .collect()
}

/// `tools/bake_v3_art_atlases.py` draws the titles in the order of the data.
#[test]
fn every_title_has_its_own_cell_in_the_order_of_the_data() {
    // Arrange
    let names = title_names();

    // Act
    let cells: Vec<_> = with_ui_locale(Locale::ZhCn, || {
        names.iter().map(|name| title_atlas_cell_uv(name)).collect()
    });

    // Assert
    for (i, cell) in cells.iter().enumerate() {
        let [u, v, du, dv] = cell.unwrap_or_else(|| panic!("{} has no lettering", names[i]));
        let index = (u / du).round() as usize + 2 * (v / dv).round() as usize;
        assert_eq!(index, i, "{}", names[i]);
    }
}

#[test]
fn in_english_a_title_keeps_its_effects_but_not_the_chinese_lettering() {
    // Arrange
    let names = title_names();
    let looks = || -> Vec<_> {
        let look = |name: &String| {
            let motif = classify_motif(name, 3);
            (motif, shader_mode_for_title(name, motif, 3))
        };
        names.iter().map(look).collect()
    };

    // Act
    let chinese = with_ui_locale(Locale::ZhCn, looks);
    let english = with_ui_locale(Locale::En, looks);
    let lettering = with_ui_locale(Locale::En, || title_atlas_cell_uv(&names[0]));

    // Assert
    assert_eq!(english, chinese);
    assert_eq!(lettering, None);
}
