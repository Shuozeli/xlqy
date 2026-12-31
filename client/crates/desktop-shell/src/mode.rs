//! Which game server the game talks to (desktop/electron/mode.js).
//!
//! Online play is the default. `--offline` or `XLQY_MODE=offline` starts the
//! bundled server instead; an explicit `--online` wins over both, because
//! the login screen's switch restarts the game with one.

use url::Url;

use crate::{Environment, ShellError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayMode {
    Offline,
    Online { ws_url: String, http_base: String },
}

impl PlayMode {
    pub fn is_offline(&self) -> bool {
        matches!(self, Self::Offline)
    }
}

pub fn play_mode(
    args: &[String],
    environment: &Environment,
    default_server_url: &str,
) -> Result<PlayMode, ShellError> {
    let online = args.iter().any(|arg| arg == "--online");
    let mode = environment.text("XLQY_MODE");
    if !online {
        if args.iter().any(|arg| arg == "--offline") || mode.as_deref() == Some("offline") {
            return Ok(PlayMode::Offline);
        }
        if let Some(unknown) = mode.filter(|mode| mode != "online") {
            return Err(ShellError(format!("未知的 XLQY_MODE：{unknown}")));
        }
    }
    let ws_url = environment
        .text("XLQY_SERVER_URL")
        .unwrap_or_else(|| default_server_url.to_owned());
    online_mode(ws_url)
}

fn online_mode(ws_url: String) -> Result<PlayMode, ShellError> {
    let url = Url::parse(&ws_url).map_err(|_| ShellError(format!("服务器地址无效：{ws_url}")))?;
    let scheme = match url.scheme() {
        "ws" => "http",
        "wss" => "https",
        _ => "",
    };
    let (Some(host), true) = (
        url.host_str(),
        !scheme.is_empty() && url.path() == "/ws" && url.query().is_none(),
    ) else {
        return Err(ShellError(format!(
            "服务器地址必须是 ws(s)://<host>/ws：{ws_url}"
        )));
    };
    let http_base = match url.port() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    };
    Ok(PlayMode::Online { ws_url, http_base })
}

/// The language the launcher chose (`--locale=zh|en`, else `XLQY_LOCALE`);
/// `None` keeps the player's last choice in the game.
pub fn locale_choice(
    args: &[String],
    environment: &Environment,
) -> Result<Option<String>, ShellError> {
    let value = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--locale="))
        .map(str::to_owned)
        .or_else(|| environment.text("XLQY_LOCALE"))
        .filter(|value| !value.is_empty());
    match value.as_deref() {
        None | Some("zh" | "en") => Ok(value),
        Some(unknown) => Err(ShellError(format!("未知的界面语言：{unknown}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = "wss://game.example.com/ws";

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn online_play_on_the_build_server_is_the_default() {
        // Arrange
        let environment = Environment::default();

        // Act
        let mode = play_mode(&[], &environment, DEFAULT);

        // Assert
        assert_eq!(
            mode,
            Ok(PlayMode::Online {
                ws_url: DEFAULT.into(),
                http_base: "https://game.example.com".into(),
            })
        );
    }

    #[test]
    fn offline_comes_from_the_flag_or_the_environment() {
        // Arrange
        let environment = Environment::from_pairs(&[("XLQY_MODE", "offline")]);

        // Act
        let by_flag = play_mode(&args(&["--offline"]), &Environment::default(), DEFAULT);
        let by_environment = play_mode(&[], &environment, DEFAULT);

        // Assert
        assert_eq!(by_flag, Ok(PlayMode::Offline));
        assert_eq!(by_environment, Ok(PlayMode::Offline));
    }

    #[test]
    fn an_explicit_online_flag_wins_over_an_offline_environment() {
        // Arrange
        let environment = Environment::from_pairs(&[
            ("XLQY_MODE", "offline"),
            ("XLQY_SERVER_URL", "ws://192.0.2.10:8080/ws"),
        ]);

        // Act
        let mode = play_mode(&args(&["--online"]), &environment, DEFAULT);

        // Assert
        assert_eq!(
            mode,
            Ok(PlayMode::Online {
                ws_url: "ws://192.0.2.10:8080/ws".into(),
                http_base: "http://192.0.2.10:8080".into(),
            })
        );
    }

    #[test]
    fn bad_server_addresses_and_modes_are_refused() {
        // Arrange
        let bad = [
            ("XLQY_SERVER_URL", "https://game.example.com/ws"),
            ("XLQY_SERVER_URL", "wss://game.example.com/other"),
            ("XLQY_SERVER_URL", "wss://game.example.com/ws?x=1"),
            ("XLQY_SERVER_URL", "not a url"),
            ("XLQY_MODE", "lan"),
        ];

        // Act
        let modes = bad.map(|pair| play_mode(&[], &Environment::from_pairs(&[pair]), DEFAULT));

        // Assert
        assert!(modes.iter().all(Result::is_err));
    }

    #[test]
    fn the_locale_flag_wins_and_unknown_values_are_refused() {
        // Arrange
        let environment = Environment::from_pairs(&[("XLQY_LOCALE", "zh")]);

        // Act
        let flag = locale_choice(&args(&["--locale=en"]), &environment);
        let fallback = locale_choice(&[], &environment);
        let none = locale_choice(&[], &Environment::default());
        let unknown = locale_choice(&args(&["--locale=fr"]), &environment);

        // Assert
        assert_eq!(flag, Ok(Some("en".into())));
        assert_eq!(fallback, Ok(Some("zh".into())));
        assert_eq!(none, Ok(None));
        assert!(unknown.is_err());
    }
}
