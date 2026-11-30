//! Typed map resources: the precompiled `S2cMapResource` frame for a source
//! map is a package file on the static asset origin, never a server route.

use super::super::clog;
use super::stream;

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
        let resource = match stream::file(relative)
            .await
            .map(|bytes| xlqy_wire::decode_s2c(&bytes))
        {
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

/// Warm a likely-next map (a portal destination): its typed frame and the
/// minimap image beside it. Tiles and scene images stay on demand.
pub fn prefetch_map(name: &str) {
    let Some(relative) = crate::package_assets::map_file(name) else {
        return;
    };
    stream::prefetch(relative.to_owned());
    if let Some(stem) = relative.strip_suffix(".fbs") {
        stream::prefetch(format!("{stem}.jpg"));
    }
}
