//! Source-backed temporary summon catalogue.
//!
//! The selected `Summon(path, level)` task host loads a transient `KsSkill`,
//! copies its selected level into the character's one `m_Summon` slot, and
//! resolves presentation through `char/召唤/%03d.chr`. Summons are therefore
//! not durable learned skills and are not ordinary map-NPC templates.

use crate::skills::{SkillLevel, SkillTemplate};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;
use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcTemplate};
use xlqy3_shared::wu_xing::WuXing;

#[derive(Debug, Clone, Default)]
pub struct SourceSummonCatalogue {
    by_path: HashMap<String, SourceSummonSkill>,
    visuals: HashMap<u16, SourceSummonVisual>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SourceSummonSkill {
    pub skill_path: String,
    pub normalized_skill_path: String,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub source_path: String,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub source_sha256: String,
    pub name: String,
    pub function: i32,
    pub max_level: i32,
    pub levels: Vec<SourceSummonLevel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct SourceSummonLevel {
    pub level: i32,
    pub accuracy: i32,
    pub dodge: i32,
    pub life: i32,
    pub physical_attack: i32,
    pub physical_defense: i32,
    pub magic_attack: i32,
    pub magic_defense: i32,
    pub fire_attack: i32,
    pub fire_defense: i32,
    pub lightning_attack: i32,
    pub lightning_defense: i32,
    pub ice_attack: i32,
    pub ice_defense: i32,
    pub poison_attack: i32,
    pub poison_defense: i32,
    pub range: i32,
    pub speed: i32,
    pub element: i32,
    pub summon_index: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct SourceSummonVisual {
    pub index: u16,
    pub chr_file: String,
    pub source_path: String,
    pub source_sha256: String,
    pub source_valid_character_ini: bool,
    pub no_draw: bool,
    pub display_name: String,
    pub directions: u8,
    pub behavior: u8,
    pub speed: u8,
    pub flying: bool,
    pub magic_count: u8,
    pub magic_level: u8,
    pub magic_interval: u32,
    pub magic_files: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct SourceSummonCatalogueFile {
    pub(crate) schema_version: u8,
    pub(crate) skills: Vec<SourceSummonSkill>,
    pub(crate) visuals: Vec<SourceSummonVisual>,
}

/// Fully resolved post-commit creation intent. The task VM owns source
/// argument scanning and catalogue lookup; World owns the transient slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSummonIntent {
    pub owner_name: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
    pub template: NpcTemplate,
}

/// Resolve a learned FUNC_SUMMON skill at its release boundary.
///
/// Unlike the task/item `Summon(path, level)` host above, the selected client
/// sends the ordinary learned-skill path back to the server when its magic
/// object blows. The server then copies the already-loaded per-level
/// `KsSkill` fields into the same one-summon slot and uses the fixed
/// `char/召唤/%03d.chr` identity table.
pub fn resolve_player_skill_intent(
    owner_name: &str,
    owner_level: u8,
    map_id: &str,
    owner_x: u16,
    owner_y: u16,
    direction: u8,
    skill: &SkillTemplate,
    level: &SkillLevel,
    learned_level: u8,
) -> Result<SourceSummonIntent> {
    anyhow::ensure!(
        skill.func == "18",
        "{} is not a selected player summon skill",
        skill.id
    );
    let visual = player_summon_visual(level.summon)
        .with_context(|| format!("{} references unknown summon {}", skill.id, level.summon))?;
    let attack = level.attack.clone().unwrap_or_default();
    let defend = level.defend.clone().unwrap_or_default();
    let template = NpcTemplate {
        template_id: format!("summon-template/{}/{}", skill.id, learned_level),
        npc_list_backed: false,
        entity_kind: EntityKind::Summon,
        chr_file: player_skill_chr(skill, level).expect("validated player summon visual"),
        death_script: String::new(),
        interaction: EntityInteraction::Unspecified,
        source_action: 0,
        source_type: 0,
        source_class: 0,
        source_wu_xing: u8::try_from(level.wu_xing_code).unwrap_or(0),
        fixed_position: false,
        name: visual.name.to_string(),
        // `SpcNewSummon` deliberately publishes the owner level.
        level: owner_level,
        life_max: level.stat_bonus.bonus_life,
        accuracy: level.stat_bonus.bonus_accuracy,
        dodge: level.stat_bonus.bonus_dodge,
        phys_atk: attack.phys,
        phys_def: defend.phys,
        magic_atk: attack.magic,
        magic_def: defend.magic,
        fire_atk: attack.fire,
        fire_def: defend.fire,
        lightning_atk: attack.lightning,
        lightning_def: defend.lightning,
        ice_atk: attack.ice,
        ice_def: defend.ice,
        poison_atk: attack.poison,
        poison_def: defend.poison,
        element: source_element(level.wu_xing_code)?,
        speed: visual.speed,
        flying: false,
        attack_interval_secs: 1,
        magic_count: 0,
        magic_level: 1,
        magic_interval_secs: 0,
        magic_files: Vec::new(),
        behavior: 1,
        source_respawn_secs: 0,
        respawn_secs: 0,
        min_drop_count: 0,
        max_drop_count: 0,
        immune_slow: false,
        immune_fixup: false,
        immune_faint: false,
        exp_reward: 0,
        drop_table: String::new(),
    };
    Ok(SourceSummonIntent {
        owner_name: owner_name.to_string(),
        map_id: map_id.to_string(),
        x: owner_x.saturating_add(64),
        y: owner_y.saturating_add(32),
        direction,
        template,
    })
}

#[derive(Clone, Copy)]
struct PlayerSummonVisual {
    name: &'static str,
    speed: u8,
}

/// The catalogue and real summon creation share this source identity lookup.
pub(crate) fn player_skill_chr(skill: &SkillTemplate, level: &SkillLevel) -> Option<String> {
    if skill.func != "18" {
        return None;
    }
    player_summon_visual(level.summon)?;
    Some(xlqy3_shared::tr!("/char/召唤/{:03}.chr", level.summon))
}

fn player_summon_visual(index: u16) -> Option<PlayerSummonVisual> {
    Some(match index {
        1 => PlayerSummonVisual {
            name: "火魔",
            speed: 4,
        },
        2 => PlayerSummonVisual {
            name: "水魔",
            speed: 4,
        },
        3 => PlayerSummonVisual {
            name: "土魔",
            speed: 4,
        },
        4 => PlayerSummonVisual {
            name: xlqy3_shared::tr!("风魔"),
            speed: 5,
        },
        5 => PlayerSummonVisual {
            name: xlqy3_shared::tr!("雷神"),
            speed: 4,
        },
        _ => return None,
    })
}

impl SourceSummonCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read source summon catalogue {}", path.display()))?;
        let file = crate::world_tables_fbs::pets_mounts::decode_summons(&raw)
            .with_context(|| format!("decode source summon catalogue {}", path.display()))?;
        anyhow::ensure!(
            file.schema_version == 1,
            "unsupported source summon schema {}",
            file.schema_version
        );

        let mut visuals = HashMap::new();
        for visual in file.visuals {
            anyhow::ensure!(
                visuals.insert(visual.index, visual).is_none(),
                "duplicate source summon visual index"
            );
        }

        let mut by_path = HashMap::new();
        for skill in file.skills {
            anyhow::ensure!(
                skill.function == 18,
                "{} is not selected FUNC_SUMMON",
                skill.skill_path
            );
            anyhow::ensure!(
                normalize_skill_path(&skill.skill_path) == skill.normalized_skill_path,
                "{} has a stale normalized skill path",
                skill.skill_path
            );
            anyhow::ensure!(
                skill.levels.len() == usize::try_from(skill.max_level + 1).unwrap_or(0),
                "{} does not contain every source level 0..={}",
                skill.skill_path,
                skill.max_level
            );
            for (index, level) in skill.levels.iter().enumerate() {
                anyhow::ensure!(
                    level.level == index as i32,
                    "{} has a non-contiguous level table",
                    skill.skill_path
                );
                if level.summon_index != 0 {
                    let visual = visuals.get(&level.summon_index).with_context(|| {
                        format!(
                            "{} level {} references missing summon visual {}",
                            skill.skill_path, level.level, level.summon_index
                        )
                    })?;
                    anyhow::ensure!(
                        skill.name == visual.display_name,
                        "{} level {} name {:?} does not match summon visual {} name {:?}",
                        skill.skill_path,
                        level.level,
                        skill.name,
                        level.summon_index,
                        visual.display_name
                    );
                }
            }
            let key = skill.normalized_skill_path.clone();
            anyhow::ensure!(
                by_path.insert(key, skill).is_none(),
                "duplicate normalized source summon skill"
            );
        }
        anyhow::ensure!(
            by_path.len() == 7 && visuals.len() == 7,
            "selected summon catalogue requires seven skills and seven visuals"
        );
        Ok(Self { by_path, visuals })
    }

    pub fn len(&self) -> usize {
        self.by_path.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_path.is_empty()
    }

    pub fn get(&self, source_path: &str) -> Option<&SourceSummonSkill> {
        self.by_path.get(&normalize_skill_path(source_path))
    }

    pub fn visual(&self, index: u16) -> Option<&SourceSummonVisual> {
        self.visuals.get(&index)
    }

    pub fn resolve_intent(
        &self,
        owner_name: &str,
        owner_level: u8,
        map_id: &str,
        owner_x: u16,
        owner_y: u16,
        direction: u8,
        source_path: &str,
        requested_level: i32,
    ) -> Result<SourceSummonIntent> {
        let skill = self
            .get(source_path)
            .with_context(|| format!("Summon references unknown selected skill '{source_path}'"))?;

        // `KsSkill::LoadFile` switches to a numeric section only inside
        // 0..=m_MaxLevel. Outside that range all level fields retain calloc
        // zero values while the wrapper still sends a summon-new packet.
        let stats = if (0..=skill.max_level).contains(&requested_level) {
            skill
                .levels
                .get(usize::try_from(requested_level).unwrap_or(usize::MAX))
                .cloned()
                .context("Summon source level table is incomplete")?
        } else {
            SourceSummonLevel {
                level: requested_level,
                ..SourceSummonLevel::default()
            }
        };
        let visual =
            self.visual(stats.summon_index)
                .cloned()
                .unwrap_or_else(|| SourceSummonVisual {
                    index: stats.summon_index,
                    chr_file: xlqy3_shared::tr!("/char/召唤/{:03}.chr", stats.summon_index),
                    speed: 2,
                    ..SourceSummonVisual::default()
                });
        let element = source_element(stats.element)?;
        let template = NpcTemplate {
            template_id: format!(
                "summon-template/{}/{}",
                skill.normalized_skill_path.trim_start_matches('\\'),
                requested_level
            ),
            npc_list_backed: false,
            entity_kind: EntityKind::Summon,
            chr_file: visual.chr_file.clone(),
            death_script: String::new(),
            interaction: EntityInteraction::Unspecified,
            source_action: 0,
            source_type: 0,
            source_class: 0,
            source_wu_xing: u8::try_from(stats.element).unwrap_or(0),
            fixed_position: false,
            name: visual.display_name,
            // SpcNewSummon deliberately publishes the player level, not the
            // level that selected this skill stat row.
            level: owner_level,
            life_max: stats.life,
            accuracy: stats.accuracy,
            dodge: stats.dodge,
            phys_atk: stats.physical_attack,
            phys_def: stats.physical_defense,
            magic_atk: stats.magic_attack,
            magic_def: stats.magic_defense,
            fire_atk: stats.fire_attack,
            fire_def: stats.fire_defense,
            lightning_atk: stats.lightning_attack,
            lightning_def: stats.lightning_defense,
            ice_atk: stats.ice_attack,
            ice_def: stats.ice_defense,
            poison_atk: stats.poison_attack,
            poison_def: stats.poison_defense,
            element,
            speed: visual.speed,
            flying: visual.flying,
            // Owned summon action cadence is completed by SUMMON-003; these
            // source character fields are retained now without inventing a
            // map-monster reward or respawn contract.
            attack_interval_secs: 1,
            magic_count: visual.magic_count,
            magic_level: visual.magic_level,
            magic_interval_secs: visual.magic_interval,
            magic_files: visual.magic_files,
            behavior: visual.behavior,
            source_respawn_secs: 0,
            respawn_secs: 0,
            min_drop_count: 0,
            max_drop_count: 0,
            immune_slow: false,
            immune_fixup: false,
            immune_faint: false,
            exp_reward: 0,
            drop_table: String::new(),
        };
        Ok(SourceSummonIntent {
            owner_name: owner_name.to_string(),
            map_id: map_id.to_string(),
            x: owner_x.saturating_sub(32),
            y: owner_y.saturating_sub(16),
            direction,
            template,
        })
    }
}

fn normalize_skill_path(value: &str) -> String {
    let mut normalized = value.replace('/', "\\");
    if !normalized.starts_with('\\') {
        normalized.insert(0, '\\');
    }
    normalized.to_lowercase()
}

fn source_element(value: i32) -> Result<WuXing> {
    Ok(match value {
        0 => WuXing::None,
        1 => WuXing::Metal,
        2 => WuXing::Wood,
        3 => WuXing::Water,
        4 => WuXing::Fire,
        5 => WuXing::Earth,
        other => anyhow::bail!("Summon source element {other} is outside 0..=5"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn production_data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn selected_catalogue_matches_every_skill_to_its_character_identity() {
        let catalogue =
            SourceSummonCatalogue::load(&production_data_dir()).expect("source summons");
        assert_eq!(catalogue.len(), 7);
        let upper = catalogue.visual(11).expect("selected index 11");
        assert!(upper.source_valid_character_ini);
        assert!(!upper.no_draw);
        assert_eq!(upper.display_name, "上灵启娴");
        assert_eq!(
            catalogue
                .get("\\Skill\\物品\\上灵启娴.txt")
                .expect("upper spirit")
                .source_sha256,
            "19688de1cbf374dcb8dd3f81bdf9db8609ecbbb916758e9718ad75d8968fcf71"
        );
    }

    #[test]
    fn item_summon_uses_skill_level_stats_but_owner_display_level() {
        let catalogue =
            SourceSummonCatalogue::load(&production_data_dir()).expect("source summons");
        let intent = catalogue
            .resolve_intent(
                "源玩家",
                82,
                "杭州城",
                7_000,
                8_000,
                6,
                "/Skill/物品/冬灵霜华.txt",
                10,
            )
            .expect("resolved summon");
        assert_eq!((intent.x, intent.y, intent.direction), (6_968, 7_984, 6));
        assert_eq!(intent.template.level, 82);
        assert_eq!(intent.template.life_max, 4_509);
        assert_eq!(intent.template.accuracy, 254);
        assert_eq!(intent.template.phys_atk, 52);
        assert_eq!(intent.template.phys_def, 22_860);
        assert_eq!(intent.template.magic_def, 720);
        assert_eq!(intent.template.chr_file, "/char/召唤/007.chr");
        assert_eq!(intent.template.name, "冬灵霜华");
        assert_eq!(intent.template.speed, 5);
    }

    #[test]
    fn known_out_of_range_level_preserves_calloc_zero_skill_fields() {
        let catalogue =
            SourceSummonCatalogue::load(&production_data_dir()).expect("source summons");
        let intent = catalogue
            .resolve_intent(
                "源玩家",
                1,
                "杭州城",
                100,
                100,
                0,
                "\\Skill\\物品\\冬灵霜华.txt",
                11,
            )
            .expect("known skill still emits a zero summon");
        assert_eq!(intent.template.life_max, 0);
        assert_eq!(intent.template.chr_file, "/char/召唤/000.chr");
        assert_eq!(intent.template.speed, 2);
    }

    #[test]
    fn learned_summon_skills_copy_the_selected_level_into_the_owner_slot() {
        let skills = crate::skills::SkillCatalogue::load(&production_data_dir());
        let expected = [
            ("道家/咒术/006", 1, "火魔", 4),
            ("道家/咒术/003", 2, "水魔", 4),
            ("道家/咒术/001", 3, "土魔", 4),
            ("道家/咒术/015", 4, "风魔", 5),
            ("道家/咒术/008", 5, "雷神", 4),
        ];
        for (skill_id, summon_index, display_name, speed) in expected {
            let skill = skills.get_by_id(skill_id).expect("selected summon skill");
            let level = skill.levels.first().expect("level one");
            let intent = resolve_player_skill_intent(
                "源玩家",
                82,
                "杭州城",
                7_000,
                8_000,
                6,
                skill,
                level,
                1,
            )
            .expect("player summon intent");
            assert_eq!((intent.x, intent.y, intent.direction), (7_064, 8_032, 6));
            assert_eq!(intent.template.level, 82);
            assert_eq!(intent.template.name, display_name);
            assert_eq!(intent.template.speed, speed);
            assert_eq!(
                intent.template.chr_file,
                format!("/char/召唤/{summon_index:03}.chr")
            );
            assert_eq!(intent.template.life_max, level.stat_bonus.bonus_life);
            assert_eq!(
                player_skill_chr(skill, level).as_deref(),
                Some(intent.template.chr_file.as_str())
            );
            assert_eq!(intent.template.accuracy, level.stat_bonus.bonus_accuracy);
            assert_eq!(intent.template.dodge, level.stat_bonus.bonus_dodge);
            assert_eq!(
                intent.template.phys_atk,
                level.attack.as_ref().map_or(0, |attack| attack.phys)
            );
            assert_eq!(
                intent.template.phys_def,
                level.defend.as_ref().map_or(0, |defend| defend.phys)
            );
        }
    }
}
