//! Compilers for `operations/old_player_gifts.json` and `operations/holiday_gifts.json`.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldBaseItemJson {
    name: String,
    count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldBaseJson {
    gold: u64,
    items: Vec<OldBaseItemJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldLineItemJson {
    name: String,
    every: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldLineJson {
    max: u32,
    #[serde(default)]
    gold_each: u64,
    #[serde(default)]
    items: Vec<OldLineItemJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldPersonalJson {
    online_hours: OldLineJson,
    tower_floor: OldLineJson,
    enhance_stars: OldLineJson,
    pet_aptitude: OldLineJson,
    saved_wan: OldLineJson,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldPlayerGiftsJson {
    format: String,
    version: u32,
    batch: String,
    min_online_hours: u32,
    free_money_per_character: u64,
    title_id: String,
    everyone: OldBaseJson,
    personal: OldPersonalJson,
}

fn build_old_line<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    l: &OldLineJson,
) -> flatbuffers::WIPOffset<fb::OldGiftLineTable<'a>> {
    let offs: Vec<_> = l
        .items
        .iter()
        .map(|i| {
            let name = Some(b.create_string(&i.name));
            fb::OldGiftLineItemTable::create(
                b,
                &fb::OldGiftLineItemTableArgs {
                    name,
                    every: i.every,
                },
            )
        })
        .collect();
    let items = Some(b.create_vector(&offs));
    fb::OldGiftLineTable::create(
        b,
        &fb::OldGiftLineTableArgs {
            max_val: l.max,
            gold_each: l.gold_each,
            items,
        },
    )
}

pub fn compile_old_player_gifts<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::OldPlayerGiftsTable<'a>>> {
    let src: OldPlayerGiftsJson = loader.read_json("operations/old_player_gifts.json")?;
    ensure!(
        src.format == "xlqy-old-player-gifts" && src.version == 1,
        "unsupported old_player_gifts format/version"
    );
    let ev_offs: Vec<_> = src
        .everyone
        .items
        .iter()
        .map(|i| {
            let name = Some(b.create_string(&i.name));
            fb::OldGiftBaseItemTable::create(
                b,
                &fb::OldGiftBaseItemTableArgs {
                    name,
                    count: i.count,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let batch = Some(b.create_string(&src.batch));
    let title_id = Some(b.create_string(&src.title_id));
    let everyone_items = Some(b.create_vector(&ev_offs));
    let online_hours = Some(build_old_line(b, &src.personal.online_hours));
    let tower_floor = Some(build_old_line(b, &src.personal.tower_floor));
    let enhance_stars = Some(build_old_line(b, &src.personal.enhance_stars));
    let pet_aptitude = Some(build_old_line(b, &src.personal.pet_aptitude));
    let saved_wan = Some(build_old_line(b, &src.personal.saved_wan));
    Ok(fb::OldPlayerGiftsTable::create(
        b,
        &fb::OldPlayerGiftsTableArgs {
            format,
            version: src.version,
            batch,
            min_online_hours: src.min_online_hours,
            free_money_per_character: src.free_money_per_character,
            title_id,
            everyone_gold: src.everyone.gold,
            everyone_items,
            online_hours,
            tower_floor,
            enhance_stars,
            pet_aptitude,
            saved_wan,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HolidayItemJson {
    name: String,
    count: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HolidayGiftJson {
    id: String,
    title: String,
    letter: Vec<String>,
    from: String,
    to: String,
    usable_days: u16,
    bound: bool,
    items: Vec<HolidayItemJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HolidayGiftsFileJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    gifts: Vec<HolidayGiftJson>,
}

pub fn compile_holiday_gifts<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::HolidayGiftsTable<'a>>> {
    let src: HolidayGiftsFileJson = loader.read_json("operations/holiday_gifts.json")?;
    ensure!(
        src.format == "xlqy-holiday-gifts" && src.version == 1,
        "unsupported holiday_gifts format/version"
    );
    let offs: Vec<_> = src
        .gifts
        .iter()
        .map(|g| {
            let id = Some(b.create_string(&g.id));
            let title = Some(b.create_string(&g.title));
            let letter = Some(str_vec(b, &g.letter));
            let from_date = Some(b.create_string(&g.from));
            let to_date = Some(b.create_string(&g.to));
            let item_offs: Vec<_> = g
                .items
                .iter()
                .map(|i| {
                    let name = Some(b.create_string(&i.name));
                    fb::HolidayGiftItemTable::create(
                        b,
                        &fb::HolidayGiftItemTableArgs {
                            name,
                            count: i.count,
                        },
                    )
                })
                .collect();
            let items = Some(b.create_vector(&item_offs));
            fb::HolidayGiftTable::create(
                b,
                &fb::HolidayGiftTableArgs {
                    id,
                    title,
                    letter,
                    from_date,
                    to_date,
                    usable_days: g.usable_days,
                    bound: g.bound,
                    items,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let gifts = Some(b.create_vector(&offs));
    Ok(fb::HolidayGiftsTable::create(
        b,
        &fb::HolidayGiftsTableArgs {
            format,
            version: src.version,
            gifts,
        },
    ))
}
