/// A registry asset ID's file on the static asset origin. Unknown IDs resolve
/// to an unloadable package URI so nothing falls back to a server route.
pub fn asset_url(static_base: &str, id: &str) -> String {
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
