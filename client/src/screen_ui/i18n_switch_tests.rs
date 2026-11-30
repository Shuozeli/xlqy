//! In-game language switch round trip (user report 2026-11-19: after a
//! switch some text stayed in the previous language, and 系统设置 and the
//! equipment attribute text never showed English).
//!
//! The window set the report named is rendered through the real egui views
//! into the UI trace: 系统设置, 人物属性 and a weapon hint with 强化, 洗练,
//! timed effects and requirements. The switch replaces the UI language and
//! the session name table exactly as `C2sSetLocale` does (the server
//! re-sends the catalogue: English names going to English, none going back
//! to Chinese). zh → en → zh → en must render the same Chinese and the same
//! English each time, the English with no CJK ideograph and the Chinese with
//! none of the English.

use bevy_egui::egui;
use xlqy_core::equipment_progression::{RefineLine, RefineStat, RefineTier};
use xlqy_core::i18n::{install_display_names, text::contains_cjk, with_ui_locale, DisplayNames, Locale};
use xlqy_core::{ItemKind, ItemTooltip, UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// Identity names only this test uses, so its name table cannot change what
/// another test reads.
const SWORD: &str = "回合测试青锋剑";
const FLOWER: &str = "回合测试牡丹";
const CITY: &str = "回合测试城";

fn english_names() -> DisplayNames {
    DisplayNames::from_pairs([
        (SWORD.to_owned(), "Round Trip Blade".to_owned()),
        (FLOWER.to_owned(), "Round Trip Peony".to_owned()),
        (CITY.to_owned(), "Round Trip City Gate".to_owned()),
    ])
}

/// The name table is process-wide: the two tests here take turns.
static NAME_TABLE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What `C2sSetLocale` changes on the client: the UI language and the name
/// table of the re-sent catalogue.
fn switch(locale: Locale) {
    install_display_names(match locale {
        Locale::En => english_names(),
        Locale::ZhCn => DisplayNames::default(),
    });
}

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "Tester".into();
    world.char.prof = "释家".into();
    world.char.level = 35;
    world.char.rota = FLOWER.into();
    world.char.gender = xlqy_core::Gender::Female;
    world
}

fn model() -> UiModel {
    let mut model = UiModel::default();
    for window in [WindowId::System, WindowId::Character] {
        xlqy_core::reduce(&mut model, UiEvent::OpenWindow(window));
    }
    model
}

fn weapon() -> ItemTooltip {
    ItemTooltip {
        name: SWORD.into(),
        kind: ItemKind::Weapon,
        enchant: 6,
        wear: 40,
        wear_max: 80,
        quality: 3,
        item_class: 4,
        wu_xing: 4,
        appearance_flags: (1 << 12) | (1 << 20),
        attack: [30, 0, 9, 0, 0, 0],
        life: 50,
        accuracy: 4,
        req_level: 30,
        req_base_level: 30,
        req_gender: 2,
        req_profession: 1,
        req_strength: 20,
        bound: true,
        inlay_stacks: vec![xlqy_core::equipment_progression::InlayStack {
            stat: xlqy_core::equipment_progression::InlayStat::LightningAttack,
            count: 2,
            bonus: 16,
        }],
        refine_lines: vec![
            RefineLine {
                stat: RefineStat::PhysicalAttackPercent,
                tier: RefineTier::Purple,
                value: 5,
            },
            RefineLine {
                stat: RefineStat::FireAttack,
                tier: RefineTier::Gold,
                value: 30,
            },
        ],
        ..ItemTooltip::default()
    }
}

/// Every text the window set paints, in paint order.
fn render(locale: Locale) -> Vec<String> {
    with_ui_locale(locale, || {
        let world = world();
        let view = xlqy_core::build_view(&model(), &world);
        let context = egui::Context::default();
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut trace = UiRenderTree::default();
        let mut rects = Vec::new();
        let mut events = Vec::new();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |_| {
                let system = view.system.as_ref().expect("system view");
                super::system::draw(&context, plane, system, &mut rects, &mut events, &mut trace);
                let character = view.character.as_ref().expect("character view");
                super::character::draw(&context, plane, character, &mut rects, &mut events, &mut trace);
                egui::Area::new("xlqy.test.hint".into()).show(&context, |ui| {
                    let mut frame = ScreenFrame::new(plane, &mut rects, &mut events, &mut trace);
                    super::inventory::paint_item_tooltip_at(
                        ui,
                        &mut frame,
                        (10.0, 10.0),
                        &weapon(),
                        "test",
                        "window.Test",
                    );
                });
            },
        );
        texts(&trace)
    })
}

fn texts(trace: &UiRenderTree) -> Vec<String> {
    trace
        .nodes
        .iter()
        .flat_map(|node| node.paint.iter())
        .filter_map(|paint| match paint {
            UiPaintTrace::Text { value, .. } if !value.trim().is_empty() => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// English words (three or more ASCII letters) in a Chinese render.
fn english_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|word| word.len() >= 3)
        .map(str::to_owned)
        .collect()
}

#[test]
fn switching_zh_en_zh_en_renders_each_language_completely_and_identically() {
    // Arrange: the Chinese session as it starts.
    let _turn = NAME_TABLE.lock().unwrap_or_else(|poison| poison.into_inner());
    switch(Locale::ZhCn);
    let chinese = render(Locale::ZhCn);

    // Act
    switch(Locale::En);
    let english = render(Locale::En);
    switch(Locale::ZhCn);
    let chinese_again = render(Locale::ZhCn);
    switch(Locale::En);
    let english_again = render(Locale::En);
    switch(Locale::ZhCn);

    // Assert
    assert_eq!(chinese_again, chinese, "Chinese after a round trip differs");
    assert_eq!(english_again, english, "English after a round trip differs");
    let leftover_chinese: Vec<&String> = english
        .iter()
        .filter(|text| contains_cjk(text) && text.as_str() != "中文")
        .collect();
    assert!(leftover_chinese.is_empty(), "Chinese in the English session:\n{leftover_chinese:#?}");
    let leftover_english: Vec<(&String, Vec<String>)> = chinese
        .iter()
        .map(|text| (text, english_words(text)))
        .filter(|(_, words)| words.iter().any(|word| !matches!(word.as_str(), "NPC" | "English" | "Tester")))
        .collect();
    assert!(leftover_english.is_empty(), "English in the Chinese session:\n{leftover_english:#?}");
}

#[test]
fn english_session_shows_the_settings_and_attribute_wording() {
    // Arrange
    let _turn = NAME_TABLE.lock().unwrap_or_else(|poison| poison.into_inner());
    switch(Locale::En);

    // Act
    let english = render(Locale::En);
    switch(Locale::ZhCn);

    // Assert
    for expected in ["Show Names", "Windowed", "World Zoom", "Buddhism", "Round Trip Peony Fairy"] {
        assert!(english.iter().any(|text| text == expected), "{expected} missing in\n{english:#?}");
    }
    // The name line is wider than the 132 px hint and wraps at the space.
    let name = english.iter().position(|text| text == "Round Trip").expect("name line");
    assert_eq!(english[name + 1], "Blade[Weapon]");
    assert!(english.iter().any(|text| text.contains("Divine Gear")), "{english:#?}");
    assert!(english.iter().any(|text| text.starts_with("Temper:")), "{english:#?}");
}

#[test]
fn hud_map_label_follows_the_name_table_and_fits_its_slot() {
    // Arrange
    let _turn = NAME_TABLE.lock().unwrap_or_else(|poison| poison.into_inner());
    let location = super::hud::location::HudLocation {
        map: CITY.into(),
        position: (8142.0, 7777.0),
        search: None,
    };

    // Act
    switch(Locale::En);
    let english = location.label();
    switch(Locale::ZhCn);
    let chinese = location.label();

    // Assert: 19 cells of the 116 px slot; the coordinates are kept.
    assert_eq!(english, "Round Trip[63,121]");
    assert!(english.len() <= 19 && english.ends_with("[63,121]"), "{english}");
    assert_eq!(chinese, format!("{CITY}[63,121]"));
}
