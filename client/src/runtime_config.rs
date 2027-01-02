//! Runtime endpoint discovery for the browser client.
//!
//! The WASM binary must not contain a machine address.  The file server owns
//! the page-level configuration; the game connection remains an independent
//! endpoint.  Query parameters are useful for review environments and override
//! the corresponding `<meta>` values without enabling the debug clock.

pub(crate) mod art_set;
pub(crate) mod asset_urls;
pub(crate) mod memo;
pub(crate) mod frame_image_loader;
pub(crate) mod owned_reader;
pub(crate) mod page_flags;
pub(crate) mod platform;
pub(crate) mod play_mode;
pub(crate) mod wardrobe_preview;
pub(crate) mod world_compositing;
mod resource_urls;
pub use resource_urls::{asset_url, is_v3_static_item_icon, static_image_url};

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeConfig {
    pub ws_url: String,
    pub server_http_base: String,
    pub static_asset_base: String,
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeInputs {
    pub page_origin: String,
    pub page_hostname: String,
    pub page_protocol: String,
    pub server_hostname: Option<String>,
    pub server_port: Option<String>,
    pub ws_url: Option<String>,
    pub server_http_base: Option<String>,
    pub static_asset_base: Option<String>,
}

#[cfg(any(target_arch = "wasm32", test))]
fn populated(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(any(target_arch = "wasm32", test))]
fn authority(hostname: &str, port: Option<&str>) -> String {
    match port.filter(|port| !port.is_empty()) {
        Some(port) => format!("{hostname}:{port}"),
        None => hostname.to_owned(),
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub fn resolve(inputs: RuntimeInputs) -> RuntimeConfig {
    let hostname = populated(inputs.server_hostname).unwrap_or(inputs.page_hostname);
    let port = populated(inputs.server_port);
    let secure = inputs.page_protocol.eq_ignore_ascii_case("https:");
    let server_authority = authority(&hostname, port.as_deref());
    let server_http_base = populated(inputs.server_http_base).unwrap_or_else(|| {
        format!(
            "{}://{server_authority}",
            if secure { "https" } else { "http" }
        )
    });
    let ws_url = populated(inputs.ws_url).unwrap_or_else(|| {
        format!(
            "{}://{server_authority}/ws",
            if secure { "wss" } else { "ws" }
        )
    });
    RuntimeConfig {
        ws_url: ws_url.trim_end_matches('/').to_owned(),
        server_http_base: server_http_base.trim_end_matches('/').to_owned(),
        static_asset_base: populated(inputs.static_asset_base)
            .unwrap_or(inputs.page_origin)
            .trim_end_matches('/')
            .to_owned(),
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn query_param(search: &str, name: &str) -> Option<String> {
    search.trim_start_matches('?').split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (key == name && !value.is_empty()).then(|| {
            js_sys::decode_uri_component(value)
                .ok()
                .and_then(|decoded| decoded.as_string())
                .unwrap_or_else(|| value.to_owned())
        })
    })
}

/// A non-empty `<meta name>` content of the page.
#[cfg(target_arch = "wasm32")]
pub(crate) fn meta(name: &str) -> Option<String> {
    let document = web_sys::window()?.document()?;
    document
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()??
        .get_attribute("content")
        .filter(|value| !value.trim().is_empty())
}

#[cfg(target_arch = "wasm32")]
pub fn from_page() -> RuntimeConfig {
    let window = web_sys::window().expect("browser window is available");
    let location = window.location();
    let search = location.search().unwrap_or_default();
    let query_or_meta =
        |query: &str, meta_name: &str| query_param(&search, query).or_else(|| meta(meta_name));
    resolve(RuntimeInputs {
        page_origin: location.origin().unwrap_or_default(),
        page_hostname: location.hostname().unwrap_or_default(),
        page_protocol: location.protocol().unwrap_or_else(|_| "http:".into()),
        server_hostname: query_or_meta("server-hostname", "xlqy-server-hostname"),
        server_port: query_or_meta("server-port", "xlqy-server-port"),
        ws_url: query_param(&search, "ws-url").or_else(|| meta("xlqy-ws-url")),
        server_http_base: query_param(&search, "server-http-base")
            .or_else(|| meta("xlqy-server-http-base")),
        static_asset_base: query_param(&search, "asset-base").or_else(|| meta("xlqy-asset-base")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> RuntimeInputs {
        RuntimeInputs {
            page_origin: "http://files.tailnet:9393".into(),
            page_hostname: "files.tailnet".into(),
            page_protocol: "http:".into(),
            server_hostname: None,
            server_port: Some("7003".into()),
            ws_url: None,
            server_http_base: None,
            static_asset_base: None,
        }
    }

    #[test]
    fn page_host_and_configured_game_port_are_independent_from_file_origin() {
        assert_eq!(
            resolve(page()),
            RuntimeConfig {
                ws_url: "ws://files.tailnet:7003/ws".into(),
                server_http_base: "http://files.tailnet:7003".into(),
                static_asset_base: "http://files.tailnet:9393".into(),
            }
        );
    }

    #[test]
    fn configured_game_hostname_and_explicit_asset_host_win() {
        let mut inputs = page();
        inputs.server_hostname = Some("macmini.tailnet".into());
        inputs.server_port = Some("17403".into());
        inputs.static_asset_base = Some("http://cdn.tailnet:9444/".into());
        let config = resolve(inputs);
        assert_eq!(config.ws_url, "ws://macmini.tailnet:17403/ws");
        assert_eq!(config.server_http_base, "http://macmini.tailnet:17403");
        assert_eq!(config.static_asset_base, "http://cdn.tailnet:9444");
    }

    #[test]
    fn https_pages_derive_secure_connection_schemes() {
        let mut inputs = page();
        inputs.page_protocol = "https:".into();
        let config = resolve(inputs);
        assert!(config.ws_url.starts_with("wss://"));
        assert!(config.server_http_base.starts_with("https://"));
    }
}
