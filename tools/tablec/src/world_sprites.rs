//! Compiler for `sprites/actor_sprites.json`.

use crate::common::{InputLoader, StringPool};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpriteActionJson {
    name: String,
    category: String,
    id: String,
    fw: f32,
    fh: f32,
    dirs: i32,
    frames: i32,
    cx: f32,
    cy: f32,
    frame_ms: i32,
    first_frame_offset_y_by_direction: Vec<i32>,
    sheet_width: u32,
    sheet_height: u32,
    cell_width: u32,
    cell_height: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpriteDescJson {
    category: String,
    id: String,
    fw: f32,
    fh: f32,
    dirs: i32,
    frames: i32,
    cx: f32,
    cy: f32,
    frame_ms: i32,
    first_frame_offset_y_by_direction: Vec<i32>,
    sheet_width: u32,
    sheet_height: u32,
    cell_width: u32,
    cell_height: u32,
    actions: Vec<SpriteActionJson>,
    corpse_fades: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayerSpriteJson {
    center_y: f32,
    first_frame_offset_y_by_direction: Vec<i32>,
    actions: Vec<(String, i32, i32)>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActorSpritesFileJson {
    schema_version: u32,
    enemies: BTreeMap<String, SpriteDescJson>,
    npcs: BTreeMap<String, SpriteDescJson>,
    supplemental: BTreeMap<String, SpriteDescJson>,
    players: BTreeMap<String, PlayerSpriteJson>,
}

fn build_sprite_map<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    map: &BTreeMap<String, SpriteDescJson>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::SpriteDescEntryTable<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, d)| {
            let key_idx = pool.intern(k);
            let category_idx = pool.intern(&d.category);
            let id_idx = pool.intern(&d.id);
            let off_y = Some(b.create_vector(&d.first_frame_offset_y_by_direction));
            let act_offs: Vec<_> = d
                .actions
                .iter()
                .map(|a| {
                    let name_idx = pool.intern(&a.name);
                    let acat_idx = pool.intern(&a.category);
                    let aid_idx = pool.intern(&a.id);
                    let aoff_y = Some(b.create_vector(&a.first_frame_offset_y_by_direction));
                    fb::SpriteActionDescTable::create(
                        b,
                        &fb::SpriteActionDescTableArgs {
                            name_idx,
                            category_idx: acat_idx,
                            id_idx: aid_idx,
                            fw: a.fw,
                            fh: a.fh,
                            dirs: a.dirs,
                            frames: a.frames,
                            cx: a.cx,
                            cy: a.cy,
                            frame_ms: a.frame_ms,
                            first_frame_offset_y_by_direction: aoff_y,
                            sheet_width: a.sheet_width,
                            sheet_height: a.sheet_height,
                            cell_width: a.cell_width,
                            cell_height: a.cell_height,
                        },
                    )
                })
                .collect();
            let actions = Some(b.create_vector(&act_offs));
            fb::SpriteDescEntryTable::create(
                b,
                &fb::SpriteDescEntryTableArgs {
                    key_idx,
                    category_idx,
                    id_idx,
                    fw: d.fw,
                    fh: d.fh,
                    dirs: d.dirs,
                    frames: d.frames,
                    cx: d.cx,
                    cy: d.cy,
                    frame_ms: d.frame_ms,
                    first_frame_offset_y_by_direction: off_y,
                    sheet_width: d.sheet_width,
                    sheet_height: d.sheet_height,
                    cell_width: d.cell_width,
                    cell_height: d.cell_height,
                    actions,
                    corpse_fades: d.corpse_fades,
                },
            )
        })
        .collect();
    b.create_vector(&offs)
}

pub fn compile_actor_sprites<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
) -> Result<flatbuffers::WIPOffset<fb::ActorSpriteCatalogueTable<'a>>> {
    let src: ActorSpritesFileJson = loader.read_json("sprites/actor_sprites.json")?;
    ensure!(src.schema_version == 1, "unsupported actor_sprites schema");

    let enemies = Some(build_sprite_map(b, pool, &src.enemies));
    let npcs = Some(build_sprite_map(b, pool, &src.npcs));
    let supplemental = Some(build_sprite_map(b, pool, &src.supplemental));
    let player_offs: Vec<_> = src
        .players
        .iter()
        .map(|(k, p)| {
            let key = Some(b.create_string(k));
            let off_y = Some(b.create_vector(&p.first_frame_offset_y_by_direction));
            let act_offs: Vec<_> = p
                .actions
                .iter()
                .map(|(name, frames, frame_ms)| {
                    let n = Some(b.create_string(name));
                    fb::PlayerSpriteActionTable::create(
                        b,
                        &fb::PlayerSpriteActionTableArgs {
                            name: n,
                            frames: *frames,
                            frame_ms: *frame_ms,
                        },
                    )
                })
                .collect();
            let actions = Some(b.create_vector(&act_offs));
            fb::PlayerSpriteMetadataTable::create(
                b,
                &fb::PlayerSpriteMetadataTableArgs {
                    key,
                    center_y: p.center_y,
                    first_frame_offset_y_by_direction: off_y,
                    actions,
                },
            )
        })
        .collect();
    let players = Some(b.create_vector(&player_offs));
    Ok(fb::ActorSpriteCatalogueTable::create(
        b,
        &fb::ActorSpriteCatalogueTableArgs {
            schema_version: src.schema_version,
            enemies,
            npcs,
            supplemental,
            players,
        },
    ))
}
