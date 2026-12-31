//! Compiler for `summons/catalogue.json`.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct SummonLevelJson {
    level: i32,
    accuracy: i32,
    dodge: i32,
    life: i32,
    physical_attack: i32,
    physical_defense: i32,
    magic_attack: i32,
    magic_defense: i32,
    fire_attack: i32,
    fire_defense: i32,
    lightning_attack: i32,
    lightning_defense: i32,
    ice_attack: i32,
    ice_defense: i32,
    poison_attack: i32,
    poison_defense: i32,
    range: i32,
    speed: i32,
    element: i32,
    summon_index: u16,
}

#[derive(Debug, Deserialize)]
struct SummonSkillJson {
    skill_path: String,
    normalized_skill_path: String,
    source_path: String,
    source_sha256: String,
    name: String,
    function: i32,
    max_level: i32,
    levels: Vec<SummonLevelJson>,
}

#[derive(Debug, Deserialize)]
struct SummonVisualJson {
    index: u16,
    chr_file: String,
    source_path: String,
    source_sha256: String,
    source_valid_character_ini: bool,
    no_draw: bool,
    display_name: String,
    directions: u8,
    behavior: u8,
    speed: u8,
    flying: bool,
    magic_count: u8,
    magic_level: u8,
    magic_interval: u32,
    magic_files: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SummonsFileJson {
    schema_version: u8,
    skills: Vec<SummonSkillJson>,
    visuals: Vec<SummonVisualJson>,
}

pub fn compile_summons<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::SummonCatalogueTable<'a>>> {
    let src: SummonsFileJson = loader.read_json("summons/catalogue.json")?;
    ensure!(src.schema_version == 1, "unsupported summons schema_version");

    let skill_offs: Vec<_> = src
        .skills
        .iter()
        .map(|sk| {
            let skill_path = Some(b.create_string(&sk.skill_path));
            let normalized_skill_path = Some(b.create_string(&sk.normalized_skill_path));
            let source_path = Some(b.create_string(&sk.source_path));
            let source_sha256 = Some(b.create_string(&sk.source_sha256));
            let name = Some(b.create_string(&sk.name));
            let lvls: Vec<_> = sk
                .levels
                .iter()
                .map(|l| {
                    fb::SummonLevelRecord::new(
                        l.level,
                        l.accuracy,
                        l.dodge,
                        l.life,
                        l.physical_attack,
                        l.physical_defense,
                        l.magic_attack,
                        l.magic_defense,
                        l.fire_attack,
                        l.fire_defense,
                        l.lightning_attack,
                        l.lightning_defense,
                        l.ice_attack,
                        l.ice_defense,
                        l.poison_attack,
                        l.poison_defense,
                        l.range,
                        l.speed,
                        l.element,
                        l.summon_index,
                    )
                })
                .collect();
            let levels = Some(b.create_vector(&lvls));
            fb::SummonSkillTable::create(
                b,
                &fb::SummonSkillTableArgs {
                    skill_path,
                    normalized_skill_path,
                    source_path,
                    source_sha256,
                    name,
                    function_code: sk.function,
                    max_level: sk.max_level,
                    levels,
                },
            )
        })
        .collect();

    let vis_offs: Vec<_> = src
        .visuals
        .iter()
        .map(|v| {
            let chr_file = Some(b.create_string(&v.chr_file));
            let source_path = Some(b.create_string(&v.source_path));
            let source_sha256 = Some(b.create_string(&v.source_sha256));
            let display_name = Some(b.create_string(&v.display_name));
            let magic_files = Some(str_vec(b, &v.magic_files));
            fb::SummonVisualTable::create(
                b,
                &fb::SummonVisualTableArgs {
                    index: v.index,
                    chr_file,
                    source_path,
                    source_sha256,
                    source_valid_character_ini: v.source_valid_character_ini,
                    no_draw: v.no_draw,
                    display_name,
                    directions: v.directions,
                    behavior: v.behavior,
                    speed: v.speed,
                    flying: v.flying,
                    magic_count: v.magic_count,
                    magic_level: v.magic_level,
                    magic_interval: v.magic_interval,
                    magic_files,
                },
            )
        })
        .collect();

    let skills = Some(b.create_vector(&skill_offs));
    let visuals = Some(b.create_vector(&vis_offs));
    Ok(fb::SummonCatalogueTable::create(
        b,
        &fb::SummonCatalogueTableArgs {
            schema_version: src.schema_version,
            skills,
            visuals,
        },
    ))
}
