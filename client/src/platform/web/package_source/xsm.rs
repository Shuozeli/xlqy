//! The desktop launcher's map image packs (`package_assets::xsm`). With
//! `asset-xsm=on` (the Electron shell over installed content) the list of
//! packs is fetched once at startup; until it has arrived, and for any image
//! it does not cover, requests take the PNG path.
//!
//! A map image directory is one fetch: its `.xmp` lands in the stream's
//! memory cache, its parsed table here, and every other tile or object of
//! that directory is a memory hit. An image decodes with zstd in budgeted
//! steps of the image lane (`budget::Lane::Images`). Any miss or invalid
//! file returns `None` for the PNG path.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::package_assets::xsm::{ImageDecoder, MapPack, XsmList, LIST_RELATIVE};

use super::budget::Lane;
use super::{budget, stream};

static LIST: Mutex<Option<Arc<XsmList>>> = Mutex::new(None);
/// Parsed pack tables (`None`: missing or invalid). The pack bytes stay in
/// the stream's byte-bounded memory cache.
static PACKS: Mutex<Option<HashMap<String, Option<Arc<MapPack>>>>> = Mutex::new(None);

/// Output bytes decoded per budget slice: about a millisecond of zstd.
const DECODE_STEP_BYTES: usize = 256 * 1024;

/// Start loading `xsm/index.txt` when the page asks for map packs.
pub(super) fn start() {
    if !crate::runtime_config::page_flags::asset_xsm_enabled() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        let parsed = match stream::file(LIST_RELATIVE).await {
            Ok(bytes) => budget::run(|| std::str::from_utf8(&bytes).ok().and_then(XsmList::parse)).await,
            Err(_) => None,
        };
        match parsed {
            Some(list) => {
                super::super::clog(&format!("[assets] map packs for {} image groups", list.len()));
                *LIST.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(list));
            }
            None => super::super::clog("[assets] no usable map pack list: map images from PNG"),
        }
    });
}

fn list() -> Option<Arc<XsmList>> {
    LIST.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// The pack bytes and parsed table of `pack`.
async fn pack(pack: &str) -> Option<(Arc<Vec<u8>>, Arc<MapPack>)> {
    let known = PACKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .get(pack)
        .cloned();
    if let Some(known) = known {
        let table = known?;
        let bytes = stream::file(pack).await.ok()?;
        return Some((bytes, table));
    }
    let bytes = stream::file(pack).await.ok();
    let parsed = match &bytes {
        Some(bytes) => budget::run_in(Lane::Images, || MapPack::parse(bytes).ok().map(Arc::new)).await,
        None => None,
    };
    if parsed.is_none() {
        super::pack_unusable(pack);
    }
    PACKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(pack.to_owned(), parsed.clone());
    Some((bytes?, parsed?))
}

/// `relative` decoded from its map pack as a raw frame (`frames::raw`),
/// or `None` for the PNG path. Also reports how long reading the pack
/// took (milliseconds).
pub(super) async fn load(relative: &str) -> Option<(Vec<u8>, f64)> {
    let list = list()?;
    let (pack_path, name) = list.locate(relative)?;
    let started = budget::now_ms();
    let (bytes, table) = pack(&pack_path).await?;
    let fetch_ms = budget::now_ms() - started;
    let unusable = |_: &_| super::pack_unusable(&pack_path);
    let mut decoder =
        budget::run_in(Lane::Images, || ImageDecoder::new(table.image(&bytes, name)?).inspect_err(unusable).ok()).await?;
    drop(bytes);
    while !budget::run_in(Lane::Images, || decoder.step(DECODE_STEP_BYTES)).await.inspect_err(unusable).ok()? {}
    Some((decoder.finish()?, fetch_ms))
}

/// Packs fetched ahead for a likely-next map: its ground tile set and its
/// most referenced object directories (each pack is read whole into the
/// stream's memory cache, so a few at most).
const PREFETCH_OBJECT_PACKS: usize = 8;

/// Fetch the image packs of `map` into memory ahead of entering it.
pub(super) fn prefetch_map_packs(map: &xlqy_core::MapResource) {
    let Some(list) = list() else {
        return;
    };
    let pack_of = |reference: &str| {
        let url = crate::static_asset_url(reference);
        let relative = crate::package_assets::AssetReference::from_package_uri(&url)
            .ok()
            .and_then(|reference| crate::package_assets::relative_path(reference).ok())?;
        list.locate(&relative).map(|(pack, _)| pack)
    };
    if let Some(name) = map.tile_names.first() {
        let base = map.tile_base.trim_end_matches('/');
        if let Some(pack) = pack_of(&format!("{base}/{name}.png")) {
            stream::prefetch(pack);
        }
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for object in map.ground_objects.iter().chain(&map.scene_objects) {
        if let Some(pack) = (!object.sprite.is_empty()).then(|| pack_of(&object.sprite)).flatten() {
            *counts.entry(pack).or_default() += 1;
        }
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (pack, _) in ranked.into_iter().take(PREFETCH_OBJECT_PACKS) {
        stream::prefetch(pack);
    }
}
