//! Source NPC drops plus chest loot for the xlqy3 server.
//!
//! `source_drops.json` is a lossless conversion of the selected Windows
//! server's `DropItem.txt`, `TaskItem.txt`, and `TaskFinish.txt`. NPC drop
//! denominators, success caps, and successful-row rotation deliberately retain
//! the original `NpcDropItem`/`NpcDropTaskItem` behavior.

use anyhow::{bail, Context, Result};
use rand::Rng;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

// ── Source NPC drops ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(crate) struct SourceDropRow {
    pub(crate) item_name: String,
    pub(crate) denominator: u32,
    #[serde(default)]
    pub(crate) source_line: u32,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(crate) struct SourceTaskDropRow {
    #[serde(default)]
    pub(crate) source_key: String,
    pub(crate) task_name: String,
    pub(crate) item_name: String,
    pub(crate) denominator: u32,
    #[serde(default)]
    pub(crate) source_line: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceSection<T> {
    pub(crate) name: String,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub(crate) source_line: u32,
    pub(crate) rows: Vec<T>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceTaskCompletion {
    pub(crate) task_name: String,
    pub(crate) completion: i32,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub(crate) source_line: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceDropFile {
    pub(crate) schema_version: u8,
    pub(crate) drop_sections: Vec<SourceSection<SourceDropRow>>,
    pub(crate) task_sections: Vec<SourceSection<SourceTaskDropRow>>,
    pub(crate) task_completion: Vec<SourceTaskCompletion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceDropKind {
    Item,
    Common,
    Task,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceNpcDrop {
    pub item_name: String,
    pub kind: SourceDropKind,
}

/// Mutable server-global table order, matching the three source `KmIniFile`s.
#[derive(Debug, Clone, Default)]
pub struct SourceDropCatalogue {
    drop_sections: HashMap<String, Vec<SourceDropRow>>,
    task_sections: HashMap<String, Vec<SourceTaskDropRow>>,
    task_completion: HashMap<String, i32>,
}

impl SourceDropCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        if !path.is_file() {
            tracing::warn!(path = %path.display(), "source NPC drop catalogue missing");
            return Ok(Self::default());
        }
        let bytes = std::fs::read(&path)
            .with_context(|| format!("read source NPC drops from {}", path.display()))?;
        let file = crate::world_tables_fbs::monsters::decode_source_drops(&bytes)
            .with_context(|| format!("decode source NPC drops from {}", path.display()))?;
        Self::from_file(file)
            .with_context(|| format!("load source NPC drops from {}", path.display()))
    }

    fn from_file(file: SourceDropFile) -> Result<Self> {
        if file.schema_version != 1 {
            bail!("unsupported source NPC drop schema {}", file.schema_version);
        }

        let mut catalogue = Self::default();
        for section in file.drop_sections {
            validate_drop_rows(&section.name, &section.rows)?;
            if catalogue
                .drop_sections
                .insert(section.name.clone(), section.rows)
                .is_some()
            {
                bail!("duplicate source drop section '{}'", section.name);
            }
        }
        for section in file.task_sections {
            validate_task_rows(&section.name, &section.rows)?;
            if catalogue
                .task_sections
                .insert(section.name.clone(), section.rows)
                .is_some()
            {
                bail!("duplicate source task-drop section '{}'", section.name);
            }
        }
        for completion in file.task_completion {
            if catalogue
                .task_completion
                .insert(completion.task_name.clone(), completion.completion)
                .is_some()
            {
                bail!(
                    "duplicate source task completion '{}'",
                    completion.task_name
                );
            }
        }
        Ok(catalogue)
    }

    pub fn drop_section_count(&self) -> usize {
        self.drop_sections.len()
    }

    pub fn task_section_count(&self) -> usize {
        self.task_sections.len()
    }

    pub fn has_player_section(&self, drop_section: &str) -> bool {
        self.drop_sections.contains_key(drop_section)
    }

    /// Perform the player-script `SpcDropItem` scan.
    ///
    /// Unlike an NPC death, this scans only one named `DropItem.txt` section,
    /// stops at the first successful row, and moves that row to the tail. A
    /// missing section or a complete probability miss produces no item.
    pub fn roll_player<R: Rng>(&mut self, drop_section: &str, rng: &mut R) -> Option<String> {
        let rows = self.drop_sections.get_mut(drop_section)?;
        let mut index = 0;
        let row_count = rows.len();
        for _ in 0..row_count {
            if rng.gen_range(1..=rows[index].denominator) != 1 {
                index += 1;
                continue;
            }
            let row = rows.remove(index);
            let item_name = row.item_name.clone();
            rows.push(row);
            return Some(item_name);
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn player_row_names(&self, drop_section: &str) -> Vec<String> {
        self.drop_sections
            .get(drop_section)
            .map(|rows| rows.iter().map(|row| row.item_name.clone()).collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    /// Perform `NpcDropItem`, `NpcDropCommonItem`, then `NpcDropTaskItem`.
    ///
    /// The current task VM stores the source task named `T` as `task_T`.
    /// Absence means the character has not accepted the task; progress at or
    /// above `TaskFinish[T].完成` suppresses its task-item row.
    pub fn roll_npc<R: Rng>(
        &mut self,
        drop_section: &str,
        npc_name: &str,
        min_drop_count: u8,
        max_drop_count: u8,
        task_vars: &HashMap<String, i32>,
        rng: &mut R,
    ) -> Vec<SourceNpcDrop> {
        let mut drops = Vec::new();
        self.roll_npc_with(
            drop_section,
            npc_name,
            min_drop_count,
            max_drop_count,
            task_vars,
            rng,
            |drop, _| drops.push(drop),
        );
        drops
    }

    /// Run the three source producers and invoke `on_drop` immediately after
    /// each successful row. The callback shares the RNG so instance quality,
    /// attachment, Wu Xing, coordinates, and party rotation occur before the
    /// next row's probability roll, exactly as in `GameMain.cpp`.
    pub fn roll_npc_with<R: Rng>(
        &mut self,
        drop_section: &str,
        npc_name: &str,
        min_drop_count: u8,
        max_drop_count: u8,
        task_vars: &HashMap<String, i32>,
        rng: &mut R,
        mut on_drop: impl FnMut(SourceNpcDrop, &mut R),
    ) {
        if let Some(rows) = self.drop_sections.get_mut(drop_section) {
            let cap = source_drop_cap(min_drop_count, max_drop_count, rng);
            roll_item_rows_with(rows, cap, SourceDropKind::Item, rng, &mut on_drop);
        }
        if let Some(rows) = self.drop_sections.get_mut("Common") {
            let cap = source_drop_cap(min_drop_count, max_drop_count, rng);
            roll_item_rows_with(rows, cap, SourceDropKind::Common, rng, &mut on_drop);
        }

        let completion = &self.task_completion;
        if let Some(rows) = self.task_sections.get_mut(npc_name) {
            let eligible: HashMap<String, bool> = rows
                .iter()
                .map(|row| {
                    let progress = task_vars.get(&format!("task_{}", row.task_name));
                    let finish = completion.get(&row.task_name).copied().unwrap_or(0);
                    (
                        row.task_name.clone(),
                        progress.is_some_and(|value| *value < finish),
                    )
                })
                .collect();
            let cap = source_drop_cap(min_drop_count, max_drop_count, rng);
            roll_task_rows_with(rows, cap, &eligible, rng, &mut on_drop);
        }
    }

    /// OpenTreasure invokes NpcDropItem only: no Common or task-drop scan.
    pub(crate) fn roll_treasure_with<R: Rng>(
        &mut self,
        chest_name: &str,
        min_drop_count: u8,
        max_drop_count: u8,
        rng: &mut R,
        mut on_drop: impl FnMut(SourceNpcDrop, &mut R),
    ) {
        if let Some(rows) = self.drop_sections.get_mut(chest_name) {
            let cap = source_drop_cap(min_drop_count, max_drop_count, rng);
            roll_item_rows_with(rows, cap, SourceDropKind::Item, rng, &mut on_drop);
        }
    }
}

fn validate_drop_rows(section: &str, rows: &[SourceDropRow]) -> Result<()> {
    if let Some(row) = rows.iter().find(|row| row.denominator == 0) {
        bail!(
            "source drop section '{}' has zero denominator at line {}",
            section,
            row.source_line
        );
    }
    Ok(())
}

fn validate_task_rows(section: &str, rows: &[SourceTaskDropRow]) -> Result<()> {
    if let Some(row) = rows.iter().find(|row| row.denominator == 0) {
        bail!(
            "source task-drop section '{}' has zero denominator at line {}",
            section,
            row.source_line
        );
    }
    Ok(())
}

fn source_drop_cap<R: Rng>(minimum: u8, maximum: u8, rng: &mut R) -> usize {
    // GmRandom clamps a reversed maximum up to the minimum. The source then
    // decrements after a success, so even a zero cap admits its first success.
    let maximum = maximum.max(minimum);
    usize::from(rng.gen_range(minimum..=maximum).max(1))
}

fn roll_item_rows_with<R: Rng>(
    rows: &mut Vec<SourceDropRow>,
    cap: usize,
    kind: SourceDropKind,
    rng: &mut R,
    on_drop: &mut impl FnMut(SourceNpcDrop, &mut R),
) {
    let mut dropped = 0;
    let mut index = 0;
    let row_count = rows.len();
    for _ in 0..row_count {
        if rng.gen_range(1..=rows[index].denominator) != 1 {
            index += 1;
            continue;
        }
        let row = rows.remove(index);
        let drop = SourceNpcDrop {
            item_name: row.item_name.clone(),
            kind,
        };
        rows.push(row);
        on_drop(drop, rng);
        dropped += 1;
        if dropped >= cap {
            break;
        }
    }
}

fn roll_task_rows_with<R: Rng>(
    rows: &mut Vec<SourceTaskDropRow>,
    cap: usize,
    eligible: &HashMap<String, bool>,
    rng: &mut R,
    on_drop: &mut impl FnMut(SourceNpcDrop, &mut R),
) {
    let mut dropped = 0;
    let mut index = 0;
    let row_count = rows.len();
    for _ in 0..row_count {
        if !eligible
            .get(&rows[index].task_name)
            .copied()
            .unwrap_or(false)
            || rng.gen_range(1..=rows[index].denominator) != 1
        {
            index += 1;
            continue;
        }
        let row = rows.remove(index);
        let drop = SourceNpcDrop {
            item_name: row.item_name.clone(),
            kind: SourceDropKind::Task,
        };
        rows.push(row);
        on_drop(drop, rng);
        dropped += 1;
        if dropped >= cap {
            break;
        }
    }
}

#[cfg(test)]
impl SourceDropCatalogue {
    pub(crate) fn from_json(json: &str) -> Result<Self> {
        let file: SourceDropFile = serde_json::from_str(json)?;
        Self::from_file(file)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;

    fn source_fixture() -> SourceDropCatalogue {
        SourceDropCatalogue::from_json(
            r#"{
              "schema_version": 1,
              "drop_sections": [{
                "name": "山鸡",
                "rows": [
                  {"item_name": "鸡毛", "denominator": 1},
                  {"item_name": "鸡肉", "denominator": 1}
                ]
              }],
              "task_sections": [{
                "name": "山鸡",
                "rows": [{
                  "source_key": "1",
                  "task_name": "寻鸡毛",
                  "item_name": "任务鸡毛",
                  "denominator": 1
                }]
              }],
              "task_completion": [{"task_name": "寻鸡毛", "completion": 1}]
            }"#,
        )
        .expect("source drop fixture")
    }

    #[test]
    fn player_script_drop_stops_at_first_success_and_rotates_only_that_row() {
        let mut catalogue = SourceDropCatalogue::from_json(
            r#"{
              "schema_version": 1,
              "drop_sections": [{
                "name": "药包",
                "rows": [
                  {"item_name":"稀有", "denominator":100, "source_line":1},
                  {"item_name":"止血散", "denominator":1, "source_line":2},
                  {"item_name":"金创药", "denominator":1, "source_line":3}
                ]
              }],
              "task_sections": [],
              "task_completion": []
            }"#,
        )
        .expect("player drop fixture");
        let mut misses_first = rand::rngs::mock::StepRng::new(1_u64 << 31, 1_u64 << 31);

        assert_eq!(
            catalogue.roll_player("药包", &mut misses_first),
            Some("止血散".into())
        );
        assert_eq!(
            catalogue.player_row_names("药包"),
            vec!["稀有", "金创药", "止血散"]
        );
        assert_eq!(catalogue.roll_player("不存在", &mut misses_first), None);
        assert!(catalogue.player_row_names("不存在").is_empty());
    }

    #[test]
    fn player_script_full_miss_preserves_the_section_order() {
        let mut catalogue = SourceDropCatalogue::from_json(
            r#"{
              "schema_version": 1,
              "drop_sections": [{
                "name": "空包",
                "rows": [
                  {"item_name":"甲", "denominator":100, "source_line":1},
                  {"item_name":"乙", "denominator":100, "source_line":2}
                ]
              }],
              "task_sections": [],
              "task_completion": []
            }"#,
        )
        .expect("full-miss fixture");
        let before = catalogue.player_row_names("空包");
        let mut misses = rand::rngs::mock::StepRng::new(1_u64 << 31, 1);

        assert!(catalogue.has_player_section("空包"));
        assert!(!catalogue.has_player_section("不存在"));
        assert_eq!(catalogue.roll_player("空包", &mut misses), None);
        assert_eq!(catalogue.player_row_names("空包"), before);
    }

    #[test]
    fn successful_source_rows_move_to_the_section_tail() {
        let mut catalogue = source_fixture();
        let mut rng = SmallRng::seed_from_u64(99);
        let no_tasks = HashMap::new();
        let first = catalogue.roll_npc("山鸡", "无任务表", 1, 1, &no_tasks, &mut rng);
        let second = catalogue.roll_npc("山鸡", "无任务表", 1, 1, &no_tasks, &mut rng);
        assert_eq!(first[0].item_name, "鸡毛");
        assert_eq!(second[0].item_name, "鸡肉");
    }

    #[test]
    fn source_reversed_and_zero_caps_match_gm_random_and_post_decrement() {
        let mut rng = SmallRng::seed_from_u64(3);
        let no_tasks = HashMap::new();
        let reversed = source_fixture().roll_npc("山鸡", "无任务表", 2, 1, &no_tasks, &mut rng);
        assert_eq!(
            reversed
                .iter()
                .map(|drop| drop.item_name.as_str())
                .collect::<Vec<_>>(),
            ["鸡毛", "鸡肉"]
        );

        let zero = source_fixture().roll_npc("山鸡", "无任务表", 0, 0, &no_tasks, &mut rng);
        assert_eq!(zero.len(), 1, "zero source cap still admits first success");
    }

    #[test]
    fn source_task_drop_requires_active_unfinished_task() {
        let mut rng = SmallRng::seed_from_u64(7);
        let mut absent = source_fixture();
        assert!(absent
            .roll_npc("", "山鸡", 1, 1, &HashMap::new(), &mut rng)
            .is_empty());

        let mut active_vars = HashMap::new();
        active_vars.insert("task_寻鸡毛".to_string(), 0);
        let active = source_fixture().roll_npc("", "山鸡", 1, 1, &active_vars, &mut rng);
        assert_eq!(active[0].item_name, "任务鸡毛");
        assert_eq!(active[0].kind, SourceDropKind::Task);

        active_vars.insert("task_寻鸡毛".to_string(), 1);
        assert!(source_fixture()
            .roll_npc("", "山鸡", 1, 1, &active_vars, &mut rng)
            .is_empty());
    }

    #[test]
    fn production_source_catalogue_loads_all_merged_sections() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourceDropCatalogue::load(&data).expect("production source drops");
        assert_eq!(catalogue.drop_section_count(), 376);
        assert_eq!(catalogue.task_section_count(), 179);
    }

    /// `DropItem.txt` misspells two monsters (眼睛蛇 and 赖蛤蟆), so the
    /// original name lookup found no table and they never dropped anything.
    #[test]
    fn misspelled_source_sections_still_belong_to_their_monsters() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourceDropCatalogue::load(&data).expect("production source drops");
        let templates: Vec<serde_json::Value> = serde_json::from_str(
            &std::fs::read_to_string(data.join("monsters/templates.json")).expect("templates"),
        )
        .expect("monster templates");

        for (monster, section) in [("眼镜蛇", "眼睛蛇"), ("癞蛤蟆", "赖蛤蟆")] {
            // Act
            let table = templates
                .iter()
                .find(|template| template["name"] == monster)
                .and_then(|template| template["drop_table"].as_str());

            // Assert
            assert_eq!(table, Some(section), "{monster}");
            assert!(catalogue.has_player_section(section), "{section}");
        }
    }
}
