//! Map files.

use std::thread;

use super::{send::try_send_bytes, ASSET_STORE};

pub fn fetch_path(map: &str, start: glam::Vec2, end: glam::Vec2, mounted: bool) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_path(map, start, end, mounted, crate::monotonic_elapsed(), send);
}

pub fn fetch_remote_path(request: xlqy_core::remote_presentation::ManualPathRequest) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_remote_path(request, crate::monotonic_elapsed(), send);
}

pub fn prefetch_map(map_name: &str) {
    fetch_map(map_name);
}

pub fn fetch_map(map_name: &str) {
    if map_name.is_empty() {
        return;
    }
    let Some(store) = ASSET_STORE.lock().unwrap().clone() else {
        return;
    };
    let name = map_name.to_owned();
    let _ = thread::Builder::new()
        .name("xlqy-map-load".into())
        .spawn(move || {
            if let Some(res) = store.read_map_resource(&name) {
                *crate::MAP_INBOX.lock().unwrap() = Some(res);
            }
        });
}
