/// Resolve source-map image references at the configured static origin.
pub fn static_image_url(static_base: &str, reference: &str) -> String {
    if reference.starts_with("http://") || reference.starts_with("https://") {
        return reference.to_string();
    }
    let path = reference.trim_start_matches('/');
    if let Some(image) = path.strip_prefix("png/source/image/") {
        return format!("{static_base}/assets/img/{image}");
    }
    if let Some(tile) = path.strip_prefix("png/source/tile/") {
        return format!("{static_base}/assets/tiles/{tile}");
    }
    if path.starts_with("assets/") {
        format!("{static_base}/{path}")
    } else {
        format!("{static_base}/assets/{path}")
    }
}
