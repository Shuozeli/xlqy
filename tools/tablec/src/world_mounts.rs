//! Compilers for mounts (gameplay + render), pets, and summons catalogues.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct MountDefJson {
    name: String,
    source_profession: u8,
    profession: String,
    render_profession: String,
    mount_id: u8,
    level: u8,
    speed_bonus: i8,
    item_image: String,
    description: String,
}

#[derive(Debug, Deserialize)]
struct MountSourceContractJson {
    item_kind: u8,
    base_speed: u8,
    min_speed: i16,
    max_speed: i16,
    tick_ms: u16,
    mounted_z_offset: u8,
    item_list: String,
    item_list_sha256: String,
}

#[derive(Debug, Deserialize)]
struct SheetLayerJson {
    sheet: String,
    frame_width: u32,
    frame_height: u32,
    directions: u32,
    frames_per_direction: u32,
    center_x: i64,
    center_y: i64,
    #[serde(default)]
    first_frame_offset_y_by_direction: Vec<i32>,
}

#[derive(Debug, Deserialize)]
struct MountVisualJson {
    actions: BTreeMap<String, SheetLayerJson>,
}

#[derive(Debug, Default, Deserialize)]
struct EquipLayersJson {
    #[serde(default)]
    clothes: BTreeMap<String, SheetLayerJson>,
    #[serde(default)]
    weapon: BTreeMap<String, SheetLayerJson>,
}

#[derive(Debug, Deserialize)]
struct RiderActionJson {
    clothes: SheetLayerJson,
    weapon: SheetLayerJson,
    #[serde(default)]
    equipment_layers: EquipLayersJson,
}

#[derive(Debug, Deserialize)]
struct RiderVisualJson {
    actions: BTreeMap<String, RiderActionJson>,
}

#[derive(Debug, Deserialize)]
struct MountFileJson {
    schema_version: u8,
    source_contract: MountSourceContractJson,
    mounts: Vec<MountDefJson>,
    visuals: BTreeMap<String, MountVisualJson>,
    rider_visuals: BTreeMap<String, RiderVisualJson>,
    layer_orders: BTreeMap<String, Vec<String>>,
}

fn build_sheet<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    s: &SheetLayerJson,
) -> flatbuffers::WIPOffset<fb::MountSheetLayerTable<'a>> {
    let sheet = Some(b.create_string(&s.sheet));
    let off = Some(b.create_vector(&s.first_frame_offset_y_by_direction));
    fb::MountSheetLayerTable::create(
        b,
        &fb::MountSheetLayerTableArgs {
            sheet,
            frame_width: s.frame_width,
            frame_height: s.frame_height,
            directions: s.directions,
            frames_per_direction: s.frames_per_direction,
            center_x: s.center_x,
            center_y: s.center_y,
            first_frame_offset_y_by_direction: off,
        },
    )
}

fn build_named_sheets<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    map: &BTreeMap<String, SheetLayerJson>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::NamedMountSheetTable<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, v)| {
            let key = Some(b.create_string(k));
            let layer = Some(build_sheet(b, v));
            fb::NamedMountSheetTable::create(b, &fb::NamedMountSheetTableArgs { key, layer })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn compile_mounts<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::MountCatalogueTable<'a>>> {
    let src: MountFileJson = loader.read_json("items/mounts.json")?;
    ensure!(src.schema_version == 2, "unsupported mounts schema_version");

    let mount_offs: Vec<_> = src
        .mounts
        .iter()
        .map(|m| {
            let name = Some(b.create_string(&m.name));
            let profession = Some(b.create_string(&m.profession));
            let render_profession = Some(b.create_string(&m.render_profession));
            let item_image = Some(b.create_string(&m.item_image));
            let description = Some(b.create_string(&m.description));
            fb::MountDefinitionTable::create(
                b,
                &fb::MountDefinitionTableArgs {
                    name,
                    source_profession: m.source_profession,
                    profession,
                    render_profession,
                    mount_id: m.mount_id,
                    level: m.level,
                    speed_bonus: m.speed_bonus,
                    item_image,
                    description,
                },
            )
        })
        .collect();

    let vis_offs: Vec<_> = src
        .visuals
        .iter()
        .map(|(k, v)| {
            let key = Some(b.create_string(k));
            let actions = Some(build_named_sheets(b, &v.actions));
            fb::MountVisualEntryTable::create(b, &fb::MountVisualEntryTableArgs { key, actions })
        })
        .collect();

    let rider_offs: Vec<_> = src
        .rider_visuals
        .iter()
        .map(|(k, rv)| {
            let act_offs: Vec<_> = rv
                .actions
                .iter()
                .map(|(ak, ra)| {
                    let action_name = Some(b.create_string(ak));
                    let clothes = Some(build_sheet(b, &ra.clothes));
                    let weapon = Some(build_sheet(b, &ra.weapon));
                    let equip_clothes = Some(build_named_sheets(b, &ra.equipment_layers.clothes));
                    let equip_weapon = Some(build_named_sheets(b, &ra.equipment_layers.weapon));
                    fb::RiderActionEntryTable::create(
                        b,
                        &fb::RiderActionEntryTableArgs {
                            action_name,
                            clothes,
                            weapon,
                            equip_clothes,
                            equip_weapon,
                        },
                    )
                })
                .collect();
            let key = Some(b.create_string(k));
            let actions = Some(b.create_vector(&act_offs));
            fb::RiderVisualEntryTable::create(b, &fb::RiderVisualEntryTableArgs { key, actions })
        })
        .collect();

    let order_offs: Vec<_> = src
        .layer_orders
        .iter()
        .map(|(k, v)| {
            let key = Some(b.create_string(k));
            let orders = Some(str_vec(b, v));
            fb::MountLayerOrderEntryTable::create(
                b,
                &fb::MountLayerOrderEntryTableArgs { key, orders },
            )
        })
        .collect();

    let item_list = Some(b.create_string(&src.source_contract.item_list));
    let item_list_sha256 = Some(b.create_string(&src.source_contract.item_list_sha256));
    let mounts = Some(b.create_vector(&mount_offs));
    let visuals = Some(b.create_vector(&vis_offs));
    let rider_visuals = Some(b.create_vector(&rider_offs));
    let layer_orders = Some(b.create_vector(&order_offs));
    Ok(fb::MountCatalogueTable::create(
        b,
        &fb::MountCatalogueTableArgs {
            schema_version: src.schema_version,
            item_kind: src.source_contract.item_kind,
            base_speed: src.source_contract.base_speed,
            min_speed: src.source_contract.min_speed,
            max_speed: src.source_contract.max_speed,
            tick_ms: src.source_contract.tick_ms,
            mounted_z_offset: src.source_contract.mounted_z_offset,
            item_list,
            item_list_sha256,
            mounts,
            visuals,
            rider_visuals,
            layer_orders,
        },
    ))
}

