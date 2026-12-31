//! Typed map resources from the package, and path requests over the game
//! connection, as in the browser build.

pub(super) mod socket_paths;

use std::thread;

use xlqy_core::MapResource;

use crate::runtime::inbox::SESSION_INBOX;
use crate::MAP_INBOX;

const MAX_RESOURCE_FRAME: u64 = super::framing::MAX_FRAME_BYTES as u64;

/// Load the precompiled typed map frame from the package or the static asset origin. The game
/// transport and server are never asked for map resources.
pub(super) fn fetch_map(name: &str) {
    if name.is_empty() {
        return;
    }
    let name = name.to_owned();
    let fatal = super::package_assets_enabled();
    let _ = thread::Builder::new()
        .name("xlqy-native-map".into())
        .spawn(move || match load_map(&name) {
            Ok(resource) => *MAP_INBOX.lock().unwrap() = Some(resource),
            Err(reason) => {
                eprintln!("xlqy map {name:?}: {reason}");
                if fatal {
                    SESSION_INBOX
                        .lock()
                        .unwrap()
                        .push(xlqy_app::SessionEvent::ConnectionLost);
                }
            }
        });
}

/// Warm a likely-next map (a portal destination, a teleport item's map): its
/// minimap is decoded before the map is entered. The rest is read from the
/// disk fast enough on arrival.
pub(super) fn prefetch_map(name: &str) {
    if crate::package_assets::map_file(name).is_none() {
        return;
    }
    let name = name.to_owned();
    let _ = thread::Builder::new()
        .name("xlqy-native-map-ahead".into())
        .spawn(move || match load_map(&name) {
            Ok(resource) if resource.image.is_empty() => {}
            Ok(resource) => {
                let picture = crate::static_asset_url(&resource.image);
                crate::runtime::asset_loading::warm_minimap(picture);
            }
            Err(reason) => eprintln!("xlqy map {name:?} ahead: {reason}"),
        });
}

fn load_map(name: &str) -> Result<MapResource, String> {
    let file = crate::package_assets::map_file(name).ok_or("not in the typed map package")?;
    let bytes = match super::PACKAGE_ASSETS.as_ref() {
        Ok(Some(package)) => package
            .read(crate::package_assets::AssetReference::Static(file))
            .map_err(|error| error.to_string())?,
        _ => {
            let base = super::endpoints::configured()?.asset_base.as_str();
            super::local_assets::HttpPackage::new(base)
                .and_then(|package| package.read_relative(file))
                .map_err(|error| error.to_string())?
        }
    };
    decode_map(name, &bytes)
}

fn decode_map(name: &str, bytes: &[u8]) -> Result<MapResource, String> {
    if bytes.len() as u64 > MAX_RESOURCE_FRAME {
        return Err("typed map frame exceeds the frame limit".into());
    }
    match xlqy_wire::decode_s2c(bytes) {
        xlqy_wire::S2cKind::MapResource(resource) if resource.map == name => Ok(*resource),
        xlqy_wire::S2cKind::MapResource(_) => Err("typed map frame names another map".into()),
        _ => Err("file is not a typed map frame".into()),
    }
}

pub(super) use socket_paths::{fetch_path, fetch_remote_path};
