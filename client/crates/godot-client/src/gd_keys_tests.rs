//! The .gd pages read the snapshot by key. A key nobody writes reads as
//! false or 0 and the page goes wrong without an error: `needsRecipe` did,
//! and for a week no item could be destroyed on the phone.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::mobile_snapshot_impl::{update_snapshot, LazyBuild, SectionCache};
use crate::ui;

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn files(dir: PathBuf, extension: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(&dir).expect("readable folder") {
        let path = entry.expect("folder entry").path();
        if path.is_dir() {
            files(path, extension, out);
        } else if path.extension().is_some_and(|found| found == extension) {
            out.push(path);
        }
    }
}

fn scripts() -> Vec<(String, String)> {
    let mut paths = Vec::new();
    files(
        crate_dir().join("../../../mobile/godot/scripts"),
        "gd",
        &mut paths,
    );
    paths
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(path).expect("script"))
        })
        .collect()
}

/// Every `key` of `UIKit.<reader>(<expression>, "key"…)`.
fn keys_read(script: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for reader in ["s", "i", "b", "f", "arr", "dict", "has_dict"] {
        for (at, call) in script.match_indices(&format!("UIKit.{reader}(")) {
            // The second argument starts at the first comma outside brackets.
            let rest = &script[at + call.len()..];
            let mut depth = 0;
            let mut quoted = false;
            let comma = rest.char_indices().find(|(_, c)| {
                match c {
                    '"' => quoted = !quoted,
                    '(' | '[' | '{' if !quoted => depth += 1,
                    ')' | ']' | '}' if !quoted => depth -= 1,
                    _ => {}
                }
                *c == ',' && depth == 0 && !quoted
            });
            let Some((comma, _)) = comma else { continue };
            let argument = rest[comma + 1..].trim_start();
            // A computed key cannot be checked from the text.
            if let Some((key, _)) = argument
                .strip_prefix('"')
                .and_then(|text| text.split_once('"'))
            {
                keys.insert(key.to_owned());
            }
        }
    }
    keys
}

fn string_literals(source: &str) -> BTreeSet<&str> {
    source
        .split('"')
        .filter(|text| {
            !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .collect()
}

fn keys_of(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                out.insert(key.clone());
                keys_of(inner, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys_of(item, out)),
        _ => {}
    }
}

#[test]
fn every_key_a_page_reads_is_written_by_this_crate() {
    // Arrange
    let mut paths = Vec::new();
    files(crate_dir().join("src"), "rs", &mut paths);
    let source: String = paths
        .into_iter()
        .filter(|path| !path.to_string_lossy().contains("tests"))
        .map(|path| std::fs::read_to_string(path).expect("source"))
        .collect();
    let written = string_literals(&source);

    // Act
    let unknown: Vec<_> = scripts()
        .iter()
        .flat_map(|(name, script)| {
            keys_read(script)
                .into_iter()
                .filter(|key| !written.contains(key.as_str()))
                .map(|key| format!("{name}: {key}"))
                .collect::<Vec<_>>()
        })
        .collect();

    // Assert
    assert!(unknown.is_empty(), "keys nobody writes: {unknown:?}");
}

#[test]
fn every_key_of_the_workshop_pages_is_in_their_own_sections() {
    // Arrange
    let mut cache = SectionCache::default();

    // Act
    project(&mut cache, busy_workshop());
    let full = cache.full_map();
    let mut written = BTreeSet::new();
    for section in ["craft", "workshop", "recycle", "equip", "bag"] {
        written.insert(section.to_owned());
        keys_of(&full[section], &mut written);
    }
    let unknown: Vec<_> = scripts()
        .iter()
        .filter(|(name, _)| name.starts_with("Craft"))
        .flat_map(|(_, script)| keys_read(script))
        .filter(|key| !written.contains(key))
        .collect();

    // Assert
    assert!(
        unknown.is_empty(),
        "keys the sections do not have: {unknown:?}"
    );
}

/// What `CraftSheet.gd` reads for 强化, for a +5 piece of class 3 at level 60.
fn enhance_section(enhance: Option<xlqy_core::equipment_upgrade::EnhanceTable>) -> Value {
    let mut world = busy_workshop();
    world.item_defs = vec![ui::ItemDef {
        name: "虎影刀".into(),
        req: xlqy_core::item_catalogue::ItemReq {
            level: 60,
            ..Default::default()
        },
        ..Default::default()
    }]
    .into();
    world.craft[0].enchant = 5;
    world
        .equipment_upgrade
        .preview
        .as_mut()
        .expect("preview")
        .enhance = enhance;
    let mut cache = SectionCache::default();
    project(&mut cache, world);
    cache.full_map()["workshop"]["enhance"].clone()
}

#[test]
fn the_enhance_page_follows_the_server_table_and_an_older_server_still_works() {
    // Arrange
    let row = xlqy_core::equipment_upgrade::EnhanceRow {
        gold_factor: 600,
        numen_factor: 60,
        gems: 6,
        success_percent: 60,
        failure_regress: 0,
    };
    let table = xlqy_core::equipment_upgrade::EnhanceTable {
        rows: vec![row; 16],
        numen_divisor: 8,
        no_setback_star: 7,
        sure_below_star: 10,
        sure_available: true,
    };

    // Act
    let (now, older_server) = (enhance_section(Some(table)), enhance_section(None));

    // Assert: 60 x 60 x 3 = 10,800 元神 on the original table.
    assert_eq!(
        (&now["numenReq"], &older_server["numenReq"]),
        (&json!(1_350), &json!(10_800))
    );
    assert_eq!(
        (&now["sureToday"], &older_server["sureToday"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(
        (&now["successPct"], &older_server["successPct"]),
        (&json!(100), &json!(60))
    );
    assert_eq!(
        (&now["failDrop"], &older_server["failDrop"]),
        (&json!(0), &json!(2))
    );
    assert_eq!(
        (&now["noSetbackStar"], &older_server["noSetbackStar"]),
        (&json!(7), &json!(0))
    );
    assert_eq!(
        (&now["sureHint"], &older_server["sureHint"]),
        (
            &json!("每日必成：今天第一次强化必定成功，不消耗幸运符和保护"),
            &json!("")
        )
    );
}

/// The whole snapshot of `world` with 工坊 open.
fn project(cache: &mut SectionCache, mut world: ui::WorldSnapshot) {
    let mut model = ui::UiModel::default();
    let opened = ui::UiEvent::OpenWindow(ui::WindowId::LifeSkill);
    xlqy_core::dispatch_with_world(&mut model, opened, &mut world);
    update_snapshot(
        cache,
        1,
        true,
        0,
        1,
        1,
        (0, 0, 0, false, 0, false),
        "craft",
        crate::ConnStatus::Live,
        &xlqy_app::SessionState::default(),
        &world,
        &model,
        &crate::Walker::default(),
        &crate::MapGrid::default(),
        None,
        &Default::default(),
        &Default::default(),
        0.0,
        &crate::guide::Guide::default(),
        LazyBuild::All,
    );
}

/// A world in which every part of 工坊 has something to show.
fn busy_workshop() -> ui::WorldSnapshot {
    use xlqy_core::{equipment_inlay, equipment_progression, equipment_recycle};
    use xlqy_core::{equipment_refine, equipment_upgrade};
    let blade = ui::ItemInstance {
        name: "虎影刀".into(),
        qty: 1,
        equippable: true,
        equip_slot: 6,
        item_class: 3,
        ..Default::default()
    };
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "百工".into();
    world.char.level = 50;
    world.craft.push(blade.clone());
    world.bag.push(blade.clone());
    world.equip.push(ui::ItemInstance { i: 7, ..blade });
    world.skills.push(ui::SkillEntry {
        name: "铸造".into(),
        level: 9,
        ..Default::default()
    });
    world.craft_recipes = vec![ui::CraftRecipeDef {
        recipe: "虎影刀".into(),
        output_item_name: "虎影刀".into(),
        required_skill: "铸造".into(),
        available: true,
        ingredients: vec![ui::CraftIngredientDef {
            item_name: "铁矿石".into(),
            quantity: 1,
            available: true,
            ..Default::default()
        }],
        ..Default::default()
    }]
    .into();
    world.craft_result = Some(ui::CraftResult {
        phase: ui::CraftPhase::Completed,
        ok: true,
        output_item: "虎影刀".into(),
        ..Default::default()
    });
    world.equipment_workshop.last_enhance_notice = Some((true, "成功".into()));
    world.equipment_upgrade.open = true;
    let line = equipment_upgrade::EquipmentUpgradeItem::default();
    world.equipment_upgrade.preview = Some(equipment_upgrade::EquipmentUpgradePreview {
        current: Some(line.clone()),
        target: Some(line),
        gem: "升级宝石".into(),
        gem_count: 1,
        ..Default::default()
    });
    world.equipment_workshop.active_tab = xlqy_core::equipment_workshop::WorkshopTab::Upgrade;
    world.equipment_inlay.open = true;
    world.equipment_inlay.snapshot = Some(equipment_inlay::EquipmentInlaySnapshot {
        rows: vec![equipment_inlay::EquipmentInlayRowSnapshot {
            stat: equipment_progression::InlayStat::Life,
            tier: 1,
            gem: "宝石".into(),
            stacks: 0,
            total_bonus: 0,
            next_bonus: 1,
            next_cost: 1,
            gems_available: 1,
        }],
        ..Default::default()
    });
    world.equipment_refine.open = true;
    world.equipment_refine.snapshot = Some(equipment_refine::EquipmentRefineSnapshot {
        line_slots: 2,
        ..Default::default()
    });
    world.equipment_recycle.open = true;
    world.equipment_recycle.snapshot = Some(equipment_recycle::EquipmentRecycleSnapshot::default());
    world
}
