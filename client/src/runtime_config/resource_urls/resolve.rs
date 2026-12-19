/// True when `id` names a validated XLQY 3.0 custom static item icon (`items/v3/<slug>.png`).
pub fn is_v3_static_item_icon(id: &str) -> bool {
    let Some(file) = id.strip_prefix("items/v3/") else {
        return false;
    };
    !file.is_empty()
        && file.ends_with(".png")
        && !file.contains('/')
        && !file.contains("..")
        && file.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
}

/// A registry asset ID's file on the static asset origin. Unknown IDs resolve
/// to an unloadable package URI so nothing falls back to a server route.
pub fn asset_url(static_base: &str, id: &str) -> String {
    if is_v3_static_item_icon(id) {
        return super::static_image_url(static_base, id);
    }
    match crate::package_assets::registry_path(id) {
        Some(path) => super::static_image_url(static_base, path),
        // Keeps the ID visible in traces; the package source rejects it.
        None => format!("xlqy://invalid/unknown-asset/{id}"),
    }
}

/// A source map's precompiled typed frame on the static asset origin.
#[cfg(test)]
pub fn map_url(static_base: &str, name: &str) -> Option<String> {
    crate::package_assets::map_file(name).map(|file| super::static_image_url(static_base, file))
}
