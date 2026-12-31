//! The server of the native process: the desktop shell's (its local server,
//! or the online one), or explicit variables in the scripted test modes.

#[cfg(unix)]
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use url::Url;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Endpoints {
    pub http_base: String,
    pub ws_url: String,
    pub asset_base: String,
    #[cfg(unix)]
    pub unix_socket: Option<PathBuf>,
}

static ENDPOINTS: LazyLock<Result<Endpoints, String>> =
    LazyLock::new(|| match super::desktop_shell::server_addresses() {
        Some((http, ws)) => Endpoints::parse(&http, &ws, None),
        None => Endpoints::from_env(),
    });

impl Endpoints {
    fn checked_base(raw: &str, schemes: &[&str], root_only: bool) -> Result<String, String> {
        let url = Url::parse(raw).map_err(|error| format!("invalid endpoint URL: {error}"))?;
        if !schemes.contains(&url.scheme())
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || (root_only && url.path() != "/")
        {
            return Err("endpoint must be an absolute URL with the expected scheme and no credentials, query, or fragment".into());
        }
        Ok(url.as_str().trim_end_matches('/').to_owned())
    }

    pub(super) fn parse(http: &str, ws: &str, assets: Option<&str>) -> Result<Self, String> {
        let http_base = Self::checked_base(http, &["http", "https"], true)?;
        let ws_url = Self::checked_base(ws, &["ws", "wss"], false)?;
        if Url::parse(&ws_url).expect("checked above").path() != "/ws" {
            return Err("native game WebSocket URL must end in /ws".into());
        }
        // The game server serves no assets: without XLQY_NATIVE_ASSET_BASE the
        // client must render from a local package (checked at startup).
        let asset_base = match assets {
            Some(value) => Self::checked_base(value, &["http", "https"], false)?,
            None => String::new(),
        };
        Ok(Self {
            http_base,
            ws_url,
            asset_base,
            #[cfg(unix)]
            unix_socket: None,
        })
    }

    fn from_env() -> Result<Self, String> {
        if let Some(socket) = std::env::var_os("XLQY_NATIVE_UNIX_SOCKET") {
            #[cfg(unix)]
            {
                let path = Self::checked_unix_socket(Path::new(&socket))?;
                return Ok(Self {
                    http_base: String::new(),
                    ws_url: String::new(),
                    asset_base: String::new(),
                    unix_socket: Some(path),
                });
            }
            #[cfg(not(unix))]
            return Err(format!(
                "XLQY_NATIVE_UNIX_SOCKET is not supported on this platform: {socket:?}"
            ));
        }
        let http = std::env::var("XLQY_NATIVE_HTTP_BASE")
            .map_err(|_| "set XLQY_NATIVE_HTTP_BASE explicitly".to_owned())?;
        let ws = std::env::var("XLQY_NATIVE_WS_URL")
            .map_err(|_| "set XLQY_NATIVE_WS_URL explicitly".to_owned())?;
        let assets = std::env::var("XLQY_NATIVE_ASSET_BASE").ok();
        Self::parse(&http, &ws, assets.as_deref())
    }

    #[cfg(unix)]
    fn checked_unix_socket(path: &Path) -> Result<PathBuf, String> {
        if !path.is_absolute()
            || path.file_name().is_none()
            || path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Err("XLQY_NATIVE_UNIX_SOCKET must be an absolute path without '..'".into());
        }
        Ok(path.to_path_buf())
    }
}

pub(super) fn configured() -> Result<&'static Endpoints, &'static str> {
    ENDPOINTS.as_ref().map_err(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_native_server_and_asset_origins_are_separate() {
        // Arrange
        let http = "http://dev.example.com:7003/";
        let ws = "ws://dev.example.com:7003/ws";

        // Act
        let endpoints = Endpoints::parse(http, ws, Some("https://cdn.example/game/")).unwrap();

        // Assert
        assert_eq!(endpoints.http_base, http.trim_end_matches('/'));
        assert_eq!(endpoints.ws_url, ws);
        assert_eq!(endpoints.asset_base, "https://cdn.example/game");
    }

    #[test]
    fn missing_asset_origin_never_defaults_to_the_game_server() {
        // Arrange
        let http = "http://host:7003";

        // Act
        let endpoints = Endpoints::parse(http, "ws://host:7003/ws", None).unwrap();

        // Assert
        assert!(endpoints.asset_base.is_empty());
    }

    #[test]
    fn native_endpoint_rejects_credentials_and_wrong_transport() {
        // Arrange
        let http = "http://user:secret@host:7003";

        // Act
        let credentials = Endpoints::parse(http, "ws://host:7003/ws", None);
        let wrong_transport = Endpoints::parse("http://host:7003", "http://host:7003/ws", None);

        // Assert
        assert!(credentials.is_err());
        assert!(wrong_transport.is_err());
    }

    #[test]
    fn native_endpoint_requires_the_binary_game_socket_path() {
        // Arrange
        let http = "http://host:7003";

        // Act
        let wrong_path = Endpoints::parse(http, "ws://host:7003/other", None);

        // Assert
        assert!(wrong_path.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn unix_socket_path_rejects_relative_and_parent_traversal() {
        // Arrange
        let valid = Path::new("/private/tmp/xlqy-owned/game.sock");

        // Act
        let accepted = Endpoints::checked_unix_socket(valid);
        let relative = Endpoints::checked_unix_socket(Path::new("game.sock"));
        let traversal = Endpoints::checked_unix_socket(Path::new("/private/tmp/../game.sock"));

        // Assert
        assert_eq!(accepted.unwrap(), valid);
        assert!(relative.is_err());
        assert!(traversal.is_err());
    }
}
