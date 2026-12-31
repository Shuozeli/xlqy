//! Compiler for `monsters/quest_target_spawns.json`.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestTargetSpawnsJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    respawn_secs: u32,
    groups: Vec<QuestTargetGroupJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestTargetGroupJson {
    quest: String,
    name: String,
    map: String,
    source_script: String,
    source_anchor: [u16; 2],
    positions: Vec<[u16; 2]>,
}

pub fn compile_quest_target_spawns<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::QuestTargetSpawnsTable<'a>>> {
    let decl: QuestTargetSpawnsJson = loader.read_json("monsters/quest_target_spawns.json")?;
    ensure!(
        decl.format == "xlqy-quest-target-spawns" && decl.schema_version == 1,
        "unsupported quest_target_spawns format/version"
    );
    if decl.groups.is_empty() {
        bail!("quest_target_spawns groups must not be empty");
    }
    let group_offs: Vec<_> = decl
        .groups
        .iter()
        .map(|g| {
            let quest = Some(b.create_string(&g.quest));
            let name = Some(b.create_string(&g.name));
            let map = Some(b.create_string(&g.map));
            let source_script = Some(b.create_string(&g.source_script));
            let anchor = fb::PointU16::new(g.source_anchor[0], g.source_anchor[1]);
            let pos: Vec<_> = g
                .positions
                .iter()
                .map(|p| fb::PointU16::new(p[0], p[1]))
                .collect();
            let positions = Some(b.create_vector(&pos));
            fb::QuestTargetGroupTable::create(
                b,
                &fb::QuestTargetGroupTableArgs {
                    quest,
                    name,
                    map,
                    source_script,
                    source_anchor: Some(&anchor),
                    positions,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&decl.format));
    let groups = Some(b.create_vector(&group_offs));
    Ok(fb::QuestTargetSpawnsTable::create(
        b,
        &fb::QuestTargetSpawnsTableArgs {
            format,
            schema_version: decl.schema_version,
            respawn_secs: decl.respawn_secs,
            groups,
        },
    ))
}
