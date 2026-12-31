//! Compilers for equipment lines, inlay, recycle, and refine declarations.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipLinesJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    classes: Vec<EquipClassJson>,
    costs: Vec<EquipCostJson>,
    lint_exceptions: Vec<EquipLintExJson>,
    lines: Vec<EquipLineJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipClassJson {
    label: String,
    item_class: i32,
    gem: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipCostJson {
    tier: u8,
    class: String,
    gem: String,
    count: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipLintExJson {
    from: String,
    to: String,
    stat: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipMemberJson {
    item: String,
    name: String,
    tier: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipLineJson {
    id: String,
    slot: String,
    profession: i32,
    gender: i32,
    upgradable: bool,
    members: Vec<EquipMemberJson>,
    #[serde(default)]
    reason: Option<String>,
}

pub fn compile_equipment_lines<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EquipmentLinesTable<'a>>> {
    let src: EquipLinesJson = loader.read_json("items/equipment_lines.json")?;
    ensure!(
        src.format == "xlqy-equipment-lines" && src.schema_version == 1,
        "unsupported equipment_lines format/version"
    );

    let cls_offs: Vec<_> = src
        .classes
        .iter()
        .map(|c| {
            let label = Some(b.create_string(&c.label));
            let gem = Some(b.create_string(&c.gem));
            fb::EquipmentLineClassTable::create(
                b,
                &fb::EquipmentLineClassTableArgs {
                    label,
                    item_class: c.item_class,
                    gem,
                },
            )
        })
        .collect();
    let cost_offs: Vec<_> = src
        .costs
        .iter()
        .map(|c| {
            let class_label = Some(b.create_string(&c.class));
            let gem = Some(b.create_string(&c.gem));
            fb::EquipmentLineCostTable::create(
                b,
                &fb::EquipmentLineCostTableArgs {
                    tier: c.tier,
                    class_label,
                    gem,
                    count: c.count,
                },
            )
        })
        .collect();
    let ex_offs: Vec<_> = src
        .lint_exceptions
        .iter()
        .map(|e| {
            let from_item = Some(b.create_string(&e.from));
            let to_item = Some(b.create_string(&e.to));
            let stat = Some(b.create_string(&e.stat));
            fb::EquipmentLineLintExceptionTable::create(
                b,
                &fb::EquipmentLineLintExceptionTableArgs {
                    from_item,
                    to_item,
                    stat,
                },
            )
        })
        .collect();
    let line_offs: Vec<_> = src
        .lines
        .iter()
        .map(|l| {
            let mem_offs: Vec<_> = l
                .members
                .iter()
                .map(|m| {
                    let item = Some(b.create_string(&m.item));
                    let name = Some(b.create_string(&m.name));
                    fb::EquipmentLineMemberTable::create(
                        b,
                        &fb::EquipmentLineMemberTableArgs {
                            item,
                            name,
                            tier: m.tier,
                        },
                    )
                })
                .collect();
            let id = Some(b.create_string(&l.id));
            let slot = Some(b.create_string(&l.slot));
            let members = Some(b.create_vector(&mem_offs));
            let reason = l.reason.as_deref().map(|s| b.create_string(s));
            fb::EquipmentLineDeclTable::create(
                b,
                &fb::EquipmentLineDeclTableArgs {
                    id,
                    slot,
                    profession: l.profession,
                    gender: l.gender,
                    upgradable: l.upgradable,
                    members,
                    reason,
                    has_reason: l.reason.is_some(),
                },
            )
        })
        .collect();

    let format = Some(b.create_string(&src.format));
    let classes = Some(b.create_vector(&cls_offs));
    let costs = Some(b.create_vector(&cost_offs));
    let lint_exceptions = Some(b.create_vector(&ex_offs));
    let lines = Some(b.create_vector(&line_offs));
    Ok(fb::EquipmentLinesTable::create(
        b,
        &fb::EquipmentLinesTableArgs {
            format,
            schema_version: src.schema_version,
            classes,
            costs,
            lint_exceptions,
            lines,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InlayJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    stats: Vec<InlayStatJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InlayStatJson {
    stat: String,
    gem: String,
    legacy_scroll: String,
    tier: u8,
    base_cost: u32,
    value_per_stack: i32,
    weight: u32,
}

pub fn compile_equipment_inlay<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EquipmentInlayTable<'a>>> {
    let src: InlayJson = loader.read_json("items/equipment_inlay.json")?;
    ensure!(
        src.format == "xlqy-equipment-inlay" && src.schema_version == 1,
        "unsupported equipment_inlay format/version"
    );
    let offs: Vec<_> = src
        .stats
        .iter()
        .map(|s| {
            let stat = Some(b.create_string(&s.stat));
            let gem = Some(b.create_string(&s.gem));
            let legacy_scroll = Some(b.create_string(&s.legacy_scroll));
            fb::InlayStatDeclTable::create(
                b,
                &fb::InlayStatDeclTableArgs {
                    stat,
                    gem,
                    legacy_scroll,
                    tier: s.tier,
                    base_cost: s.base_cost,
                    value_per_stack: s.value_per_stack,
                    weight: s.weight,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let stats = Some(b.create_vector(&offs));
    Ok(fb::EquipmentInlayTable::create(
        b,
        &fb::EquipmentInlayTableArgs {
            format,
            schema_version: src.schema_version,
            stats,
        },
    ))
}

