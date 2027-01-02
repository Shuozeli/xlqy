//! Compilers for gathering, peeling, herb additions, and flower catalogues.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct GatheringSummaryJson {
    category_count: u32,
    table_count: u32,
    resource_template_count: u32,
    resource_spawn_count: u32,
    entry_count: u32,
}

#[derive(Debug, Deserialize)]
struct PeelingSummaryJson {
    table_count: u32,
    entry_count: u32,
}

#[derive(Debug, Deserialize)]
struct ShaOnlyJson {
    sha256: String,
}

#[derive(Debug, Deserialize)]
struct ResourceEntryJson {
    name: String,
    value: u16,
    is_level: bool,
    source_line: u32,
}

#[derive(Debug, Deserialize)]
struct ResourceTableJson {
    name: String,
    entries: Vec<ResourceEntryJson>,
    required_level: u8,
}

#[derive(Debug, Deserialize)]
struct ResourceCategoryJson {
    id: String,
    interaction: String,
    source_action: u8,
    entity_state: String,
    skill_id: String,
    skill_display_name: String,
    server_command: String,
    ready_seconds: u8,
    source: ShaOnlyJson,
    tables: Vec<ResourceTableJson>,
}

#[derive(Debug, Deserialize)]
struct GatheringFileJson {
    schema_version: u8,
    summary: GatheringSummaryJson,
    categories: Vec<ResourceCategoryJson>,
}

#[derive(Debug, Deserialize)]
struct PeelingFileJson {
    schema_version: u8,
    summary: PeelingSummaryJson,
    category: ResourceCategoryJson,
}

fn build_category<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    cat: &ResourceCategoryJson,
) -> flatbuffers::WIPOffset<fb::ResourceCategoryTable<'a>> {
    let tab_offs: Vec<_> = cat
        .tables
        .iter()
        .map(|t| {
            let ent_offs: Vec<_> = t
                .entries
                .iter()
                .map(|e| {
                    let name = Some(b.create_string(&e.name));
                    fb::ResourceEntryTable::create(
                        b,
                        &fb::ResourceEntryTableArgs {
                            name,
                            value: e.value,
                            is_level: e.is_level,
                            source_line: e.source_line,
                        },
                    )
                })
                .collect();
            let name = Some(b.create_string(&t.name));
            let entries = Some(b.create_vector(&ent_offs));
            fb::ResourceTableEntry::create(
                b,
                &fb::ResourceTableEntryArgs {
                    name,
                    entries,
                    required_level: t.required_level,
                },
            )
        })
        .collect();
    let id = Some(b.create_string(&cat.id));
    let interaction = Some(b.create_string(&cat.interaction));
    let entity_state = Some(b.create_string(&cat.entity_state));
    let skill_id = Some(b.create_string(&cat.skill_id));
    let skill_display_name = Some(b.create_string(&cat.skill_display_name));
    let server_command = Some(b.create_string(&cat.server_command));
    let source_sha256 = Some(b.create_string(&cat.source.sha256));
    let tables = Some(b.create_vector(&tab_offs));
    fb::ResourceCategoryTable::create(
        b,
        &fb::ResourceCategoryTableArgs {
            id,
            interaction,
            source_action: cat.source_action,
            entity_state,
            skill_id,
            skill_display_name,
            server_command,
            ready_seconds: cat.ready_seconds,
            source_sha256,
            tables,
        },
    )
}

#[derive(Debug, Deserialize)]
struct V3GatheringTableJson {
    category_id: String,
    name: String,
    required_level: u8,
    entries: Vec<ResourceEntryJson>,
}

#[derive(Debug, Deserialize)]
struct V3GatheringTablesFileJson {
    format: String,
    schema_version: u32,
    #[serde(default)]
    _provenance: Option<String>,
    tables: Vec<V3GatheringTableJson>,
}

pub fn compile_gathering<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::GatheringCatalogueTable<'a>>> {
    let g: GatheringFileJson = loader.read_json("gathering/catalogue.json")?;
    let p: PeelingFileJson = loader.read_json("gathering/peeling.json")?;
    let v3: V3GatheringTablesFileJson = loader.read_json("gathering/v3_tables.json")?;
    ensure!(g.schema_version == 1 && p.schema_version == 1, "unsupported gathering schema");
    ensure!(
        v3.format == "xlqy-v3-gathering-tables" && v3.schema_version == 1,
        "unsupported v3_tables format/version"
    );

    let cat_offs: Vec<_> = g.categories.iter().map(|c| build_category(b, c)).collect();
    let categories = Some(b.create_vector(&cat_offs));
    let peeling_category = Some(build_category(b, &p.category));
    let v3_offs: Vec<_> = v3
        .tables
        .iter()
        .map(|t| {
            let ent_offs: Vec<_> = t
                .entries
                .iter()
                .map(|e| {
                    let name = Some(b.create_string(&e.name));
                    fb::ResourceEntryTable::create(
                        b,
                        &fb::ResourceEntryTableArgs {
                            name,
                            value: e.value,
                            is_level: e.is_level,
                            source_line: e.source_line,
                        },
                    )
                })
                .collect();
            let name = Some(b.create_string(&t.name));
            let entries = Some(b.create_vector(&ent_offs));
            let table = Some(fb::ResourceTableEntry::create(
                b,
                &fb::ResourceTableEntryArgs {
                    name,
                    entries,
                    required_level: t.required_level,
                },
            ));
            let category_id = Some(b.create_string(&t.category_id));
            fb::V3GatheringTableDecl::create(
                b,
                &fb::V3GatheringTableDeclArgs {
                    category_id,
                    table,
                },
            )
        })
        .collect();
    let v3_tables = Some(b.create_vector(&v3_offs));
    Ok(fb::GatheringCatalogueTable::create(
        b,
        &fb::GatheringCatalogueTableArgs {
            schema_version: g.schema_version,
            summary_category_count: g.summary.category_count,
            summary_table_count: g.summary.table_count,
            summary_resource_template_count: g.summary.resource_template_count,
            summary_resource_spawn_count: g.summary.resource_spawn_count,
            summary_entry_count: g.summary.entry_count,
            categories,
            peeling_schema_version: p.schema_version,
            peeling_table_count: p.summary.table_count,
            peeling_entry_count: p.summary.entry_count,
            peeling_category,
            v3_tables,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HerbAdditionsJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    additions: Vec<HerbAdditionItemJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HerbAdditionItemJson {
    table: String,
    item: String,
    value: u16,
}

pub fn compile_herb_additions<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::HerbAdditionsTable<'a>>> {
    let src: HerbAdditionsJson = loader.read_json("gathering/herb_additions.json")?;
    ensure!(
        src.format == "xlqy-gathering-additions" && src.schema_version == 1,
        "unsupported herb_additions format/version"
    );
    let offs: Vec<_> = src
        .additions
        .iter()
        .map(|a| {
            let table_name = Some(b.create_string(&a.table));
            let item = Some(b.create_string(&a.item));
            fb::HerbAdditionEntryTable::create(
                b,
                &fb::HerbAdditionEntryTableArgs {
                    table_name,
                    item,
                    value: a.value,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let additions = Some(b.create_vector(&offs));
    Ok(fb::HerbAdditionsTable::create(
        b,
        &fb::HerbAdditionsTableArgs {
            format,
            schema_version: src.schema_version,
            additions,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct FlowerContractJson {
    path: String,
    sha256: String,
    decoded_as: String,
    count_key: String,
    name_section: String,
    index_base: u8,
}

#[derive(Debug, Deserialize)]
struct FlowerRecordJson {
    source_index: u32,
    name: String,
}

#[derive(Debug, Deserialize)]
struct FlowersFileJson {
    schema_version: u32,
    source_contract: FlowerContractJson,
    declared_count: u32,
    flowers: Vec<FlowerRecordJson>,
}

pub fn compile_flowers<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::FlowerCatalogueTable<'a>>> {
    let src: FlowersFileJson = loader.read_json("social/flowers.json")?;
    ensure!(src.schema_version == 1, "unsupported flowers schema");
    let offs: Vec<_> = src
        .flowers
        .iter()
        .map(|f| {
            let name = Some(b.create_string(&f.name));
            fb::FlowerRecordTable::create(
                b,
                &fb::FlowerRecordTableArgs {
                    source_index: f.source_index,
                    name,
                },
            )
        })
        .collect();
    let c = &src.source_contract;
    let source_path = Some(b.create_string(&c.path));
    let source_sha256 = Some(b.create_string(&c.sha256));
    let decoded_as = Some(b.create_string(&c.decoded_as));
    let count_key = Some(b.create_string(&c.count_key));
    let name_section = Some(b.create_string(&c.name_section));
    let flowers = Some(b.create_vector(&offs));
    Ok(fb::FlowerCatalogueTable::create(
        b,
        &fb::FlowerCatalogueTableArgs {
            schema_version: src.schema_version,
            source_path,
            source_sha256,
            decoded_as,
            count_key,
            name_section,
            index_base: c.index_base,
            declared_count: src.declared_count,
            flowers,
        },
    ))
}
