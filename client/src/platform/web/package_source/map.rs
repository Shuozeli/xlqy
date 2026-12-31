//! Typed map resources: the precompiled `S2cMapResource` frame for a source
//! map is a package file on the static asset origin, never a server route.

use super::super::clog;
use super::stream;
use crate::runtime_config::art_set;

/// Fetch one complete typed resource: terrain, roads, buildings, and
/// painter-order anchors. Missing or malformed FBS fails closed.
pub fn fetch_map(name: &str) {
    let name = name.to_string();
    wasm_bindgen_futures::spawn_local(async move {
        // The precompiled typed frame is a package file on the static asset
        // origin (Electron serves it from disk); the server has no map route.
        let Some(relative) = crate::package_assets::map_file(&name) else {
            clog(&format!("[map] {name}: not in the typed map package"));
            return;
        };
        let started = super::budget::now_ms();
        let fetched = stream::file(relative).await;
        let fetched_at = super::budget::now_ms();
        let decoded = fetched.map(|bytes| xlqy_wire::decode_s2c(&bytes));
        crate::runtime::map_timeline::record_map_frame(
            &name,
            fetched_at - started,
            super::budget::now_ms() - fetched_at,
        );
        let resource = match decoded {
            Ok(xlqy_wire::S2cKind::MapResource(resource)) if resource.map == name => resource,
            _ => {
                clog(&format!("[map] {name}: typed map frame unavailable"));
                return;
            }
        };
        clog(&format!(
            "[map] {name}: loaded {} ground + {} scene objects from fbs",
            resource.ground_objects.len(),
            resource.scene_objects.len()
        ));
        *crate::runtime::inbox::MAP_INBOX.lock().unwrap() = Some(*resource);
    });
}

/// Warm a likely-next map (a portal destination, a teleport item's map):
/// its typed frame and the minimap image beside it, then, once the frame
/// is in, the minimap texture and (desktop) the map image packs its ground
/// tiles and most used objects come from. Single tiles and objects stay on
/// demand: where the character lands is not known yet.
pub fn prefetch_map(name: &str) {
    let Some(relative) = crate::package_assets::map_file(name) else {
        return;
    };
    stream::prefetch(relative.to_owned());
    if let Some(stem) = relative.strip_suffix(".fbs") {
        let picture = art_set::address(format!("assets/{stem}.jpg"));
        stream::prefetch(picture.trim_start_matches("assets/").to_owned());
    }
    let name = name.to_owned();
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(bytes) = stream::file(relative).await else {
            return;
        };
        let Some(resource) = super::budget::run_in(super::budget::Lane::Images, || {
            match xlqy_wire::decode_s2c(&bytes) {
                xlqy_wire::S2cKind::MapResource(resource) if resource.map == name => Some(resource),
                _ => None,
            }
        })
        .await
        else {
            return;
        };
        if !resource.image.is_empty() {
            crate::runtime::asset_loading::warm_minimap(crate::static_asset_url(&resource.image));
        }
        super::xsm::prefetch_map_packs(&resource);
    });
}
