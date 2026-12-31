//! Compilers for source drop tables (`source_drops.json`) and death scripts (`source_death_scripts.json`).

use crate::common::{InputLoader, StringPool};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct DropRowJson {
    item_name: String,
    denominator: u32,
    #[serde(default)]
    source_line: u32,
}

#[derive(Debug, Deserialize)]
struct TaskDropRowJson {
    #[serde(default)]
    source_key: String,
    task_name: String,
    item_name: String,
    denominator: u32,
    #[serde(default)]
    source_line: u32,
}

#[derive(Debug, Deserialize)]
struct DropSectionJson<T> {
    name: String,
    #[serde(default)]
    source_line: u32,
    rows: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct TaskCompletionJson {
    task_name: String,
    completion: i32,
    #[serde(default)]
    source_line: u32,
}

#[derive(Debug, Deserialize)]
struct SourceDropsJson {
    schema_version: u8,
    drop_sections: Vec<DropSectionJson<DropRowJson>>,
    task_sections: Vec<DropSectionJson<TaskDropRowJson>>,
    task_completion: Vec<TaskCompletionJson>,
}

pub fn compile_loot<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
) -> Result<flatbuffers::WIPOffset<fb::SourceDropCatalogueTable<'a>>> {
    let src: SourceDropsJson = loader.read_json("monsters/source_drops.json")?;
    ensure!(src.schema_version == 1, "unsupported source_drops schema_version");

    let drop_offs: Vec<_> = src
        .drop_sections
        .iter()
        .map(|sec| {
            let name_idx = pool.intern(&sec.name);
            let rows_vec: Vec<_> = sec
                .rows
                .iter()
                .map(|r| {
                    fb::SourceDropRowRecord::new(
                        pool.intern(&r.item_name),
                        r.denominator,
                        r.source_line,
                    )
                })
                .collect();
            let rows = Some(b.create_vector(&rows_vec));
            fb::SourceDropSectionTable::create(
                b,
                &fb::SourceDropSectionTableArgs {
                    name_idx,
                    source_line: sec.source_line,
                    rows,
                },
            )
        })
        .collect();

    let task_offs: Vec<_> = src
        .task_sections
        .iter()
        .map(|sec| {
            let name_idx = pool.intern(&sec.name);
            let rows_vec: Vec<_> = sec
                .rows
                .iter()
                .map(|r| {
                    fb::SourceTaskDropRowRecord::new(
                        pool.intern(&r.source_key),
                        pool.intern(&r.task_name),
                        pool.intern(&r.item_name),
                        r.denominator,
                        r.source_line,
                    )
                })
                .collect();
            let rows = Some(b.create_vector(&rows_vec));
            fb::SourceTaskDropSectionTable::create(
                b,
                &fb::SourceTaskDropSectionTableArgs {
                    name_idx,
                    source_line: sec.source_line,
                    rows,
                },
            )
        })
        .collect();

    let comp_records: Vec<_> = src
        .task_completion
        .iter()
        .map(|c| {
            fb::SourceTaskCompletionRecord::new(
                pool.intern(&c.task_name),
                c.completion,
                c.source_line,
            )
        })
        .collect();

    let drop_sections = Some(b.create_vector(&drop_offs));
    let task_sections = Some(b.create_vector(&task_offs));
    let task_completion = Some(b.create_vector(&comp_records));
    Ok(fb::SourceDropCatalogueTable::create(
        b,
        &fb::SourceDropCatalogueTableArgs {
            schema_version: src.schema_version,
            drop_sections,
            task_sections,
            task_completion,
        },
    ))
}

