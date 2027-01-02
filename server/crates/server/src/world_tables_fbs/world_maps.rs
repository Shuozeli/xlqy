//! FlatBuffers decoders for gathering/peeling, herb additions, flowers, and teleport portals.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::{opt_str, verify};
use crate::flowers::{
    SourceContract as FlowerContract, SourceFlowerFile, SourceFlowerRecord,
};
use crate::gathering::herb_additions::{AdditionDecl, Declaration as HerbAdditionsDecl};
use crate::gathering::{
    PeelingSourceFile, PeelingSourceSummary, ResourceEntry, ResourceTable, SourceCategory,
    SourceContract as GatheringContract, SourceFile as GatheringSourceFile, SourceSummary,
};
use crate::teleport::{
    SourceDestination, SourceMapRule, SourcePoint, SourcePortal, SourcePortalFile,
    SourcePortalKind, SourcePortalRequirements, SourceTaskRequirement,
};

fn decode_category(c: fb::ResourceCategoryTable<'_>) -> SourceCategory {
    let tables = c
        .tables()
        .map(|tv| {
            tv.iter()
                .map(|t| ResourceTable {
                    name: opt_str(t.name()),
                    entries: t
                        .entries()
                        .map(|ev| {
                            ev.iter()
                                .map(|e| ResourceEntry {
                                    name: opt_str(e.name()),
                                    value: e.value(),
                                    is_level: e.is_level(),
                                    source_line: e.source_line() as usize,
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    required_level: t.required_level(),
                })
                .collect()
        })
        .unwrap_or_default();
    SourceCategory {
        id: opt_str(c.id()),
        interaction: opt_str(c.interaction()),
        source_action: c.source_action(),
        entity_state: opt_str(c.entity_state()),
        skill_id: opt_str(c.skill_id()),
        skill_display_name: opt_str(c.skill_display_name()),
        server_command: opt_str(c.server_command()),
        ready_seconds: c.ready_seconds(),
        source: GatheringContract {
            sha256: opt_str(c.source_sha256()),
        },
        tables,
    }
}

pub(crate) fn decode_gathering(
    bytes: &[u8],
) -> Result<(
    GatheringSourceFile,
    PeelingSourceFile,
    Vec<(String, ResourceTable)>,
)> {
    let root = verify(bytes)?;
    let t = root
        .gathering()
        .ok_or_else(|| anyhow!("missing gathering"))?;
    let categories = t
        .categories()
        .map(|cv| cv.iter().map(decode_category).collect())
        .unwrap_or_default();
    let peeling_cat = t
        .peeling_category()
        .ok_or_else(|| anyhow!("missing gathering.peeling_category"))?;
    let v3_tables = t
        .v3_tables()
        .map(|vt| {
            vt.iter()
                .filter_map(|decl| {
                    let tbl = decl.table()?;
                    Some((
                        opt_str(decl.category_id()),
                        ResourceTable {
                            name: opt_str(tbl.name()),
                            entries: tbl
                                .entries()
                                .map(|ev| {
                                    ev.iter()
                                        .map(|e| ResourceEntry {
                                            name: opt_str(e.name()),
                                            value: e.value(),
                                            is_level: e.is_level(),
                                            source_line: e.source_line() as usize,
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                            required_level: tbl.required_level(),
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((
        GatheringSourceFile {
            schema_version: t.schema_version(),
            summary: SourceSummary {
                category_count: t.summary_category_count() as usize,
                table_count: t.summary_table_count() as usize,
                resource_template_count: t.summary_resource_template_count() as usize,
                resource_spawn_count: t.summary_resource_spawn_count() as usize,
                entry_count: t.summary_entry_count() as usize,
            },
            categories,
        },
        PeelingSourceFile {
            schema_version: t.peeling_schema_version(),
            summary: PeelingSourceSummary {
                table_count: t.peeling_table_count() as usize,
                entry_count: t.peeling_entry_count() as usize,
            },
            category: decode_category(peeling_cat),
        },
        v3_tables,
    ))
}

pub(crate) fn decode_herb_additions(bytes: &[u8]) -> Result<HerbAdditionsDecl> {
    let root = verify(bytes)?;
    let t = root
        .herb_additions()
        .ok_or_else(|| anyhow!("missing herb_additions"))?;
    let additions = t
        .additions()
        .map(|v| {
            v.iter()
                .map(|a| AdditionDecl {
                    table: opt_str(a.table_name()),
                    item: opt_str(a.item()),
                    value: a.value(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(HerbAdditionsDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        additions,
    })
}

pub(crate) fn decode_flowers(bytes: &[u8]) -> Result<SourceFlowerFile> {
    let root = verify(bytes)?;
    let t = root.flowers().ok_or_else(|| anyhow!("missing flowers"))?;
    let flowers = t
        .flowers()
        .map(|v| {
            v.iter()
                .map(|f| SourceFlowerRecord {
                    source_index: f.source_index() as usize,
                    name: opt_str(f.name()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(SourceFlowerFile {
        schema_version: t.schema_version(),
        source_contract: FlowerContract {
            path: opt_str(t.source_path()),
            sha256: opt_str(t.source_sha256()),
            decoded_as: opt_str(t.decoded_as()),
            count_key: opt_str(t.count_key()),
            name_section: opt_str(t.name_section()),
            index_base: t.index_base(),
        },
        declared_count: t.declared_count() as usize,
        flowers,
    })
}

fn decode_portal_entry(p: fb::PortalEntryTable<'_>) -> Result<SourcePortal> {
    let kind = match p.kind() {
        fb::PortalKindStorage::Region => SourcePortalKind::Region,
        fb::PortalKindStorage::Npc => SourcePortalKind::Npc,
        other => bail!("unknown PortalKindStorage {:?}", other),
    };
    let quad = p
        .quad()
        .map(|qv| qv.iter().map(|pt| SourcePoint(pt.x(), pt.y())).collect())
        .unwrap_or_default();
    let destination = p.destination().map(|d| SourceDestination {
        map: opt_str(d.map()),
        x: d.x(),
        y: d.y(),
        direction: d.direction(),
    });
    let task_logs = p
        .req_task_logs()
        .map(|tv| {
            tv.iter()
                .map(|tr| SourceTaskRequirement {
                    name: opt_str(tr.name()),
                    any_of: tr.any_of().map(|v| v.iter().collect()).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(SourcePortal {
        id: opt_str(p.id()),
        kind,
        map: opt_str(p.map()),
        provider: opt_str(p.provider()),
        quad,
        action_kind: opt_str(p.action_kind()),
        script: opt_str(p.script()),
        destination,
        requirements: SourcePortalRequirements {
            gold: p.req_gold(),
            nearby_npc: opt_str(p.req_nearby_npc()),
            min_ascension_class: p.req_min_ascension_class(),
            task_logs,
            failure_message: opt_str(p.req_failure_message()),
        },
    })
}

pub(crate) fn decode_teleport(bytes: &[u8]) -> Result<SourcePortalFile> {
    let root = verify(bytes)?;
    let t = root.teleport().ok_or_else(|| anyhow!("missing teleport"))?;
    let maps = t
        .maps()
        .map(|v| {
            v.iter()
                .map(|m| SourceMapRule {
                    name: opt_str(m.name()),
                    pk_mode: m.pk_mode(),
                    source: opt_str(m.source()),
                })
                .collect()
        })
        .unwrap_or_default();
    let mut regions = Vec::new();
    if let Some(rv) = t.regions() {
        for r in rv.iter() {
            regions.push(decode_portal_entry(r)?);
        }
    }
    let mut npc_portals = Vec::new();
    if let Some(nv) = t.npc_portals() {
        for n in nv.iter() {
            npc_portals.push(decode_portal_entry(n)?);
        }
    }
    Ok(SourcePortalFile {
        version: t.version(),
        maps,
        regions,
        npc_portals,
    })
}
