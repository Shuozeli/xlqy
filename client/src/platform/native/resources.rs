//! Typed map resources from the package and path fetches from the retained
//! authoritative game server (`/path`, or the transport in binary mode).

pub(super) mod steam;

use bevy::prelude::Vec2;
use std::io::Read;
use std::thread;
use url::Url;
use xlqy_core::{MapCoord, MapResource, PathResponse};

use crate::runtime::inbox::SESSION_INBOX;
use crate::{MovementTransportEvent, MAP_INBOX, MOVEMENT_TRANSPORT_INBOX, PATH_INBOX};

const MAX_RESOURCE_FRAME: u64 = super::framing::MAX_FRAME_BYTES as u64;

fn fetch_frame(url: &str) -> Option<xlqy_wire::S2cKind> {
    let response = ureq::get(url).call().ok()?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_RESOURCE_FRAME + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_RESOURCE_FRAME {
        return None;
    }
    Some(xlqy_wire::decode_s2c(&bytes))
}

fn path_url(
    base: &str,
    map: &str,
    start_x: u16,
    start_y: u16,
    end_x: u16,
    end_y: u16,
    mounted: bool,
) -> Option<String> {
    let mut url = Url::parse(&format!("{base}/path")).ok()?;
    url.query_pairs_mut()
        .append_pair("map", map)
        .append_pair("start_x", &start_x.to_string())
        .append_pair("start_y", &start_y.to_string())
        .append_pair("end_x", &end_x.to_string())
        .append_pair("end_y", &end_y.to_string())
        .append_pair("mounted", &mounted.to_string());
    Some(url.to_string())
}

/// Load the precompiled typed map frame from the package (Steam and
/// private-socket modes require one) or the static asset origin. The game
/// transport and server are never asked for map resources.
pub(super) fn fetch_map(name: &str) {
    if name.is_empty() {
        return;
    }
    let name = name.to_owned();
    let fatal = binary_resource_mode();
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

pub(super) fn fetch_path(map: &str, start: Vec2, end: Vec2, mounted: bool) {
    if binary_resource_mode() {
        steam::fetch_path(map, start, end, mounted);
        return;
    }
    let map = map.to_owned();
    let start_x = xlqy_core::source_coordinate(start.x);
    let start_y = xlqy_core::source_coordinate(start.y);
    let end_x = xlqy_core::source_coordinate(end.x);
    let end_y = xlqy_core::source_coordinate(end.y);
    let _ = thread::Builder::new()
        .name("xlqy-native-path".into())
        .spawn(move || {
            let reply = path_url(
                super::server_http_base(),
                &map,
                start_x,
                start_y,
                end_x,
                end_y,
                mounted,
            )
            .and_then(|url| fetch_frame(&url))
            .and_then(|event| match event {
                xlqy_wire::S2cKind::PathResponse(reply) => Some(reply),
                _ => None,
            })
            .unwrap_or_else(|| PathResponse {
                request_end: MapCoord {
                    x: i32::from(end_x),
                    y: i32::from(end_y),
                },
                effective_end: MapCoord {
                    x: i32::from(end_x),
                    y: i32::from(end_y),
                },
                ..Default::default()
            });
            *PATH_INBOX.lock().unwrap() = Some(reply);
        });
}

pub(super) fn fetch_remote_path(request: xlqy_core::remote_presentation::ManualPathRequest) {
    if binary_resource_mode() {
        steam::fetch_remote_path(request);
        return;
    }
    let _ = thread::Builder::new()
        .name("xlqy-native-peer-path".into())
        .spawn(move || {
            let encoded: String =
                url::form_urlencoded::byte_serialize(request.map_id.as_bytes()).collect();
            let query =
                crate::movement_sync::peer_manual_path::strict_source_query(&request, &encoded);
            let url = format!("{}/path?{query}", super::server_http_base());
            let path = fetch_frame(&url).and_then(|event| match event {
                xlqy_wire::S2cKind::PathResponse(path) => Some(path),
                _ => None,
            });
            MOVEMENT_TRANSPORT_INBOX
                .lock()
                .unwrap()
                .push(MovementTransportEvent::PeerManual(
                    crate::movement_sync::peer_manual_path::PeerManualEvent::PathReply(
                        xlqy_core::remote_presentation::ManualPathReply { request, path },
                    ),
                ));
        });
}

pub(super) fn binary_resource_mode() -> bool {
    super::endpoints::configured().is_ok_and(|endpoints| {
        #[cfg(not(unix))]
        let _ = endpoints;
        #[cfg(unix)]
        if endpoints.unix_socket.is_some() {
            return true;
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_query_preserves_chinese_map_name_and_coordinates() {
        // Arrange
        let base = "http://host:7003";

        // Act
        let url = path_url(base, "杭州城", 100, 200, 300, 400, true).unwrap();
        let parsed = Url::parse(&url).unwrap();
        let query = parsed
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();

        // Assert
        assert_eq!(query.get("map").map(|value| value.as_ref()), Some("杭州城"));
        assert_eq!(query.get("end_y").map(|value| value.as_ref()), Some("400"));
        assert_eq!(
            query.get("mounted").map(|value| value.as_ref()),
            Some("true")
        );
    }
}
