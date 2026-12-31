//! English coverage of the modules the 2026-11-19 report named (系统设置,
//! item hints and equipment attribute text, 人物属性): none of their
//! production files may hold a bare Chinese literal beyond the listed
//! identity keys, and every key they translate (`tr!` / `tr_ui`) must have
//! an English entry in `data/i18n/en/ui.client.json` or `ui.web.json`.
//!
//! The whole-client literal ratchet (`i18n_literal_ratchet.rs`) only keeps
//! the allowlist from growing; this test keeps these modules at zero, so a
//! new untranslated attribute line or setting label fails here at once.

#[path = "../../build_support/i18n_literals.rs"]
mod i18n_literals;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Guarded production files (relative to `client/`) and the bare literals
/// each may keep: identity keys compared against data, never shown.
const GUARDED: &[(&str, &[&str])] = &[
    ("crates/core/src/item_hint/body.rs", &[]),
    ("crates/core/src/item_hint/food.rs", &[]),
    ("crates/core/src/item_hint/head.rs", &[]),
    ("crates/core/src/item_hint/mod.rs", &[]),
    ("crates/core/src/item_hint/pet.rs", &[]),
    ("crates/core/src/item_hint/stats.rs", &[]),
    ("crates/core/src/item_hint/wrap.rs", &[]),
    ("crates/core/src/equipment_progression/model.rs", &[]),
    ("crates/core/src/equipment_upgrade/model.rs", &[]),
    ("crates/core/src/equipment_upgrade/projection.rs", &[]),
    ("crates/core/src/view/system.rs", &[]),
    // 活动中心 玩法介绍 guides (2026-11-22).
    ("crates/core/src/activity_hub/guide/basics.rs", &[]),
    ("crates/core/src/activity_hub/guide/daily.rs", &[]),
    ("crates/core/src/activity_hub/guide/gear.rs", &[]),
    ("crates/core/src/activity_hub/guide/mod.rs", &[]),
    ("src/screen_ui/activity_hub/guide_layout.rs", &[]),
    ("src/screen_ui/activity_hub/guide_tab.rs", &[]),
    // The language buttons name each language in itself.
    ("src/screen_ui/system/view.rs", &["中文"]),
    // 系统设置 redesign and 画面缩放 (2026-11-22).
    // The shared 活动中心 glass style and the sheets moved onto it (2026-11-25).
    ("src/screen_ui/glass/controls.rs", &[]),
    ("src/screen_ui/glass/sheet.rs", &[]),
    ("src/screen_ui/equipment_inlay/view.rs", &[]),
    ("src/screen_ui/equipment_recycle/view.rs", &[]),
    ("src/screen_ui/life_skill/auto_enhance_panel.rs", &[]),
    ("crates/core/src/system_settings/mod.rs", &[]),
    // 花名 suffixes recognised in server data.
    ("src/screen_ui/character/model.rs", &["仙子", "使者"]),
    ("src/screen_ui/character/view.rs", &[]),
    ("src/screen_ui/equipment_refine/view.rs", &[]),
    ("src/screen_ui/equipment_upgrade/view.rs", &[]),
    ("src/screen_ui/inventory/hint.rs", &[]),
    ("src/screen_ui/skills/hint.rs", &[]),
    // 每日日常 panel (2026-12-11). The 循环任务 NPC names are compared with
    // the map's NPC table and 已完成 with the quest's state, never shown.
    ("crates/core/src/daily_panel/calendar.rs", &[]),
    ("crates/core/src/daily_panel/capture.rs", &[]),
    ("crates/core/src/daily_panel/explain.rs", &[]),
    ("crates/core/src/daily_panel/mod.rs", &[]),
    ("crates/core/src/daily_panel/cards.rs", &["钟步庭", "钟步修", "已完成"]),
    ("crates/core/src/daily_panel/projection.rs", &[]),
    ("crates/core/src/daily_panel/reducer.rs", &[]),
    ("src/screen_ui/daily_panel/calendar.rs", &[]),
    ("src/screen_ui/daily_panel/explain.rs", &[]),
    ("src/screen_ui/daily_panel/mod.rs", &[]),
    ("src/screen_ui/daily_panel/today.rs", &[]),
];

fn client_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Production part of a source file: `#[cfg(test)]` items are dropped by
/// the literal scanner; for key extraction the trailing test module is cut.
fn production_source(relative: &str) -> String {
    let path = client_dir().join(relative);
    let source = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("read {relative}"));
    match source.find("#[cfg(test)]\nmod tests {") {
        Some(at) => source[..at].to_owned(),
        None => source,
    }
}

/// Chinese key literals of `tr!(...)`, `tr!(fmt ...)` and `tr_ui("...")`.
fn translated_keys(source: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for marker in ["tr!(", "tr_ui("] {
        let mut rest = source;
        while let Some(at) = rest.find(marker) {
            rest = &rest[at + marker.len()..];
            let body = rest.trim_start();
            let body = body.strip_prefix("fmt ").unwrap_or(body).trim_start();
            let Some(literal) = body.strip_prefix('"') else {
                continue;
            };
            let mut key = String::new();
            let mut chars = literal.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => key.push('\n'),
                        Some(other) => key.push(other),
                        None => break,
                    },
                    _ => key.push(c),
                }
            }
            if i18n_literals::contains_cjk(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

/// Keys with a non-empty English target in the UI catalogs.
fn english_keys() -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for domain in ["ui.client", "ui.web"] {
        let path = client_dir().join(format!("../data/i18n/en/{domain}.json"));
        let text = std::fs::read_to_string(&path).expect("read catalog");
        let value: serde_json::Value = serde_json::from_str(&text).expect("catalog JSON");
        for entry in value["entries"].as_array().expect("entries") {
            let target = entry["target"].as_str().unwrap_or("");
            if !target.is_empty() && !i18n_literals::contains_cjk(target) {
                keys.insert(entry["key"].as_str().expect("key").to_owned());
            }
        }
    }
    keys
}

#[test]
fn guarded_modules_have_no_untranslated_bare_literal() {
    // Arrange
    let files = GUARDED;

    // Act
    let bare: Vec<String> = files
        .iter()
        .flat_map(|(relative, allowed)| {
            i18n_literals::bare_literals(&production_source(relative))
                .into_iter()
                .filter(|literal| !allowed.contains(&literal.as_str()))
                .map(move |literal| format!("{relative}: {literal}"))
        })
        .collect();

    // Assert
    assert!(bare.is_empty(), "wrap these with tr! (or list an identity key):\n{}", bare.join("\n"));
}

#[test]
fn every_key_of_the_guarded_modules_has_an_english_entry() {
    // Arrange
    let english = english_keys();

    // Act
    let mut checked = 0;
    let missing: Vec<String> = GUARDED
        .iter()
        .flat_map(|(relative, _)| {
            translated_keys(&production_source(relative))
                .into_iter()
                .map(move |key| (relative, key))
        })
        .inspect(|_| checked += 1)
        .filter(|(_, key)| !english.contains(key))
        .map(|(relative, key)| format!("{relative}: {key:?}"))
        .collect();

    // Assert
    assert!(checked > 150, "only {checked} keys found");
    assert!(missing.is_empty(), "no English entry:\n{}", missing.join("\n"));
}

#[test]
fn key_extraction_reads_plain_format_and_lookup_keys() {
    // Arrange
    let source = r#"let a = tr!("确定"); let b = xlqy_core::tr!(fmt "需要{x}"); tr_ui("取消"); tr!("{}", n);"#;

    // Act
    let keys = translated_keys(source);

    // Assert
    assert_eq!(keys, ["确定", "需要{x}", "取消"]);
}
