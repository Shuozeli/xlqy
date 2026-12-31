//! Compilers for map teleport portals, obstacle catalogue, and client trap catalogue.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PortalMapRuleJson {
    name: String,
    pk_mode: u8,
    #[serde(default)]
    source: String,
}

#[derive(Debug, Deserialize)]
struct PortalDestJson {
    map: String,
    x: u16,
    y: u16,
    direction: u8,
}

#[derive(Debug, Default, Deserialize)]
struct PortalTaskReqJson {
    name: String,
    #[serde(default)]
    any_of: Vec<i32>,
}

#[derive(Debug, Default, Deserialize)]
struct PortalReqsJson {
    #[serde(default)]
    gold: u64,
    #[serde(default)]
    nearby_npc: String,
    #[serde(default)]
    min_ascension_class: u8,
    #[serde(default)]
    task_logs: Vec<PortalTaskReqJson>,
    #[serde(default)]
    failure_message: String,
}

#[derive(Debug, Deserialize)]
struct PortalEntryJson {
    id: String,
    kind: String,
    map: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    quad: Vec<[i32; 2]>,
    action_kind: String,
    #[serde(default)]
    script: String,
    destination: Option<PortalDestJson>,
    #[serde(default)]
    requirements: PortalReqsJson,
}

#[derive(Debug, Deserialize)]
struct PortalFileJson {
    version: u32,
    maps: Vec<PortalMapRuleJson>,
    regions: Vec<PortalEntryJson>,
    npc_portals: Vec<PortalEntryJson>,
}

fn build_portal<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    p: &PortalEntryJson,
) -> Result<flatbuffers::WIPOffset<fb::PortalEntryTable<'a>>> {
    let kind = match p.kind.as_str() {
        "region" => fb::PortalKindStorage::Region,
        "npc" => fb::PortalKindStorage::Npc,
        other => bail!("unknown portal kind '{other}'"),
    };
    let id = Some(b.create_string(&p.id));
    let map = Some(b.create_string(&p.map));
    let provider = Some(b.create_string(&p.provider));
    let pts: Vec<_> = p.quad.iter().map(|q| fb::PointI32::new(q[0], q[1])).collect();
    let quad = Some(b.create_vector(&pts));
    let action_kind = Some(b.create_string(&p.action_kind));
    let script = Some(b.create_string(&p.script));
    let destination = p.destination.as_ref().map(|d| {
        let dmap = Some(b.create_string(&d.map));
        fb::PortalDestinationTable::create(
            b,
            &fb::PortalDestinationTableArgs {
                map: dmap,
                x: d.x,
                y: d.y,
                direction: d.direction,
            },
        )
    });
    let req_nearby_npc = Some(b.create_string(&p.requirements.nearby_npc));
    let req_failure_message = Some(b.create_string(&p.requirements.failure_message));
    let task_offs: Vec<_> = p
        .requirements
        .task_logs
        .iter()
        .map(|tl| {
            let name = Some(b.create_string(&tl.name));
            let any_of = Some(b.create_vector(&tl.any_of));
            fb::PortalTaskRequirementTable::create(
                b,
                &fb::PortalTaskRequirementTableArgs { name, any_of },
            )
        })
        .collect();
    let req_task_logs = Some(b.create_vector(&task_offs));
    Ok(fb::PortalEntryTable::create(
        b,
        &fb::PortalEntryTableArgs {
            id,
            kind,
            map,
            provider,
            quad,
            action_kind,
            script,
            destination,
            req_gold: p.requirements.gold,
            req_nearby_npc,
            req_min_ascension_class: p.requirements.min_ascension_class,
            req_task_logs,
            req_failure_message,
        },
    ))
}

pub fn compile_teleport<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::PortalCatalogueTable<'a>>> {
    let src: PortalFileJson = loader.read_json("maps/interactions/catalogue.json")?;
    ensure!(src.version == 1, "unsupported portal catalogue version");

    let map_offs: Vec<_> = src
        .maps
        .iter()
        .map(|m| {
            let name = Some(b.create_string(&m.name));
            let source = Some(b.create_string(&m.source));
            fb::PortalMapRuleTable::create(
                b,
                &fb::PortalMapRuleTableArgs {
                    name,
                    pk_mode: m.pk_mode,
                    source,
                },
            )
        })
        .collect();
    let mut reg_offs = Vec::with_capacity(src.regions.len());
    for r in &src.regions {
        reg_offs.push(build_portal(b, r)?);
    }
    let mut npc_offs = Vec::with_capacity(src.npc_portals.len());
    for p in &src.npc_portals {
        npc_offs.push(build_portal(b, p)?);
    }
    let maps = Some(b.create_vector(&map_offs));
    let regions = Some(b.create_vector(&reg_offs));
    let npc_portals = Some(b.create_vector(&npc_offs));
    Ok(fb::PortalCatalogueTable::create(
        b,
        &fb::PortalCatalogueTableArgs {
            version: src.version,
            maps,
            regions,
            npc_portals,
        },
    ))
}

